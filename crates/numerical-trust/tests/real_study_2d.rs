//! Issue #41 against the real solvers (WSL2 "Ubuntu", OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1). Each version's own pitzDaily tutorial (a 2D case: one
//! cell thick, `empty` front and back) is cloned and meshed with `blockMesh`. Then
//! `study_geometry` finds it 2D, with the blocks' one-cell axis, and `prepare_study` makes the
//! study's refined copies. The real `blockMesh` meshes each copy, and the real `checkMesh`
//! confirms it is still 2D ("2 geometric (non-empty/wedge) directions"). With ratio 2 the finest
//! copy has exactly 4 times the cells (in-plane ×2 × ×2, the thickness kept), not 8.
//!
//! Run with
//! `cargo test -p numerical-trust --test real_study_2d -- --ignored --test-threads=1 --nocapture`.

use numerical_trust::study::{
    achieved_ratios, prepare_study, study_geometry, RefinementRatio, StudyGeometry,
    CELL_RATIO_TOLERANCE,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

fn case_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-41-{label}-{}", std::process::id()));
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

/// Meshes `case` with blockMesh and checks it; returns (cell count, checkMesh log).
fn mesh_and_check(installation: &OpenFoamInstallation, case: &Path) -> (usize, String) {
    let label = installation.version.label();
    let wsl_case = wsl2_bridge::windows_to_wsl_path(case).unwrap();
    let (code, log) = run(
        installation,
        "blockMesh",
        &["-case".to_string(), wsl_case.clone()],
    );
    assert_eq!(
        code,
        0,
        "{label}: blockMesh failed on {}\n{log}",
        case.display()
    );
    let (code, check) = run(installation, "checkMesh", &["-case".to_string(), wsl_case]);
    assert_eq!(code, 0, "{label}: checkMesh failed\n{check}");
    let cells = check
        .lines()
        .find_map(|l| l.trim().strip_prefix("cells:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or_else(|| panic!("{label}: no cell count in checkMesh\n{check}"));
    (cells, check)
}

#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn real_issue_41_2d_study_meshes_stay_one_cell_thick_on_both_versions() {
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
        let base = dir.join("case");
        let wsl_base = wsl2_bridge::windows_to_wsl_path(&base).unwrap();
        let (code, log) = run(
            &installation,
            "foamCloneCase",
            &[tutorial.to_string(), wsl_base],
        );
        assert_eq!(code, 0, "{label}: foamCloneCase failed\n{log}");
        let (base_cells, base_check) = mesh_and_check(&installation, &base);
        assert!(
            base_check.contains("2 geometric (non-empty/wedge) directions"),
            "{label}: pitzDaily is 2D\n{base_check}"
        );
        assert_eq!(
            study_geometry(&base).unwrap(),
            StudyGeometry {
                dimension: 2,
                one_cell_axis: Some(2)
            },
            "{label}"
        );

        let dirs = prepare_study(
            &base,
            &dir.join("convergence-study-1"),
            RefinementRatio::Two,
        )
        .expect("the study's copies are prepared");
        let mut counts = vec![base_cells];
        for case in &dirs[1..] {
            let (cells, check) = mesh_and_check(&installation, case);
            assert!(
                check.contains("2 geometric (non-empty/wedge) directions"),
                "{label}: {} is still 2D\n{check}",
                case.display()
            );
            counts.push(cells);
        }
        assert_eq!(
            counts,
            vec![base_cells, 4 * base_cells, 16 * base_cells],
            "{label}: ratio 2 in-plane only"
        );
        eprintln!("{label}: PASS — 2D, one-cell axis x3, cells {counts:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// MSH-37 against the real `blockMesh`: a √2 study of each version's pitzDaily makes three
/// meshes whose real cell counts (from `checkMesh`) grow by √2 per in-plane direction within 5 %.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn real_msh_37_sqrt2_study_cell_counts_match_the_ratio_on_both_versions() {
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
        let dir = case_dir(&format!("msh37-{label}"));
        let base = dir.join("case");
        let wsl_base = wsl2_bridge::windows_to_wsl_path(&base).unwrap();
        let (code, log) = run(
            &installation,
            "foamCloneCase",
            &[tutorial.to_string(), wsl_base],
        );
        assert_eq!(code, 0, "{label}: foamCloneCase failed\n{log}");
        let (base_cells, _) = mesh_and_check(&installation, &base);
        let dirs = prepare_study(
            &base,
            &dir.join("convergence-study-1"),
            RefinementRatio::Sqrt2,
        )
        .expect("the study's copies are prepared");
        let mut counts = vec![base_cells as u64];
        for case in &dirs[1..] {
            counts.push(mesh_and_check(&installation, case).0 as u64);
        }
        for r in achieved_ratios(&counts, 2) {
            assert!(
                (r / std::f64::consts::SQRT_2 - 1.0).abs() <= CELL_RATIO_TOLERANCE,
                "{label}: cells {counts:?} give {r} per direction"
            );
        }
        eprintln!("{label}: PASS — cells {counts:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
