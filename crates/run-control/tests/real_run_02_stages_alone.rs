//! RUN-02 against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1 nightly validation): "Each stage runs alone. Each stage
//! leaves the case in a valid state for the next stage." Run with `cargo test -p run-control
//! --test real_run_02_stages_alone -- --ignored --nocapture`.

use meshing::runner::{run_block_mesh_sequence, run_check_only_sequence, MeshRunOutcome};
use run_control::session::{RunEvent, RunSession, RunStatus};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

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

/// Every file under `dir` with its bytes, keyed by its `/`-separated path relative to `dir`.
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                out.insert(relative.replace('\\', "/"), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn names(snapshot: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    snapshot.keys().collect()
}

fn assert_meshed(case: &Path, label: &str) {
    for file in ["points", "faces", "owner", "neighbour", "boundary"] {
        assert!(
            case.join("constant/polyMesh").join(file).is_file(),
            "{label}: constant/polyMesh/{file}"
        );
    }
}

fn assert_ok(outcome: &MeshRunOutcome, label: &str) {
    assert_eq!(outcome.stage_failed, None, "{label}\n{}", outcome.log_text);
    assert!(!outcome.checks.is_empty(), "{label}: a quality report");
}

fn time_names(case: &Path) -> Vec<String> {
    let mut times: Vec<(f64, String)> = std::fs::read_dir(case)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Some((name.parse::<f64>().ok()?, name))
        })
        .collect();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    times.into_iter().map(|(_, n)| n).collect()
}

/// RUN-02 — Given each version's own pitzDaily tutorial copied to a fresh folder, When each
/// stage is run alone in turn — mesh only, check only, solve only (on 2 cores), post only —
/// Then mesh only leaves a complete `constant/polyMesh`, no results and no processor folders;
/// check only reports the quality and leaves every file of the case byte for byte as it was;
/// solve only starts from that case, ends Finished and leaves a reconstructed final time;
/// post only (the reconstruct, run on a case whose reconstructed time was removed) restores
/// that final time with the same bytes and runs no mesher and no solver.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_run_02_real_each_stage_alone_leaves_a_valid_case_on_both_versions() {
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
        let dir: PathBuf =
            std::env::temp_dir().join(format!("orion-real-run02-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let base = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
        run_program(
            &installation,
            "foamCloneCase",
            &[tutorial.to_string(), format!("{base}/case")],
        );
        let case = dir.join("case");
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let control = run_control::sweep::set_top_level_entry(&control, "endTime", "20")
            .and_then(|c| run_control::sweep::set_top_level_entry(&c, "writeInterval", "20"))
            .expect("endTime and writeInterval set");
        std::fs::write(case.join("system/controlDict"), control).unwrap();
        let not_cancelled = AtomicBool::new(false);

        // Mesh only.
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let outcome = run_block_mesh_sequence(&mut bridge, &installation, &case, &not_cancelled);
        assert_ok(&outcome, &format!("{label}: mesh only"));
        assert_meshed(&case, &format!("{label}: after mesh only"));
        assert_eq!(
            time_names(&case),
            ["0"],
            "{label}: mesh only writes no results"
        );
        assert!(
            !case.join("processor0").exists(),
            "{label}: mesh only leaves no processor folder"
        );
        for file in ["controlDict", "fvSchemes", "fvSolution", "blockMeshDict"] {
            assert!(case.join("system").join(file).is_file(), "{label}: {file}");
        }

        // Check only: nothing in the case changes.
        let before = snapshot(&case);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let checked = run_check_only_sequence(
            &mut bridge,
            &installation,
            &case,
            &not_cancelled,
            &AtomicBool::new(false),
            &|_| {},
        );
        assert_ok(&checked, &format!("{label}: check only"));
        let after = snapshot(&case);
        assert_eq!(
            names(&before),
            names(&after),
            "{label}: check only adds or removes no file"
        );
        assert!(before == after, "{label}: check only changes no file");

        // Solve only, on 2 cores: decompose, solve, reconstruct the final time.
        let mut session = RunSession::start(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            2,
        )
        .expect("the solve starts on the meshed case");
        let deadline = Instant::now() + Duration::from_secs(1800);
        while session.status == RunStatus::Running {
            if let RunEvent::Failed(f) = session.poll() {
                panic!("{label}: solve only: {f}\n{}", session.log_text());
            }
            assert!(Instant::now() < deadline, "{label}: solve only timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(session.status, RunStatus::Finished, "{label}");
        assert_eq!(
            time_names(&case),
            ["0", "20"],
            "{label}: final time reconstructed"
        );
        assert_meshed(&case, &format!("{label}: after solve only"));
        let fields =
            post_processing::field_reader::read_result_fields(&case.join("20")).expect("fields");
        assert!(
            fields.scalar_values("p", 1).is_some(),
            "{label}: p readable"
        );

        // Post only: reconstruct again after removing the reconstructed time.
        let reference = std::fs::read(case.join("20/p")).unwrap();
        std::fs::remove_dir_all(case.join("20")).unwrap();
        let _ = std::fs::remove_file(case.join(run_control::session::RECONSTRUCT_MARKER));
        let mut post = RunSession::reconstruct_only(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
        )
        .expect("post only starts on the solved case");
        let deadline = Instant::now() + Duration::from_secs(600);
        while post.status == RunStatus::Running {
            if let RunEvent::Failed(f) = post.poll() {
                panic!("{label}: post only: {f}\n{}", post.log_text());
            }
            assert!(Instant::now() < deadline, "{label}: post only timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(post.status, RunStatus::Finished, "{label}");
        let log = post.log_text();
        assert!(
            !log.contains("blockMesh") && !log.contains("simpleFoam"),
            "{label}: post only runs no mesher and no solver\n{log}"
        );
        assert_eq!(
            time_names(&case),
            ["0", "20"],
            "{label}: post only restores the time"
        );
        assert!(
            std::fs::read(case.join("20/p")).unwrap() == reference,
            "{label}: post only reproduces the same p"
        );
        eprintln!(
            "{label}: mesh only, check only, solve only and post only each left a valid case"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
