//! UIX-24: an automated contrast scan of the main screens in both themes. It paints each screen
//! through the real app, then reads the shapes egui produced: every text is compared with the
//! opaque fill painted under it (the last filled rectangle before it that contains its centre,
//! else the panel fill), and the text must clear 4.5:1 (3:1 for large text). Text drawn faded
//! (a disabled control) is exempt, as WCAG 2.2 SC 1.4.3 exempts inactive components: egui gives a
//! disabled button the visuals' fade colour as its fill, so text on that fill is not checked.
//! (Weak text on the ordinary fills is checked, and `theme::egui_visuals` keeps it at `mid`.)

use super::*;
use crate::theme::{contrast_ratio, Mode, Rgb};

/// A fill this opaque counts as opaque (a window fading in at the start of its animation is
/// painted at alpha 252 for a frame or so).
const OPAQUE: u8 = 240;

/// Large text under WCAG: 18 pt (24 px) or 14 pt (18.7 px) bold. egui's heading is 19 pt.
const LARGE_TEXT_PX: f32 = 24.0;

/// `over` is premultiplied (egui's `Color32`), so it adds to the part of `under` it lets through.
fn blend(over: egui::Color32, under: Rgb) -> Rgb {
    let a = over.a() as f32 / 255.0;
    let mix = |o: u8, u: u8| (o as f32 + u as f32 * (1.0 - a)).round().min(255.0) as u8;
    (
        mix(over.r(), under.0),
        mix(over.g(), under.1),
        mix(over.b(), under.2),
    )
}

/// One text and the pair it is drawn in.
struct Pair {
    /// How many fills had been painted when this text was (a later translucent fill covering it
    /// is a modal backdrop: the text is blocked and inactive).
    seen: usize,
    centre: egui::Pos2,
    text: String,
    ratio: f64,
    large: bool,
    colour: Rgb,
    bg: Rgb,
}

fn collect(
    shape: &egui::Shape,
    fills: &mut Vec<(egui::Rect, egui::Color32)>,
    panel: Rgb,
    disabled_fill: Rgb,
    out: &mut Vec<Pair>,
) {
    match shape {
        egui::Shape::Vec(shapes) => shapes
            .iter()
            .for_each(|s| collect(s, fills, panel, disabled_fill, out)),
        egui::Shape::Rect(r) if r.fill.a() > 0 => fills.push((r.rect, r.fill)),
        egui::Shape::Text(t) => {
            let text = t.galley.text();
            if text.trim().is_empty() || t.opacity_factor < 1.0 {
                return;
            }
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            let centre = rect.center();
            let bg = fills
                .iter()
                .rev()
                .find(|(r, c)| c.a() >= OPAQUE && r.contains(centre))
                .map(|(_, c)| (c.r(), c.g(), c.b()))
                .unwrap_or(panel);
            let near = |a: u8, b: u8| a.abs_diff(b) <= 2;
            if near(bg.0, disabled_fill.0)
                && near(bg.1, disabled_fill.1)
                && near(bg.2, disabled_fill.2)
            {
                return;
            }
            for section in &t.galley.job.sections {
                let colour = t.override_text_color.unwrap_or_else(|| {
                    if section.format.color == egui::Color32::PLACEHOLDER {
                        t.fallback_color
                    } else {
                        section.format.color
                    }
                });
                if colour.a() == 0 {
                    continue;
                }
                out.push(Pair {
                    seen: fills.len(),
                    centre,
                    text: text.chars().take(40).collect(),
                    ratio: contrast_ratio(blend(colour, bg), bg),
                    large: section.format.font_id.size >= LARGE_TEXT_PX,
                    colour: (colour.r(), colour.g(), colour.b()),
                    bg,
                });
            }
        }
        _ => {}
    }
}

