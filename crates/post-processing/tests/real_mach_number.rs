//! PST-06, opt-in: on a real compressible OpenFOAM case, the Mach number Post-Processing
//! computes (`|U| / sqrt(gamma R T)` from the case's thermophysicalProperties) equals the `Ma`
//! field OpenFOAM's own MachNo function object wrote, cell by cell, within 0.1 percent.
//!
//! Make the case first (OpenFOAM v2406 or 11), e.g. the rhoCentralFoam shockTube tutorial run to
//! any time, then `rhoCentralFoam -postProcess -func MachNo -latestTime`. Run with
//! `ORION_REAL_MACH_CASE=<case folder> cargo test -p post-processing --test real_mach_number --
//! --ignored`.

use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a solved compressible OpenFOAM case (ORION_REAL_MACH_CASE)"]
fn real_pst_06_mach_number_matches_openfoams_machno() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_MACH_CASE").expect("set ORION_REAL_MACH_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let n = loaded.poly_mesh.cell_centers.len();
    let ma = loaded
        .fields
        .scalar_values("Ma", n)
        .expect("the case's latest time has OpenFOAM's Ma field (run -func MachNo)");
    let ours = post_processing::derived_fields::compute_cell_field(
        &loaded.poly_mesh,
        &loaded.fields,
        loaded.gas.clone(),
        post_processing::derived_fields::CellField::Mach,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .expect("Mach number is computed");
    assert_eq!(ours.len(), n);
    let mut worst: f64 = 0.0;
    for (cell, (a, b)) in ours.iter().zip(&ma).enumerate() {
        let err = (a - b).abs() / b.abs().max(1e-6);
        assert!(err < 1e-3, "cell {cell}: ORION {a} vs OpenFOAM {b}");
        worst = worst.max(err);
    }
    eprintln!("{n} cells, worst relative difference {worst:e}");
}
