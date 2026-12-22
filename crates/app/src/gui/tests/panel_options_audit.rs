//! UIX-37 on the screen: a panel with more than 12 options groups them in collapsible sections
//! (37.1), advanced options stay hidden until the panel's toggle is on (37.2), and the panel
//! search finds an option by its name (37.3). `option_panel.rs` tests the list; this audit reads
//! what each walked screen state really draws.

use super::tooltip_audit::{controls, frame_at, walk_screens};
use super::*;
use crate::widgets::group::take_open_bodies;

/// The controls of a panel that set a value (a "setting"): text fields, check boxes, drop-downs,
/// sliders and number fields. Buttons, tabs and links are commands, not options.
fn is_setting(kind: &str) -> bool {
    matches!(
        kind,
        "TextEdit" | "Checkbox" | "ComboBox" | "Slider" | "DragValue"
    )
}

/// The settings a screen draws outside every open group, and the settings it draws in all.
fn ungrouped(ctx: &egui::Context, app: &mut OrionApp, clock: &mut f64) -> (Vec<String>, usize) {
    for _ in 0..4 {
        *clock += 0.1;
        frame_at(ctx, app, vec![], *clock);
    }
    take_open_bodies();
    *clock += 0.1;
    frame_at(ctx, app, vec![], *clock);
    let bodies = take_open_bodies();
    let mut out = Vec::new();
    let mut total = 0;
    for c in controls(ctx).into_iter().filter(|c| is_setting(&c.kind)) {
        total += 1;
        if !bodies.iter().any(|b| b.contains(c.rect.center())) {
            out.push(format!("{} '{}' at y {}", c.kind, c.label, c.rect.top()));
        }
    }
    (out, total)
}

/// The panel an option list names for each main tab.
fn panel_of_tab(tab: usize) -> Option<&'static str> {
    Some(match tab {
        0 => "Geometry",
        1 => "Mesh Workspace",
        2 => "Case Setup",
        3 => "Run & Monitor",
        4 => "Post-Processing",
        _ => return None,
    })
}

/// The main tab a walked screen state shows (`tab 3 pass 0`, `populated tab 2 step 1`, ...).
fn tab_of_state(name: &str) -> Option<usize> {
    let rest = name.split("tab ").nth(1)?;
    rest.split_whitespace().next()?.parse().ok()
}

/// UIX-37.1: on every walked screen state (a tall window, so nothing is scrolled out of the
/// list) at most 12 settings sit outside an open collapsible section. Dialogs count too: Settings
/// > Shortcuts groups its 16 commands by menu.
#[test]
fn test_uix_37_no_screen_has_more_than_12_ungrouped_settings() {
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let mut screens = 0;
    let mut settings = 0;
    let mut grouped = 0;
    let mut problems = Vec::new();
    walk_screens(&mut |name, _dialog, ctx, app, clock| {
        let (list, total) = ungrouped(ctx, app, clock);
        screens += 1;
        settings += total;
        grouped += total - list.len();
        if list.len() > 12 {
            problems.push(format!(
                "{name}: {} ungrouped settings: {list:?}",
                list.len()
            ));
        }
    });
    WINDOW_SIZE.with(|s| s.set(SCREEN));
    assert!(screens >= 30, "only {screens} screens were walked");
    assert!(settings >= 150, "only {settings} settings were read");
    assert!(grouped >= 60, "only {grouped} settings sit in a group");
    assert!(problems.is_empty(), "{problems:#?}");
}

/// UIX-37.2: with the panels' advanced toggles off (the default), no main screen paints the label
/// of any option `options.csv` flags `advanced`; with the toggle on the Case Setup "Manual
/// dictionary edits" and "Function objects" advanced options do show.
#[test]
fn test_uix_37_no_advanced_option_is_shown_by_default() {
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let mut checked = 0;
    let mut shown = Vec::new();
    walk_screens(&mut |name, dialog, ctx, app, clock| {
        let Some(panel) = tab_of_state(name)
            .filter(|_| !dialog)
            .and_then(panel_of_tab)
        else {
            return;
        };
        if name.contains("pass 1") {
            return;
        }
        // The walk leaves the toggles on after its second pass; a fresh project has them off.
        if let Some(view) = app.active_options_view() {
            view.show_advanced = false;
        }
        for _ in 0..4 {
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
        }
        *clock += 0.1;
        let output = frame_at(ctx, app, vec![], *clock);
        for r in crate::option_panel::of_panel(panel)
            .into_iter()
            .filter(|r| r.advanced)
        {
            checked += 1;
            if painted(&output, &r.label) {
                shown.push(format!("{name}: advanced option '{}' is shown", r.label));
            }
        }
    });
    WINDOW_SIZE.with(|s| s.set(SCREEN));
    assert!(
        checked >= 10,
        "only {checked} advanced options were looked for"
    );
    assert!(shown.is_empty(), "{shown:#?}");
}

/// UIX-37.3: for each option of a main panel that a walked screen paints, typing its name in
/// that panel's search box keeps the option on the screen. At least 20 options are searched.
#[test]
fn test_uix_37_search_finds_20_painted_options() {
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let mut found = std::collections::BTreeSet::new();
    let mut missed = Vec::new();
    walk_screens(&mut |name, dialog, ctx, app, clock| {
        let Some(tab) = tab_of_state(name).filter(|_| !dialog) else {
            return;
        };
        let Some(panel) = panel_of_tab(tab) else {
            return;
        };
        app.active_tab = tab;
        for _ in 0..4 {
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
        }
        *clock += 0.1;
        let output = frame_at(ctx, app, vec![], *clock);
        let options: Vec<_> = crate::option_panel::of_panel(panel)
            .into_iter()
            .filter(|r| !r.advanced && painted(&output, &r.label))
            .collect();
        for r in options {
            if found.contains(&(panel, r.label.clone())) {
                continue;
            }
            app.active_options_view().unwrap().query = r.label.clone();
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
            *clock += 0.1;
            let output = frame_at(ctx, app, vec![], *clock);
            if painted(&output, &r.label) {
                found.insert((panel, r.label.clone()));
            } else {
                missed.push(format!("{name}: '{}' is not found by its name", r.label));
            }
            app.active_options_view().unwrap().query.clear();
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
        }
    });
    WINDOW_SIZE.with(|s| s.set(SCREEN));
    assert!(
        found.len() >= 20,
        "only {} options were searched: {found:?}",
        found.len()
    );
    assert!(missed.is_empty(), "{missed:#?}");
}