/// Every text pair of one frame's output.
fn scan(output: &egui::FullOutput, panel: Rgb, disabled_fill: Rgb) -> Vec<Pair> {
    let mut fills = Vec::new();
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut fills, panel, disabled_fill, &mut out);
    }
    // A translucent fill painted over a text that covers its centre is a modal backdrop (or a
    // tint): the text under it is blocked, so it is not scanned.
    out.retain(|p| {
        !fills[p.seen..]
            .iter()
            .any(|(r, c)| c.a() < OPAQUE && c.a() >= 64 && r.contains(p.centre))
    });
    out
}

fn failures(output: &egui::FullOutput, panel: Rgb, disabled_fill: Rgb) -> Vec<String> {
    failures_within(output, panel, disabled_fill, None)
}

/// As `failures`, counting only the texts inside `within` (a dialog's own window: the screen
/// under a dialog that does not dim it is disabled, so its colours are not checked).
fn failures_within(
    output: &egui::FullOutput,
    panel: Rgb,
    disabled_fill: Rgb,
    within: Option<egui::Rect>,
) -> Vec<String> {
    scan(output, panel, disabled_fill)
        .into_iter()
        .filter(|p| within.is_none_or(|r| r.contains(p.centre)))
        .filter(|p| p.ratio < if p.large { 3.0 } else { 4.5 })
        .map(|p| {
            format!(
                "{:?} {:.2}:1 text #{:02X}{:02X}{:02X} on #{:02X}{:02X}{:02X}",
                p.text, p.ratio, p.colour.0, p.colour.1, p.colour.2, p.bg.0, p.bg.1, p.bg.2
            )
        })
        .collect()
}

/// The scan itself catches a pair that is too faint and passes one that is not.
#[test]
fn test_uix_24_scan_finds_a_faint_text() {
    let ctx = egui::Context::default();
    let run = |colour: egui::Color32| {
        ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(egui::Color32::WHITE))
                .show(ctx, |ui| {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 200.0)),
                        0.0,
                        egui::Color32::WHITE,
                    );
                    ui.label(egui::RichText::new("faint words").color(colour));
                });
        })
    };
    let faint = run(egui::Color32::from_rgb(200, 200, 200));
    assert!(!failures(&faint, (255, 255, 255), (0, 0, 0)).is_empty());
    let dark = run(egui::Color32::from_rgb(20, 20, 20));
    assert!(failures(&dark, (255, 255, 255), (0, 0, 0)).is_empty());
}

fn scan_screens(mode: Mode) -> Vec<String> {
    let dir = unique_dir("contrast-scan");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Contrast Scan");
    app.general.saved.theme = match mode {
        Mode::Dark => crate::screens::general_settings::ThemeChoice::Dark,
        Mode::Light => crate::screens::general_settings::ThemeChoice::Light,
    };
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.mode, mode);
    let panel = mode.tokens().fill;
    let fade = ctx.style().visuals.fade_out_to_color();
    let disabled_fill = (fade.r(), fade.g(), fade.b());
    let mut bad = Vec::new();
    // The second pass has every panel's advanced options on, so those controls are scanned too.
    for (pass, tab) in (0..2).flat_map(|pass| (0..6).map(move |tab| (pass, tab))) {
        app.active_tab = tab;
        if pass == 1 {
            if let Some(view) = app.active_options_view() {
                view.show_advanced = true;
            }
        }
        let mut out = frame(&ctx, &mut app, vec![]);
        for _ in 0..3 {
            out = frame(&ctx, &mut app, vec![]);
        }
        for f in failures(&out, panel, disabled_fill) {
            bad.push(format!("tab {tab} (pass {pass}): {f}"));
        }
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
    bad
}

#[test]
fn test_uix_24_main_tabs_have_no_text_under_4_5_in_the_dark_theme() {
    let bad = scan_screens(Mode::Dark);
    assert!(bad.is_empty(), "{} pairs: {bad:#?}", bad.len());
}

#[test]
fn test_uix_24_main_tabs_have_no_text_under_4_5_in_the_light_theme() {
    let bad = scan_screens(Mode::Light);
    assert!(bad.is_empty(), "{} pairs: {bad:#?}", bad.len());
}

