//! BAS-09.1: every numeric field shows its unit.

use super::tooltip_audit::{controls, frame_at, walk_screens, Control};
use super::*;
use crate::widgets::group::force_open_groups;

/// Units that name themselves wherever they stand in a text.
const UNITS: [&str; 40] = [
    "mm", "cm", "ft", "m/s", "ft/s", "m²", "m^2", "m2", "ft²", "ft^2", "m³", "m3/s", "m³/s",
    "m^3/s", "m²/s", "m^2/s", "ft^2/s", "kg/m³", "kg/m^3", "kg/m3", "lb/ft^3", "Pa", "psi", "kPa",
    "kg/s", "°", "deg", "°C", "%", "Hz", "rpm", "rad/s", "seconds", "degrees", "minutes", "metres",
    "chords", "g/m3", "um", "degC",
];

/// Units that are also ordinary words or letters ("in", "s", "m", "K"): they count only inside
/// brackets, or as a text of their own beside the field.
const SHORT_UNITS: [&str; 14] = [
    "m", "in", "s", "K", "N", "W", "J", "kg", "m/s²", "m/s^2", "m/s2", "N·m", "Nm", "GB",
];

/// What a dimensionless number counts, or that it is a pure number.
const KINDS: [&str; 26] = [
    "-",
    "ratio",
    "count",
    "iterations",
    "cells",
    "cores",
    "layers",
    "level",
    "levels",
    "steps",
    "points",
    "blades",
    "sides",
    "samples",
    "lines",
    "cases",
    "seeds",
    "processes",
    "parcels",
    "runs",
    "ranks",
    "evaluations",
    "correctors",
    "snapshots",
    "frames",
    "particles",
];

/// Whether `text` names a unit or, for a dimensionless number, its kind.
fn shows_unit(text: &str) -> bool {
    let word = |w: &str| {
        let w = w.trim_matches(|c: char| ",:;.?!\"'".contains(c));
        UNITS.contains(&w) || KINDS[2..].iter().any(|k| w.eq_ignore_ascii_case(k))
    };
    if text.split_whitespace().any(word) {
        return true;
    }
    // A unit on its own or after its number: "m", "0.5 m".
    let alone = match text.trim().split_once(' ') {
        Some((number, unit)) if number.parse::<f64>().is_ok() => unit,
        _ => text.trim(),
    };
    if SHORT_UNITS.contains(&alone) {
        return true;
    }
    // Inside brackets: "(m)", "(x, y, z in m)", "[K]", "(ratio)".
    text.split(['(', '['])
        .skip(1)
        .filter_map(|rest| rest.split([')', ']']).next())
        .flat_map(|inside| inside.split([' ', ',', ';']))
        .any(|w| SHORT_UNITS.contains(&w) || UNITS.contains(&w) || KINDS.contains(&w))
}

/// Names that say in themselves that the number is a pure one. They count only in the field's
/// own label.
const DIMENSIONLESS: [&str; 7] = [
    "mach number",
    "courant number",
    "y-plus",
    "ratio",
    "fraction",
    "factor",
    "residual",
];

/// Words beside an empty single-line field that say it holds text, not a number.
const TEXT_FIELDS: [&str; 15] = [
    "search",
    "folder",
    "find words",
    "tag",
    "with solver",
    "name",
    "bashrc",
    "predict at",
    "coefficient",
    "parameters",
    "program",
    "command",
    "optimizer",
    "patches",
    "expression",
];

