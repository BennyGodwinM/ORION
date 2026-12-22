//! RUN-05 against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1 nightly validation): "A run on 4 cores decomposes into 4
//! processors. The reconstructed results equal the serial run within the solver tolerance."
//! Run with `cargo test -p run-control --test real_run_05_parallel_equals_serial -- --ignored
//! --nocapture`.

use case_writer::dict_writer::{write_decompose_par_dict_with, DecompositionMethod};
use run_control::session::{RunEvent, RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

/// The largest relative L2 difference between a serial and a reconstructed parallel field that
/// counts as "within the solver tolerance". The pitzDaily tutorials solve p with GAMG at
/// relTol 0.1 and U with smoothSolver at relTol 0.1 — a parallel run partitions the multigrid
/// and the smoother, so the two runs follow different (equally valid) iteration paths: at the
/// fixed iteration the fields agree to a few parts in a thousand, not to round-off. The limit
/// is one percent, an order below the solver's own per-iteration tolerance of ten percent.
const SOLVER_TOLERANCE: f64 = 0.01;
const ITERATIONS: &str = "300";

fn case_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-run05-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn run_program(installation: &OpenFoamInstallation, program: &str, args: &[String]) {
    let mut bridge = Wsl2Bridge::for_installation(installation);
    bridge
        .start(&installation.distribution, program, args)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(600);
    loop {
        let _ = bridge.poll_output();
        if let Some(code) = bridge.try_wait() {
            assert_eq!(code.unwrap(), 0, "{program} failed");
            return;
        }
        assert!(Instant::now() < deadline, "{program} timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The tutorial meshed in a fresh folder, solved for exactly `ITERATIONS` iterations (no
/// `residualControl`, so a serial and a parallel run stop at the same iteration).
fn prepared_case(installation: &OpenFoamInstallation, tutorial: &str, name: &str) -> PathBuf {
    let dir = case_dir(name);
    std::fs::create_dir_all(&dir).unwrap();
    let base = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
    run_program(
        installation,
        "foamCloneCase",
        &[tutorial.to_string(), format!("{base}/case")],
    );
    run_program(
        installation,
        "blockMesh",
        &["-case".to_string(), format!("{base}/case")],
    );
    let case = dir.join("case");
    let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    let control = run_control::sweep::set_top_level_entry(&control, "endTime", ITERATIONS)
        .and_then(|c| run_control::sweep::set_top_level_entry(&c, "writeInterval", ITERATIONS))
        .expect("endTime and writeInterval set");
    std::fs::write(case.join("system/controlDict"), control).unwrap();
    let solution = std::fs::read_to_string(case.join("system/fvSolution")).unwrap();
    // `residualControl { ... }` would stop the two runs at different iterations.
    if let Some(start) = solution.find("residualControl") {
        let open = start + solution[start..].find('{').unwrap();
        let mut depth = 0;
        let mut end = open;
        for (i, c) in solution[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        let stripped = format!("{}{}", &solution[..start], &solution[end..]);
        std::fs::write(case.join("system/fvSolution"), stripped).unwrap();
    }
    case
}

fn solve(installation: &OpenFoamInstallation, case: &Path, cores: u32, label: &str) {
    let mut session = RunSession::start(
        installation,
        case,
        Box::new(Wsl2Bridge::for_installation(installation)),
        cores,
    )
    .expect("the run starts");
    let deadline = Instant::now() + Duration::from_secs(1800);
    while session.status == RunStatus::Running {
        if let RunEvent::Failed(f) = session.poll() {
            panic!("{label}: {f}\n{}", session.log_text());
        }
        assert!(Instant::now() < deadline, "{label}: run timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.status, RunStatus::Finished, "{label}");
    assert_eq!(
        session.samples().last().map(|s| s.iteration),
        Some(ITERATIONS.parse().unwrap()),
        "{label}"
    );
}

/// (p, U flattened) at the final time of a case.
fn final_fields(case: &Path) -> (Vec<f64>, Vec<f64>) {
    let time = post_processing::field_reader::find_latest_time_dir(case).expect("a time dir");
    assert_eq!(time.file_name().unwrap().to_string_lossy(), ITERATIONS);
    let owner = std::fs::read_to_string(case.join("constant/polyMesh/owner")).unwrap();
    let cells = owner
        .lines()
        .find_map(|l| l.split("nCells:").nth(1))
        .and_then(|r| r.split_whitespace().next())
        .and_then(|n| n.trim_matches('"').parse::<usize>().ok())
        .expect("cell count in the owner header");
    let fields = post_processing::field_reader::read_result_fields(&time).expect("fields");
    let p = fields.scalar_values("p", cells).expect("p");
    let u = fields
        .vector_values("U", cells)
        .expect("U")
        .into_iter()
        .flatten()
        .collect();
    (p, u)
}

fn relative_l2(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let diff: f64 = a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum();
    let norm: f64 = b.iter().map(|y| y * y).sum();
    (diff / norm).sqrt()
}

/// RUN-05 — Given each version's own steady pitzDaily, meshed, solved for a fixed number of
/// iterations once in serial and once on 4 cores with each of the simple, scotch and
/// hierarchical methods, Then the run decomposes into exactly 4 `processor<N>` folders, and the
/// reconstructed p and U equal the serial run's within the solver tolerance.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_run_05_real_four_core_runs_equal_the_serial_run_on_both_versions() {
    let mut worst: f64 = 0.0;
    for (installation, tutorial) in [
        (
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
            "/usr/lib/openfoam/openfoam2406/tutorials/incompressible/simpleFoam/pitzDaily",
        ),
        (
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            "/opt/openfoam11/tutorials/incompressibleFluid/pitzDailySteady",
        ),
    ] {
        // On Windows the installation lives inside WSL2 and cannot be checked from here.
        if !cfg!(windows) && !Path::new(&installation.path).exists() {
            eprintln!("skipping {}: not installed", installation.version.label());
            continue;
        }
        let label = installation.version.label();
        let serial = prepared_case(&installation, tutorial, &format!("serial-{label}"));
        solve(&installation, &serial, 1, &format!("{label} serial"));
        let (p_serial, u_serial) = final_fields(&serial);

        for method in DecompositionMethod::ALL {
            let name = format!("{}-{label}", method.keyword());
            let case = prepared_case(&installation, tutorial, &name);
            write_decompose_par_dict_with(&case, 4, method).unwrap();
            solve(&installation, &case, 4, &format!("{label} {name}"));
            let processors = std::fs::read_dir(&case)
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("processor"))
                .count();
            assert_eq!(processors, 4, "{name}: four processor folders");
            let (p, u) = final_fields(&case);
            let (dp, du) = (relative_l2(&p, &p_serial), relative_l2(&u, &u_serial));
            eprintln!("{label} {name}: relative L2 vs serial: p {dp:.3e}, U {du:.3e}");
            assert!(dp <= SOLVER_TOLERANCE, "{name}: p differs by {dp:.3e}");
            assert!(du <= SOLVER_TOLERANCE, "{name}: U differs by {du:.3e}");
            worst = worst.max(dp).max(du);
        }
    }
    assert!(worst > 0.0, "at least one installation was compared");
}
