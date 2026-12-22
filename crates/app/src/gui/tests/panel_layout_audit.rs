//! UIX-26: the user can dock, resize, tab, split, float and hide each panel; the layout is saved
//! and comes back on the next start with every panel within 1 pixel of where it was.

use super::*;
use layouts::{apply_panel_action, panel_state, PanelAction, PanelState};

/// Where each panel is, in screen points: its docked viewport, or its floating window's
/// rectangle; `None` when hidden.
fn placement(app: &mut OrionApp) -> Vec<(&'static str, Option<egui::Rect>)> {
    DOCK_PANELS
        .iter()
        .map(|panel| {
            let rect = match panel_state(&app.dock_state, panel) {
                PanelState::Hidden => None,
                PanelState::Docked => Some(panel_rect(app, panel)),
                PanelState::Floating => {
                    let [x, y, w, h] = app.floating_panels[*panel];
                    Some(egui::Rect::from_min_size(
                        egui::pos2(x, y),
                        egui::vec2(w, h),
                    ))
                }
            };
            (*panel, rect)
        })
        .collect()
}

/// Every on-screen text equal to `text`, top to bottom.
fn rects_of(output: &egui::FullOutput, text: &str) -> Vec<egui::Rect> {
    let mut found: Vec<egui::Rect> = texts(output)
        .into_iter()
        .filter(|(t, _)| t == text)
        .map(|(_, r)| r)
        .collect();
    found.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    found
}

fn settle(ctx: &egui::Context, app: &mut OrionApp, size: egui::Vec2) {
    for _ in 0..4 {
        frame_at(ctx, app, size, vec![]);
    }
}

