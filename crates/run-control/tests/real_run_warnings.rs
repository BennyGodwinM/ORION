//! MON-22, opt-in: runs a real solver log through the run-warning tracker and checks each
//! warning against the log's own text, found by plain search rather than by the tracker.
//! `ORION_REAL_LOG=<log>` (a steady RANS log, e.g. pitzDaily with high relaxation, whose
//! `bounding` lines show a negative minimum) and `ORION_REAL_COURANT_LOG=<log>` (a transient log
//! with a `Courant Number mean: .. max: ..` line, e.g. icoFoam cavity at deltaT 0.025).
//! Run with `cargo test -p run-control --test real_run_warnings -- --ignored --nocapture`.

use run_control::residual::ResidualAccumulator;
use run_control::run_warnings::{WarningKind, WarningTracker};

fn tracker_over(text: &str, courant_limit: f64) -> WarningTracker {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut tracker = WarningTracker::new(courant_limit);
    tracker.feed_lines(&lines);
    let mut acc = ResidualAccumulator::default();
    let mut samples = acc.feed(&lines);
    samples.extend(acc.finish());
    for sample in &samples {
        tracker.observe_sample(sample);
    }
    tracker
}

#[test]
#[ignore = "needs a real solver log (ORION_REAL_LOG)"]
fn real_log_negative_value_warnings_name_the_fields_the_log_bounded() {
    let text =
        std::fs::read_to_string(std::env::var("ORION_REAL_LOG").expect("set ORION_REAL_LOG"))
            .expect("the log is readable");
    // Independent: fields with a `bounding <field>, min: <negative>` line.
    let mut expected: Vec<String> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("bounding "))
        .filter_map(|rest| {
            let (field, values) = rest.split_once(", min: ")?;
            let min: f64 = values.split_whitespace().next()?.parse().ok()?;
            (min < 0.0).then(|| field.trim().to_string())
        })
        .collect();
    expected.sort();
    expected.dedup();
    let tracker = tracker_over(&text, 1.0);
    let mut got: Vec<String> = tracker
        .warnings()
        .iter()
        .filter(|w| w.kind == WarningKind::NegativeValues)
        .map(|w| w.field.clone())
        .collect();
    got.sort();
    for w in tracker.warnings() {
        println!(
            "{}: {} (field {:?}, time {})",
            w.kind.label(),
            w.message,
            w.field,
            w.time
        );
    }
    assert!(
        !expected.is_empty(),
        "the log has no negative bounding line"
    );
    assert_eq!(got, expected);
}

#[test]
#[ignore = "needs a real transient solver log (ORION_REAL_COURANT_LOG)"]
fn real_log_courant_warning_fires_exactly_when_the_log_exceeds_the_limit() {
    let text = std::fs::read_to_string(
        std::env::var("ORION_REAL_COURANT_LOG").expect("set ORION_REAL_COURANT_LOG"),
    )
    .expect("the log is readable");
    let max_courant = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Courant Number mean: "))
        .filter_map(|rest| rest.split("max: ").nth(1)?.trim().parse::<f64>().ok())
        .fold(0.0_f64, f64::max);
    assert!(
        max_courant > 1.0,
        "the log never exceeds Courant 1 ({max_courant})"
    );
    let raised = |limit: f64| {
        tracker_over(&text, limit)
            .warnings()
            .iter()
            .any(|w| w.kind == WarningKind::HighCourant)
    };
    assert!(
        raised(1.0),
        "no warning at limit 1 with a maximum of {max_courant}"
    );
    assert!(raised(max_courant - 0.01));
    assert!(
        !raised(max_courant + 0.01),
        "a warning above the largest Courant number"
    );
}

/// Prints the residual-growth warnings of a real log and, for a log of a run that went on to
/// converge (`ORION_REAL_HEALTHY_LOG`), requires none.
#[test]
#[ignore = "needs a real, healthy solver log (ORION_REAL_HEALTHY_LOG)"]
fn real_healthy_log_raises_no_residual_growth_warning() {
    let text = std::fs::read_to_string(
        std::env::var("ORION_REAL_HEALTHY_LOG").expect("set ORION_REAL_HEALTHY_LOG"),
    )
    .expect("the log is readable");
    let tracker = tracker_over(&text, 1.0);
    let growth: Vec<_> = tracker
        .warnings()
        .iter()
        .filter(|w| w.kind == WarningKind::ResidualGrowth)
        .collect();
    for w in &growth {
        println!("{} (time {})", w.message, w.time);
    }
    assert!(growth.is_empty(), "{} growth warnings", growth.len());
}
