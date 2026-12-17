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

/// MON-06 (removal): removes the first probe from the case's controlDict while a real solver
/// runs it, as the Remove probe button does; `post-processing --test real_probes` then reads
/// the narrowed rows with the case's current list.
#[test]
#[ignore = "needs a real case (ORION_REAL_CASE)"]
fn real_case_loses_its_first_probe() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    let points = run_control::live_probes::remove_probe(&case, 0).unwrap();
    assert_eq!(points.len(), 1);
}
