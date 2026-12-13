//! NUM-04, opt-in: on a real solved OpenFOAM case, the wall-treatment check reads each wall's
//! `nut` model from the case and reports its percentage of wall faces out of range.
//!
//! Make the case first, e.g. the OpenFOAM v2406 simpleFoam pitzDaily tutorial run to
//! convergence. Run with `ORION_REAL_WALL_CASE=<case folder> cargo test -p post-processing
//! --test real_wall_treatment -- --ignored --nocapture`.

use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a solved OpenFOAM case (ORION_REAL_WALL_CASE)"]
fn real_num_04_wall_check_reads_the_cases_wall_models() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_WALL_CASE").expect("set ORION_REAL_WALL_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let check = loaded.wall_check.expect("the check runs");
    assert!(!check.patches.is_empty());
    for p in &check.patches {
        assert!(p.model.is_some(), "{} has a nut model", p.patch);
        assert!(p.range.is_some(), "{} has a known range", p.patch);
        let percent = p.percent();
        let expected = 100.0 * p.out_of_range as f64 / p.faces as f64;
        assert!((percent - expected).abs() < 1e-9);
        eprintln!(
            "{}: {:?}, {} faces, y+ {:.3} to {:.3}, {} out of range ({percent:.1} %)",
            p.patch, p.model, p.faces, p.y_plus_min, p.y_plus_max, p.out_of_range
        );
    }
    let (faces, out) = check.totals();
    eprintln!("total: {out} of {faces} ({:.1} %)", check.percent());
}
