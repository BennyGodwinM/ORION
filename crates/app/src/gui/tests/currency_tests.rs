//! Epic czhzI0d, app level: the out-of-date mesh on S-02, S-04, S-05 and the credibility record
//! (TOR-06-7j3FtMm), the refused Run (TOR-06-CGM1u0g) and the mark that clears only on a state
//! comparison of 0 differences (TOR-06-EA4pCRv). The rule itself has its unit tests in
//! `mesh_currency`; the headless refusal is in `tests/cli.rs`.

use super::*;
use crate::mesh_currency::{HowChanged, MeshBasis};
use crate::screens::run_monitoring::RUN_BUTTON;
use meshing::runner::MeshRunOutcome;

const NEXT_ACTION: &str = "click \"Mesh\" on the Mesh Workspace";

/// Given a meshed case with a finished run: a project whose mesh was built from the case as it
/// stands (its basis is recorded), Case Setup solved, one converged run on record.
fn meshed_app(label: &str) -> (PathBuf, OrionApp, egui::Context) {
    let dir = unique_dir(label);
    let case_dir = dir.join("case");
    std::fs::create_dir_all(case_dir.join("system")).unwrap();
    std::fs::write(
        case_dir.join("system/controlDict"),
        "application     simpleFoam;\nstartFrom       startTime;\nstopAt          endTime;\n\
         endTime         1000;\nwriteControl    timeStep;\nwriteInterval   1;\n",
    )
    .unwrap();
    write_runnable_case_files(&case_dir);
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Currency Study");
    app.case_setup.solved = true;
    app.mesh.case_dir = case_dir.clone();
    app.run_monitoring.case_dir = case_dir.clone();
    app.run_monitoring.cores.set(1);
    app.mesh.cores.set(1);
    app.mesh.last_outcome = Some(MeshRunOutcome::default());
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Converged,
        Some(100),
    );
    let inputs = app.current_case_inputs().unwrap();
    app.mesh.built_from = Some(MeshBasis::from_case_inputs(&inputs));
    (dir, app, egui::Context::default())
}

fn set_upstream(app: &mut OrionApp, chords: f64) {
    app.with_undo_snapshot(|app| app.geometry.domain.upstream_chords = chords);
}

fn set_material_point_z(app: &mut OrionApp, z: f32) {
    app.with_undo_snapshot(|app| app.geometry.material_point[2] = z);
}

/// The state of the case after change #4 (the upstream distance) was suppressed.
fn suppress_change_4(app: &mut OrionApp) {
    set_upstream(app, 9.5);
    app.note_case_changed(
        4,
        "Domain upstream (chords)".to_string(),
        Some(HowChanged::Suppressed),
    );
}

fn notice(change: &str) -> String {
    format!("The mesh is out of date: {change}. Next: {NEXT_ACTION}.")
}

fn any_text_contains(output: &egui::FullOutput, needle: &str) -> bool {
    text_list(output).iter().any(|t| t.contains(needle))
}

