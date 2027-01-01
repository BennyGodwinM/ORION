//! Opening a large project in the background (BAS-08).

use super::*;

/// An ASCII STL of a flat sheet with `cells` x `cells` squares, two triangles each.
fn sheet_stl(cells: usize) -> String {
    let mut text = String::from("solid sheet\n");
    let h = 1.0 / cells as f32;
    for i in 0..cells {
        for j in 0..cells {
            let (x, y) = (i as f32 * h, j as f32 * h);
            for [a, b, c] in [
                [[x, y], [x + h, y], [x + h, y + h]],
                [[x, y], [x + h, y + h], [x, y + h]],
            ] {
                text.push_str("facet normal 0 0 1\nouter loop\n");
                for [px, py] in [a, b, c] {
                    text.push_str(&format!("vertex {px} {py} 0\n"));
                }
                text.push_str("endloop\nendfacet\n");
            }
        }
    }
    text.push_str("endsolid sheet\n");
    text
}

#[test]
fn test_bas_08_a_large_project_is_read_off_the_ui_thread() {
    let dir = unique_dir("bas08-open");
    let name = "Large";
    let mut writer = test_app();
    project_in(&mut writer, &dir, name, crate::project::Units::Meters);
    let surface = dir.join("sheet.stl");
    std::fs::write(&surface, sheet_stl(150)).unwrap();
    writer.with_undo_snapshot(|app| app.geometry.import_from_path(&surface));
    assert!(writer.save_project());
    let size = std::fs::metadata(project_file_path(&dir, name))
        .unwrap()
        .len();
    assert!(size >= BACKGROUND_OPEN_BYTES, "the project is {size} bytes");
    drop(writer);

    let mut app = test_app();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    app.open_project_at(&dir, name).unwrap();
    assert!(
        app.project_open.is_some(),
        "the read was handed to a thread"
    );
    assert!(app.any_modal_open(), "nothing can be edited meanwhile");
    assert!(app.geometry.imported_mesh.is_none());

    let started = std::time::Instant::now();
    while app.project_open.is_some() {
        frame(&ctx, &mut app, vec![]);
        assert!(
            started.elapsed().as_secs() < 60,
            "the project never arrived"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.open_project_name.as_deref(), Some(name));
    assert_eq!(
        app.geometry
            .imported_mesh
            .as_ref()
            .map(|m| m.triangles.len()),
        Some(45_000)
    );
    assert!(app.project_banner.is_none());
}

#[test]
fn test_bas_08_a_small_project_opens_at_once() {
    let dir = unique_dir("bas08-small");
    let name = "Small";
    let mut writer = test_app();
    project_in(&mut writer, &dir, name, crate::project::Units::Meters);
    drop(writer);

    let mut app = test_app();
    app.open_project_at(&dir, name).unwrap();
    assert!(app.project_open.is_none());
    assert_eq!(app.open_project_name.as_deref(), Some(name));
}

/// The Mesh tab fills in the base cell size it takes from the geometry: that is not an edit.
#[test]
fn test_bas_02_looking_at_the_mesh_tab_leaves_the_project_saved() {
    let dir = unique_dir("bas02-mesh-tab");
    let name = "Looked";
    let mut writer = test_app();
    project_in(&mut writer, &dir, name, crate::project::Units::Meters);
    let surface = dir.join("sheet.stl");
    std::fs::write(&surface, sheet_stl(4)).unwrap();
    writer.with_undo_snapshot(|app| app.geometry.import_from_path(&surface));
    assert!(writer.save_project());
    drop(writer);

    let mut app = test_app();
    let ctx = egui::Context::default();
    app.load_project(&dir, name).unwrap();
    frame(&ctx, &mut app, vec![]);
    app.active_tab = 1;
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![]);
    assert!(app.mesh.resolution.base_derived, "the size was filled in");
    assert!(!app.has_unsaved_changes());
}

/// BAS-08: the Mesh tab's 3D data of a large surface is built off the UI thread.
#[test]
fn test_bas_08_the_mesh_tab_prepares_a_large_surface_off_the_ui_thread() {
    let dir = unique_dir("bas08-mesh-pick");
    let surface = dir.join("sheet.stl");
    std::fs::write(&surface, sheet_stl(320)).unwrap();
    let mut app = test_app();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    app.with_undo_snapshot(|app| app.geometry.import_from_path(&surface));
    app.active_tab = 1;
    frame(&ctx, &mut app, vec![]);
    assert!(
        app.mesh_pick_job.is_some(),
        "the build was handed to a thread"
    );
    assert!(app.mesh_pick_key.is_none());

    let started = std::time::Instant::now();
    while app.mesh_pick_key.is_none() {
        frame(&ctx, &mut app, vec![]);
        assert!(started.elapsed().as_secs() < 60, "the scene never arrived");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.mesh_pick_job.is_none());
}