fn assert_within_one_pixel(
    want: &[(&'static str, Option<egui::Rect>)],
    got: &[(&'static str, Option<egui::Rect>)],
    what: &str,
) {
    for ((panel, want), (_, got)) in want.iter().zip(got) {
        match (want, got) {
            (None, None) => {}
            (Some(want), Some(got)) => {
                let off = (got.min - want.min)
                    .length()
                    .max((got.max - want.max).length());
                assert!(
                    off <= 1.0,
                    "{what}: {panel} moved {off} px ({got:?} vs {want:?})"
                );
            }
            _ => panic!("{what}: {panel} is {got:?}, was {want:?}"),
        }
    }
}

/// UIX-26: 10 scripted moves that dock, resize, tab, split, float and hide panels; after a
/// restart every docked panel is within 1 pixel, every floating panel is where it was, and every
/// hidden panel is still hidden.
#[test]
fn test_uix_26_ten_moves_with_float_and_hide_restore_after_a_restart() {
    let (dir, file) = temp_state_file("uix26-float-hide");
    let size = egui::vec2(1920.0, 1080.0);
    let mut app = launch_with(&file);
    app.active_tab = 0;
    let ctx = egui::Context::default();
    settle(&ctx, &mut app, size);

    // 1 resize, 2 tab, 3 float, 4 hide, 5 show, 6 resize, 7 float another, 8 dock it back,
    // 9 split (move Log beside Model Tree), 10 hide.
    set_separator(&mut app, 0, 0.3);
    move_panel(&mut app, "Log", "Properties", TabInsert::Append);
    apply_panel_action(&mut app.dock_state, "Properties", PanelAction::Float);
    apply_panel_action(&mut app.dock_state, "Model Tree", PanelAction::Hide);
    apply_panel_action(&mut app.dock_state, "Model Tree", PanelAction::Show);
    set_separator(&mut app, 1, 0.6);
    apply_panel_action(&mut app.dock_state, "Log", PanelAction::Float);
    apply_panel_action(&mut app.dock_state, "Log", PanelAction::Dock);
    move_panel(
        &mut app,
        "Log",
        "Model Tree",
        TabInsert::Split(egui_dock::Split::Below),
    );
    apply_panel_action(&mut app.dock_state, "Log", PanelAction::Hide);
    settle(&ctx, &mut app, size);
    assert_eq!(
        panel_state(&app.dock_state, "Properties"),
        PanelState::Floating
    );
    assert_eq!(panel_state(&app.dock_state, "Log"), PanelState::Hidden);
    assert_eq!(
        panel_state(&app.dock_state, "Model Tree"),
        PanelState::Docked
    );
    let before = placement(&mut app);
    force_stop_launch(app);

    let mut app = launch_with(&file);
    app.active_tab = 0;
    let ctx = egui::Context::default();
    settle(&ctx, &mut app, size);
    assert_within_one_pixel(&before, &placement(&mut app), "after the restart");
    assert_eq!(panel_state(&app.dock_state, "Log"), PanelState::Hidden);
    assert_eq!(
        panel_state(&app.dock_state, "Properties"),
        PanelState::Floating
    );

    // Show brings the hidden panel back, docked.
    apply_panel_action(&mut app.dock_state, "Log", PanelAction::Show);
    settle(&ctx, &mut app, size);
    assert_eq!(panel_state(&app.dock_state, "Log"), PanelState::Docked);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// UIX-26: the Layouts window lists each panel with its state and a button to float, dock,
/// hide or show it; clicking changes the layout.
#[test]
fn test_uix_26_the_layouts_window_floats_hides_and_shows_a_panel() {
    let mut app = test_app();
    app.active_tab = 0;
    let ctx = egui::Context::default();
    let size = egui::vec2(1920.0, 1080.0);
    let output = frame_at(&ctx, &mut app, size, vec![]);
    click_text_at(&ctx, &mut app, size, &output, "Layouts");
    let output = frame_at(&ctx, &mut app, size, vec![]);
    assert!(
        painted(&output, "Log: Docked"),
        "the panel list shows each state"
    );
    // The Log row's buttons: the second "Hide" in the list is the Log's (rows run in
    // DOCK_PANELS order, each Docked with Float and Hide).
    let hides = rects_of(&output, "Hide");
    assert_eq!(hides.len(), 4, "one Hide button per docked panel");
    click_pos(&ctx, &mut app, size, hides[3].center());
    let output = frame_at(&ctx, &mut app, size, vec![]);
    assert_eq!(panel_state(&app.dock_state, "Log"), PanelState::Hidden);
    assert!(painted(&output, "Log: Hidden"));
    let shows = rects_of(&output, "Show");
    assert_eq!(shows.len(), 1);
    click_pos(&ctx, &mut app, size, shows[0].center());
    let output = frame_at(&ctx, &mut app, size, vec![]);
    assert_eq!(panel_state(&app.dock_state, "Log"), PanelState::Docked);
    let floats = rects_of(&output, "Float");
    click_pos(&ctx, &mut app, size, floats[2].center());
    frame_at(&ctx, &mut app, size, vec![]);
    assert_eq!(
        panel_state(&app.dock_state, "Properties"),
        PanelState::Floating
    );
}

/// UIX-26: a layout with a hidden panel is a usable layout (saved, recalled by name); a layout
/// with a panel twice or an unknown panel is not.
#[test]
fn test_uix_26_a_layout_may_hide_a_panel_but_not_repeat_or_invent_one() {
    let mut dock = default_dock_layout();
    apply_panel_action(&mut dock, "Log", PanelAction::Hide);
    assert!(layout_is_usable(&dock));
    let mut saved = Vec::new();
    layouts::save_named(&mut saved, "No log", &dock).unwrap();
    let back = layouts::recall(&saved[0].layout).expect("a layout without the Log recalls");
    assert_eq!(panel_state(&back, "Log"), PanelState::Hidden);
    let mut twice = default_dock_layout();
    twice
        .main_surface_mut()
        .push_to_first_leaf("Log".to_string());
    assert!(!layout_is_usable(&twice));
    let mut unknown = default_dock_layout();
    unknown
        .main_surface_mut()
        .push_to_first_leaf("Weather".to_string());
    assert!(!layout_is_usable(&unknown));
}

/// UIX-26: right-clicking a panel's tab offers Float panel and Hide panel; choosing one acts.
#[test]
fn test_uix_26_a_tab_menu_floats_and_hides_its_panel() {
    let mut app = test_app();
    app.active_tab = 0;
    let ctx = egui::Context::default();
    let size = egui::vec2(1920.0, 1080.0);
    frame_at(&ctx, &mut app, size, vec![]);
    let output = frame_at(&ctx, &mut app, size, vec![]);
    for (panel, choice, want) in [
        ("Log", "Float panel", PanelState::Floating),
        ("Properties", "Hide panel", PanelState::Hidden),
    ] {
        let tab = rects_of(&output, panel)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("{panel} tab"));
        let secondary = |pressed| egui::Event::PointerButton {
            pos: tab.center(),
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame_at(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(tab.center())],
        );
        frame_at(&ctx, &mut app, size, vec![secondary(true)]);
        frame_at(&ctx, &mut app, size, vec![secondary(false)]);
        let menu = frame_at(&ctx, &mut app, size, vec![]);
        assert!(
            painted(&menu, choice),
            "the {panel} tab menu offers {choice:?}"
        );
        click_pos(&ctx, &mut app, size, rect_of(&menu, choice).center());
        frame_at(&ctx, &mut app, size, vec![]);
        assert_eq!(
            panel_state(&app.dock_state, panel),
            want,
            "{panel} after {choice}"
        );
        frame_at(&ctx, &mut app, size, vec![]);
    }
}
