//! INT-09 / INT-10: "Export mesh…" on the Mesh screen writes the mesh in the format of the file
//! the user names, on its own thread, and says what it wrote.

use super::*;

#[test]
fn test_int_09_export_mesh_button_writes_gmsh_vtk_and_cgns() {
    let (dir, case_dir, mut app, ctx, _obs) = s02_app("mesh-export", 1);
    let output = mesh_through_s02(&ctx, &mut app);
    // The stub backend writes no polyMesh of its own: put a real one-cell mesh in the case.
    crate::mesh_export::one_hex_case_at(&case_dir);
    let settings = dir.join("settings");
    app.access_dir = Some(settings.clone());
    let out = dir.join("exports");
    std::fs::create_dir_all(&out).unwrap();
    for file in ["cube.msh", "cube.vtu", "cube.cgns"] {
        let target = out.join(file);
        let chosen = target.clone();
        app.mesh_export_dialog = Box::new(move |_| Some(chosen.clone()));
        let output = frames_until_visible(&ctx, &mut app, &["Export mesh\u{2026}"]);
        let after = click(&ctx, &mut app, &output, "Export mesh\u{2026}");
        let _ = after;
        frames_until(&ctx, &mut app, "the export finishing", |app| {
            app.mesh_export_rx.is_none()
        });
        let note = app.export_note.clone().expect("a note");
        assert!(note.starts_with("Exported the mesh (1 cells"), "{note}");
        assert!(
            note.contains(file) && !note.contains(dir.to_str().unwrap()),
            "{note}"
        );
        assert!(target.is_file(), "{file} was written");
        app.export_note = None;
    }
    let _ = output;
    // INT-24: the export is one line in the access log, with no path in it.
    app.open_project(dir.clone(), "Mesh Study".to_string());
    let log = std::fs::read_to_string(settings.join("access.log")).unwrap();
    assert_eq!(log.matches(" local export-mesh ").count(), 3, "{log}");
    assert!(log.contains(" local project-open "), "{log}");
    assert!(
        !log.contains(dir.to_str().unwrap()) && !log.contains("Mesh Study"),
        "{log}"
    );
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}
