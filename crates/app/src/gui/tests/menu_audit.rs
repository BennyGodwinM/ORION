//! UIX-34: the context menu audit. For 20 or more object types (the Model Tree's items and the 3D
//! view's objects) the menu opens in under 100 ms and lists at least one command, and every
//! enabled command of every object runs without failing.

use super::*;
use crate::screens::project_tree::{TreeCommand, TreeNode};
use crate::screens::study_results::ResultsState;

/// The kind of object a Model Tree item is, from its label ("Probe 0 (…)" is a "Probe").
fn kind_of(label: &str) -> String {
    label
        .split(|c: char| c == ':' || c == '(' || c.is_ascii_digit() || c == '\'')
        .next()
        .unwrap_or(label)
        .trim()
        .trim_end_matches(" case")
        .to_string()
}

/// An app whose Model Tree holds every kind of item: patches, a refinement box, a mesh, a
/// written case, a run, a study and its cases, queued cases and probes.
pub(super) fn full_tree_app() -> (PathBuf, OrionApp) {
    let (dir, case_dir, mut app, _ctx) = s05_app("uix34-audit");
    write_reference_case(&case_dir);
    app.run_monitoring.case_dir = case_dir.clone();
    app.mesh.override_recorded = true;
    let stl = dir.join("cube.stl");
    std::fs::write(&stl, closed_cube_stl()).unwrap();
    app.geometry.import_from_path(&stl);
    app.geometry.patches.name_patch(&[0, 1], "inlet");
    app.geometry.patches.name_patch(&[2, 3], "outlet");
    app.geometry.add_refinement_box();
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Finished,
        Some(100),
    );
    run_control::live_probes::add_probe(&case_dir, "0.1 0 0.02").unwrap();
    let (project_dir, name) = app.project_dir_and_name();
    let study_dir = crate::study_run::study_dir(&project_dir, &name);
    std::fs::create_dir_all(study_dir.join("case-001/system")).unwrap();
    std::fs::write(
        study_dir.join("case-001/system/controlDict"),
        "endTime 1;\n",
    )
    .unwrap();
    app.study_results.state = ResultsState::Populated(crate::study_results::StudyResults {
        cases: vec![crate::study_results::CaseResult {
            folder: "case-001".into(),
            label: "alpha = 4".into(),
            parameters: Default::default(),
            outcome: Err("no result yet".into()),
            case_setup: None,
        }],
        parameter_names: vec![],
        coefficient_names: vec![],
        current_case_setup: None,
        uncertainties: Default::default(),
    });
    app.run_queue.queue.add(case_dir);
    (dir, app)
}

/// Right-clicks the item labelled `label` in a drawing of `tree`; returns the time from the
/// click to the frame that paints the menu, and the menu's entries as painted.
fn open_menu(tree: &TreeNode, label: &str, first_entry: &str) -> std::time::Duration {
    let ctx = egui::Context::default();
    let run = |events: Vec<egui::Event>| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::screens::project_tree::ui(ui, tree, &mut Default::default());
                });
            },
        )
    };
    run(vec![]);
    let output = run(vec![]);
    let at = rect_of(&output, label).center();
    run(vec![egui::Event::PointerMoved(at)]);
    let secondary = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    run(vec![secondary(true)]);
    let started = std::time::Instant::now();
    let mut out = run(vec![secondary(false)]);
    for _ in 0..3 {
        if painted(&out, first_entry) {
            return started.elapsed();
        }
        out = run(vec![]);
    }
    panic!("the menu of {label:?} did not show {first_entry:?}");
}

#[test]
fn test_uix_34_twenty_object_types_open_a_menu_in_under_100_ms_and_each_command_runs() {
    let (dir, mut app) = full_tree_app();
    let tree = app.project_tree();
    let mut kinds = std::collections::BTreeSet::new();
    let mut slowest = std::time::Duration::ZERO;
    for node in tree.walk() {
        let entries: Vec<_> = node.menu.iter().filter(|e| e.enabled).collect();
        assert!(!entries.is_empty(), "{} lists no command", node.label);
        kinds.insert(kind_of(&node.label));
        let took = open_menu(&tree, &node.label, &entries[0].label);
        slowest = slowest.max(took);
        assert!(
            took < std::time::Duration::from_millis(100),
            "{}: the menu opened in {took:?}",
            node.label
        );
    }
    // The 3D view's objects list commands at once as well (the whole-view commands with nothing
    // picked; `view_menu`'s own tests run each command on a picked object).
    for object in crate::view_menu::ViewObject::ALL {
        kinds.insert(format!("{object:?} (3D view)"));
        let started = std::time::Instant::now();
        let list = crate::view_menu::commands(object, None);
        assert!(started.elapsed() < std::time::Duration::from_millis(100));
        assert!(!list.is_empty(), "{object:?} lists no command");
    }
    assert!(kinds.len() >= 20, "{} object types: {kinds:?}", kinds.len());

    // Every enabled command of every tree object runs (the carried-out effect is checked per
    // command by `test_uix_34_study_queue_and_probe_objects_have_working_menus` and
    // `test_prj_08_*`; here none may panic or leave the app unusable).
    for node in tree.walk() {
        for entry in node.menu.iter().filter(|e| e.enabled) {
            if matches!(
                entry.command,
                TreeCommand::ExportCase | TreeCommand::ExportReport | TreeCommand::ExportStudy
            ) {
                continue; // these open a file dialog, covered by their own tests
            }
            app.run_tree_command(entry.command.clone());
            let ctx = egui::Context::default();
            frame(&ctx, &mut app, vec![]);
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
