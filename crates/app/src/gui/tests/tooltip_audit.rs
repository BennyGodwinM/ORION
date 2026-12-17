//! UIX-06 / BAS-13 / UIX-32: a scripted hover audit. egui records every widget a frame produced
//! (id, rectangle, what it senses, and for the standard widgets a type and label). The audit
//! lists the interactive ones of a screen, moves the pointer onto each, lets the tooltip delay
//! pass, and records the ones that showed no tooltip.

use super::*;

/// What the audit does with a widget that egui produced.
#[derive(Clone, Debug)]
struct Control {
    id: egui::Id,
    rect: egui::Rect,
    kind: String,
    label: String,
}

/// A frame at a given time (seconds), so a test can let the tooltip delay pass.
fn frame_at(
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
fn controls(ctx: &egui::Context) -> Vec<Control> {
    use egui::WidgetType as T;
    ctx.viewport(|v| {
        let widgets = &v.prev_frame.widgets;
        let mut out = Vec::new();
        for layer in widgets.layer_ids() {
            for w in widgets.get_layer(layer) {
                let Some(info) = widgets.info(w.id) else {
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
                );
                if !interactive || !w.enabled || w.interact_rect.area() < 1.0 {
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
                        .unwrap_or_default(),
                });
            }
        }
        out
    })
}

/// Whether a tooltip layer is showing.
fn tooltip_showing(ctx: &egui::Context) -> bool {
    ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .iter()
            .any(|l| l.order == egui::Order::Tooltip)
    })
}

/// Hovers `control` for longer than the tooltip delay. `Some(hit)` is whether it showed a
/// tooltip; `None` when the pointer did not land on that control (covered, or clipped).
fn hover(
    ctx: &egui::Context,
    app: &mut OrionApp,
    control: &Control,
    clock: &mut f64,
) -> Option<bool> {
    let at = control.rect.center();
    // Away first, so the tooltip delay starts afresh.
    *clock += 1.0;
    frame_at(ctx, app, vec![egui::Event::PointerGone], *clock);
    *clock += 0.05;
    frame_at(ctx, app, vec![egui::Event::PointerMoved(at)], *clock);
    let landed = ctx.viewport(|v| {
        v.hits.click.as_ref().is_some_and(|w| w.id == control.id)
            || v.hits.drag.as_ref().is_some_and(|w| w.id == control.id)
    });
    let mut shown = false;
    for _ in 0..3 {
        *clock += 0.2;
        frame_at(ctx, app, vec![], *clock);
        shown |= tooltip_showing(ctx);
    }
    landed.then_some(shown)
}

/// The controls of the active screen that show no tooltip.
fn missing_on_active_screen(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
) -> (usize, Vec<String>) {
    let mut out = frame_at(ctx, app, vec![], *clock);
    for _ in 0..4 {
        *clock += 0.1;
        out = frame_at(ctx, app, vec![], *clock);
    }
    let all_texts = texts(&out);
    let mut list = controls(ctx);
    list.sort_by(|a, b| a.rect.min.y.total_cmp(&b.rect.min.y));
    let total = list.len();
    let mut missing = Vec::new();
    for c in list {
        let shown = hover(ctx, app, &c, clock);
        if shown.is_none() {
            missing.push(format!("UNREACHED {} '{}'", c.kind, c.label));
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
            missing.push(format!("{} '{}'{near}", c.kind, c.label));
        }
    }
    (total, missing)
}

/// Every tab with advanced options off and on, then every dialog.
fn audit_everything() -> Vec<String> {
    let mut report = Vec::new();
    let dir = unique_dir("tooltip-audit");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Tooltip Audit");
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
            let (total, missing) = missing_on_active_screen(&ctx, &mut app, &mut clock);
            report.push(format!("tab {tab} pass {pass}: {total} controls"));
            report.extend(missing.into_iter().map(|m| format!("tab {tab}: {m}")));
        }
    }
    // A project with geometry imported.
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
            let (total, missing) = missing_on_active_screen(&ctx, &mut app, &mut clock);
            report.push(format!("populated tab {tab} step {step}: {total} controls"));
            report.extend(
                missing
                    .into_iter()
                    .map(|m| format!("populated tab {tab}: {m}")),
            );
        }
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
    type Opener = fn(&mut OrionApp, &egui::Context);
    let openers: [(&str, Opener); 9] = [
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
        ("New project", |a, _| a.open_new_project_dialog()),
    ];
    for (name, open) in openers {
        let dir = unique_dir("tooltip-dialogs");
        let mut app = test_app();
        open_test_project(&mut app, &dir, "Tooltip Audit");
        let ctx = egui::Context::default();
        ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
        let mut clock = 1.0;
        frame_at(&ctx, &mut app, vec![], clock);
        open(&mut app, &ctx);
        let (total, missing) = missing_on_active_screen(&ctx, &mut app, &mut clock);
        report.push(format!("{name}: {total} controls"));
        report.extend(missing.into_iter().map(|m| format!("{name}: {m}")));
        force_stop_launch(app);
        let _ = std::fs::remove_dir_all(dir);
    }
    audit_run_screens(&mut report);
    report
}

/// A run in progress, then the same project once the run has converged: Run & Monitor with its
/// plots and run controls, Run History, and Post-Processing with a result.
fn audit_run_screens(report: &mut Vec<String>) {
    for converge in [false, true] {
        let (dir, _, _, mut app, ctx) = s04_app(if converge {
            "tooltip-converged"
        } else {
            "tooltip-running"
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
        frames_until_visible(&ctx, &mut app, &[RUN_BUTTON]);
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
            let (total, missing) = missing_on_active_screen(&ctx, &mut app, &mut clock);
            report.push(format!("tab {tab} {name}: {total} controls"));
            report.extend(
                missing
                    .into_iter()
                    .map(|m| format!("tab {tab} {name}: {m}")),
            );
        }
        force_stop_launch(app);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// UIX-06 / BAS-13 / UIX-32: on every main screen (advanced options off and on, with and without
/// geometry and a started Case Setup, each Case Setup step) and in every dialog, each control the
/// pointer can reach shows a tooltip within the delay, and no control of a main screen is out of
/// the pointer's reach. A control behind a modal dialog is not reachable, so dialogs skip those.
#[test]
fn test_uix_06_every_control_shows_a_tooltip() {
    let report = audit_everything();
    let screens = report.iter().filter(|l| l.contains(" controls")).count();
    assert!(screens >= 30, "only {screens} screens were audited");
    let controls: usize = report
        .iter()
        .filter_map(|l| {
            l.split_once(": ")?
                .1
                .strip_suffix(" controls")?
                .parse::<usize>()
                .ok()
        })
        .sum();
    assert!(controls >= 500, "only {controls} controls were audited");
    let bad: Vec<&String> = report
        .iter()
        .filter(|l| !l.contains(" controls"))
        .filter(|l| !(l.contains("UNREACHED") && is_dialog_line(l)))
        .collect();
    assert!(
        bad.is_empty(),
        "{} controls without a tooltip: {bad:#?}",
        bad.len()
    );
}

/// Whether a report line comes from a dialog (the lines of a main screen start with `tab`).
fn is_dialog_line(line: &str) -> bool {
    !(line.starts_with("tab ") || line.starts_with("populated tab "))
}