/// TOR-06-7j3FtMm — Given a meshed case with a finished run, When the user suppresses a change
/// that alters the domain, Then the Mesh Workspace, Run & Monitoring and
/// Post-Processing each show visible text stating that the mesh is out of date and
/// naming the change.
#[test]
fn test_tor_06_7j3ftmm_s02_s04_s05_each_name_the_change() {
    let (dir, mut app, ctx) = meshed_app("currency-7j3");
    // Current mesh: no notice anywhere.
    for tab in [1, 3, 4] {
        app.active_tab = tab;
        let output = frame(&ctx, &mut app, vec![]);
        assert!(
            !any_text_contains(&output, "The mesh is out of date"),
            "tab {tab}: {:?}",
            text_list(&output)
        );
    }

    suppress_change_4(&mut app);
    assert_eq!(app.mesh.out_of_date.as_ref().map(|m| m.change_id), Some(4));
    let expected = notice("change #4 (Domain upstream (chords)) was suppressed");
    for (tab, screen) in [(1, "S-02"), (3, "S-04"), (4, "S-05")] {
        app.active_tab = tab;
        let output = frames_until_visible(&ctx, &mut app, &[&expected]);
        assert!(
            painted(&output, crate::mesh_currency::NOTICE_HEADING.get()),
            "{screen} has the heading: {:?}",
            text_list(&output)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A rollback names itself as one.
#[test]
fn test_tor_06_7j3ftmm_a_rollback_is_named_as_a_rollback() {
    let (dir, mut app, ctx) = meshed_app("currency-7j3-rollback");
    set_upstream(&mut app, 9.5);
    app.note_case_changed(
        6,
        "Domain upstream (chords)".to_string(),
        Some(HowChanged::RolledBack),
    );
    app.active_tab = 1;
    frames_until_visible(
        &ctx,
        &mut app,
        &[&notice(
            "change #6 (Domain upstream (chords)) was rolled back",
        )],
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The entry point the history actions call: it names the change and the way it was made is
/// left open.
#[test]
fn test_note_case_changed_by_history_marks_the_mesh() {
    let (dir, mut app, _ctx) = meshed_app("currency-by-history");
    set_upstream(&mut app, 9.5);
    app.note_case_changed_by_history(4, "Domain upstream (chords)".to_string());
    let mark = app.mesh.out_of_date.clone().unwrap();
    assert_eq!(mark.change_id, 4);
    assert!(mark.notice_text().contains("suppressed or rolled back"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A change to something the mesh does not depend on (Case Setup) does not mark it, and a case
/// that was never meshed has nothing to mark.
#[test]
fn test_a_change_the_mesh_does_not_depend_on_leaves_it_current() {
    let (dir, mut app, _ctx) = meshed_app("currency-unrelated");
    app.with_undo_snapshot(|app| app.case_setup.chord_m = Some(2.0));
    app.note_case_changed(3, "Chord length".to_string(), None);
    assert_eq!(app.mesh.out_of_date, None);

    app.mesh.last_outcome = None;
    set_upstream(&mut app, 9.5);
    app.note_case_changed(4, "Domain upstream (chords)".to_string(), None);
    assert_eq!(app.mesh.out_of_date, None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// TOR-06-7j3FtMm — And the credibility record should mark the results as built on an
/// out-of-date mesh: in its card, and in the lines attached to the report.
#[test]
fn test_tor_06_7j3ftmm_credibility_record_is_marked_in_its_card_and_attached_lines() {
    use numerical_trust::credibility::{build_record, RunBases, OUT_OF_DATE_MESH_FLAG};
    use numerical_trust::study::MeshStudy;

    let (dir, mut app, ctx) = meshed_app("currency-7j3-credibility");
    // The run is on record in the project's Run History, and its credibility record was
    // attached to the report before the mesh went out of date.
    let run = app.run_monitoring.history.records[0].clone();
    app.run_monitoring
        .history
        .save(&dir.join(run_history_file_name("Currency Study")))
        .unwrap();
    let record = build_record(&run, MeshStudy::NoStudy, &RunBases::default()).unwrap();
    app.post_processing.attached_credibility = Some(record.report_lines());
    app.history_trust.credibility.visible = true;
    assert!(!app
        .post_processing
        .report_text()
        .contains(OUT_OF_DATE_MESH_FLAG.get()));

    suppress_change_4(&mut app);

    // The attached lines (and so the report preview and the exported report) carry the flag.
    let lines = app.post_processing.attached_credibility.clone().unwrap();
    assert!(
        lines[1].starts_with(OUT_OF_DATE_MESH_FLAG.get()) && lines[1].contains("change #4"),
        "{lines:?}"
    );
    assert!(app
        .post_processing
        .report_text()
        .contains(OUT_OF_DATE_MESH_FLAG.get()));

    // The card says so on screen (S-06, with the record of the run open).
    let flag = lines[1].clone();
    app.active_tab = 5;
    let mut shown = false;
    for _ in 0..8 {
        let output = frame_at(&ctx, &mut app, TALL_WINDOW, vec![]);
        shown |= painted(&output, &flag);
    }
    assert!(shown, "the Credibility Record card shows {flag:?}");
    let record = app.history_trust.credibility.record.clone().unwrap();
    assert!(record
        .out_of_date_mesh
        .as_deref()
        .unwrap()
        .contains("change #4"));

    // Meshing again clears it everywhere.
    app.mesh.out_of_date = None;
    app.sync_out_of_date_flags();
    assert!(!app
        .post_processing
        .report_text()
        .contains(OUT_OF_DATE_MESH_FLAG.get()));
    assert_eq!(
        app.history_trust
            .credibility
            .record
            .as_ref()
            .unwrap()
            .out_of_date_mesh,
        None
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// TOR-06-CGM1u0g — Given the mesh is marked out of date because change #4 was suppressed, When
/// the user clicks "Run" on Run & Monitoring, Then no solver run starts, And a message
/// names change #4 and gives the next action: click "Mesh" on the Mesh Workspace.
#[test]
fn test_tor_06_cgm1u0g_run_is_refused_on_an_out_of_date_mesh() {
    let (dir, mut app, ctx) = meshed_app("currency-cgm");
    let backend = StubBackend::new()
        .with_output_per_poll(vec![iteration_lines(1, 0.5, 0.6)])
        .with_keeps_running();
    let taken = queue_stub_backends(&mut app, vec![backend]);
    suppress_change_4(&mut app);
    app.active_tab = 3;
    let output = frames_until_visible(&ctx, &mut app, &[RUN_BUTTON.get()]);

    // When the user clicks "Run".
    press_and_release(&ctx, &mut app, &output, RUN_BUTTON.get());
    let output = frame(&ctx, &mut app, vec![]);

    // Then no solver run starts...
    assert_eq!(
        taken.load(Ordering::SeqCst),
        0,
        "no solver backend was made"
    );
    assert!(!app.run_monitoring.is_running());
    assert!(app.run_monitoring.samples().is_empty());
    // ...and the message names change #4 and the next action.
    let message = text_list(&output)
        .into_iter()
        .find(|t| t.starts_with("Cannot run the solver"))
        .unwrap_or_else(|| panic!("no refusal on screen: {:?}", text_list(&output)));
    assert!(message.contains("change #4"), "{message}");
    assert!(
        any_text_contains(&output, NEXT_ACTION),
        "{:?}",
        text_list(&output)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The F5 accelerator and a banner's way to the Mesh Workspace go through the same refusal; the
/// refusal's action takes the user to S-02, and the refusal is gone once the mesh is current.
#[test]
fn test_tor_06_cgm1u0g_f5_is_refused_and_its_action_opens_the_mesh_workspace() {
    let (dir, mut app, ctx) = meshed_app("currency-cgm-f5");
    let backend = StubBackend::new().with_keeps_running();
    let taken = queue_stub_backends(&mut app, vec![backend]);
    suppress_change_4(&mut app);
    app.active_tab = 3;
    frames_until_visible(&ctx, &mut app, &[RUN_BUTTON.get()]);

    app.run_command();
    assert_eq!(taken.load(Ordering::SeqCst), 0);
    let output = frames_until_visible(&ctx, &mut app, &[currency::GO_TO_MESH_LABEL.get()]);
    assert!(any_text_contains(&output, "change #4"));

    click(&ctx, &mut app, &output, currency::GO_TO_MESH_LABEL.get());
    assert_eq!(app.active_tab, 1, "the Mesh Workspace is open");
    assert_eq!(app.run_monitoring.state, RunScreenState::Empty);
    assert_eq!(taken.load(Ordering::SeqCst), 0);

    // A stale refusal goes once the mesh is current again.
    app.active_tab = 3;
    app.run_monitoring
        .show_refusal(app.out_of_date_refusal().unwrap());
    app.mesh.out_of_date = None;
    let output = frames_until_visible(&ctx, &mut app, &[RUN_BUTTON.get()]);
    assert!(!any_text_contains(&output, "Cannot run the solver"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// With the mesh current, Run still starts the solver.
#[test]
fn test_run_is_not_refused_on_a_current_mesh() {
    let (dir, mut app, ctx) = meshed_app("currency-current-run");
    let backend = StubBackend::new()
        .with_output_per_poll(vec![iteration_lines(1, 0.5, 0.6)])
        .with_keeps_running();
    let taken = queue_stub_backends(&mut app, vec![backend]);
    // MSH-36: this fixture's mesh has no quality table; a recorded override lets it run, so
    // only the currency rule is under test.
    app.mesh.override_recorded = true;
    app.active_tab = 3;
    let output = frames_until_visible(&ctx, &mut app, &[RUN_BUTTON.get()]);
    press_and_release(&ctx, &mut app, &output, RUN_BUTTON.get());
    assert_eq!(taken.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// TOR-06-EA4pCRv — Given the mesh is marked out of date after a rollback, When a further
/// rollback returns the case to the state the mesh was built from, Then the mark clears only if
/// a state comparison finds 0 differences from that state, And if the comparison finds even one
/// difference, the mesh stays marked out of date.
#[test]
fn test_tor_06_ea4pcrv_mark_clears_only_when_the_case_equals_the_state_the_mesh_was_built_from() {
    let (dir, mut app, ctx) = meshed_app("currency-ea4");
    let built_upstream = app.geometry.domain.upstream_chords;

    // Out of date after a rollback.
    set_upstream(&mut app, 9.5);
    app.note_case_changed(
        4,
        "Domain upstream (chords)".to_string(),
        Some(HowChanged::RolledBack),
    );
    assert!(app.mesh.out_of_date.is_some());

    // A further rollback that goes only part of the way back: still different, still marked
    // (and still naming the change that made it so).
    set_upstream(&mut app, 7.0);
    app.note_case_changed(
        3,
        "Domain upstream (chords)".to_string(),
        Some(HowChanged::RolledBack),
    );
    assert_eq!(app.mesh.out_of_date.as_ref().map(|m| m.change_id), Some(4));

    // Back to the built upstream distance, but one part (the material point) still differs by
    // a single coordinate: one difference keeps it out of date.
    set_upstream(&mut app, built_upstream);
    set_material_point_z(&mut app, 0.001);
    app.note_case_changed(
        2,
        "Material point".to_string(),
        Some(HowChanged::RolledBack),
    );
    assert!(
        app.mesh.out_of_date.is_some(),
        "a state comparison with one difference must not clear the mark"
    );
    app.active_tab = 1;
    frames_until_visible(
        &ctx,
        &mut app,
        &[&notice(
            "change #4 (Domain upstream (chords)) was rolled back",
        )],
    );

    // The case equals the state the mesh was built from: 0 differences, the mark clears.
    set_material_point_z(&mut app, 0.0);
    app.note_case_changed(
        1,
        "Material point".to_string(),
        Some(HowChanged::RolledBack),
    );
    assert_eq!(app.mesh.out_of_date, None);
    let output = frame(&ctx, &mut app, vec![]);
    assert!(!any_text_contains(&output, "The mesh is out of date"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The mark and the basis are part of the project: a save and reopen gives the same mark, and
/// the mark survives to refuse Run in the reopened project.
#[test]
fn test_the_mark_and_basis_survive_save_and_reopen() {
    let (dir, mut app, _ctx) = meshed_app("currency-reopen");
    suppress_change_4(&mut app);
    let state = app.current_project_state();
    assert!(state.mesh.out_of_date.is_some() && state.mesh.built_from.is_some());
    let json = serde_json::to_string(&state).unwrap();
    let back: ProjectState = serde_json::from_str(&json).unwrap();
    assert_eq!(back.mesh.out_of_date, state.mesh.out_of_date);
    assert_eq!(back.mesh.built_from, state.mesh.built_from);

    let mut other = test_app();
    other.apply_state(&back);
    assert_eq!(other.mesh.out_of_date, state.mesh.out_of_date);
    assert_eq!(other.mesh.built_from, state.mesh.built_from);
    assert!(other.out_of_date_refusal().is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project saved before bases were recorded takes the case as it was saved as the mesh's
/// basis, so later suppressions have something to compare with.
#[test]
fn test_a_project_without_a_basis_adopts_the_case_as_saved() {
    let (dir, mut app, _ctx) = meshed_app("currency-adopt");
    app.mesh.built_from = None;
    app.adopt_mesh_basis_if_missing();
    let basis = app.mesh.built_from.clone().expect("a basis was adopted");
    assert!(
        crate::mesh_currency::evaluate(&app.current_case_inputs().unwrap(), &basis).is_current()
    );
    // An existing mark is never overwritten by adopting.
    suppress_change_4(&mut app);
    app.mesh.built_from = None;
    app.adopt_mesh_basis_if_missing();
    assert_eq!(app.mesh.built_from, None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Starting a mesh run records the case it meshes as the basis the run takes if it succeeds.
#[test]
fn test_starting_a_mesh_run_records_the_pending_basis() {
    let (dir, mut app, _ctx) = meshed_app("currency-pending");
    // Not running: nothing pending.
    app.record_pending_mesh_basis();
    assert_eq!(app.mesh.pending_basis, None);
    app.mesh.state = MeshScreenState::Loading;
    app.record_pending_mesh_basis();
    let pending = app.mesh.pending_basis.clone().unwrap();
    assert_eq!(Some(pending), app.mesh.built_from);
    let _ = std::fs::remove_dir_all(&dir);
}
