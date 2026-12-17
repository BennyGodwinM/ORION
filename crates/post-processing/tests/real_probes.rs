//! MON-06, opt-in: reads a real solver run's probes output (`ORION_REAL_CASE=<case dir>`, run
//! with the probes `run-control --test real_live_probes` added) and checks each probe's last
//! value against the file's last row, read here as plain text.
//! Run with `ORION_REAL_CASE=<case> cargo test -p post-processing --test real_probes -- --ignored --nocapture`.

use post_processing::probes::{probe_sets, read_probe_set};

#[test]
#[ignore = "needs a real run (ORION_REAL_CASE)"]
fn real_probe_output_is_read_per_probe() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    let sets = probe_sets(&case, "p");
    assert_eq!(sets.len(), 1, "one probes output: {sets:?}");
    let history = read_probe_set(&sets[0], "p").unwrap();
    assert_eq!(history.probes.len(), 2);
    let text = std::fs::read_to_string(sets[0].join("0/p")).unwrap();
    let last: Vec<f64> = text
        .lines()
        .rev()
        .find(|l| !l.starts_with('#') && !l.trim().is_empty())
        .unwrap()
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(*history.times.last().unwrap(), last[0]);
    for (i, probe) in history.probes.iter().enumerate() {
        assert_eq!(*probe.values.last().unwrap(), vec![last[i + 1]]);
    }
    println!(
        "{} rows; locations {:?}",
        history.times.len(),
        history
            .probes
            .iter()
            .map(|p| p.location)
            .collect::<Vec<_>>()
    );
}

/// MON-06 (removal), after `run-control --test real_live_probes real_case_loses_its_first_probe`
/// ran against the solver mid-run: the first probe's series ends (NaN) and the second keeps
/// going to the last row.
#[test]
#[ignore = "needs a real run with a probe removed mid-run (ORION_REAL_CASE)"]
fn real_probe_removed_mid_run_ends_its_series() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    // The second probe added by `real_case_gets_two_probes` is the one left.
    let now = [[0.1, 0.0, 0.0005]];
    let sets = probe_sets(&case, "p");
    let history = post_processing::probes::read_probe_set_with(&sets[0], "p", Some(&now)).unwrap();
    assert_eq!(history.probes.len(), 2);
    let first = history.signal(0, None).unwrap();
    let second = history.signal(1, None).unwrap();
    assert!(first.last().unwrap().is_nan(), "the removed probe ends");
    assert!(first.first().unwrap().is_finite());
    assert!(
        second.iter().all(|v| v.is_finite()),
        "the kept probe never gaps"
    );
    println!(
        "{} rows; removed probe has {} values before ending",
        history.times.len(),
        first.iter().filter(|v| v.is_finite()).count()
    );
}
