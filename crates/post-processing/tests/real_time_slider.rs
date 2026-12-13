//! PST-02, opt-in: on a real transient OpenFOAM case, the time slider's list of times equals
//! OpenFOAM's own `foamListTimes`, and loading each listed time shows exactly that time
//! directory: its name, and its own pressure values (no two consecutive times alike).
//!
//! Make the case first (OpenFOAM v2406 or 11), e.g. the nonNewtonianIcoFoam offsetCylinder
//! tutorial with endTime 0.25 (blockMesh, then the solver), then run with
//! `ORION_REAL_TIMES_CASE=<case folder> ORION_REAL_TIMES_LIST="$(foamListTimes -case <case>)"
//! cargo test -p post-processing --test real_time_slider -- --ignored`.

use std::sync::atomic::AtomicBool;

#[test]
#[ignore = "needs a solved transient OpenFOAM case (ORION_REAL_TIMES_CASE, ORION_REAL_TIMES_LIST)"]
fn real_pst_02_each_listed_time_loads_that_time_directory() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_TIMES_CASE").expect("set ORION_REAL_TIMES_CASE"),
    );
    let expected: Vec<String> = std::env::var("ORION_REAL_TIMES_LIST")
        .expect("set ORION_REAL_TIMES_LIST to foamListTimes' output")
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let times = post_processing::case_loader::result_times(&case);
    assert_eq!(times, expected, "the slider lists what foamListTimes lists");
    assert!(
        times.len() >= 2,
        "a transient case with several written times"
    );

    let mut previous: Option<Vec<f64>> = None;
    for time in &times {
        let loaded =
            post_processing::case_loader::load_case_at(&case, Some(time), &AtomicBool::new(false))
                .unwrap_or_else(|e| panic!("time {time} loads: {e:?}"));
        assert_eq!(&loaded.time_name, time);
        let n = loaded.poly_mesh.cell_centers.len();
        let p = loaded
            .fields
            .scalar_values("p", n)
            .expect("p at every time");
        let own = post_processing::field_reader::read_result_fields(&case.join(time))
            .expect("the time directory reads on its own");
        assert_eq!(own.scalar_values("p", n).unwrap(), p, "time {time}");
        if let Some(prev) = &previous {
            assert_ne!(
                prev, &p,
                "time {time} shows different values from the time before"
            );
        }
        previous = Some(p);
    }
    eprintln!("{} times, each loaded as itself", times.len());
}