/// The rectangle of the window whose heading text is `heading`: the smallest filled rectangle
/// that contains the heading and is bigger than it.
fn window_of(output: &egui::FullOutput, heading: &str) -> egui::Rect {
    fn walk(
        shape: &egui::Shape,
        heading: &str,
        rects: &mut Vec<egui::Rect>,
        at: &mut Option<egui::Pos2>,
    ) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, heading, rects, at)),
            egui::Shape::Rect(r) if r.fill.a() > 0 => rects.push(r.rect),
            egui::Shape::Text(t) if t.galley.text() == heading => {
                *at = Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => {}
        }
    }
    let (mut rects, mut at) = (Vec::new(), None);
    for c in &output.shapes {
        walk(&c.shape, heading, &mut rects, &mut at);
    }
    let at = at.expect("the heading is painted");
    rects
        .into_iter()
        .filter(|r| r.contains(at) && r.height() > 40.0)
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .expect("the window has a fill")
}

/// Every dialog and settings screen, in both themes: each is opened on a fresh app and scanned.
fn scan_dialogs(mode: Mode) -> Vec<String> {
    type Opener = fn(&mut OrionApp, &egui::Context);
    let openers: [(&str, Opener); 11] = [
        ("Settings > OpenFOAM", |a, _| a.openfoam.open_screen(None)),
        ("Settings > General", |a, _| a.general.open_screen(None)),
        ("Settings > Shortcuts", |a, _| a.open_shortcuts_screen(None)),
        ("Settings > All settings", |a, _| {
            a.open_all_settings_screen(None)
        }),
        ("Settings > Theme", |a, _| a.open_theme_screen(None)),
        ("Command palette", |a, ctx| a.palette.open(ctx)),
        ("About", |a, _| a.show_about = true),
        ("Layouts", |a, _| a.layouts_window.open()),
        ("Help", |a, _| a.help_window.open()),
        ("Tour", |a, _| a.tour.start()),
        ("New project", |a, _| a.open_new_project_dialog()),
    ];
    let mut bad = Vec::new();
    for (name, open) in openers {
        let dir = unique_dir("contrast-dialogs");
        let mut app = test_app();
        open_test_project(&mut app, &dir, "Contrast Scan");
        app.general.saved.theme = match mode {
            Mode::Dark => crate::screens::general_settings::ThemeChoice::Dark,
            Mode::Light => crate::screens::general_settings::ThemeChoice::Light,
        };
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![]);
        open(&mut app, &ctx);
        let mut out = frame(&ctx, &mut app, vec![]);
        for _ in 0..4 {
            out = frame(&ctx, &mut app, vec![]);
        }
        // Settings > OpenFOAM greys its buttons while installation detection runs on a
        // background thread, which can outlast those frames when the whole suite runs at once:
        // scan the settled dialog (up to 5 s).
        for _ in 0..500 {
            if !app.openfoam.is_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            out = frame(&ctx, &mut app, vec![]);
        }
        for _ in 0..4 {
            out = frame(&ctx, &mut app, vec![]);
        }
        let fade = ctx.style().visuals.fade_out_to_color();
        let disabled_fill = (fade.r(), fade.g(), fade.b());
        let texts = scan(&out, mode.tokens().fill, disabled_fill).len();
        assert!(texts > 0, "{name} painted no text");
        let within = (name == "Command palette").then(|| window_of(&out, name));
        for f in failures_within(&out, mode.tokens().fill, disabled_fill, within) {
            bad.push(format!("{name}: {f}"));
        }
        force_stop_launch(app);
        let _ = std::fs::remove_dir_all(dir);
    }
    bad
}

#[test]
fn test_uix_24_dialogs_have_no_text_under_4_5_in_the_dark_theme() {
    let bad = scan_dialogs(Mode::Dark);
    assert!(bad.is_empty(), "{} pairs: {bad:#?}", bad.len());
}

#[test]
fn test_uix_24_dialogs_have_no_text_under_4_5_in_the_light_theme() {
    let bad = scan_dialogs(Mode::Light);
    assert!(bad.is_empty(), "{} pairs: {bad:#?}", bad.len());
}

