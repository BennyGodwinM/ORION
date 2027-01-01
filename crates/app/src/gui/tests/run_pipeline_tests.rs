//! RUN-01: one Run button — an unmeshed blockMesh case is meshed, checked and then solved by
//! a single press of Run, with the stub backends standing in for blockMesh, checkMesh and the
//! solver (the real v2406 run is in `crates/app/tests/real_run_01_one_button.rs`).

use super::*;
use crate::run_pipeline::{MESHING_BEFORE_RUN_TEXT, NEEDS_MESH_TEXT};

/// A runnable case with a blockMeshDict and no mesh, on the Run screen with the stubs queued:
/// the mesher (blockMesh writes the mesh's boundary file, checkMesh prints the golden report)
/// and one solver run.
fn unmeshed_case_app(
    label: &str,
    mesher: StubBackend,
) -> (PathBuf, PathBuf, OrionApp, egui::Context, Arc<AtomicUsize>) {
    let (dir, _name, case_dir, mut app, ctx) = s04_app(label);
    std::fs::write(case_dir.join("system/blockMeshDict"), "FoamFile {}\n").unwrap();
    let slot = Mutex::new(Some(mesher));
    app.mesh_backend = Box::new(move |_| {
        Box::new(
            slot.lock()
                .unwrap()
                .take()
                .expect("one mesh run per test backend"),
        )
    });
    let solves = queue_stub_backends(
        &mut app,
        vec![StubBackend::new()
            .with_output_per_poll(vec![vec![
                "Time = 1".to_string(),
                "GAMG:  Solving for p, Initial residual = 1e-3, Final residual = 1e-4, No Iterations 2"
                    .to_string(),
                "ExecutionTime = 0.1 s  ClockTime = 0 s".to_string(),
            ]])
            .with_exit_code(0)],
    );
    (dir, case_dir, app, ctx, solves)
}

fn passing_mesher() -> StubBackend {
    StubBackend::new()
        .with_program_files(
            "blockMesh",
            vec![(
                "constant/polyMesh/boundary".to_string(),
                "FoamFile {}\n0()\n".to_string(),
            )],
        )
        .with_golden_snappy_log()
        .with_exit_code(0)
}

