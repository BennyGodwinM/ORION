//! GEO-15: the Geometry screen's Edit geometry section — the buttons cut a tool body out of the
//! model, Undo brings the old surface back, and a refusal names the fix.

use super::*;

fn sphere_app(label: &str) -> (PathBuf, OrionApp, egui::Context) {
    let dir = unique_dir(label);
    let mut app = test_app();
    project_in(
        &mut app,
        &dir,
        "Edit Sphere",
        crate::project::Units::Millimeters,
    );
    let stl = dir.join("sphere.stl");
    geometry::stl::write(&geometry::fixtures::icosphere(5.0, 3), &stl).unwrap();
    app.with_undo_snapshot(|app| app.geometry.import_from_path(&stl));
    app.active_tab = 0;
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut app, vec![]);
    }
    (dir, app, ctx)
}

fn volume(app: &OrionApp) -> f64 {
    geometry::measure::enclosed_volume(app.geometry.imported_mesh.as_ref().unwrap())
}

/// GEO-15: Subtract tool body cuts a hole through a sphere, and Edit > Undo puts the sphere back.
#[test]
fn test_geo_15_subtract_button_cuts_a_hole_and_undo_restores_the_surface() {
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let (dir, mut app, ctx) = sphere_app("geo15-subtract");
    let before = volume(&app);
    let output = frames_until_visible(&ctx, &mut app, &["Subtract tool body", "Union tool body"]);
    app.geometry.edit_panel.shape = crate::screens::geometry_edit::ToolShape::Cylinder;
    app.geometry.edit_panel.centre = [0.0; 3];
    app.geometry.edit_panel.diameter = 2.0;
    app.geometry.edit_panel.length = 14.0;
    let output = {
        let _ = output;
        frames_until_visible(&ctx, &mut app, &["Subtract tool body"])
    };
    click(&ctx, &mut app, &output, "Subtract tool body");
    // The boolean runs on a background thread; a debug build on a slow runner needs well over 2 s.
    for _ in 0..3000 {
        frame(&ctx, &mut app, vec![]);
        if app.geometry.edit_panel.pending.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.geometry.edit_panel.problem, None);
    let after = volume(&app);
    assert!(after < before - 20.0, "{after} vs {before}");
    assert_eq!(app.geometry.watertight_loop_count, 0);

    press_undo_keys(&ctx, &mut app, false);
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![]);
    }
    let restored = volume(&app);
    assert!((restored - before).abs() < 1e-3, "{restored} vs {before}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// GEO-15: a tool body that cannot be built says what to change, in text beside the buttons.
#[test]
fn test_geo_15_bad_tool_body_shows_the_problem_in_the_panel() {
    WINDOW_SIZE.with(|s| s.set(TALL_WINDOW));
    let (dir, mut app, ctx) = sphere_app("geo15-problem");
    frames_until_visible(&ctx, &mut app, &["Subtract tool body"]);
    app.geometry.edit_panel.shape = crate::screens::geometry_edit::ToolShape::Cylinder;
    app.geometry.edit_panel.diameter = -1.0;
    let output = frames_until_visible(&ctx, &mut app, &["Subtract tool body"]);
    click(&ctx, &mut app, &output, "Subtract tool body");
    let output = frame(&ctx, &mut app, vec![]);
    let texts = text_list(&output);
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("Cannot build the tool body:") && t.contains("diameter")),
        "{texts:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
