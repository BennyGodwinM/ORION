//! INT-07: a change of one dimension in the CAD file is found, the geometry is updated on the
//! user's choice, and the change history shows the new geometry size.

use super::*;

fn stretched_cube(factor: f32) -> String {
    closed_cube_stl()
        .lines()
        .map(|l| match l.strip_prefix("vertex ") {
            Some(rest) => {
                let v: Vec<f32> = rest.split(' ').map(|x| x.parse().unwrap()).collect();
                format!("vertex {} {} {}", v[0] * factor, v[1], v[2])
            }
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn shown_texts(output: &egui::FullOutput) -> Vec<String> {
    texts(output).into_iter().map(|(t, _)| t).collect()
}

fn wait_for_import(app: &mut OrionApp) {
    for _ in 0..500 {
        if app.geometry.poll_import() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the import did not finish");
}

#[test]
fn test_int_07_a_changed_cad_file_is_offered_and_the_history_shows_the_new_size() {
    let dir = unique_dir("int07");
    let name = "Link";
    let mut app = test_app();
    project_in(&mut app, &dir, name, crate::project::Units::Meters);
    let cad = dir.join("cube.stl");
    std::fs::write(&cad, closed_cube_stl()).unwrap();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    app.with_undo_snapshot(|app| app.geometry.import_from_path(&cad));
    app.active_tab = 0;
    frame(&ctx, &mut app, vec![]);

    // The geometry is linked to the file, and the link is saved beside the project.
    app.finish_cad_link_save();
    let link = app.geometry.cad_link.clone().expect("linked after import");
    assert_eq!(link.path, cad);
    assert_eq!(link.updates, 0);
    assert_eq!(
        crate::cad_link::load(&dir, name).map(|l| l.path),
        Some(cad.clone())
    );
    assert_eq!(app.geometry.cad_check, crate::cad_link::Check::Unchanged);
    let output = frame(&ctx, &mut app, vec![]);
    assert!(!shown_texts(&output)
        .iter()
        .any(|t| t == crate::widgets::cad_link_notice::CHANGED_HEADING));

    // One dimension of the CAD file grows by 10 percent.
    std::fs::write(&cad, stretched_cube(1.1)).unwrap();
    app.geometry.expire_cad_look_timer();
    let output = frame(&ctx, &mut app, vec![]);
    assert_eq!(app.geometry.cad_check, crate::cad_link::Check::Changed);
    let shown = shown_texts(&output);
    assert!(
        shown
            .iter()
            .any(|t| t == crate::widgets::cad_link_notice::CHANGED_HEADING),
        "the offer is on the screen: {shown:?}"
    );
    assert!(shown
        .iter()
        .any(|t| t == crate::widgets::cad_link_notice::UPDATE_LABEL));
    // The geometry itself is not touched until the user chooses.
    let before = app.geometry.imported_mesh.clone().unwrap().bounding_box();
    assert!((before.extent(0) - 1.0).abs() < 1e-6);

    // Update geometry.
    app.with_undo_snapshot(|app| {
        app.geometry.update_from_cad_file();
        wait_for_import(app);
    });
    frame(&ctx, &mut app, vec![]);
    let after = app.geometry.imported_mesh.clone().unwrap().bounding_box();
    assert!(
        (after.extent(0) - 1.1).abs() < 1e-5 && (after.extent(1) - 1.0).abs() < 1e-6,
        "the measured size grew by 10 percent: {}",
        after.extent(0)
    );
    assert_eq!(app.geometry.cad_link.as_ref().unwrap().updates, 1);
    assert_eq!(app.geometry.cad_check, crate::cad_link::Check::Unchanged);
    app.geometry.expire_cad_look_timer();
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.geometry.cad_check, crate::cad_link::Check::Unchanged);

    // The history shows the change in size with the same triangle count.
    app.flush_state_history();
    let log = change_history::ChangeLog::load(&dir, name).unwrap();
    let geometry: Vec<(String, String)> = log
        .entries()
        .iter()
        .filter(|e| e.field.as_deref() == Some("Geometry"))
        .map(|e| {
            (
                e.old_value.clone().unwrap_or_default(),
                e.new_value.clone().unwrap_or_default(),
            )
        })
        .collect();
    let last = geometry.last().expect("a Geometry entry");
    assert!(last.0.contains("extent 1 x 1 x 1"), "{last:?}");
    assert!(last.1.contains("extent 1.1 x 1 x 1"), "{last:?}");

    // Keeping the geometry over a later change stops the offer.
    std::fs::write(&cad, stretched_cube(1.3)).unwrap();
    app.geometry.expire_cad_look_timer();
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.geometry.cad_check, crate::cad_link::Check::Changed);
    app.geometry.keep_geometry_over_cad_file();
    app.geometry.expire_cad_look_timer();
    frame(&ctx, &mut app, vec![]);
    assert_eq!(app.geometry.cad_check, crate::cad_link::Check::Unchanged);

    // The file goes away: the screen says so and offers no update.
    std::fs::remove_file(&cad).unwrap();
    app.geometry.expire_cad_look_timer();
    let output = frame(&ctx, &mut app, vec![]);
    assert_eq!(app.geometry.cad_check, crate::cad_link::Check::Missing);
    let shown = shown_texts(&output);
    assert!(shown
        .iter()
        .any(|t| t == crate::widgets::cad_link_notice::MISSING_HEADING));
    assert!(!shown
        .iter()
        .any(|t| t == crate::widgets::cad_link_notice::UPDATE_LABEL));
    let _ = std::fs::remove_dir_all(dir);
}

/// INT-08: a parametric model (OpenSCAD) is built through the open-source kernel, its named
/// dimensions are listed, and a named dimension changed by 10 percent changes the measured size
/// by 10 percent. Skipped where OpenSCAD is not installed.
#[test]
fn test_int_08_a_named_dimension_changed_by_ten_percent_changes_the_size_by_ten_percent() {
    if std::process::Command::new(crate::parametric_cad::openscad_program())
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("OpenSCAD is not installed: skipped");
        return;
    }
    let dir = unique_dir("int08");
    let name = "Model";
    let mut app = test_app();
    project_in(&mut app, &dir, name, crate::project::Units::Millimeters);
    let model = dir.join("wing.scad");
    std::fs::write(
        &model,
        "span = 400; // mm\nchord = 100; // mm\nthickness = 12;\ncube([chord, span, thickness]);\n",
    )
    .unwrap();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    app.with_undo_snapshot(|app| app.geometry.import_from_path(&model));
    app.active_tab = 0;
    assert!(
        app.geometry.imported_mesh.is_some(),
        "the model did not import: {:?}",
        app.geometry.error
    );
    let output = frame(&ctx, &mut app, vec![]);
    let size = |app: &OrionApp| {
        let b = app.geometry.imported_mesh.as_ref().unwrap().bounding_box();
        [b.extent(0), b.extent(1), b.extent(2)]
    };
    let before = size(&app);
    assert_eq!(before, [100.0, 400.0, 12.0]);
    let names: Vec<String> = app
        .geometry
        .parametric
        .as_ref()
        .expect("listed")
        .dimensions
        .iter()
        .map(|d| d.name.clone())
        .collect();
    assert_eq!(names, ["span", "chord", "thickness"]);
    let shown = shown_texts(&output);
    assert!(shown.iter().any(|t| t == "Rebuild geometry"), "{shown:?}");
    assert!(shown.iter().any(|t| t.starts_with("chord")));

    // chord 100 -> 110.
    app.with_undo_snapshot(|app| {
        let model = app.geometry.parametric.as_mut().unwrap();
        model.values.insert("chord".into(), 110.0);
        app.geometry.update_from_cad_file();
        wait_for_import(app);
    });
    frame(&ctx, &mut app, vec![]);
    let after = size(&app);
    let error_percent = ((f64::from(after[0]) / f64::from(before[0]) - 1.1).abs()) * 100.0;
    assert!(
        error_percent < 0.01,
        "{after:?}: {error_percent} percent off"
    );
    assert_eq!([after[1], after[2]], [before[1], before[2]]);
    // The values are in the link, saved beside the project, and survive the dimension list
    // being rebuilt from the file.
    app.save_cad_link_if_unsaved_for_test();
    let saved = crate::cad_link::load(&dir, name).unwrap();
    assert_eq!(saved.dimensions.get("chord"), Some(&110.0));
    app.geometry.restore_parametric();
    assert_eq!(
        app.geometry
            .parametric
            .as_ref()
            .unwrap()
            .values
            .get("chord"),
        Some(&110.0)
    );
    // A model that does not build says what to do.
    std::fs::write(&model, "cube([chord, 1, 1]);\n").unwrap();
    app.geometry.begin_import(&model);
    wait_for_import(&mut app);
    assert!(app.geometry.error.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

/// BAS-08: the link is flushed to the disk, so the frame hands the write to a thread.
#[test]
fn test_bas_08_the_cad_link_is_written_off_the_ui_thread() {
    let dir = unique_dir("bas08-link");
    let name = "Link";
    let mut app = test_app();
    project_in(&mut app, &dir, name, crate::project::Units::Meters);
    let cad = dir.join("cube.stl");
    std::fs::write(&cad, closed_cube_stl()).unwrap();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    app.with_undo_snapshot(|app| app.geometry.import_from_path(&cad));
    app.active_tab = 0;
    wait_for_import(&mut app);
    assert!(
        app.cad_link_save.is_none(),
        "nothing is written before a frame"
    );

    frame(&ctx, &mut app, vec![]);
    assert!(app.cad_link_save.is_some(), "the frame started the write");
    assert!(!app.geometry.cad_link_unsaved);

    app.finish_cad_link_save();
    assert_eq!(crate::cad_link::load(&dir, name).map(|l| l.path), Some(cad));
}