/// The screens with something on them: geometry imported, Case Setup started (each of its steps),
/// a run under way, and a converged run with its result in Post-Processing.
fn scan_populated(mode: Mode) -> Vec<String> {
    let theme = match mode {
        Mode::Dark => crate::screens::general_settings::ThemeChoice::Dark,
        Mode::Light => crate::screens::general_settings::ThemeChoice::Light,
    };
    let mut bad = Vec::new();
    let mut check = |ctx: &egui::Context, app: &mut OrionApp, what: &str| -> Vec<String> {
        let mut out = frame(ctx, app, vec![]);
        for _ in 0..4 {
            out = frame(ctx, app, vec![]);
        }
        let fade = ctx.style().visuals.fade_out_to_color();
        let disabled_fill = (fade.r(), fade.g(), fade.b());
        let texts = scan(&out, mode.tokens().fill, disabled_fill).len();
        assert!(texts > 0, "{what} painted no text");
        for f in failures(&out, mode.tokens().fill, disabled_fill) {
            bad.push(format!("{what}: {f}"));
        }
        super::text_list(&out)
    };

    // Geometry imported and Case Setup started.
    let dir = unique_dir("contrast-populated");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Contrast Scan");
    app.general.saved.theme = theme;
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    let stl = dir.join("two_parts.stl");
    std::fs::write(
        &stl,
        geometry::fixtures::two_overlapping_parts_with_gaps_stl(),
    )
    .unwrap();
    app.geometry.import_from_path(&stl);
    for _ in 0..30 {
        frame(&ctx, &mut app, vec![]);
    }
    assert_eq!(app.mode, mode);
    app.case_setup.start(
        SolverFamily::SteadyIncompressibleRans,
        &[MeshPatch {
            name: "domain".to_string(),
            patch_type: Some("patch".to_string()),
        }],
    );
    for tab in 0..6 {
        app.active_tab = tab;
        let steps = if tab == 2 { 0..4 } else { 0..1 };
        for step in steps {
            app.case_setup.step_index = step;
            let shown = check(
                &ctx,
                &mut app,
                &format!("geometry imported, tab {tab} step {step}"),
            );
            if tab == 0 {
                assert!(shown.iter().any(|t| t == "Wrap Surface"), "{shown:?}");
            }
        }
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);

    // A run under way, then a converged one.
    for converge in [false, true] {
        let (dir, _, _, mut app, ctx) = s04_app("contrast-run");
        app.general.saved.theme = theme;
        let backend = if converge {
            StubBackend::new()
                .with_output_per_poll(vec![
                    iteration_lines(1, 0.5, 0.5),
                    iteration_lines(2, 0.01, 0.05),
                    iteration_lines(3, 0.000005, 0.00005),
                ])
                .with_exit_code(0)
        } else {
            StubBackend::new()
                .with_output_per_poll(vec![
                    iteration_lines(1, 0.5, 0.6),
                    iteration_lines(2, 0.2, 0.3),
                ])
                .with_keeps_running()
        };
        queue_stub_backends(&mut app, vec![backend]);
        frames_until_visible(&ctx, &mut app, &[RUN_BUTTON]);
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::F5, egui::Modifiers::NONE)],
        );
        for _ in 0..12 {
            frame(&ctx, &mut app, vec![]);
        }
        let tabs: &[usize] = if converge { &[3, 4] } else { &[3] };
        for &tab in tabs {
            app.active_tab = tab;
            let shown = check(
                &ctx,
                &mut app,
                &format!(
                    "{} run, tab {tab}",
                    if converge { "converged" } else { "running" }
                ),
            );
            assert!(
                !shown.iter().any(|t| t == "Go to Run & Monitor"),
                "no result is on screen: {shown:?}"
            );
            if tab == 3 && !converge {
                assert!(shown.iter().any(|t| t == "Stop"), "{shown:?}");
            }
        }
        force_stop_launch(app);
        let _ = std::fs::remove_dir_all(dir);
    }
    bad
}

