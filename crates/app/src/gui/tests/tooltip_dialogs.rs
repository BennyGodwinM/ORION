//! UIX-06: the confirmation, recovery, start-up and history dialogs, the confirmations asked for
//! inline on a screen, and the finished-result states of the optional tools.

use super::*;
use crate::screens::history_trust::ActionDialog;
use crate::widgets::group::force_open_groups;

type Visit<'a> = dyn FnMut(&str, bool, &egui::Context, &mut OrionApp, &mut f64) + 'a;

const WIDE_TALL: egui::Vec2 = egui::vec2(1920.0, 8000.0);

pub(super) fn walk(visit: &mut Visit<'_>) {
    WINDOW_SIZE.with(|s| s.set(WIDE_TALL));
    dialogs(visit);
    startup_dialogs(visit);
    force_open_groups(true);
    finished_tools(visit);
    hidden_lists(visit);
    force_open_groups(false);
    WINDOW_SIZE.with(|s| s.set(SCREEN));
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    ctx
}

/// A project with geometry, a Case Setup and a change to suppress, on a fresh context.
fn project(label: &str) -> (PathBuf, OrionApp, egui::Context, f64) {
    let dir = unique_dir(label);
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Dialog Audit");
    let ctx = context();
    let mut clock = 1.0;
    frame_at(&ctx, &mut app, vec![], clock);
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
            name: "wing".to_string(),
            patch_type: Some("wall".to_string()),
        }],
    );
    (dir, app, ctx, clock)
}

