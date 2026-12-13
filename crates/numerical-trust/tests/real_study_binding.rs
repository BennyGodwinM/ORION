//! Issue #40 against the real solvers (WSL2 "Ubuntu", OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1). Each version's own steady pitzDaily tutorial is cloned and
//! meshed with `blockMesh`, then solved on 2 cores through the real `RunSession` (the code S-04
//! drives: `decomposePar`, the solver with `-parallel`, `reconstructPar`), recorded the way S-04
//! records a run. Then:
//! 1. `covered_run` binds a convergence study to that run — the parallel solve's own
//!    reconstruct (OpenFOAM 11 adds `constant/polyMesh/cellProc`) is not taken for a re-mesh;
//! 2. after `blockMesh` runs again, the same run is refused as re-meshed.
//!
//! Run with
//! `cargo test -p numerical-trust --test real_study_binding -- --ignored --test-threads=1 --nocapture`.

use numerical_trust::study::{covered_run, CoverRefusal};
use run_control::history::{RunHistory, RunRecord, RunSource, RunStatusRecord};
use run_control::session::{RunEvent, RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

fn case_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-40-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs `program args` through the bridge to completion; returns its exit code and output.
fn run(installation: &OpenFoamInstallation, program: &str, args: &[String]) -> (i32, String) {
    let mut bridge = Wsl2Bridge::for_installation(installation);
    bridge
        .start(&installation.distribution, program, args)
        .unwrap_or_else(|e| panic!("{program} could not start: {e:?}"));
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut log = String::new();
    loop {
        for line in bridge.poll_output() {
            log.push_str(&line);
            log.push('\n');
        }
        if let Some(code) = bridge.try_wait() {
            for line in bridge.poll_output() {
                log.push_str(&line);
                log.push('\n');
            }
            return (code.unwrap_or(-1), log);
        }
        assert!(Instant::now() < deadline, "{program} timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn block_mesh(installation: &OpenFoamInstallation, case: &Path) {
    let wsl_case = wsl2_bridge::windows_to_wsl_path(case).unwrap();
    let (code, log) = run(installation, "blockMesh", &["-case".to_string(), wsl_case]);
    assert_eq!(code, 0, "blockMesh failed\n{log}");
}

#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn real_issue_40_study_binds_to_a_parallel_run_and_refuses_after_a_re_mesh_on_both_versions() {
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
        let label = installation.version.label();
        let dir = case_dir(label);
        let case = dir.join("case");
        let wsl_case = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        let (code, log) = run(
            &installation,
            "foamCloneCase",
            &[tutorial.to_string(), wsl_case.clone()],
        );
        assert_eq!(code, 0, "{label}: foamCloneCase failed\n{log}");
        block_mesh(&installation, &case);
        let control_path = case.join("system/controlDict");
        let control = std::fs::read_to_string(&control_path).unwrap();
        let control = run_control::sweep::set_top_level_entry(&control, "endTime", "5").unwrap();
        let control =
            run_control::sweep::set_top_level_entry(&control, "writeInterval", "5").unwrap();
        std::fs::write(&control_path, control).unwrap();

        // The run, as S-04 starts and records it (gui.rs `start_solver_run`).
        let started_at = change_history::now_rfc3339();
        let mut session = RunSession::start(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            2,
        )
        .expect("the solver starts");
        let deadline = Instant::now() + Duration::from_secs(600);
        while session.status == RunStatus::Running {
            if let RunEvent::Failed(f) = session.poll() {
                panic!("{label}: the solver failed: {f}\n{}", session.log_text());
            }
            assert!(Instant::now() < deadline, "{label}: solve timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
        let status = match session.status {
            RunStatus::Converged => RunStatusRecord::Converged,
            RunStatus::Finished => RunStatusRecord::Finished,
            other => panic!("{label}: run ended {other:?}\n{}", session.log_text()),
        };
        assert!(
            case.join("processor0").is_dir()
                && case.join("processor1").is_dir()
                && case.join("5").is_dir(),
            "{label}: the run was decomposed on 2 cores and reconstructed at time 5"
        );
        let mesh_files: Vec<String> = std::fs::read_dir(case.join("constant/polyMesh"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        let runs = RunHistory {
            records: vec![RunRecord {
                inputs: None,
                id: "run-1".to_string(),
                started_at,
                status,
                source: RunSource::Interactive,
                log_path: None,
                locked: false,
                case_dir: Some(case.clone()),
                final_iteration: None,
                solver_process: None,
                summary: Default::default(),
            }],
        };

        // 1. Bound to the 2-core run, its reconstruct notwithstanding.
        assert_eq!(
            covered_run(&runs, &case),
            Ok("run-1".to_string()),
            "{label}: polyMesh after the run: {mesh_files:?}"
        );

        // 2. Re-meshed without running again: refused. (The mesh time is recorded to the second.)
        std::thread::sleep(Duration::from_millis(1100));
        block_mesh(&installation, &case);
        assert_eq!(
            covered_run(&runs, &case),
            Err(CoverRefusal::ReMeshed {
                run_id: "run-1".to_string()
            }),
            "{label}"
        );
        eprintln!(
            "{label}: PASS — bound to the 2-core run (polyMesh after it: {mesh_files:?}), \
             refused after blockMesh again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