/// The fields of the last frame that hold a number and show no unit, as `label | nearby text`,
/// and the number of numeric fields read.
fn unitless(ctx: &egui::Context, out: &egui::FullOutput) -> (usize, Vec<String>) {
    let all = glyph_texts(out);
    let labels = own_labels(out);
    let mut bad = Vec::new();
    let mut read = 0;
    for c in controls(ctx) {
        let own = labels
            .get(&c.id.value())
            .cloned()
            .unwrap_or_else(|| c.label.clone());
        let numeric = match c.kind.as_str() {
            "DragValue" | "Slider" => true,
            // Single-line fields only (a text editor is taller than a row).
            "TextEdit" => c.rect.height() < 30.0 && holds_number(ctx, &c, &own, &all),
            _ => false,
        };
        if !numeric {
            continue;
        }
        read += 1;
        let named = own.to_lowercase();
        // The row speaks for a field only when its own label cannot (an axis letter, or none),
        // so that a neighbour's "(m)" does not pass for this field.
        let row = own.chars().count() <= 1 && beside(&c, &all).iter().any(|t| shows_unit(t));
        if !row
            && !suffixed(&c, &all)
            && !shows_unit(&own)
            && !DIMENSIONLESS.iter().any(|d| named.contains(d))
        {
            let near = beside(&c, &all).join(" / ");
            bad.push(format!("{} '{own}' | {near}", c.kind));
        }
    }
    (read, bad)
}

/// Whether a unit is written on the field (a number box's own text) or in a text of its row
/// starting within 40 points of its right end.
fn suffixed(c: &Control, all: &[(String, egui::Rect)]) -> bool {
    all.iter().any(|(t, r)| {
        let from = if c.kind == "TextEdit" {
            c.rect.right()
        } else {
            c.rect.left()
        };
        !is_egui_debug_text(t)
            && !["click", "drag", "click+drag", "?"].contains(&t.as_str())
            && r.center().y > c.rect.top()
            && r.center().y < c.rect.bottom()
            && r.left() >= from
            && r.left() < c.rect.right() + 40.0
            && shows_unit(t)
    })
}

