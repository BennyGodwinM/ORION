//! MON-06, opt-in: reads a real solver run's `surfaceFieldValue` output (`ORION_REAL_CASE=<case
//! dir>` run with the function object `case-writer --test real_surface_average` wrote) and
//! checks the last row against the file's text, read here as plain text.
//! Run with `ORION_REAL_CASE=<case> cargo test -p post-processing --test real_surface_values -- --ignored --nocapture`.

use post_processing::surface_values::{read_surface_values, surface_value_sets};

#[test]
#[ignore = "needs a real run (ORION_REAL_CASE)"]
fn real_surface_average_output_is_read_per_column() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    let sets = surface_value_sets(&case);
    let set = sets
        .iter()
        .find(|s| s.ends_with("surfaceAverage_outlet"))
        .expect("the surfaceAverage_outlet output");
    let history = read_surface_values(set).unwrap();
    assert_eq!(history.region, "patch outlet");
    assert_eq!(history.columns.len(), 2);
    let text = std::fs::read_to_string(set.join("0/surfaceFieldValue.dat")).unwrap();
    let last = text
        .lines()
        .rev()
        .find(|l| !l.starts_with('#') && !l.trim().is_empty())
        .unwrap();
    let numbers: Vec<f64> = last
        .replace(['(', ')'], " ")
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(*history.times.last().unwrap(), numbers[0]);
    assert_eq!(*history.columns[0].signal().last().unwrap(), numbers[1]);
    let u = (numbers[2].powi(2) + numbers[3].powi(2) + numbers[4].powi(2)).sqrt();
    assert!((history.columns[1].signal().last().unwrap() - u).abs() <= 1e-12 * u.max(1.0));
    println!(
        "{} rows; p {:?}",
        history.times.len(),
        history.columns[0].signal().last()
    );
}