/// Each dialog on its own project: `open` puts the app in the state that shows it.
fn dialogs(visit: &mut Visit<'_>) {
    type Open = fn(&mut OrionApp, &Path);
    let cases: [(&str, usize, Open); 20] = [
        ("Recover Project?", 0, |a, dir| recover(a, dir, None)),
        ("Recover Project? compared", 0, |a, dir| {
            recover(a, dir, Some(Ok(vec!["Cells per chord: 20 -> 30".into()])))
        }),
        ("Recover Project? compare failed", 0, |a, dir| {
            recover(a, dir, Some(Err("Nothing could be compared.".into())))
        }),
        ("Unsaved changes on close", 0, |a, _| {
            a.unsaved_confirm = Some(LeaveAction::Close);
            a.unsaved_confirm_needs_focus = true;
        }),
        ("Unsaved changes on open", 0, |a, dir| {
            a.unsaved_confirm = Some(LeaveAction::Open(dir.join("other.orion.json")));
        }),
        ("Save anyway and switch?", 0, |a, dir| {
            a.switch_confirm = Some(SwitchTarget::Open {
                dir: dir.to_path_buf(),
                name: "Other".into(),
            });
        }),
        ("Stop the solve and close?", 3, |a, _| {
            a.close_confirm_open = true
        }),
        ("Discard this record?", 0, |a, dir| {
            a.unrecorded_history = vec![unrecorded(dir)];
            a.unrecorded_confirm_open = true;
        }),
        ("Unrecorded edits strip", 0, |a, dir| {
            a.unrecorded_history = vec![unrecorded(dir)];
        }),
        ("Imported OpenFOAM case", 0, |a, _| {
            a.case_import_report = Some(vec!["Read 3 dictionaries".into()]);
        }),
        ("Clear leftover files?", 0, |a, _| {
            a.geometry.clear_leftovers_confirm_open = true;
        }),
        ("Repair this mesh?", 0, |a, _| {
            a.geometry.repair_confirm_open = true;
        }),
        ("Name as patch", 0, |a, _| {
            a.geometry.select_face(0, false);
            a.geometry.patch_naming_dialog_open = true;
        }),
        ("Overwrite case files?", 2, |a, _| {
            a.case_setup.overwrite_confirm = Some(vec!["system/fvSchemes"]);
        }),
        ("Delete run?", 3, |a, _| {
            a.run_monitoring.delete_confirm = Some("1".into());
        }),
        ("Remove old times?", 3, |a, _| {
            a.run_monitoring.storage_confirm = Some(vec!["100".into(), "200".into()]);
        }),
        ("Clear later results?", 3, |a, _| {
            a.run_monitoring.restart_confirm = true;
        }),
        ("Remake cases?", 2, |a, _| {
            a.study_results
                .ask_remake_for_test(&["case-001", "case-002"]);
        }),
        ("Override mesh check", 1, |a, _| {
            a.mesh.override_dialog_open = true;
        }),
        ("Convergence study form", 5, |a, _| {
            a.history_trust.convergence.open_form();
        }),
    ];
    for (name, tab, open) in cases {
        let (dir, mut app, ctx, mut clock) = project("uix06-dialog");
        app.active_tab = tab;
        frame_at(&ctx, &mut app, vec![], clock);
        open(&mut app, &dir);
        for _ in 0..3 {
            clock += 0.1;
            frame_at(&ctx, &mut app, vec![], clock);
        }
        visit(name, true, &ctx, &mut app, &mut clock);
        force_stop_launch(app);
        let _ = std::fs::remove_dir_all(dir);
    }
    // A panel in a window of its own.
    let (dir, mut app, ctx, mut clock) = project("uix06-floating");
    app.pending_panel_action = Some(("Log".to_string(), layouts::PanelAction::Float));
    for _ in 0..4 {
        clock += 0.1;
        frame_at(&ctx, &mut app, vec![], clock);
    }
    visit("floating panel", false, &ctx, &mut app, &mut clock);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
    // History & Trust's own confirmations.
    let (dir, mut app, ctx, mut clock) = project("uix06-history-dialog");
    app.active_tab = 5;
    let spec: [(&str, Option<ActionDialog>); 4] = [
        ("Suppress change?", Some(ActionDialog::Suppress { id: 1 })),
        (
            "Suppress with dependents?",
            Some(ActionDialog::SuppressWithDependents {
                id: 1,
                dependents: vec![2],
            }),
        ),
        (
            "Roll back?",
            Some(ActionDialog::RollBack {
                id: 1,
                affected: vec![2],
            }),
        ),
        ("Suppress a Case Setup change?", None),
    ];
    for (name, dialog) in spec {
        app.history_trust.confirm_suppress_dialog = dialog.is_none().then_some(1);
        app.history_trust.action_dialog = dialog;
        visit(name, true, &ctx, &mut app, &mut clock);
    }
    app.history_trust.confirm_suppress_dialog = None;
    app.history_trust.conflict_dialog = Some(change_history::DependencyConflict {
        suppressed_id: 1,
        dependent_ids: vec![2],
    });
    visit("Dependency conflict", true, &ctx, &mut app, &mut clock);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

fn unrecorded(dir: &Path) -> UnrecordedHistory {
    UnrecordedHistory {
        project_dir: dir.to_path_buf(),
        project_name: "Dialog Audit".to_string(),
        edits: vec!["Domain downstream (chords)".to_string()],
        total_edits: 1,
        earlier_session: false,
    }
}

fn recover(app: &mut OrionApp, dir: &Path, comparison: Option<Result<Vec<String>, String>>) {
    app.pending_recovery = Some((dir.to_path_buf(), "Dialog Audit".to_string()));
    app.geometry.recover_dialog_open = true;
    app.geometry.recover_needs_initial_focus = true;
    app.geometry.recover_comparison = comparison;
}

/// The dialogs a launch can open: the crash report, the setup guide, an update check.
fn startup_dialogs(visit: &mut Visit<'_>) {
    let (dir, mut app, ctx, mut clock) = project("uix06-startup");
    let app_dir = dir.join("app");
    let report = crate::crash_report::pending_report(&app_dir);
    std::fs::create_dir_all(report.parent().unwrap()).unwrap();
    std::fs::write(&report, "report").unwrap();
    app.crash_prompt.check(&app_dir);
    visit("Crash report", true, &ctx, &mut app, &mut clock);
    app.crash_prompt.open = false;
    app.setup_guide.open = true;
    visit("Setup guide", true, &ctx, &mut app, &mut clock);
    app.setup_guide.open = false;
    let fixture = crate::screens::update_dialog::tests::Fixture::new();
    for (name, settings) in [
        ("Update available", fixture.settings.clone()),
        ("Update check with no source", Default::default()),
    ] {
        app.update.target = fixture.target();
        app.update.check(&settings, &ctx, None);
        let start = std::time::Instant::now();
        while app.update.busy() && start.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            clock += 0.1;
            frame_at(&ctx, &mut app, vec![], clock);
        }
        visit(name, true, &ctx, &mut app, &mut clock);
        app.update.open = false;
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// The optional tools once they have something to show: study results with their exports and
/// derivatives, the design tools' notes, the inline confirmations of Run & Monitor, and the
/// History & Trust panels after changes and runs.
fn finished_tools(visit: &mut Visit<'_>) {
    let (dir, mut app, ctx, mut clock) = project("uix06-finished");
    let coefficients = |cl: f64| {
        Ok(crate::study_results::Coefficients {
            file_name: "forceCoeffs.dat".into(),
            time: "100".into(),
            values: vec![
                ("Cd".into(), "0.02".into(), 0.02),
                ("Cl".into(), cl.to_string(), cl),
            ],
        })
    };
    let case = |n: u32, alpha: f64| crate::study_results::CaseResult {
        folder: format!("case-00{n}"),
        label: format!("alpha = {alpha}"),
        parameters: [("alpha".to_string(), alpha)].into_iter().collect(),
        outcome: coefficients(alpha * 0.1),
        case_setup: Some("old".into()),
    };
    let results = crate::study_results::StudyResults {
        cases: vec![case(1, 0.0), case(2, 2.0), case(3, 4.0)],
        parameter_names: vec!["alpha".into()],
        coefficient_names: vec!["Cd".into(), "Cl".into()],
        current_case_setup: Some("new".into()),
        uncertainties: Default::default(),
    };
    app.study_results.derivatives.ensure_defaults(&results);
    app.study_results.derivatives.compute(&results);
    app.study_results.export_note = Some(Ok("Saved results.csv.".into()));
    app.study_results.measured = Some(crate::measured_data::parse_measured(
        "alpha,Cl\n0,0.0\n2,0.2\n",
        "measured.csv",
    ));
    let (project_dir, name) = app.project_dir_and_name();
    let study_dir = crate::study_run::study_dir(&project_dir, &name);
    app.study_results.populate_for_test(&study_dir, results);
    let tools = &mut app.design_tools;
    tools.lhs_cases = vec![[("alpha".to_string(), 1.0)].into_iter().collect()];
    tools.lhs_note = Some(Ok("1 sample made.".into()));
    tools.surrogate_note = Some(Ok("Fitted.".into()));
    tools.opt_note = Some(Ok("Search finished.".into()));
    tools.branch_note = Some(Ok("Branched.".into()));
    tools.compare_note = Some(Ok("Cases made.".into()));
    tools.compare_table = Some("scheme  Cd".into());
    tools.tables_for_test("alpha,Cd\n1,0.02\n");
    app.adv_templates.result_note = Some(Ok("Template written.".into()));
    app.active_tab = 2;
    visit(
        "finished study and tools",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );

    app.active_tab = 3;
    app.run_monitoring.disk.confirming = true;
    app.run_monitoring.layout_panel.delete_pending = Some("Wing".into());
    visit(
        "disk and layout questions",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );
    app.run_monitoring.disk.confirming = false;
    app.run_monitoring.layout_panel.delete_pending = None;
    app.run_monitoring.layout_panel.replace_pending = Some("Wing".into());
    visit("layout replace question", false, &ctx, &mut app, &mut clock);

    // Two recorded changes and two runs, so History & Trust has rows to compare and record.
    app.with_undo_snapshot(|app| app.mesh.override_recorded = true);
    app.with_undo_snapshot(|app| app.mesh.override_recorded = false);
    let case_dir = app.mesh.case_dir.clone();
    std::fs::create_dir_all(&case_dir).unwrap();
    for status in [
        run_control::history::RunStatusRecord::Converged,
        run_control::history::RunStatusRecord::Failed,
    ] {
        record_run(&mut app, &case_dir, status, Some(10));
    }
    app.active_tab = 5;
    app.history_trust_opened = false;
    visit(
        "history with changes and runs",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// The states that show the remaining drop-down lists: each is on screen only once its own
/// switch is on, or once there is a result for it to list.
fn hidden_lists(visit: &mut Visit<'_>) {
    use crate::screens::advanced_templates::Template;
    use crate::screens::geometry_edit::ToolShape;
    use crate::screens::run_monitoring::RestartChoice;

    let (dir, mut app, ctx, mut clock) = project("uix06-lists");
    app.active_tab = 0;
    app.geometry.clip_enabled = true;
    app.geometry.edit_panel.shape = ToolShape::Cylinder;
    visit(
        "clip plane and cylinder tool",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );

    app.active_tab = 2;
    for (name, template) in [
        ("pressure pulse template", Template::Pulse),
        ("gas template", Template::Gas),
    ] {
        app.adv_templates.template = template;
        visit(name, false, &ctx, &mut app, &mut clock);
    }
    let set = &mut app.case_setup.study.set;
    let mut flap = study::Parameter::new("flap", study::ParameterKind::Flap, 0.0);
    flap.hinge = Some(study::Hinge::new("wing"));
    set.add(flap).unwrap();
    set.add(study::Parameter::new(
        "alpha",
        study::ParameterKind::Alpha,
        0.0,
    ))
    .unwrap();
    let set = app.case_setup.study.set.clone();
    app.case_setup.study.matrix.add_factor(&set);
    visit(
        "hinged parameter and factor row",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );

    app.active_tab = 1;
    let sets = app.mesh.case_dir.join("constant/polyMesh/sets");
    std::fs::create_dir_all(&sets).unwrap();
    std::fs::write(
        sets.join("badCells"),
        "FoamFile\n{\n    class cellSet;\n}\n0()\n",
    )
    .unwrap();
    app.mesh.last_outcome = Some(meshing::runner::MeshRunOutcome {
        checks: vec![meshing::quality_parser::QualityCheck {
            name: "Max skewness".to_string(),
            value: 9.0,
            value_text: "9".to_string(),
            limit: "max 4".to_string(),
            passed: false,
            failed_cells: vec![],
            failed_cells_problem: None,
            advisory: None,
            overridable_blocked: false,
            problem: None,
        }],
        ..Default::default()
    });
    app.mesh.state = crate::screens::mesh_workspace::ScreenState::Populated;
    visit(
        "mesh checks with cell sets",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );

    let (points, faces, owner, neighbour) = stub_backend::fixtures::block_row_topology(5);
    app.mesh_statistics.start(Ok(std::sync::Arc::new(
        meshing::poly_topology::PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        },
    )));
    visit("mesh statistics", false, &ctx, &mut app, &mut clock);

    // A credibility record over a converged run.
    let case_dir = app.mesh.case_dir.clone();
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Converged,
        Some(10),
    );
    let (project_dir, name) = app.project_dir_and_name();
    app.run_monitoring
        .history
        .save(&project_dir.join(format!("{name}.runs.json")))
        .unwrap();
    app.active_tab = 5;
    visit(
        "history before the record",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );
    app.history_trust.credibility.visible = true;
    app.history_trust
        .credibility
        .open(&project_dir, &name, &Default::default(), &case_dir);
    visit("credibility record", false, &ctx, &mut app, &mut clock);

    app.active_tab = 3;
    app.run_monitoring.restart_choice = RestartChoice::Selected;
    app.run_monitoring.restart_times = vec!["100".into(), "200".into()];
    app.run_monitoring.state = crate::screens::run_monitoring::ScreenState::Populated;
    visit(
        "restart from a chosen time",
        false,
        &ctx,
        &mut app,
        &mut clock,
    );
    app.run_monitoring.cluster.residuals_for_test(
        (1..=3)
            .map(|iteration| run_control::residual::ResidualSample {
                iteration,
                fields: [("p".to_string(), 0.5 / f64::from(iteration))].into(),
                ..Default::default()
            })
            .collect(),
    );
    visit("cluster residuals", false, &ctx, &mut app, &mut clock);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);

    // Help Me Choose is part of Case Setup before it is started.
    let dir = unique_dir("uix06-help-choose");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Help Choose");
    let ctx = context();
    let mut clock = 1.0;
    app.mesh.override_recorded = true;
    app.case_setup.help.open = true;
    app.active_tab = 2;
    frame_at(&ctx, &mut app, vec![], clock);
    visit("help me choose", false, &ctx, &mut app, &mut clock);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);

    // A reacting case, whose Case Setup lists the fuels of its mechanism.
    let (dir, mut app, ctx, mut clock) = project("uix06-reacting");
    app.case_setup.start(
        SolverFamily::TransientReactingLaminar,
        &[MeshPatch {
            name: "wing".to_string(),
            patch_type: Some("wall".to_string()),
        }],
    );
    app.case_setup.wizard.imported_chemistry =
        Some(case_writer::chemistry_import::reference_flame());
    app.active_tab = 2;
    for step in 0..4 {
        app.case_setup.step_index = step;
        visit(
            &format!("reacting case step {step}"),
            false,
            &ctx,
            &mut app,
            &mut clock,
        );
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);

    // A solved case with forces output: the axis system and the vector field.
    let (dir, case_dir, mut app, ctx) =
        s05_force_case("uix06-forces", ForcesLayout::Nested, ForcesLayout::Flat);
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Converged,
        Some(10),
    );
    let mut clock = 1.0;
    app.active_tab = 4;
    frame_at(&ctx, &mut app, vec![], clock);
    app.post_processing.wait_for_load();
    app.post_processing.show_vectors = true;
    app.post_processing.add_cut_plane();
    visit("forces and vectors", false, &ctx, &mut app, &mut clock);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}
