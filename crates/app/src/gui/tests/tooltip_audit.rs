//! UIX-06 / BAS-13 / UIX-32: a scripted hover audit. egui records every widget a frame produced
//! (id, rectangle, what it senses, and for the standard widgets a type and label). The audit
//! lists the interactive ones of a screen, moves the pointer onto each, lets the tooltip delay
//! pass, and records the ones that showed no tooltip.

use super::*;

/// What the audit does with a widget that egui produced.
#[derive(Clone, Debug)]
pub(super) struct Control {
    pub(super) id: egui::Id,
    pub(super) rect: egui::Rect,
    pub(super) kind: String,
    pub(super) label: String,
    pub(super) enabled: bool,
    pub(super) layer: egui::LayerId,
}

/// A frame at a given time (seconds), so a test can let the tooltip delay pass.
pub(super) fn frame_at(
    ctx: &egui::Context,
    app: &mut OrionApp,
    events: Vec<egui::Event>,
    time: f64,
) -> egui::FullOutput {
    let size = WINDOW_SIZE.with(|s| s.get());
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        events,
        time: Some(time),
        ..Default::default()
    };
    eframe::App::raw_input_hook(app, ctx, &mut input);
    ctx.run(input, |ctx| app.ui_frame(ctx, None))
}

/// The interactive standard widgets of the last frame that are enabled and have a visible centre.
pub(super) fn controls(ctx: &egui::Context) -> Vec<Control> {
    let mut list = all_controls(ctx);
    list.retain(|c| c.enabled);
    list
}

/// [`controls`] and the disabled ones, with the disabled labels that stand in for controls.
fn all_controls(ctx: &egui::Context) -> Vec<Control> {
    use egui::WidgetType as T;
    // The areas of the windows, read first: the context's lock cannot be taken twice.
    let layers: Vec<egui::LayerId> = ctx.viewport(|v| v.prev_frame.widgets.layer_ids().collect());
    let areas: std::collections::HashMap<egui::LayerId, egui::Rect> = ctx.memory(|m| {
        layers
            .iter()
            .filter_map(|l| Some((*l, m.area_rect(l.id)?)))
            .collect()
    });
    ctx.viewport(|v| {
        let widgets = &v.prev_frame.widgets;
        let mut out = Vec::new();
        for layer in widgets.layer_ids() {
            for w in widgets.get_layer(layer) {
                let Some(info) = widgets.info(w.id) else {
                    // A hand-made control that egui knows nothing about (a panel's tab, its
                    // close button, a tree's fold triangle): anything small that takes a click.
                    // Larger or thinner surfaces are views, splitters, backdrops and window
                    // frames, which are not controls.
                    let size = w.interact_rect.size();
                    // A window's title bar moves the window: not a control.
                    let title_bar = layer.order != egui::Order::Background
                        && areas.get(&layer).is_some_and(|area| {
                            w.interact_rect.top() - area.top() < 14.0
                                && w.interact_rect.width() > area.width() * 0.6
                        });
                    // The further rows of a wrapped label: egui gives each row an id of its own
                    // with no type. It starts where the label's row above it ends.
                    let label_row = w.sense.drag
                        && widgets.get_layer(layer).any(|above| {
                            widgets.info(above.id).is_some_and(|i| i.typ == T::Label)
                                && (above.rect.left() - w.rect.left()).abs() < 1.0
                                && (above.rect.bottom() - w.rect.top()).abs() < 1.0
                        });
                    if w.enabled
                        && !title_bar
                        && !label_row
                        && w.sense.click
                        && (10.0..=400.0).contains(&size.x)
                        && (10.0..=40.0).contains(&size.y)
                    {
                        out.push(Control {
                            id: w.id,
                            rect: w.interact_rect,
                            kind: "Surface".to_string(),
                            label: String::new(),
                            enabled: true,
                            layer,
                        });
                    }
                    continue;
                };
                let interactive = matches!(
                    info.typ,
                    T::Link
                        | T::TextEdit
                        | T::Button
                        | T::Checkbox
                        | T::RadioButton
                        | T::SelectableLabel
                        | T::ComboBox
                        | T::Slider
                        | T::DragValue
                        | T::ColorButton
                        | T::ImageButton
                        | T::CollapsingHeader
                );
                let stands_in = !w.enabled && crate::widgets::skippable::is_disabled_label(w.id);
                if !(interactive || stands_in) || w.interact_rect.area() < 1.0 {
                    continue;
                }
                out.push(Control {
                    id: w.id,
                    rect: w.interact_rect,
                    kind: format!("{:?}", info.typ),
                    label: info
                        .label
                        .clone()
                        .or_else(|| info.current_text_value.clone())
                        .unwrap_or_default()
                        .chars()
                        .take(40)
                        .collect(),
                    enabled: w.enabled,
                    layer,
                });
            }
        }
        out
    })
}

/// The layers drawn at the tooltip level: tooltips, and the modal dialog windows, which use the
/// same level so that they sit above their backdrop.
fn tooltip_layers(ctx: &egui::Context) -> Vec<egui::LayerId> {
    ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|l| l.order == egui::Order::Tooltip)
            .collect()
    })
}