/// The painted texts, each row boxed by its glyphs: in a wrapping row egui's own box of a
/// label starts at the row's left edge, not at the text.
fn glyph_texts(out: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::Shape, found: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, found)),
            egui::Shape::Text(t) => {
                for row in &t.galley.rows {
                    let (Some(first), Some(last)) = (row.glyphs.first(), row.glyphs.last()) else {
                        continue;
                    };
                    let rect = egui::Rect::from_min_max(
                        egui::pos2(first.pos.x, row.rect.min.y),
                        egui::pos2(last.pos.x + last.size.x, row.rect.max.y),
                    );
                    found.push((t.galley.text().to_string(), rect.translate(t.pos.to_vec2())));
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    out.shapes.iter().for_each(|c| walk(&c.shape, &mut found));
    found
}

/// Each widget's own label in the screen-reader tree: the text it is `labelled_by` (which is
/// above the field in a form that stacks them), else its own name.
fn own_labels(out: &egui::FullOutput) -> std::collections::HashMap<u64, String> {
    let Some(update) = &out.platform_output.accesskit_update else {
        return Default::default();
    };
    let names: std::collections::HashMap<_, _> = update
        .nodes
        .iter()
        .filter_map(|(id, node)| Some((*id, node.name()?.to_string())))
        .collect();
    update
        .nodes
        .iter()
        .filter_map(|(id, node)| {
            let by = node.labelled_by().iter().find_map(|l| names.get(l));
            Some((id.0, by.cloned().or_else(|| names.get(id).cloned())?))
        })
        .collect()
}

/// The painted texts in the field's row, within 250 points either side; the field's own content
/// and hint are left out of a text field (they go away as soon as something else is typed).
fn beside(c: &Control, all: &[(String, egui::Rect)]) -> Vec<String> {
    let mut near: Vec<&(String, egui::Rect)> = all
        .iter()
        .filter(|(t, r)| {
            !is_egui_debug_text(t)
                && !["click", "drag", "click+drag"].contains(&t.as_str())
                && r.center().y > c.rect.top()
                && r.center().y < c.rect.bottom()
                && r.right() > c.rect.left() - 250.0
                && r.left() < c.rect.right() + 250.0
                && !(c.kind == "TextEdit" && c.rect.expand(1.0).contains(r.center()))
        })
        .collect();
    near.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    near.into_iter().map(|(t, _)| t.clone()).collect()
}

/// Whether a single-line text field holds a number (or numbers), or is empty and not named as a
/// text field.
fn holds_number(ctx: &egui::Context, c: &Control, own: &str, all: &[(String, egui::Rect)]) -> bool {
    let value = ctx
        .viewport(|v| {
            v.prev_frame
                .widgets
                .info(c.id)
                .and_then(|i| i.current_text_value.clone())
        })
        .unwrap_or_default();
    if value.trim().is_empty() {
        // Named by its own label, or by the row when it has none.
        let near = if own.is_empty() {
            beside(c, all).join(" ").to_lowercase()
        } else {
            own.to_lowercase()
        };
        return !TEXT_FIELDS.iter().any(|w| near.contains(w));
    }
    value
        .split([' ', ','])
        .filter(|p| !p.is_empty())
        .all(|p| p.parse::<f64>().is_ok())
}

/// Draws the screen until it settles and reads its fields.
fn read(
    name: &str,
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
    report: &mut (usize, Vec<String>, Vec<String>),
) {
    ctx.enable_accesskit();
    let mut out = frame_at(ctx, app, vec![], *clock);
    for _ in 0..4 {
        *clock += 0.1;
        out = frame_at(ctx, app, vec![], *clock);
    }
    let (read, bad) = unitless(ctx, &out);
    report.0 += read;
    report
        .2
        .extend(bad.into_iter().map(|b| format!("{name}: {b}")));
}

/// The fields that show only once something is switched on: every transform and tool body,
/// refinement zones and shells, adaptive and rotating zones, each physics type's mesh guidance,
/// each kind of study parameter with its hinge and rotor, the other pipe drive and shapes, and
/// each branch parameter.
fn read_optional_fields(report: &mut (usize, Vec<String>, Vec<String>)) {
    use crate::screens::geometry_edit::ToolShape;
    use crate::screens::geometry_transform::TransformKind;
    use crate::screens::mesh_resolution::ZoneKind;
    use crate::screens::pipe_flow::{DriveChoice, Shape};
    use case_writer::physics::{PhysicsChoice, PhysicsType, TimeTreatment, TurbulenceApproach};

    let dir = unique_dir("bas09-optional");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Unit Audit");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    let mut clock = 1.0;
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
    app.active_tab = 0;
    for kind in TransformKind::ALL {
        app.geometry.transform_panel.set_kind(kind);
        let name = format!("transform {}", kind.label());
        read(&name, &ctx, &mut app, &mut clock, report);
    }
    for shape in [ToolShape::Block, ToolShape::Cylinder, ToolShape::Prism] {
        app.geometry.edit_panel.shape = shape;
        let name = format!("tool body {}", shape.label());
        read(&name, &ctx, &mut app, &mut clock, report);
    }

    app.active_tab = 1;
    for kind in ZoneKind::ALL {
        app.mesh.resolution.add_zone(kind);
    }
    app.mesh.resolution.shells_on = true;
    app.mesh.adaptive_fields.enabled = true;
    app.mesh.rotor_enabled = true;
    app.mesh
        .ami_fields
        .rows
        .push(crate::screens::ami_fields::AmiRow::new(1));
    for physics in PhysicsType::ALL {
        app.case_setup.wizard.physics = Some(PhysicsChoice {
            physics,
            time: TimeTreatment::ALL[0],
            turbulence: TurbulenceApproach::ALL[0],
        });
        let name = format!("mesh {physics:?}");
        read(&name, &ctx, &mut app, &mut clock, report);
    }

    app.active_tab = 2;
    app.case_setup.wizard.physics = None;
    app.case_setup.start(
        SolverFamily::SteadyIncompressibleRans,
        &[MeshPatch {
            name: "wing".to_string(),
            patch_type: Some("wall".to_string()),
        }],
    );
    app.case_setup.options_view.show_advanced = true;
    app.case_setup.study.options_view.show_advanced = true;
    app.case_setup.study.patches = vec!["wing".to_string()];
    for (i, kind) in study::ParameterKind::ALL.into_iter().enumerate() {
        let mut p = study::Parameter::new(&format!("par{i}"), kind, 1.0);
        if kind.group() == study::parameters::ParameterGroup::ControlSurface {
            let mut hinge = study::Hinge::new("wing");
            if kind == study::ParameterKind::BladePitch {
                hinge.blades = 3;
            }
            p.hinge = Some(hinge);
        }
        app.case_setup.study.set.add(p).unwrap();
    }
    for (shape, drive) in [
        (Shape::Straight, DriveChoice::PressureDrop),
        (Shape::Bend, DriveChoice::FlowRate),
    ] {
        app.pipe_flow.shape = shape;
        app.pipe_flow.drive = drive;
        read("pipe flow", &ctx, &mut app, &mut clock, report);
    }
    for parameter in 0..crate::screens::design_tools::BRANCH_PARAMETERS.len() {
        app.design_tools.branch_parameter = parameter;
        read("branch", &ctx, &mut app, &mut clock, report);
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// BAS-09.1: on every walked screen state, and on every Case Setup step of every solver family
/// in both unit systems, each numeric field shows its unit.
///
/// A numeric field is an enabled number box or slider, or a single-line text field whose text is
/// numbers or which is empty (and is not a search box). It shows its unit when its own label (the
/// text it is labelled by) names it, or the text written on it or just after it does; a field
/// named only by a letter (X, Y, Z) takes it from its row, within 250 points either side. A dimensionless number names
/// its kind instead: "(ratio)", "(count)" or "(-)" in the label or beside the field, or a count
/// word such as "iterations", "cells", "cores", "layers" or "level".
#[test]
fn test_bas_09_every_numeric_field_shows_its_unit() {
    let mut report = (0, Vec::new(), Vec::new());
    // Tall, so nothing is scrolled out of sight, with every group open.
    WINDOW_SIZE.with(|s| s.set(egui::vec2(1920.0, 8000.0)));
    force_open_groups(true);
    walk_screens(&mut |name, _dialog, ctx, app, clock| {
        read(name, ctx, app, clock, &mut report);
    });
    let dir = unique_dir("bas09-families");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Unit Audit");
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    app.active_tab = 2;
    let mut clock = 1.0;
    for family in case_writer::wizard_state::SolverFamily::ALL {
        app.case_setup.start(
            family,
            &[
                MeshPatch {
                    name: "inlet".to_string(),
                    patch_type: Some("patch".to_string()),
                },
                MeshPatch {
                    name: "outlet".to_string(),
                    patch_type: Some("patch".to_string()),
                },
                MeshPatch {
                    name: "wing".to_string(),
                    patch_type: Some("wall".to_string()),
                },
            ],
        );
        app.case_setup.options_view.show_advanced = true;
        app.case_setup.wizard.force_monitoring = true;
        app.case_setup.wizard.function_objects.probes = true;
        for system in case_writer::units::UnitSystem::ALL {
            app.case_setup.wizard.unit_system = system;
            for step in 0..4 {
                app.case_setup.step_index = step;
                let name = format!("{family:?} {} step {step}", system.label());
                read(&name, &ctx, &mut app, &mut clock, &mut report);
            }
        }
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
    read_optional_fields(&mut report);
    force_open_groups(false);
    WINDOW_SIZE.with(|s| s.set(SCREEN));
    let (read, _, mut bad) = report;
    bad.sort();
    bad.dedup();
    for line in &bad {
        eprintln!("{line}");
    }
    assert!(read >= 100, "only {read} numeric fields were audited");
    assert!(bad.is_empty(), "{} fields with no unit shown", bad.len());
}
