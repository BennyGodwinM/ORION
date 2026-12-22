//! RUN-06 against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1 nightly validation): "The load imbalance in the report
//! equals the value from an independent calculation on the decomposed mesh within 1 percent."
//! Run with `cargo test -p run-control --test real_run_06_decomposition_preview -- --ignored
//! --nocapture`.

use case_writer::dict_writer::DecompositionMethod;
use run_control::decomposition_preview::{imbalance_percent, preview, read_processor_dirs};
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

fn meshed_case(installation: &OpenFoamInstallation, tutorial: &str, label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-run06-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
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
    dir.join("case")
}

fn count(case: &Path) -> usize {
    std::fs::read_dir(case).unwrap().flatten().count()
}

/// RUN-06 — Given the real pitzDaily mesh on each version, When the decomposition is
/// previewed for 2, 3, 4 and 8 cores with each method, Then the preview's imbalance equals the
/// imbalance counted from `cellDecomposition` (an independent route) and the value
/// `decomposePar` prints, each within 1 percentage point; the processor folders are read the
/// same; and the case itself is left as it was.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_run_06_real_preview_imbalance_equals_the_independent_count() {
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
        if !cfg!(windows) && !Path::new(&installation.path).exists() {
            eprintln!("skipping {}: not installed", installation.version.label());
            continue;
        }
        let label = installation.version.label();
        let case = meshed_case(&installation, tutorial, label);
        let before = count(&case);
        let cells = {
            let owner = std::fs::read(case.join("constant/polyMesh/owner")).unwrap();
            let head = String::from_utf8_lossy(&owner[..owner.len().min(2000)]).into_owned();
            run_control::decomposition_preview::cells_from_owner_header(&head).unwrap()
        };
        for method in DecompositionMethod::ALL {
            for cores in [2u32, 3, 4, 8] {
                let mut bridge = Wsl2Bridge::for_installation(&installation);
                let cancel = AtomicBool::new(false);
                let p = preview(
                    &mut bridge,
                    &installation.distribution,
                    &case,
                    &std::env::temp_dir(),
                    cores,
                    method,
                    &cancel,
                )
                .unwrap_or_else(|e| panic!("{label} {} {cores}: {e}", method.keyword()));
                assert_eq!(p.stats.processors.len(), cores as usize);
                assert_eq!(p.stats.total_cells(), cells, "every cell is on a processor");
                let ours = p.stats.imbalance_percent();
                let independent = p.independent_imbalance_percent.expect("cellDecomposition");
                let reported = p
                    .reported_imbalance_percent
                    .expect("decomposePar's own line");
                eprintln!(
                    "{label} {:>12} {cores} cores: cells {:?}, imbalance {ours:.4} % (independent \
                     {independent:.4} %, decomposePar {reported:.4} %), {} shared faces",
                    method.keyword(),
                    p.stats.cells(),
                    p.stats.shared_faces()
                );
                for other in [independent, reported] {
                    worst = worst.max((ours - other).abs());
                    assert!((ours - other).abs() < 1.0, "{label} {}", method.keyword());
                }
                assert!((imbalance_percent(&p.stats.cells()) - ours).abs() < 1e-12);
                assert!(p.stats.shared_faces() > 0);
            }
        }
        assert_eq!(count(&case), before, "the preview must not touch the case");
        assert!(read_processor_dirs(&case).is_err(), "no processor folders");
    }
    eprintln!("largest difference between the preview and an independent value: {worst:.6} points");
}