#[test]
fn test_uix_24_populated_screens_have_no_text_under_4_5_in_the_dark_theme() {
    let bad = scan_populated(Mode::Dark);
    assert!(bad.is_empty(), "{} pairs: {bad:#?}", bad.len());
}

#[test]
fn test_uix_24_populated_screens_have_no_text_under_4_5_in_the_light_theme() {
    let bad = scan_populated(Mode::Light);
    assert!(bad.is_empty(), "{} pairs: {bad:#?}", bad.len());
}

/// What is painted at a control's own rectangle: its fill and its border.
fn boundary_of(
    output: &egui::FullOutput,
    control: egui::Rect,
    panel: Rgb,
) -> Option<(Rgb, Option<Rgb>, Rgb)> {
    // (fill, stroke colour, the opaque fill behind it)
    fn walk(
        shape: &egui::Shape,
        control: egui::Rect,
        behind: &mut Vec<(egui::Rect, egui::Color32)>,
        own: &mut Option<(egui::Color32, egui::Stroke, usize)>,
        covered: &mut bool,
    ) {
        match shape {
            egui::Shape::Vec(v) => v
                .iter()
                .for_each(|s| walk(s, control, behind, own, covered)),
            egui::Shape::Rect(r) => {
                let near = |a: f32, b: f32| (a - b).abs() <= 2.5;
                let same = near(r.rect.min.x, control.min.x)
                    && near(r.rect.min.y, control.min.y)
                    && near(r.rect.max.x, control.max.x)
                    && near(r.rect.max.y, control.max.y);
                if same && (r.fill.a() > 0 || r.stroke.width > 0.0) {
                    *own = Some((r.fill, r.stroke, behind.len()));
                } else if own.is_some()
                    && (64..OPAQUE).contains(&r.fill.a())
                    && r.rect.contains(control.center())
                {
                    // A dimming backdrop painted over it: a modal blocks this control.
                    *covered = true;
                } else if r.fill.a() >= OPAQUE && r.rect.contains_rect(control.shrink(1.0)) {
                    behind.push((r.rect, r.fill));
                }
            }
            _ => {}
        }
    }
    let mut behind = Vec::new();
    let mut own = None;
    let mut covered = false;
    for clipped in &output.shapes {
        walk(&clipped.shape, control, &mut behind, &mut own, &mut covered);
    }
    if covered {
        return None;
    }
    let (fill, stroke, n) = own?;
    let bg = behind[..n.min(behind.len())]
        .last()
        .map(|(_, c)| (c.r(), c.g(), c.b()))
        .unwrap_or(panel);
    let stroke_colour = (stroke.width > 0.0 && stroke.color.a() > 0)
        .then(|| (stroke.color.r(), stroke.color.g(), stroke.color.b()));
    Some(((fill.r(), fill.g(), fill.b()), stroke_colour, bg))
}

/// Controls whose edge is drawn, in a theme, over every screen state of the hover audit: those
/// whose fill and border both fall under 3:1 against what is behind them. Returns how many
/// controls were checked and the faint ones.
fn faint_boundaries(mode: Mode) -> (usize, Vec<String>) {
    let panel = mode.tokens().fill;
    let mut checked = 0;
    let mut bad = Vec::new();
    super::tooltip_audit::walk_screens(&mut |name, _dialog, ctx, app, clock| {
        if name == "Command palette" {
            return;
        }
        app.general.saved.theme = match mode {
            Mode::Dark => crate::screens::general_settings::ThemeChoice::Dark,
            Mode::Light => crate::screens::general_settings::ThemeChoice::Light,
        };
        // The controls' rectangles come from frames with egui's widget record on; the shapes
        // from the same layout without it (the record paints its own outlines).
        for _ in 0..4 {
            *clock += 0.1;
            super::tooltip_audit::frame_at(ctx, app, vec![], *clock);
        }
        let list = super::tooltip_audit::controls(ctx);
        ctx.style_mut(|s| s.debug.show_interactive_widgets = false);
        *clock += 0.1;
        let out = super::tooltip_audit::frame_at(ctx, app, vec![], *clock);
        ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
        for c in list {
            if !["Button", "TextEdit", "ComboBox", "DragValue", "Slider"].contains(&c.kind.as_str())
            {
                continue;
            }
            let Some((fill, stroke, bg)) = boundary_of(&out, c.rect, panel) else {
                continue;
            };
            checked += 1;
            let best = boundary_ratio(&out, c.rect, panel).unwrap_or(0.0);
            if best < 3.0 {
                bad.push(format!(
                    "{name}: {} '{}' {best:.2}:1 (fill {fill:?}, border {stroke:?}, behind {bg:?})",
                    c.kind, c.label
                ));
            }
        }
    });
    bad.sort();
    bad.dedup();
    (checked, bad)
}

