//! UIX-06: the screen states the common walk does not reach: every group open, a project with
//! mesh check results and the optional tools switched on, a mesh run and a cluster run in
//! progress (locked controls), and a loaded result in Post-Processing.

use super::*;
use crate::widgets::group::force_open_groups;

type Visit<'a> = dyn FnMut(&str, bool, &egui::Context, &mut OrionApp, &mut f64) + 'a;

/// Tall and wide, so no control of an opened screen is scrolled out of the pointer's reach.
const WIDE_TALL: egui::Vec2 = egui::vec2(1920.0, 8000.0);

pub(super) fn walk(visit: &mut Visit<'_>) {
    WINDOW_SIZE.with(|s| s.set(WIDE_TALL));
    force_open_groups(true);
    walk_screens(&mut |name, dialog, ctx, app, clock| {
        visit(&format!("{name} (groups open)"), dialog, ctx, app, clock);
    });
    WINDOW_SIZE.with(|s| s.set(WIDE_TALL));
    switched_on_tools(visit);
    mesh_check_results(visit);
    loaded_result(visit);
    mesh_run_going(visit);
    force_open_groups(false);
    WINDOW_SIZE.with(|s| s.set(SCREEN));
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    ctx
}

/// Geometry with its tools open, Case Setup with its optional settings on for several solver
/// families, and Run & Monitor with a cluster run going.
fn switched_on_tools(visit: &mut Visit<'_>) {
    let dir = unique_dir("uix06-tools");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Tooltip Audit");
    let ctx = context();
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
    app.geometry.wrap_dialog_open = true;
    app.geometry.select_face(0, false);
    app.geometry.name_selected_as_patch("inlet");
    app.active_tab = 0;
    visit("tab 0 wrap and patch", false, &ctx, &mut app, &mut clock);
    app.geometry.wrap_dialog_open = false;

    app.active_tab = 1;
    for kind in crate::screens::mesh_resolution::ZoneKind::ALL {
        app.mesh.resolution.add_zone(kind);
    }
    app.mesh.resolution.shells_on = true;
    app.mesh.adaptive_fields.enabled = true;
    app.mesh.rotor_enabled = true;
    app.mesh
        .ami_fields
        .rows
        .push(crate::screens::ami_fields::AmiRow::new(1));
    visit("tab 1 zones on", false, &ctx, &mut app, &mut clock);

    app.case_setup.start(
        SolverFamily::SteadyIncompressibleRans,
        &[MeshPatch {
            name: "wing".to_string(),
            patch_type: Some("wall".to_string()),
        }],
    );
    app.active_tab = 2;
    app.case_setup.options_view.show_advanced = true;
    app.case_setup.wizard.force_monitoring = true;
    app.case_setup.wizard.force_axes_typed = true;
    app.case_setup.wizard.function_objects.probes = true;
    // The groups were opened in the walk above; here each family's own controls matter.
    force_open_groups(false);
    for family in SolverFamily::ALL {
        app.case_setup.wizard.solver_family = Some(family);
        for step in 0..4 {
            app.case_setup.step_index = step;
            let name = format!("populated tab 2 {family:?} step {step}");
            visit(&name, false, &ctx, &mut app, &mut clock);
        }
    }

    force_open_groups(true);
    app.active_tab = 3;
    app.run_monitoring.convergence_enabled = true;
    app.run_monitoring.cluster.pretend_running();
    visit("tab 3 cluster run going", false, &ctx, &mut app, &mut clock);

    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// The Mesh Workspace after a mesh run whose check report has a pass and a failure, and Case
/// Setup and History & Trust behind that failed check.
fn mesh_check_results(visit: &mut Visit<'_>) {
    let (dir, _, _, mut app, ctx) = s04_app("uix06-mesh-check");
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    let check = |name: &str, passed: bool| meshing::quality_parser::QualityCheck {
        name: name.to_string(),
        value: 9.0,
        value_text: "9".to_string(),
        limit: "max 4".to_string(),
        passed,
        failed_cells: if passed { vec![] } else { vec![0, 1] },
        failed_cells_problem: None,
        advisory: None,
        overridable_blocked: false,
        problem: None,
    };
    app.mesh.last_outcome = Some(meshing::runner::MeshRunOutcome {
        log_text: "    cells:          12225\n".to_string(),
        checks: vec![
            check("Max skewness", false),
            check("Max non-orthogonality", true),
        ],
        snappy_processes: Some(4),
        ..Default::default()
    });
    let mut clock = 100.0;
    for tab in [1, 2, 3, 5] {
        app.active_tab = tab;
        let name = format!("tab {tab} mesh check results");
        visit(&name, false, &ctx, &mut app, &mut clock);
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// Post-Processing with a loaded result, a cut plane and every view switched on, then History &
/// Trust with two recorded runs.
fn loaded_result(visit: &mut Visit<'_>) {
    let (dir, case_dir, mut app, ctx) = s05_app("uix06-result");
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    write_reference_case(&case_dir);
    app.active_tab = 4;
    let mut clock = 100.0;
    frame_at(&ctx, &mut app, vec![], clock);
    app.post_processing.wait_for_load();
    for _ in 0..4 {
        clock += 0.1;
        frame_at(&ctx, &mut app, vec![], clock);
    }
    visit("tab 4 loaded result", false, &ctx, &mut app, &mut clock);
    // Added directly: a click would leave egui holding a tooltip, which hides the others.
    app.post_processing.add_cut_plane();
    app.post_processing.plane_inputs.normal = crate::screens::post_processing::PlaneNormal::Custom;
    app.post_processing.show_contours = true;
    app.post_processing.show_iso_surface = true;
    app.post_processing.show_streamlines = true;
    app.post_processing.volume.show = true;
    visit("tab 4 every view on", false, &ctx, &mut app, &mut clock);
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Converged,
        Some(100),
    );
    record_run(
        &mut app,
        &case_dir,
        run_control::history::RunStatusRecord::Failed,
        Some(7),
    );
    app.active_tab = 5;
    visit("tab 5 recorded runs", false, &ctx, &mut app, &mut clock);
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// The Mesh Workspace while a mesh run is going: its settings are locked.
fn mesh_run_going(visit: &mut Visit<'_>) {
    let (dir, _, mut app, ctx, _) = s02_app("uix06-meshing", 2);
    WINDOW_SIZE.with(|s| s.set(WIDE_TALL));
    ctx.style_mut(|s| s.debug.show_interactive_widgets = true);
    let backend = StubBackend::new().with_keeps_running();
    let slot = Mutex::new(Some(backend));
    app.mesh_backend =
        Box::new(move |_| Box::new(slot.lock().unwrap().take().expect("one mesh run")));
    app.start_mesh_run();
    let mut clock = 100.0;
    frame_at(&ctx, &mut app, vec![], clock);
    assert_eq!(app.mesh.state, MeshState::Loading);
    visit("tab 1 mesh run going", false, &ctx, &mut app, &mut clock);
    app.mesh.cancel_mesh();
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}
