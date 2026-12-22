//! MIL-01 against the real solver (OpenFOAM v2406): the pitzDaily mesh study. The real tutorial is
//! meshed with `blockMesh` and solved with `simpleFoam` (`forceCoeffs` on `lowerWall`) as run
//! `run-1`; then ORION's own `numerical_trust::study` code makes the study: `study_geometry`
//! finds the case 2D, `prepare_study` makes `mesh-0` (the case as it is) and the refined
//! `mesh-1` and `mesh-2` (refinement ratio √2, so about 2 times the cells each), each case is
//! meshed again by `blockMesh` where it has no mesh and solved by `simpleFoam`, `read_cell_count`
//! and the force coefficient file give each case's cells and final Cd, Cl and Cm, and
//! `compute_results` makes the Celik GCI. The study is stored as covering `run-1` and ORION's own
//! `CredibilityPanel` exports the V&V report (`vv_inputs::gather` and `vv_report::render`).
//! The report has a section for each of the 8 DoDI 5000.61 items, each either filled or
//! `Not provided.`; the test also asserts the mesh-study data is in it (GCI, three meshes).
//! The report is printed (`--nocapture`).
//!
//! Opt-in (`#[ignore]`): set `ORION_OPENFOAM_BASHRC` to OpenFOAM v2406's `etc/bashrc`, then
//! `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo test -p app --test
//! real_mil01_mesh_study -- --ignored --nocapture`. The solver and mesher run as plain Linux
//! processes; the bridge (`run_study`) is not used because it is WSL2-only. Set `ORION_KEEP` to
//! keep the scratch folder.

mod real_common;
use real_common::*;

use app::screens::credibility_record::CredibilityPanel;
use numerical_trust::study::{
    compute_results, mesh_version, planned_case_dirs, prepare_study, read_cell_count,
    study_geometry, CaseStatus, ConvergenceStudy, ForceValues, OutputQuantity, RefinementRatio,
    StudyStore,
};
use numerical_trust::vv_report::{ITEMS, NOT_PROVIDED};

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn real_mil01_pitzdaily_mesh_study_report_has_every_item() {
    let work = scratch("mil01");
    let project = work.join("project");
    let base = project.join("pitzDaily");
    pitzdaily_copy(&base);
    foam_logged(&base, "blockMesh");
    foam_logged(&base, "simpleFoam");
    let log = std::fs::read_to_string(base.join("log.simpleFoam")).unwrap();
    let iterations: u32 = log
        .lines()
        .find_map(|l| l.strip_prefix("SIMPLE solution converged in "))
        .and_then(|r| r.split_whitespace().next())
        .expect("run-1 converged")
        .parse()
        .unwrap();
    project_with_run(&project, &base, iterations);

    // The study, made by ORION's own code.
    let geometry = study_geometry(&base).unwrap();
    assert_eq!(geometry.dimension, 2);
    let study_dir = project.join("convergence-study-1");
    let dirs = prepare_study(&base, &study_dir, RefinementRatio::Sqrt2).unwrap();
    assert_eq!(dirs, planned_case_dirs(&study_dir));
    let mut study = ConvergenceStudy::new(
        1,
        &base,
        dirs,
        RefinementRatio::Sqrt2,
        OutputQuantity::ALL.to_vec(),
        5.0,
    )
    .covering(Some("run-1".to_string()));
    study.dimension = geometry.dimension;
    for case in &mut study.cases {
        if !case.dir.join("constant/polyMesh/owner").exists() {
            foam_logged(&case.dir, "blockMesh");
        }
        case.mesh_version = mesh_version(&case.dir).ok();
        foam_logged(&case.dir, "simpleFoam");
        case.cell_count = Some(read_cell_count(&case.dir).unwrap());
        let file = run_control::force_coeffs::find_force_coeffs_file(&case.dir)
            .expect("the case wrote force coefficients");
        let last = run_control::force_coeffs::read_force_coeffs_samples(&file)
            .unwrap()
            .pop()
            .unwrap();
        case.final_values = Some(ForceValues {
            cd: last.cd,
            cl: last.cl,
            cm: last.cm,
        });
        case.status = CaseStatus::Done;
        println!(
            "{}: {} cells, Cd {:e} Cl {:e} Cm {:e}",
            case.name,
            case.cell_count.unwrap(),
            last.cd,
            last.cl,
            last.cm
        );
    }
    study.results = compute_results(&study).unwrap_or_else(|e| panic!("GCI: {e}"));
    for r in &study.results {
        println!(
            "GCI {}: fine {:.3} %, verdict pass {}",
            r.quantity.label(),
            r.gci.gci_fine21 * 100.0,
            r.verdict.pass
        );
    }
    assert!(study.is_complete());
    let mut studies = StudyStore::default();
    studies.upsert(study);

    // ORION exports the V&V report.
    let mut panel = CredibilityPanel::default();
    panel.open(&project, "proj", &studies, &base);
    assert!(panel.set_author("pitzDaily mesh-study reproducer"));
    assert!(panel.set_intended_use("Demonstrate the V&V report of a mesh study on pitzDaily"));
    let out = work.join("vv-report.md");
    panel.export_vv_report_to(&out, &base, "2026-12-19T11:00:00Z");
    assert!(matches!(panel.vv_note, Some(Ok(_))), "{:?}", panel.vv_note);
    let report = std::fs::read_to_string(&out).unwrap();
    println!("----- V&V report -----\n{report}----- end -----");

    // 8 items: each a section, each filled or "Not provided.", none left out.
    let mut filled = 0;
    let mut not_provided = Vec::new();
    for (i, item) in ITEMS.iter().enumerate() {
        let heading = format!("## {}. {item}", i + 1);
        let at = report
            .find(&heading)
            .unwrap_or_else(|| panic!("item {} '{item}' is left out", i + 1));
        let after = &report[at + heading.len()..];
        let body = after.split("\n## ").next().unwrap().trim();
        assert!(!body.is_empty(), "item '{item}' has an empty section");
        if body == NOT_PROVIDED {
            not_provided.push(*item);
        } else {
            filled += 1;
        }
    }
    println!("items filled: {filled} of 8; marked Not provided: {not_provided:?}");
    assert_eq!(filled + not_provided.len(), 8);
    // The mesh study's own data is in the report.
    assert!(report.contains("Mesh convergence (GCI)"), "{report}");
    assert!(report.contains("OpenFOAM"), "{report}");
    assert!(report.contains("pitzDaily mesh-study reproducer"));
    assert!(report.contains("Demonstrate the V&V report"));
    assert!(report.contains("Force coefficients of the run"));

    if std::env::var("ORION_KEEP").is_err() {
        let _ = std::fs::remove_dir_all(&work);
    } else {
        println!("kept: {}", work.display());
    }
}