/// The border scan's rule on one control: the best of its fill and its border against what is
/// behind it.
fn boundary_ratio(output: &egui::FullOutput, control: egui::Rect, panel: Rgb) -> Option<f64> {
    let (fill, stroke, bg) = boundary_of(output, control, panel)?;
    Some(
        [Some(fill), stroke]
            .into_iter()
            .flatten()
            .map(|colour| contrast_ratio(colour, bg))
            .fold(0.0, f64::max),
    )
}

/// The scan itself catches a control whose edge is too faint and passes one that is not.
#[test]
fn test_uix_24_scan_finds_a_faint_border() {
    let panel = (30, 35, 44);
    let panel_colour = egui::Color32::from_rgb(panel.0, panel.1, panel.2);
    let run = |stroke: egui::Color32| {
        let mut rect = egui::Rect::NOTHING;
        let out = egui::Context::default().run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(panel_colour))
                .show(ctx, |ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, panel_colour);
                    let w = &mut ui.visuals_mut().widgets.inactive;
                    w.weak_bg_fill = panel_colour;
                    w.bg_fill = panel_colour;
                    w.bg_stroke = egui::Stroke::new(1.0_f32, stroke);
                    rect = ui.button("A button").rect;
                });
        });
        boundary_ratio(&out, rect, panel).expect("the button paints its edge")
    };
    assert!(run(egui::Color32::from_rgb(44, 50, 60)) < 3.0);
    assert!(run(egui::Color32::from_rgb(150, 160, 175)) >= 3.0);
}

/// UIX-24 (WCAG 1.4.11): in both themes, on every screen state of the hover audit, each button,
/// text field, list, number field and slider that draws an edge has a fill or a border at least
/// 3:1 against what is behind it. The command palette's rows are list items marked by their text
/// and a highlight, not by an edge, so that one state is not scanned.
#[test]
fn test_uix_24_control_borders_clear_3_to_1_in_both_themes() {
    for mode in [Mode::Dark, Mode::Light] {
        let (checked, bad) = faint_boundaries(mode);
        assert!(checked >= 300, "{mode:?}: only {checked} controls checked");
        assert!(bad.is_empty(), "{mode:?}: {} faint: {bad:#?}", bad.len());
    }
}

/// UIX-24 (WCAG 1.4.11, 2.4.11): the focus ring (egui's selection stroke) is at least 3:1 against
/// the panel, the window, the text-field fill and a button's fill, in both themes.
#[test]
fn test_uix_24_focus_ring_clears_3_to_1_on_every_surface() {
    for mode in [Mode::Dark, Mode::Light] {
        let v = crate::theme_file::visuals(mode);
        let rgb = |c: egui::Color32| (c.r(), c.g(), c.b());
        let ring = rgb(v.selection.stroke.color);
        for (what, under) in [
            ("panel", mode.tokens().fill),
            ("panel fill", rgb(v.panel_fill)),
            ("window", rgb(v.window_fill)),
            ("text field", rgb(v.extreme_bg_color)),
            ("button", rgb(v.widgets.inactive.weak_bg_fill)),
        ] {
            let ratio = contrast_ratio(ring, under);
            assert!(
                ratio >= 3.0,
                "{mode:?}: focus ring on {what} is {ratio:.2}:1"
            );
        }
    }
}