/// UIX-06.1: the pointer has rested this long, in seconds, when a tooltip must be showing.
const UIX_06_DELAY: f64 = 0.5;

/// [`hover_once`], again while the pointer misses: a window still taking its place on a small
/// screen moves its rows between the aim and the hover.
fn hover(
    ctx: &egui::Context,
    app: &mut OrionApp,
    control: &Control,
    clock: &mut f64,
) -> Option<bool> {
    // The middle first, then near the top: a scroll bar that floats over the last row of a
    // scrolling table covers the lower half of its controls.
    [0.5, 0.5, 0.2]
        .into_iter()
        .find_map(|height| hover_once(ctx, app, control, height, clock))
}

/// Hovers `control` for [`UIX_06_DELAY`]. `Some(hit)` is whether it showed a tooltip by then;
/// `None` when the pointer did not land on that control (covered, or clipped).
fn hover_once(
    ctx: &egui::Context,
    app: &mut OrionApp,
    control: &Control,
    height: f32,
    clock: &mut f64,
) -> Option<bool> {
    // Away first, so the tooltip delay starts afresh.
    *clock += 1.0;
    frame_at(ctx, app, vec![egui::Event::PointerGone], *clock);
    // A second idle frame: the last control's tooltip is still a layer in the first, and it
    // would cover a neighbour from the pointer.
    *clock += 0.05;
    frame_at(ctx, app, vec![], *clock);
    // Where the control is now: a window still taking its size moves its rows.
    let rect = ctx
        .viewport(|v| {
            v.prev_frame
                .widgets
                .get(control.id)
                .map(|w| w.interact_rect)
        })
        .filter(|r| r.area() >= 1.0)
        .unwrap_or(control.rect);
    let at = egui::pos2(rect.center().x, rect.min.y + rect.height() * height);
    // What is at the tooltip level before the pointer arrives is no tooltip of this control.
    let before = tooltip_layers(ctx);
    // Three positions close together, so egui sees the pointer move and then rest: a pointer
    // that only appears counts as never having moved, which after any click suppresses every
    // tooltip.
    for pos in [at + egui::vec2(1.0, 0.0), at + egui::vec2(0.5, 0.0), at] {
        *clock += 0.02;
        frame_at(ctx, app, vec![egui::Event::PointerMoved(pos)], *clock);
    }
    // A disabled control takes no click or drag: egui shows its hover text when the pointer is
    // in its rectangle and nothing covers it.
    let landed = if control.enabled {
        ctx.viewport(|v| {
            v.hits.click.as_ref().is_some_and(|w| w.id == control.id)
                || v.hits.drag.as_ref().is_some_and(|w| w.id == control.id)
        })
    } else {
        ctx.rect_contains_pointer(control.layer, rect)
    };
    let arrived = *clock;
    let mut shown = false;
    for rested in [UIX_06_DELAY / 2.0, UIX_06_DELAY] {
        *clock = arrived + rested;
        frame_at(ctx, app, vec![], *clock);
        shown |= tooltip_layers(ctx).iter().any(|l| !before.contains(l));
    }
    landed.then_some(shown)
}

