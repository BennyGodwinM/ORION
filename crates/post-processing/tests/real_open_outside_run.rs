//! PST-01, opt-in: a run ORION did not start (e.g. the OpenFOAM v2406 motorBike tutorial run
//! with its own Allrun) opens, and its pressure field is there for every cell.
//!
//! Run with `ORION_REAL_OUTSIDE_CASE=<case folder> cargo test -p post-processing --test
//! real_open_outside_run -- --ignored --nocapture`.

use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a solved OpenFOAM case (ORION_REAL_OUTSIDE_CASE)"]
fn real_pst_01_outside_run_opens_with_its_pressure_field() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_OUTSIDE_CASE").expect("set ORION_REAL_OUTSIDE_CASE"),
    );
    let started = std::time::Instant::now();
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .unwrap_or_else(|e| panic!("the case does not open: {e:?}"));
    let n = loaded.poly_mesh.cell_centers.len();
    let p = loaded
        .fields
        .scalar_values("p", n)
        .expect("p for every cell");
    let (min, max) = p
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    eprintln!(
        "time {}, {n} cells, p {min:.6} to {max:.6} {}, walls {:?}, y+ {:?}, forces {}, \
         wall check {}, loaded in {:.1} s",
        loaded.time_name,
        loaded.fields.unit("p"),
        loaded.poly_mesh.wall_faces.keys().count(),
        loaded.derived.y_plus_method,
        match &loaded.forces {
            post_processing::forces_reader::ForceBreakdownState::Ready(_) => "ready".into(),
            other => format!("{other:?}"),
        },
        match &loaded.wall_check {
            Ok(c) => format!("{} patches", c.patches.len()),
            Err(e) => e.clone(),
        },
        started.elapsed().as_secs_f64()
    );
    assert!(p.iter().all(|v| v.is_finite()));
    assert!(max > min, "p is not uniform after a solve");
}