/// Runs frames until the one-button run's meshing stage is over (at most 30 s).
fn frames_until_pipeline_ends(ctx: &egui::Context, app: &mut OrionApp) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.pipeline.is_some() {
        frame(ctx, app, vec![]);
        assert!(
            std::time::Instant::now() < deadline,
            "the meshing stage never ended"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// RUN-01 — Given a case with a blockMeshDict and no mesh, When the user presses Run, Then the
/// Run screen says it meshes first, the mesh is made and checked, and the solver starts with no
/// further press.
#[test]
fn test_run_01_run_meshes_an_unmeshed_case_then_starts_the_solver() {
    let (dir, _case_dir, mut app, ctx, solves) =
        unmeshed_case_app("run01-mesh-then-solve", passing_mesher());
    let output = frames_until_visible(&ctx, &mut app, &["Run", NEEDS_MESH_TEXT.get()]);
    assert_eq!(
        solves.load(Ordering::SeqCst),
        0,
        "nothing solves before Run"
    );
    let output = click(&ctx, &mut app, &output, "Run");
    // The Run screen shows the meshing stage at once (or the solver already, on a fast stub).
    let painted = text_list(&output);
    assert!(
        app.pipeline.is_some()
            || app.run_monitoring.is_running()
            || painted.iter().any(|t| t == MESHING_BEFORE_RUN_TEXT),
        "{painted:?}"
    );
    frames_until_pipeline_ends(&ctx, &mut app);
    assert!(
        app.mesh.error.is_none(),
        "the mesh was made: {:?}",
        app.mesh.error
    );
    assert!(!app.mesh.checks().is_empty(), "the mesh was checked");
    assert_eq!(
        solves.load(Ordering::SeqCst),
        1,
        "the solver started by itself after the mesh"
    );
    assert!(
        app.run_monitoring.error.is_none(),
        "{:?}",
        app.run_monitoring.error
    );
    assert_eq!(app.run_monitoring.history.records.len(), 1, "one run began");
    let _ = std::fs::remove_dir_all(&dir);
}

/// RUN-01 — Given a case that has a mesh already, When the user presses Run, Then no mesh stage
/// runs: the solver starts at once.
#[test]
fn test_run_01_run_on_a_meshed_case_goes_straight_to_the_solver() {
    let (dir, _name, case_dir, mut app, ctx) = s04_app("run01-straight");
    std::fs::create_dir_all(case_dir.join("constant/polyMesh")).unwrap();
    std::fs::write(case_dir.join("constant/polyMesh/faces"), "x").unwrap();
    std::fs::write(case_dir.join("system/blockMeshDict"), "x").unwrap();
    let solves = queue_stub_backends(&mut app, vec![StubBackend::new().with_exit_code(0)]);
    let output = frames_until_visible(&ctx, &mut app, &["Run"]);
    assert!(!text_list(&output).iter().any(|t| t == NEEDS_MESH_TEXT));
    click(&ctx, &mut app, &output, "Run");
    assert!(app.pipeline.is_none());
    assert_eq!(solves.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// RUN-01 — Given a case whose blockMesh fails, When the user presses Run, Then the solver does
/// not start, and the Run screen says why and offers the way to the Mesh tab.
#[test]
fn test_run_01_a_failed_mesh_stops_the_run_and_says_why() {
    let failing = StubBackend::new().with_program_exit_code("blockMesh", 1);
    let (dir, _case_dir, mut app, ctx, solves) = unmeshed_case_app("run01-mesh-fails", failing);
    let output = frames_until_visible(&ctx, &mut app, &["Run"]);
    click(&ctx, &mut app, &output, "Run");
    frames_until_pipeline_ends(&ctx, &mut app);
    let output = frame(&ctx, &mut app, vec![]);
    assert_eq!(
        solves.load(Ordering::SeqCst),
        0,
        "no solver after a failed mesh"
    );
    assert_eq!(app.run_monitoring.state, RunScreenState::Error);
    let painted = text_list(&output);
    assert!(
        painted
            .iter()
            .any(|t| t.starts_with("The run did not start:")),
        "{painted:?}"
    );
    assert!(
        painted
            .iter()
            .any(|t| t == crate::run_pipeline::OPEN_MESH_LABEL),
        "names the way to the Mesh tab: {painted:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// RUN-01 — Given the meshing stage is running, When the user clicks Cancel, Then the mesher
/// stops, the solver never starts and Run is offered again.
#[test]
fn test_run_01_cancel_during_meshing_stops_the_run() {
    let slow = passing_mesher().with_delay_polls(100_000);
    let (dir, _case_dir, mut app, ctx, solves) = unmeshed_case_app("run01-cancel", slow);
    let output = frames_until_visible(&ctx, &mut app, &["Run"]);
    click(&ctx, &mut app, &output, "Run");
    let output = frames_until_visible(&ctx, &mut app, &["Cancel", MESHING_BEFORE_RUN_TEXT.get()]);
    click(&ctx, &mut app, &output, "Cancel");
    frames_until_pipeline_ends(&ctx, &mut app);
    let output = frames_until_visible(&ctx, &mut app, &["Run"]);
    assert_eq!(solves.load(Ordering::SeqCst), 0, "no solver after Cancel");
    assert!(!text_list(&output)
        .iter()
        .any(|t| t.starts_with("The run did not start")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// An app on the Mesh tab with an empty case folder, a stub backend standing in for `cp`.
fn template_app(label: &str, copy: StubBackend) -> (PathBuf, PathBuf, OrionApp, egui::Context) {
    let dir = unique_dir(label);
    let case_dir = dir.join("case");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Template Study");
    app.mesh.case_dir = case_dir.clone();
    queue_stub_backends(&mut app, vec![copy]);
    app.active_tab = 1;
    (dir, case_dir, app, egui::Context::default())
}

fn frames_until_template_ends(ctx: &egui::Context, app: &mut OrionApp) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.template_load.is_some() {
        frame(ctx, app, vec![]);
        assert!(std::time::Instant::now() < deadline, "the copy never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// RUN-01 — Given an empty case folder, When the user clicks "Copy pitzDaily template", Then the
/// tutorial is copied through the backend (`cp -r <tutorial>/. <case>`), the Run tab opens and
/// the Mesh screen says to press Run.
#[test]
fn test_run_01_load_template_copies_the_tutorial_and_opens_the_run_tab() {
    let (dir, _case_dir, mut app, ctx) =
        template_app("run01-template", StubBackend::new().with_exit_code(0));
    assert!(!app.tab_enabled(3), "the Run tab waits for a case");
    let output = frames_until_visible(
        &ctx,
        &mut app,
        &[crate::run_pipeline::LOAD_TEMPLATE_LABEL.get()],
    );
    click(
        &ctx,
        &mut app,
        &output,
        crate::run_pipeline::LOAD_TEMPLATE_LABEL.get(),
    );
    frames_until_template_ends(&ctx, &mut app);
    let output = frame(&ctx, &mut app, vec![]);
    assert!(app.tab_enabled(3), "the template is a complete case");
    assert!(
        text_list(&output)
            .iter()
            .any(|t| t.starts_with("The pitzDaily template is loaded.")),
        "{:?}",
        text_list(&output)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// RUN-01 — Given a case folder that already holds a case, When the user clicks "Copy pitzDaily
/// template", Then nothing is copied and the screen says to choose an empty folder.
#[test]
fn test_run_01_load_template_never_overwrites_a_case() {
    let (dir, case_dir, mut app, ctx) = template_app("run01-template-refused", StubBackend::new());
    std::fs::create_dir_all(case_dir.join("system")).unwrap();
    let output = frames_until_visible(
        &ctx,
        &mut app,
        &[crate::run_pipeline::LOAD_TEMPLATE_LABEL.get()],
    );
    click(
        &ctx,
        &mut app,
        &output,
        crate::run_pipeline::LOAD_TEMPLATE_LABEL.get(),
    );
    assert!(app.template_load.is_none(), "no copy started");
    let output = frame(&ctx, &mut app, vec![]);
    assert!(
        text_list(&output)
            .iter()
            .any(|t| t.contains("already holds a case")),
        "{:?}",
        text_list(&output)
    );
    assert!(!app.tab_enabled(3));
    let _ = std::fs::remove_dir_all(&dir);
}

/// RUN-01 against the real OpenFOAM v2406: loads the installed pitzDaily tutorial through
/// "Copy pitzDaily template", presses Run once on `cores` cores, and checks that every stage
/// ran with no further step: mesh made and checked, decomposed (more than one core), solved,
/// reconstructed, and the final results written.
fn real_one_button_run(cores: u32, label: &str) {
    let (dir, _) = real_one_button_case(cores, label);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `real_one_button_run`, keeping the project folder: returns it and the case folder.
fn real_one_button_case(cores: u32, label: &str) -> (PathBuf, PathBuf) {
    let dir = unique_dir(label);
    let case_dir = dir.join("case");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "One Button");
    app.mesh.case_dir = case_dir.clone();
    app.mesh_backend = Box::new(|i| Box::new(wsl2_bridge::Wsl2Bridge::for_installation(i)));
    app.solver_backend = Box::new(|i| Box::new(wsl2_bridge::Wsl2Bridge::for_installation(i)));
    app.openfoam
        .set_probe(Arc::new(wsl2_bridge::installation::WslProbe));
    let installation = wsl2_bridge::OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        wsl2_bridge::OpenFoamVersion::V2406,
    );
    app.openfoam.choice.chosen = Some(installation.clone());
    app.openfoam.detection = crate::screens::openfoam_settings::DetectionState::NotStarted;
    settle_detection(&mut app);
    assert_eq!(app.openfoam.usable(), Ok(installation));
    app.active_tab = 1;
    let ctx = egui::Context::default();
    let output = frames_until_visible(
        &ctx,
        &mut app,
        &[crate::run_pipeline::LOAD_TEMPLATE_LABEL.get()],
    );
    click(
        &ctx,
        &mut app,
        &output,
        crate::run_pipeline::LOAD_TEMPLATE_LABEL.get(),
    );
    frames_until_template_ends(&ctx, &mut app);
    assert!(
        case_dir.join("system/blockMeshDict").is_file(),
        "{label}: the template was copied: {:?}",
        app.mesh.error
    );
    assert!(!case_dir.join("constant/polyMesh/faces").exists());
    assert!(app.tab_enabled(3));
    app.run_monitoring.cores.set(cores);
    app.mesh.cores.set(cores);
    app.active_tab = 3;
    // The one press.
    let started = std::time::Instant::now();
    frames_until_visible(&ctx, &mut app, &["Run"]);
    app.press_run();
    let deadline = started + Duration::from_secs(900);
    let mut saw_run = false;
    loop {
        frame(&ctx, &mut app, vec![]);
        saw_run |= app.run_monitoring.is_running();
        if app.pipeline.is_none() && saw_run && !app.run_monitoring.is_running() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{label}: the run never ended"
        );
        assert!(
            app.run_monitoring.error.is_none(),
            "{label}: {:?}",
            app.run_monitoring.error
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!(
        "{label}: pipeline took {:.1} s",
        started.elapsed().as_secs_f64()
    );
    // Stage 1 and 2: the mesh was made and every check passed.
    assert!(
        case_dir.join("constant/polyMesh/faces").is_file(),
        "{label}: meshed"
    );
    assert!(!app.mesh.checks().is_empty());
    assert!(
        app.mesh.checks().iter().all(|c| c.passed),
        "{label}: {:?}",
        app.mesh.checks()
    );
    // Stage 3: decomposed on more than one core.
    if cores > 1 {
        assert!(
            case_dir.join("processor0").is_dir(),
            "{label}: decomposed into processor folders"
        );
    }
    // Stage 4: solved — the run ended Converged or Finished and the solver log ends "End".
    let record = app.run_monitoring.history.records.last().unwrap().clone();
    eprintln!("{label}: run status {:?}", record.status);
    let log = std::fs::read_to_string(record.log_path.as_ref().expect("a solver log")).unwrap();
    assert!(
        log.trim_end().ends_with("End"),
        "{label}: solver log:\n{log}"
    );
    // Stage 5: reconstructed — the final time is a case-root folder with p and U.
    let latest = post_processing::field_reader::find_latest_time_dir(&case_dir).expect("a time");
    let name = latest.file_name().unwrap().to_string_lossy().into_owned();
    assert_ne!(name, "0", "{label}: results were written");
    for field in ["p", "U"] {
        assert!(
            latest.join(field).is_file(),
            "{label}: {name}/{field} written"
        );
    }
    assert!(
        app.run_monitoring.error.is_none(),
        "{label}: {:?}",
        app.run_monitoring.error
    );
    if std::env::var_os("ORION_KEEP_CASE").is_some() {
        // Save writes the project's state, so that the app can reopen the finished run.
        assert!(app.save_project());
    }
    (dir, case_dir)
}

/// RUN-01.1 / RUN-01.2 — one press of Run on the pitzDaily template, serial.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 (nightly validation)"]
fn test_run_01_real_one_press_runs_every_stage_on_one_core() {
    real_one_button_run(1, "run01-real-1core");
}

/// RUN-01.1 / RUN-01.2 — the same on four cores: decompose and reconstruct run too.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 (nightly validation)"]
fn test_run_01_real_one_press_runs_every_stage_on_four_cores() {
    real_one_button_run(4, "run01-real-4cores");
}

/// (p, U flattened) of the latest time of a case, and that time's name.
fn latest_p_u(case: &Path) -> (String, Vec<f64>, Vec<f64>) {
    let time = post_processing::field_reader::find_latest_time_dir(case).expect("a time dir");
    let cells = std::fs::read_to_string(case.join("constant/polyMesh/owner"))
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.split("nCells:").nth(1))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|n| n.trim_matches('"').parse::<usize>().ok())
        })
        .expect("cell count in the owner header");
    let fields = post_processing::field_reader::read_result_fields(&time).expect("fields");
    let p = fields.scalar_values("p", cells).expect("p");
    let u = fields
        .vector_values("U", cells)
        .expect("U")
        .into_iter()
        .flatten()
        .collect();
    (
        time.file_name().unwrap().to_string_lossy().into_owned(),
        p,
        u,
    )
}

/// INT-02.1 — Given the pitzDaily template run by one press of Run in the app, and the same
/// template run by `run-script` with no GUI, Then the final time, every p value and every U
/// value are identical (difference 0), `orion compare` of the two reports 0 and the script's
/// case exports with `export-case`.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 (nightly validation)"]
fn test_int_02_real_script_run_equals_the_gui_run() {
    let (gui_dir, gui_case) = real_one_button_case(1, "int02-gui");
    // The script side: the same template, copied by the same backend, run by run-script.
    let dir = unique_dir("int02-script");
    let base = dir.join("base");
    let installation = wsl2_bridge::OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        wsl2_bridge::OpenFoamVersion::V2406,
    );
    let mut backend = wsl2_bridge::Wsl2Bridge::for_installation(&installation);
    crate::run_pipeline::clone_template(
        &mut backend,
        &installation,
        &base,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .expect("the template is copied");
    std::fs::create_dir_all(dir.join("project")).unwrap();
    let sweep = dir.join("sweep.toml");
    std::fs::write(
        &sweep,
        format!(
            "project = \"{}\"\nbase_case = \"{}\"\nconcurrency = 1\n\n[[combinations]]\n",
            dir.join("project/P.orion.json").display(),
            base.display()
        ),
    )
    .unwrap();
    let state = dir.join("app-state.json");
    std::fs::write(&state, "{}").unwrap();
    let options = crate::cli::HeadlessOptions {
        openfoam: Some("Ubuntu:v2406".to_string()),
        app_state: Some(state),
        ..Default::default()
    };
    let code = crate::cli::run_script(sweep.to_str().unwrap(), &options);
    assert_eq!(code, 0, "the script run completes");
    let script_case = dir.join("sweep-variants/case-0001");
    let (gui_time, gui_p, gui_u) = latest_p_u(&gui_case);
    let (script_time, script_p, script_u) = latest_p_u(&script_case);
    assert_eq!(gui_time, script_time, "the same final time");
    assert_eq!(gui_p.len(), script_p.len());
    let worst = |a: &[f64], b: &[f64]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max)
    };
    eprintln!(
        "INT-02: final time {gui_time}, max |dp| {:e}, max |dU| {:e}",
        worst(&gui_p, &script_p),
        worst(&gui_u, &script_u)
    );
    assert_eq!(
        worst(&gui_p, &script_p),
        0.0,
        "p differs between GUI and script"
    );
    assert_eq!(
        worst(&gui_u, &script_u),
        0.0,
        "U differs between GUI and script"
    );
    assert_eq!(crate::cli::compare(&gui_case, &script_case, None), 0);
    let exported = dir.join("exported");
    assert_eq!(crate::cli::export_case(&script_case, &exported), 0);
    assert!(exported.join("system/controlDict").is_file());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&gui_dir);
}

/// NUM-16 — Given the pitzDaily template solved by one press of Run, with the wall shear stress
/// written, When the Force Comparison section's work is started in Post-Processing along x, Then
/// the surface-integrated and the momentum-balance totals agree within 3 percent, the viscous
/// force is the real one, and the same numbers come out of the library the CLI uses.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 (nightly validation)"]
fn test_num_16_real_gui_force_comparison_on_pitz_daily() {
    use crate::screens::post_processing::RunSignal;
    let (dir, case) = real_one_button_case(1, "num16-gui");
    let shear = std::process::Command::new("simpleFoam")
        .args(["-postProcess", "-func", "wallShearStress", "-latestTime"])
        .arg("-case")
        .arg(&case)
        .current_dir(&case)
        .output()
        .expect("simpleFoam starts (source the OpenFOAM v2406 bashrc first)");
    assert!(shear.status.success(), "wallShearStress failed");
    let mut app = test_app();
    app.post_processing.open(
        &case,
        "pitzDaily",
        RunSignal::NoRecord,
        std::time::Instant::now(),
    );
    for _ in 0..600 {
        app.post_processing.poll();
        if app.post_processing.state == crate::screens::post_processing::ScreenState::Populated {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(
        app.post_processing.state,
        crate::screens::post_processing::ScreenState::Populated
    );
    // pitzDaily is incompressible: p is kinematic, so the density is asked for (1 for p/rho).
    app.post_processing.force_cmp.start(&case, false);
    while app.post_processing.force_cmp.poll() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let c = app
        .post_processing
        .force_cmp
        .result
        .clone()
        .expect("a result")
        .expect("a comparison");
    eprintln!(
        "{}",
        c.report(post_processing::domain_balance::ForceMethod::MomentumBalance)
    );
    assert!(c.viscous_included);
    assert!(
        c.difference_percent < 3.0,
        "the two totals differ by {} percent",
        c.difference_percent
    );
    let direct = post_processing::domain_balance::domain_balance(&case, 1.0, false)
        .unwrap()
        .momentum
        .force_comparison([1.0, 0.0, 0.0])
        .unwrap();
    assert_eq!(c, direct);
    if std::env::var_os("ORION_KEEP_CASE").is_some() {
        eprintln!("project kept in {}", dir.display());
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
}