/// The controls of the active screen that show no tooltip.
fn missing_on_active_screen(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
    dialog: bool,
) -> (usize, usize, Vec<String>) {
    let mut out = frame_at(ctx, app, vec![], *clock);
    for _ in 0..4 {
        *clock += 0.1;
        out = frame_at(ctx, app, vec![], *clock);
    }
    let all_texts = texts(&out);
    let delay = ctx.style().interaction.tooltip_delay;
    assert!(
        f64::from(delay) <= UIX_06_DELAY,
        "the tooltip delay is {delay} s"
    );
    // Every option of a long drop-down list shows at once, so none is scrolled out of reach.
    ctx.style_mut(|s| s.spacing.combo_height = 4000.0);
    let mut list = all_controls(ctx);
    // A dialog's own window is walked; the screen behind it is walked on its own.
    if dialog {
        list.retain(|c| c.layer.order != egui::Order::Background);
    }
    // A group's header names what it holds: it needs no tooltip (it is in the keyboard audit).
    list.retain(|c| c.kind != "CollapsingHeader");
    list.sort_by(|a, b| a.rect.min.y.total_cmp(&b.rect.min.y));
    let openable: Vec<Control> = list.iter().filter(|c| c.enabled).cloned().collect();
    let total = list.len();
    let disabled = list.iter().filter(|c| !c.enabled).count();
    let mut missing = Vec::new();
    for c in list {
        let shown = hover(ctx, app, &c, clock);
        let state = if c.enabled { "" } else { "disabled " };
        if shown.is_none() {
            missing.push(format!(
                "UNREACHED {state}{} '{}' {:?} {:?}",
                c.kind, c.label, c.rect, c.layer.order
            ));
        }
        if shown == Some(false) {
            // A control with no label of its own is named by the closest text before it on its row.
            let near = if c.label.is_empty() || c.label.chars().all(|ch| ch.is_ascii_digit()) {
                all_texts
                    .iter()
                    .filter(|(_, r)| {
                        r.right() <= c.rect.left() + 1.0
                            && r.center().y > c.rect.top()
                            && r.center().y < c.rect.bottom()
                    })
                    .max_by(|a, b| a.1.right().total_cmp(&b.1.right()))
                    .map(|(t, _)| format!(" after '{t}'"))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            missing.push(format!(
                "{state}{} '{}'{near} {:?} {:?}",
                c.kind, c.label, c.rect, c.layer.order
            ));
        }
    }
    missing_in_popups(ctx, app, clock, &openable, dialog, &mut missing);
    (total, disabled, missing)
}

thread_local! {
    /// The popups the audit opened and the controls it hovered inside them.
    static POPUPS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// The buttons that open a menu. `test_uix_06_menu_openers_are_listed` holds this list to the
/// source. Option help buttons ("Help on ...") open a popup and are opened too.
const MENU_BUTTONS: [&str; 2] = ["Project", "Add Zone"];

/// A press and release of `button` on `at`, then the frames a popup needs to take its size.
fn click_on(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
    at: egui::Pos2,
    button: egui::PointerButton,
) {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // Well apart from the last click, so that two never make a double click.
    *clock += 1.0;
    frame_at(ctx, app, vec![egui::Event::PointerMoved(at)], *clock);
    *clock += 0.05;
    frame_at(ctx, app, vec![press(true)], *clock);
    *clock += 0.05;
    frame_at(ctx, app, vec![press(false)], *clock);
    for _ in 0..2 {
        *clock += 0.05;
        frame_at(ctx, app, vec![], *clock);
    }
}

/// Closes the open popup: Escape on a screen; in a dialog, where Escape would also cancel the
/// dialog, a click on the dimmed corner outside it.
fn close_popups(ctx: &egui::Context, app: &mut OrionApp, clock: &mut f64, dialog: bool) {
    ctx.memory_mut(|m| m.close_popup());
    if dialog {
        let at = ctx.screen_rect().max - egui::vec2(2.0, 2.0);
        click_on(ctx, app, clock, at, egui::PointerButton::Primary);
        return;
    }
    for pressed in [true, false] {
        *clock += 0.1;
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame_at(ctx, app, vec![escape], *clock);
    }
    *clock += 0.1;
    frame_at(ctx, app, vec![], *clock);
}

/// Opens every drop-down list, menu and right-click menu of the screen and hovers each control
/// inside it.
fn missing_in_popups(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
    openers: &[Control],
    dialog: bool,
    missing: &mut Vec<String>,
) {
    let ids = |ctx: &egui::Context| -> std::collections::HashSet<egui::Id> {
        all_controls(ctx).iter().map(|c| c.id).collect()
    };
    for opener in openers {
        let primary = opener.kind == "ComboBox"
            || MENU_BUTTONS.contains(&opener.label.as_str())
            || (opener.kind == "Button" && opener.label.starts_with("Help on "));
        let buttons: &[egui::PointerButton] = if primary {
            &[egui::PointerButton::Primary, egui::PointerButton::Secondary]
        } else {
            &[egui::PointerButton::Secondary]
        };
        for &button in buttons {
            let before = ids(ctx);
            click_on(ctx, app, clock, opener.rect.center(), button);
            let inside: Vec<Control> = all_controls(ctx)
                .into_iter()
                .filter(|c| c.layer.order == egui::Order::Foreground && !before.contains(&c.id))
                .filter(|c| c.kind != "Surface" && c.kind != "CollapsingHeader")
                .collect();
            let what = format!("{button:?} on {} '{}'", opener.kind, opener.label);
            if inside.is_empty() {
                // A list with nothing to choose from opens empty.
                if opener.kind == "ComboBox"
                    && button == egui::PointerButton::Primary
                    && !ctx.memory(|m| m.any_popup_open())
                {
                    missing.push(format!(
                        "UNOPENED {what} {:?} {:?}",
                        opener.rect, opener.layer.order
                    ));
                } else if ctx.memory(|m| m.any_popup_open()) {
                    close_popups(ctx, app, clock, dialog);
                }
                continue;
            }
            POPUPS.with(|p| {
                let (popups, items) = p.get();
                p.set((popups + 1, items + inside.len()));
            });
            for item in &inside {
                match hover(ctx, app, item, clock) {
                    Some(true) => {}
                    shown => missing.push(format!(
                        "{}{what} > {} '{}'",
                        if shown.is_none() { "UNREACHED " } else { "" },
                        item.kind,
                        item.label
                    )),
                }
            }
            close_popups(ctx, app, clock, dialog);
        }
    }
}

/// Every screen state the audits visit, in the order the report lists them.
pub(super) fn walk_screens(
    visit: &mut dyn FnMut(&str, bool, &egui::Context, &mut OrionApp, &mut f64),
) {
    let dir = unique_dir("screen-walk");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Screen Walk");
    let ctx = egui::Context::default();
    // Without this egui keeps no widget type or label (release builds never do).
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    let mut clock = 1.0;
    frame_at(&ctx, &mut app, vec![], clock);
    for pass in 0..2 {
        for tab in 0..6 {
            app.active_tab = tab;
            if pass == 1 {
                if let Some(view) = app.active_options_view() {
                    view.show_advanced = true;
                }
            }
            visit(
                &format!("tab {tab} pass {pass}"),
                false,
                &ctx,
                &mut app,
                &mut clock,
            );
        }
    }
    // A project with geometry imported and Case Setup started.
    let stl = dir.join("cube.stl");
    std::fs::write(
        &stl,
        geometry::fixtures::two_overlapping_parts_with_gaps_stl(),
    )
    .unwrap();
    app.geometry.import_from_path(&stl);
    for _ in 0..30 {
        clock += 0.1;
        frame_at(&ctx, &mut app, vec![], clock);
    }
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
            visit(
                &format!("populated tab {tab} step {step}"),
                false,
                &ctx,
                &mut app,
                &mut clock,
            );
        }
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
    type Opener = fn(&mut OrionApp, &egui::Context);
    let openers: [(&str, Opener); 11] = [
        ("Settings > OpenFOAM", |a, _| {
            a.openfoam.open_screen(None);
            // Detection runs on a thread; a result arriving mid-walk re-lays the dialog out
            // and drops the focus (flaky on a loaded Windows runner), so let it finish first.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while a.openfoam.is_busy() && std::time::Instant::now() < deadline {
                let _ = a.openfoam.poll();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }),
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
    for (name, open) in openers {
        let dir = unique_dir("screen-walk-dialogs");
        let mut app = test_app();
        open_test_project(&mut app, &dir, "Screen Walk");
        let ctx = egui::Context::default();
        ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
        let mut clock = 1.0;
        frame_at(&ctx, &mut app, vec![], clock);
        open(&mut app, &ctx);
        visit(name, true, &ctx, &mut app, &mut clock);
        force_stop_launch(app);
        let _ = std::fs::remove_dir_all(dir);
    }
    // A run in progress, then the same project once the run has converged: Run & Monitor with
    // its plots and run controls, Run History, and Post-Processing with a result.
    for converge in [false, true] {
        let (dir, _, _, mut app, ctx) = s04_app(if converge {
            "screen-walk-converged"
        } else {
            "screen-walk-running"
        });
        ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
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
        frames_until_visible(&ctx, &mut app, &[RUN_BUTTON.get()]);
        // F5, not a click: a click on Run leaves egui holding a tooltip for a button that is
        // gone, which hides every other tooltip.
        frame(
            &ctx,
            &mut app,
            vec![key(egui::Key::F5, egui::Modifiers::NONE)],
        );
        for _ in 0..12 {
            frame(&ctx, &mut app, vec![]);
        }
        let mut clock = 100.0;
        let screens: &[(usize, &str)] = if converge {
            &[(3, "converged run"), (4, "converged result")]
        } else {
            &[(3, "running")]
        };
        for &(tab, name) in screens {
            app.active_tab = tab;
            visit(
                &format!("tab {tab} {name}"),
                false,
                &ctx,
                &mut app,
                &mut clock,
            );
        }
        force_stop_launch(app);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// The report of the tooltip audit: one `<screen>: <n> controls, <m> disabled` line per screen,
/// then one line per control without a tooltip.
fn audit_everything() -> Vec<String> {
    let mut report = Vec::new();
    let mut visit =
        |name: &str, dialog: bool, ctx: &egui::Context, app: &mut OrionApp, clock: &mut f64| {
            let (total, disabled, missing) = missing_on_active_screen(ctx, app, clock, dialog);
            report.push(format!("{name}: {total} controls, {disabled} disabled"));
            report.extend(missing.into_iter().map(|m| {
                let kind = if dialog { "dialog " } else { "" };
                format!("{kind}{name}: {m}")
            }));
        };
    walk_everything(&mut visit);
    report
}

/// Every screen state the audit reads: the main screens, the states with results and the
/// dialogs.
pub(super) fn walk_everything(
    visit: &mut dyn FnMut(&str, bool, &egui::Context, &mut OrionApp, &mut f64),
) {
    walk_screens(visit);
    result_states::walk(visit);
    dialog_states::walk(visit);
}

/// The confirmation, recovery and other dialogs, and the finished states of the optional tools.
#[path = "tooltip_dialogs.rs"]
mod dialog_states;

/// The screen states with results, locked controls and opened groups.
#[path = "tooltip_states.rs"]
mod result_states;

/// UIX-06 / UIX-06.1 / BAS-13 / UIX-32: on every walked screen state (main screens with advanced
/// options off and on, each Case Setup step, every dialog, groups open, mesh check results, a
/// loaded result, run data, locked controls), each control the pointer can reach, enabled or
/// disabled, shows a tooltip once the pointer has rested on it for 0.5 seconds, and no control
/// of a main screen is out of the pointer's reach. A control behind a modal dialog is not
/// reachable, so dialogs skip those.
#[test]
fn test_uix_06_every_control_shows_a_tooltip() {
    let report = audit_everything();
    let counts: Vec<(usize, usize)> = report
        .iter()
        .filter_map(|l| {
            let (_, tail) = l.rsplit_once(": ")?;
            let (total, rest) = tail.split_once(" controls, ")?;
            let disabled = rest.strip_suffix(" disabled")?;
            Some((total.parse().ok()?, disabled.parse().ok()?))
        })
        .collect();
    let screens = counts.len();
    let controls: usize = counts.iter().map(|c| c.0).sum();
    let disabled: usize = counts.iter().map(|c| c.1).sum();
    let (popups, items) = POPUPS.with(|p| p.get());
    println!("audited {screens} states, {controls} controls, {disabled} disabled");
    println!("opened {popups} popups, {items} controls inside them");
    assert!(popups >= 400, "only {popups} popups were opened");
    assert!(
        items >= 2000,
        "only {items} controls inside popups were hovered"
    );
    assert!(screens >= 90, "only {screens} screens were audited");
    assert!(controls >= 2000, "only {controls} controls were audited");
    assert!(
        disabled >= 20,
        "only {disabled} disabled controls were audited"
    );
    let bad: Vec<&String> = report
        .iter()
        .filter(|l| !l.ends_with(" disabled"))
        .collect();
    assert!(
        bad.is_empty(),
        "{} controls without a tooltip: {bad:#?}",
        bad.len()
    );
}

/// UIX-06: the audit opens the menus named in [`MENU_BUTTONS`]; a new `menu_button` in the
/// app has to be added there.
#[test]
fn test_uix_06_menu_openers_are_listed() {
    let mut dirs = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut found = std::collections::BTreeSet::new();
    let call = concat!("menu_", "button(ui_text::tr!(\"");
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for rest in text.split(call).skip(1) {
                    let key = rest.split('"').next().unwrap();
                    let (_, english) = ui_text::ENGLISH
                        .iter()
                        .find(|(k, _)| *k == key)
                        .expect("a key of the language files");
                    found.insert(english.to_string());
                }
            }
        }
    }
    let listed: std::collections::BTreeSet<String> =
        MENU_BUTTONS.iter().map(|s| s.to_string()).collect();
    assert_eq!(found, listed);
}

/// UIX-06: the native menu bar is drawn by Windows, where the harness cannot hover and no item
/// takes a tooltip. Each of ORION's own items therefore runs a command that the command palette
/// lists, and the hover audit walks the palette's rows. The rest of the bar is Windows' own
/// standard items (Close, Undo, Redo, Cut, Copy, Paste, Select All, Minimize).
#[test]
fn test_uix_06_every_native_menu_item_has_a_palette_command() {
    use crate::command_palette::{CommandId as C, COMMANDS};
    let _menu_lock = lock_native_menu();
    let m = build_native_menu_unlocked();
    let pairs = [
        (&m.about_id, C::About),
        (&m.help_id, C::Help),
        (&m.setup_id, C::SetupGuide),
        (&m.new_project_id, C::NewProject),
        (&m.open_project_id, C::OpenProject),
        (&m.import_case_id, C::ImportCase),
        (&m.open_example_id, C::OpenExample),
        (&m.save_id, C::Save),
        (&m.save_as_id, C::SaveAs),
        (&m.export_report_id, C::ExportReport),
        (&m.settings_id, C::Settings),
        (&m.export_case_id, C::ExportCase),
        (&m.run_id, C::Run),
        (&m.stop_id, C::Stop),
        (&m.quit_id, C::Quit),
        (&m.reset_layout_id, C::ResetLayout),
        (&m.layouts_id, C::Layouts),
        (&m.compact_toolbar_id, C::CompactToolbar),
    ];
    fn own(items: Vec<muda::MenuItemKind>, out: &mut Vec<muda::MenuId>) {
        for item in items {
            match item {
                muda::MenuItemKind::MenuItem(i) => out.push(i.id().clone()),
                muda::MenuItemKind::Submenu(sub) => own(sub.items(), out),
                _ => {}
            }
        }
    }
    let mut items = Vec::new();
    own(m.menu.items(), &mut items);
    assert_eq!(
        items.len(),
        pairs.len(),
        "a menu item has no palette command"
    );
    for id in items {
        let command = pairs.iter().find(|(i, _)| **i == id).map(|(_, c)| *c);
        assert!(
            command.is_some_and(|c| COMMANDS.iter().any(|p| p.id == c)),
            "menu item {id:?} has no palette command"
        );
    }
}

/// What the keyboard walk found on one screen.
#[derive(Default, Debug)]
pub(super) struct KeyboardWalk {
    pub(super) controls: usize,
    pub(super) unreached: Vec<String>,
    pub(super) no_focus_mark: Vec<String>,
    pub(super) order_jumps: usize,
    /// The labels of the controls in the order Tab visited them.
    pub(super) sequence: Vec<String>,
}

/// Presses Tab through a screen and records which controls took focus, in which order, and
/// whether focusing each one changed what is painted on it.
pub(super) fn keyboard_walk(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
    dialog: bool,
) -> KeyboardWalk {
    let mut out = frame_at(ctx, app, vec![], *clock);
    for _ in 0..4 {
        *clock += 0.1;
        out = frame_at(ctx, app, vec![], *clock);
    }
    let mut list = controls(ctx);
    if dialog {
        // The screen behind a dialog is blocked: only the dialog's own window is walked.
        let windows: Vec<egui::LayerId> = ctx.viewport(|v| {
            v.prev_frame
                .widgets
                .layer_ids()
                .filter(|l| l.order != egui::Order::Background)
                .collect()
        });
        list.retain(|c| {
            ctx.viewport(|v| {
                windows
                    .iter()
                    .any(|l| v.prev_frame.widgets.get_layer(*l).any(|w| w.id == c.id))
            })
        });
    }
    let mut walk = KeyboardWalk {
        controls: list.len(),
        ..Default::default()
    };
    // Start from no focus.
    if let Some(id) = ctx.memory(|m| m.focused()) {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
    *clock += 0.1;
    let baseline = frame_at(ctx, app, vec![], *clock);
    let before = painted_near(&baseline);
    // A dialog that puts the focus in its first field itself (the theme editor, the command
    // palette) has that field focused already in the baseline.
    let focused_at_start = ctx.memory(|m| m.focused());
    let mut seen: Vec<egui::Id> = Vec::new();
    let mut focus_rect = std::collections::HashMap::new();
    let mut last_right = f32::MAX;
    let mut last_y = f32::NEG_INFINITY;
    let mut shown = std::collections::HashSet::new();
    for _ in 0..400 {
        *clock += 0.1;
        frame_at(
            ctx,
            app,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            *clock,
        );
        *clock += 0.1;
        out = frame_at(ctx, app, vec![], *clock);
        let Some(id) = ctx.memory(|m| m.focused()) else {
            continue;
        };
        if seen.contains(&id) {
            break;
        }
        seen.push(id);
        walk.sequence.push(
            list.iter()
                .find(|c| c.id == id)
                .map_or("?".to_string(), |c| format!("{} '{}'", c.kind, c.label)),
        );
        if let Some(c) = list.iter().find(|c| c.id == id) {
            focus_rect.insert(id, c.rect);
            // The first stop is wherever focus happened to start: not counted.
            // Going on to the next column (the control starts right of the last one's end) is
            // reading order, not a jump up the screen.
            let next_column = c.rect.min.x >= last_right;
            if walk.sequence.len() > 2 && c.rect.min.y + 2.0 < last_y && !next_column {
                walk.order_jumps += 1;
            }
            last_y = c.rect.min.y;
            last_right = c.rect.max.x;
            let now = painted_near(&out);
            if focused_at_start == Some(id) || painted_differs(&before, &now, c.rect) {
                shown.insert(id);
            } else {
                walk.no_focus_mark
                    .push(format!("{} '{}' at {:?}", c.kind, c.label, c.rect.min));
            }
        }
    }
    let _ = (out, shown);
    for c in &list {
        if !seen.contains(&c.id) {
            walk.unreached
                .push(format!("{} '{}' at {:?}", c.kind, c.label, c.rect.min));
        }
    }
    walk
}

/// Every rectangle and its fill and stroke, as text, with where it is.
fn painted_near(output: &egui::FullOutput) -> Vec<(egui::Rect, String)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(egui::Rect, String)>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Rect(r) => out.push((r.rect, format!("{:?}{:?}", r.fill, r.stroke))),
            egui::Shape::LineSegment { points, stroke } => out.push((
                egui::Rect::from_two_pos(points[0], points[1]),
                format!("{stroke:?}"),
            )),
            egui::Shape::Circle(c) => out.push((
                egui::Rect::from_center_size(c.center, egui::Vec2::splat(c.radius * 2.0)),
                format!("{:?}{:?}", c.fill, c.stroke),
            )),
            egui::Shape::Path(p) => out.push((
                egui::Rect::from_points(&p.points),
                format!("{:?}{:?}", p.fill, p.stroke),
            )),
            egui::Shape::Text(t) => {
                let colours: Vec<egui::Color32> = t
                    .galley
                    .job
                    .sections
                    .iter()
                    .map(|s| s.format.color)
                    .collect();
                out.push((
                    t.galley.rect.translate(t.pos.to_vec2()),
                    format!(
                        "{colours:?}{:?}{:?}",
                        t.override_text_color, t.fallback_color
                    ),
                ));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// Whether what is painted on `rect` (and a margin around it) differs between two frames.
fn painted_differs(
    before: &[(egui::Rect, String)],
    now: &[(egui::Rect, String)],
    rect: egui::Rect,
) -> bool {
    let area = rect.expand(4.0);
    let pick = |all: &[(egui::Rect, String)]| {
        let mut v: Vec<String> = all
            .iter()
            // Not a panel behind the control; but a text editor taller than what shows of it
            // (it scrolls) still counts, as long as it is no wider than the control.
            .filter(|(r, _)| {
                area.intersects(*r)
                    && (r.area() < area.area() * 4.0
                        || (r.min.x >= area.min.x && r.max.x <= area.max.x))
            })
            .map(|(r, s)| format!("{:?}{s}", r))
            .collect();
        v.sort();
        v
    };
    let (a, b) = (pick(before), pick(now));
    if std::env::var("AUDIT_DEBUG").is_ok() && a == b {
        eprintln!("SAME {rect:?}: {a:#?}");
    }
    a != b
}

/// UIX-15 / Keyboard & focus baseline: on every main screen and in every dialog, Tab reaches each
/// control (no trap: a walk that comes back to where it started has visited them all), each one
/// shows a focus mark when it has focus, and the order follows the layout from top to bottom. The
/// command palette is the exception on reach: its field keeps the focus and its rows are chosen
/// with Up and Down.
#[test]
fn test_uix_15_tab_reaches_every_control_and_each_shows_focus() {
    let mut problems = Vec::new();
    let mut controls = 0;
    walk_screens(&mut |name, dialog, ctx, app, clock| {
        let w = keyboard_walk(ctx, app, clock, dialog);
        controls += w.controls;
        if name != "Command palette" {
            problems.extend(w.unreached.iter().map(|u| {
                format!(
                    "{name}: not reached by Tab: {u} (Tab visited {:?})",
                    w.sequence
                )
            }));
        }
        problems.extend(
            w.no_focus_mark
                .iter()
                .map(|u| format!("{name}: no focus mark: {u}")),
        );
        if w.order_jumps > 0 {
            problems.push(format!(
                "{name}: Tab went up the screen {} times",
                w.order_jumps
            ));
        }
    });
    assert!(controls >= 400, "only {controls} controls were walked");
    assert!(
        problems.is_empty(),
        "{} problems: {problems:#?}",
        problems.len()
    );
}

/// UIX-16: every font size of the style, multiplied (text scaling of 100 to 200 percent).
fn scale_text(ctx: &egui::Context, factor: f32) {
    ctx.style_mut(|s| {
        for font in s.text_styles.values_mut() {
            font.size *= factor;
        }
    });
}

/// The screens visited and the problems found with every font size multiplied by `factor` on
/// the 1920 x 1080 default window.
fn scan_scaled(factor: f32) -> (usize, Vec<String>) {
    scan_scaled_in(factor, egui::vec2(1920.0, 1080.0))
}

/// [`scan_scaled`] on a window of another size.
fn scan_scaled_in(factor: f32, size: egui::Vec2) -> (usize, Vec<String>) {
    scan_scaled_with(&walk_screens, factor, size)
}

/// A screen walker: calls its visitor on each screen state.
pub(super) type Walker =
    dyn Fn(&mut dyn FnMut(&str, bool, &egui::Context, &mut OrionApp, &mut f64));

/// [`scan_scaled_in`] over the screen states `walk` visits.
pub(super) fn scan_scaled_with(
    walk: &Walker,
    factor: f32,
    size: egui::Vec2,
) -> (usize, Vec<String>) {
    WINDOW_SIZE.with(|s| s.set(size));
    let mut problems = Vec::new();
    let mut screens = 0;
    walk(&mut |name, _dialog, ctx, app, clock| {
        // Each screen walk may use a context of its own (a dialog, a run): scale every one once.
        let mark = egui::Id::new("text-scale-applied");
        if ctx.data(|d| d.get_temp::<bool>(mark)).is_none() {
            crate::theme::apply_style(ctx);
            scale_text(ctx, factor);
            ctx.data_mut(|d| d.insert_temp(mark, true));
        }
        screens += 1;
        let mut out = frame_at(ctx, app, vec![], *clock);
        for _ in 0..3 {
            *clock += 0.1;
            out = frame_at(ctx, app, vec![], *clock);
        }
        for (kind, text) in clipped_texts(&out) {
            if kind != Clip::Vertical {
                problems.push(format!("{name}: {kind:?} {text:?}"));
            }
        }
        for line in overlapping_texts(&out) {
            problems.push(format!("{name}: overlap {line}"));
        }
    });
    WINDOW_SIZE.with(|s| s.set(SCREEN));
    problems.sort();
    problems.dedup();
    (screens, problems)
}

/// UIX-16 / Layout floor: at 200 percent text on the 1920 x 1080 default window, no text of any
/// screen state (main screens with advanced options on and off, populated Geometry and Case
/// Setup, every dialog, a running and a converged run) is cut at a side or shortened with an
/// ellipsis, and no two texts of one panel overlap. Rows that need to scroll are not a defect.
#[test]
fn test_uix_16_text_at_200_percent_is_not_clipped_or_overlapping() {
    let (screens, problems) = scan_scaled(2.0);
    assert!(screens >= 30, "only {screens} screens were scanned");
    assert!(
        problems.is_empty(),
        "{} problems: {problems:#?}",
        problems.len()
    );
}

/// The scan itself works: at 600 percent the same screens do lose text.
#[test]
fn test_uix_16_scan_finds_text_that_does_not_fit() {
    let (_, problems) = scan_scaled(6.0);
    assert!(
        problems.len() >= 5,
        "a 600 percent scan found only {problems:?}"
    );
}

/// Pairs of different texts painted in the same clip area whose boxes overlap by more than a
/// few pixels each way.
fn overlapping_texts(output: &egui::FullOutput) -> Vec<String> {
    let mut by_clip: Vec<(egui::Rect, Vec<(egui::Rect, String)>)> = Vec::new();
    fn walk(
        shape: &egui::Shape,
        clip: egui::Rect,
        out: &mut Vec<(egui::Rect, Vec<(egui::Rect, String)>)>,
    ) {
        match shape {
            egui::Shape::Text(t) => {
                let text = t.galley.text().to_string();
                // The sense words egui's debug overlay paints over each widget are not screen text.
                // (Turned text, such as a plot's y axis title, has no box of this shape.)
                if text.trim().is_empty()
                    || super::is_egui_debug_text(&text)
                    || t.angle != 0.0
                    || ["click", "drag", "click+drag"].contains(&text.as_str())
                {
                    return;
                }
                // The box of the glyphs of each row: the galley's own box of a label in a
                // wrapping layout starts at the left edge of the row, not at the text.
                for row in &t.galley.rows {
                    let (Some(first), Some(last)) = (row.glyphs.first(), row.glyphs.last()) else {
                        continue;
                    };
                    let rect = egui::Rect::from_min_max(
                        egui::pos2(first.pos.x, row.rect.min.y),
                        egui::pos2(last.pos.x + last.size.x, row.rect.max.y),
                    )
                    .translate(t.pos.to_vec2());
                    match out.iter_mut().find(|(c, _)| *c == clip) {
                        Some((_, v)) => v.push((rect, text.clone())),
                        None => out.push((clip, vec![(rect, text.clone())])),
                    }
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            _ => {}
        }
    }
    for clipped in &output.shapes {
        walk(&clipped.shape, clipped.clip_rect, &mut by_clip);
    }
    let mut found = Vec::new();
    for (_, texts) in &by_clip {
        for (i, (a, ta)) in texts.iter().enumerate() {
            for (b, tb) in &texts[i + 1..] {
                let both = a.intersect(*b);
                if both.width() > 3.0 && both.height() > 3.0 && ta != tb {
                    found.push(format!("{ta:?} {a:?} / {tb:?} {b:?}"));
                }
            }
        }
    }
    found
}

/// UIX-41: a language whose text runs 40 percent longer than English fits: with every font size
/// 1.4 times larger (at least as wide and as tall as 40 percent more text), no text of any
/// screen state is cut or overlaps, in the default window and at the 1024 x 768 minimum.
#[test]
fn test_uix_41_text_40_percent_longer_shows_no_truncated_label() {
    for size in [egui::vec2(1280.0, 900.0), MIN_CLIENT] {
        let (screens, problems) = scan_scaled_in(1.4, size);
        assert!(screens >= 30, "only {screens} screens were scanned");
        assert!(
            problems.is_empty(),
            "{size:?}: {} problems: {problems:#?}",
            problems.len()
        );
    }
}

/// UIX-41.2: in the test language, whose text is 40 percent longer than English, no label of any
/// screen state is cut or shortened, and no two texts overlap.
#[test]
fn test_uix_41_the_longer_language_shows_no_truncated_label() {
    let sizes = [
        egui::vec2(1920.0, 1080.0),
        egui::vec2(1280.0, 900.0),
        MIN_CLIENT,
    ];
    let problems = ui_text::with_language(ui_text::longer_language(), || {
        let mut problems = Vec::new();
        for size in sizes {
            let (screens, found) = scan_scaled_in(1.0, size);
            assert!(screens >= 20, "only {screens} screens were scanned");
            problems.extend(found.into_iter().map(|p| format!("{size:?} {p}")));
        }
        problems
    });
    assert!(
        problems.is_empty(),
        "{} problems: {problems:#?}",
        problems.len()
    );
}

/// BAS-15: at 100 percent on a 1080p screen, and at the 1024 x 768 minimum, nothing is clipped
/// (a 4K screen at 200 percent lays out as the same 1920 x 1080 points).
#[test]
fn test_bas_15_default_and_minimum_windows_have_no_clipping() {
    for size in [egui::vec2(1920.0, 1080.0), MIN_CLIENT] {
        let (screens, problems) = scan_scaled_in(1.0, size);
        assert!(screens >= 30, "only {screens} screens were scanned");
        assert!(
            problems.is_empty(),
            "{size:?}: {} problems: {problems:#?}",
            problems.len()
        );
    }
}

/// Words that name one action in two ways; a screen state of the app may use only the first of
/// each pair on a button (UIX-10: the same words for the same action in all modules).
const ONE_WORD_PER_ACTION: [(&str, &str); 10] = [
    ("remove", "delete"),
    ("cancel", "abort"),
    ("close", "dismiss"),
    ("open", "load"),
    ("save", "store"),
    ("browse", "choose"),
    ("create", "make"),
    ("apply", "confirm"),
    ("stop", "halt"),
    ("run", "execute"),
];

/// UIX-10: across every screen state, the buttons never use both words of a pair in
/// [`ONE_WORD_PER_ACTION`] (the first words of the button's label). It reads the 30+ states of the
/// hover audit, about 600 buttons. Buttons that do two different things (a "Delete" of a file and
/// a "Remove" of a list row) are why the pairs are few: add a pair only for one action.
#[test]
fn test_uix_10_one_word_per_action_on_buttons() {
    let mut first_words = std::collections::BTreeSet::new();
    let mut buttons = 0;
    walk_screens(&mut |_name, _dialog, ctx, app, clock| {
        for _ in 0..3 {
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
        }
        for c in controls(ctx) {
            if c.kind == "Button" {
                buttons += 1;
                if let Some(word) = c.label.split_whitespace().next() {
                    first_words.insert(word.trim_end_matches('…').to_lowercase());
                }
            }
        }
    });
    assert!(buttons >= 200, "only {buttons} buttons were read");
    let both: Vec<_> = ONE_WORD_PER_ACTION
        .iter()
        .filter(|(a, b)| first_words.contains(*a) && first_words.contains(*b))
        .collect();
    assert!(both.is_empty(), "two words for one action: {both:?}");
}
