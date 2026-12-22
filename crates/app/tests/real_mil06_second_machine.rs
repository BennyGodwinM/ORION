//! MIL-06 against the real solver (OpenFOAM v2406): the real pitzDaily tutorial is solved
//! (`blockMesh`, `simpleFoam`, a `forceCoeffs` function object on `lowerWall`), ORION exports
//! the evidence package, and the package is imported and run again as a second analyst on
//! another machine would: into a new folder at another path, by `evidence_package::import_package`
//! only (nothing is copied from the first run's folder), and with the solver started in a
//! scrubbed environment (`env_clear`, another `HOME` and `TMPDIR`, another working directory).
//! The checks:
//!
//! - every hash in the manifest equals the hash of its file (`verify_package`);
//! - the imported case has the same input hash (0/, constant/, system/) as the original, before
//!   and after `blockMesh` makes the mesh again;
//! - the force coefficients of the second run are within the solver's tolerance of the first
//!   (the pitzDaily `simpleFoam` residual control is 1e-5; the limit used is 1e-6 relative) and
//!   the two runs converge at the same iteration. The numbers are printed (`--nocapture`).
//!
//! A second physical machine is not available in the cloud container: a clean folder, a
//! scrubbed environment and a separate process stand in for it. The same container, solver
//! build and CPU architecture are used, so the check shows the package is self-contained, not
//! that results are identical across hardware. Flagged for Benny's review (MIL-06).
//!
//! Opt-in (`#[ignore]`): `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo
//! test -p app --test real_mil06_second_machine -- --ignored --nocapture`.

mod real_common;
use real_common::*;

use app::evidence_package::{import_package, verify_package};
use app::screens::credibility_record::CredibilityPanel;
use numerical_trust::study::StudyStore;
use project_store::marking::HandlingMarking;
use std::path::Path;
use std::process::Command;

/// Runs `program` in `case` with OpenFOAM loaded in an otherwise empty environment, as a second
/// machine would have it; keeps `log.<program>`.
fn foam_clean(case: &Path, home: &Path, program: &str) {
    let out = Command::new("/usr/bin/env")
        .arg("-i")
        .arg(format!("HOME={}", home.display()))
        .arg(format!("TMPDIR={}", home.display()))
        .arg("PATH=/usr/bin:/bin")
        .arg("bash")
        .arg("-c")
        .arg(r#"b=$1; d=$2; shift 2; load() { source "$b"; }; load >/dev/null 2>&1; cd "$d" || exit 97; exec "$@""#)
        .arg("_")
        .arg(bashrc())
        .arg(case)
        .arg(program)
        .output()
        .unwrap_or_else(|e| panic!("{program} could not start: {e}"));
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    std::fs::write(case.join(format!("log.{program}")), &text).unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{program} failed:\n{}",
        tail(&text)
    );
}

fn converged_at(case: &Path) -> u32 {
    std::fs::read_to_string(case.join("log.simpleFoam"))
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("SIMPLE solution converged in "))
        .and_then(|r| r.split_whitespace().next())
        .expect("simpleFoam converged")
        .parse()
        .unwrap()
}

fn final_row(case: &Path) -> Vec<(String, f64)> {
    let dir = case.join("postProcessing/forceCoeffs1/0");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_file())
        .expect("a force coefficient file");
    last_row(&std::fs::read_to_string(file).unwrap())
}

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn real_mil06_imported_package_runs_again_to_the_same_coefficients() {
    let work = scratch("mil06");
    let case = work.join("first-machine/pitzDaily");
    pitzdaily_copy(&case);
    foam_logged(&case, "blockMesh");
    foam_logged(&case, "simpleFoam");
    let iterations = converged_at(&case);
    let first = final_row(&case);

    // The first analyst exports the package.
    let project = work.join("first-machine/project");
    project_with_run(&project, &case, iterations);
    let mut panel = CredibilityPanel::default();
    panel.open(&project, "proj", &StudyStore::default(), &case);
    let pkg = work.join("evidence-package");
    panel.export_evidence_to(
        &pkg,
        &case,
        &HandlingMarking::default(),
        "2026-12-22T10:00:00Z",
    );
    assert!(matches!(panel.vv_note, Some(Ok(_))), "{:?}", panel.vv_note);

    // The second analyst has only the package. Every hash in the manifest equals its file's.
    let verified = verify_package(&pkg).expect("every manifest hash equals its file's hash");
    println!(
        "manifest hashes verified: {} files",
        verified.manifest.files.len()
    );
    let second = work.join("second-machine/imported-case");
    let report = import_package(&pkg, &second).expect("the package imports");
    println!("{}", report.summary("imported-case"));
    // The inputs are the original's.
    let hash = post_processing::provenance::case_inputs_sha256;
    let before = hash(&case).unwrap();
    assert_eq!(before, hash(&second).unwrap(), "imported inputs differ");
    // Results are not part of the inputs: the rerun makes its own.
    assert!(
        !second.join("postProcessing").exists() || {
            std::fs::remove_dir_all(second.join("postProcessing")).unwrap();
            true
        }
    );
    let home = work.join("second-machine/home");
    std::fs::create_dir_all(&home).unwrap();
    foam_clean(&second, &home, "blockMesh");
    assert_eq!(
        before,
        hash(&second).unwrap(),
        "blockMesh made another mesh than the package holds"
    );
    foam_clean(&second, &home, "simpleFoam");
    let again = converged_at(&second);
    let rerun = final_row(&second);

    let mut worst: f64 = 0.0;
    for name in ["Cd", "Cl", "CmPitch"] {
        let (a, b) = (column(&first, name), column(&rerun, name));
        let relative = (a - b).abs() / a.abs().max(1e-30);
        println!("{name}: first {a:e}  rerun {b:e}  relative difference {relative:e}");
        worst = worst.max(relative);
    }
    println!("iterations: first {iterations}, rerun {again}");
    assert_eq!(
        iterations, again,
        "the two runs converge at the same iteration"
    );
    assert!(worst < 1e-6, "worst relative difference {worst:e}");
    let _ = std::fs::remove_dir_all(&work);
}
