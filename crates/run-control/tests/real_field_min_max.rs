//! MON-07, opt-in: reads a real solver run's `fieldMinMax` output (`ORION_REAL_CASE=<case dir>`
//! of a run with a `fieldMinMax` function object and the last time written) and checks that the
//! pressure range at the last time is the range of the written `p` field (the internal values
//! sit inside it, and its extremes are reached by the values or the boundary).
//! Run with `ORION_REAL_CASE=<case> cargo test -p run-control --test real_field_min_max -- --ignored --nocapture`.

use run_control::field_min_max::{FieldMinMaxTail, RangeUpdate};

fn internal_values(text: &str) -> Vec<f64> {
    let start = text.find("internalField").expect("internalField");
    let body = &text[start..];
    let open = body.find('(').expect("list");
    let close = body.find("\n)").expect("end of list");
    body[open + 1..close]
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

#[test]
#[ignore = "needs a real run (ORION_REAL_CASE)"]
fn real_pressure_range_brackets_the_written_field() {
    let case =
        std::path::PathBuf::from(std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"));
    let RangeUpdate::Appended(rows) = FieldMinMaxTail::default().poll(&case) else {
        panic!("first poll appends")
    };
    assert!(!rows.is_empty(), "no fieldMinMax rows read");
    let last_time = rows.iter().map(|r| r.time).fold(f64::MIN, f64::max);
    let p = rows
        .iter()
        .find(|r| r.field == "p" && r.time == last_time)
        .expect("p at the last time");
    let text = std::fs::read_to_string(case.join(format!("{last_time}/p"))).expect("written p");
    let values = internal_values(&text);
    let (lo, hi) = values
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    println!(
        "fieldMinMax p [{}, {}]; written internal [{lo}, {hi}]",
        p.min, p.max
    );
    assert!(p.min <= lo + 1e-4 * lo.abs().max(1.0));
    assert!(p.max >= hi - 1e-4 * hi.abs().max(1.0));
    assert!(
        (p.max - hi).abs() < 0.05 * hi.abs().max(1.0),
        "range far from the field"
    );
}
