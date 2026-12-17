//! MON-06, opt-in: adds two probes to a real case's controlDict (`ORION_REAL_CASE=<case dir>`
//! of a tutorial case such as pitzDaily, meshed, no probes yet) with `live_probes::add_probe`,
//! for a real solver to run; `post-processing --test real_probes` then reads what it wrote.
//! Run with `ORION_REAL_CASE=<case> cargo test -p run-control --test real_live_probes -- --ignored`.

#[test]
#[ignore = "needs a real case (ORION_REAL_CASE)"]
fn real_case_gets_two_probes() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    run_control::live_probes::add_probe(&case, "0.01 0 0.0005").unwrap();
    let points = run_control::live_probes::add_probe(&case, "0.1, 0.0, 0.0005").unwrap();
    assert_eq!(points.len(), 2);
}
