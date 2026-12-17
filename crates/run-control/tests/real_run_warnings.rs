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

/// A real run that diverged (`ORION_REAL_DIVERGING_LOG`, e.g. the icoFoam cavity at deltaT 1 with
/// the lid at 0.02 m/s, whose Courant number reaches 1e38 before the floating point exception):
/// both the Courant warning and the residual-growth warning are raised at a step before the
/// first one whose Courant maximum the log shows above 100. (The time step must make `Time =` an
/// integer: a fractional time is not an iteration, so a transient log with deltaT 0.2 gives the
/// residual tracker only the whole-number steps and the growth rule too few samples.)
#[test]
#[ignore = "needs a real diverging solver log (ORION_REAL_DIVERGING_LOG)"]
fn real_diverging_log_raises_both_warnings_before_the_blowup() {
    let text = std::fs::read_to_string(
        std::env::var("ORION_REAL_DIVERGING_LOG").expect("set ORION_REAL_DIVERGING_LOG"),
    )
    .expect("the log is readable");
    // Independent: the time at which the log's Courant maximum first exceeds 100.
    let mut time = f64::NAN;
    let mut blowup_time = None;
    for line in text.lines() {
        if let Some(t) = line.strip_prefix("Time = ") {
            time = t.trim().parse().unwrap_or(f64::NAN);
        } else if let Some(rest) = line.trim().strip_prefix("Courant Number mean: ") {
            let max = rest
                .split("max: ")
                .nth(1)
                .and_then(|m| m.trim().parse::<f64>().ok());
            if max.is_some_and(|m| m > 100.0) && blowup_time.is_none() {
                blowup_time = Some(time);
            }
        }
    }
    let blowup_time = blowup_time.expect("the log never shows a Courant number above 100");
    let tracker = tracker_over(&text, 1.0);
    for w in tracker.warnings() {
        println!("{}: {} (time {})", w.kind.label(), w.message, w.time);
    }
    let courant_time = tracker
        .warnings()
        .iter()
        .find(|w| w.kind == WarningKind::HighCourant)
        .and_then(|w| w.time.parse::<f64>().ok())
        .expect("no Courant warning on a run that diverged");
    assert!(
        courant_time < blowup_time,
        "warned at {courant_time}, not before the blow-up at {blowup_time}"
    );
    let growth_iteration = tracker
        .warnings()
        .iter()
        .filter(|w| w.kind == WarningKind::ResidualGrowth)
        .filter_map(|w| {
            w.message
                .split("at iteration ")
                .nth(1)?
                .split('.')
                .next()?
                .parse::<f64>()
                .ok()
        })
        .fold(f64::INFINITY, f64::min);
    assert!(
        growth_iteration < blowup_time,
        "no residual-growth warning before the blow-up at {blowup_time} (first at {growth_iteration})"
    );
}

/// MON-02, opt-in: a real transient log whose times are fractions (`ORION_REAL_TRANSIENT_LOG`,
/// e.g. icoFoam cavity at its default deltaT 0.005) gives one residual sample per `Time = `
/// block, numbered 1, 2, 3 …, with the Initial residual the log prints for the first solve.
#[test]
#[ignore = "needs a real transient solver log (ORION_REAL_TRANSIENT_LOG)"]
fn real_transient_log_gives_one_residual_sample_per_time_step() {
    let text = std::fs::read_to_string(
        std::env::var("ORION_REAL_TRANSIENT_LOG").expect("set ORION_REAL_TRANSIENT_LOG"),
    )
    .expect("the log is readable");
    let steps = text.lines().filter(|l| l.starts_with("Time = ")).count();
    assert!(steps > 10, "the log has {steps} time steps");
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut acc = ResidualAccumulator::default();
    let mut samples = acc.feed(&lines);
    samples.extend(acc.finish());
    assert_eq!(samples.len(), steps);
    for (i, sample) in samples.iter().enumerate() {
        assert_eq!(sample.iteration as usize, i + 1);
    }
    // Independent: the first `Solving for p` line after the last `Time =` is that step's value.
    let last_block = text.rsplit("\nTime = ").next().unwrap();
    let first_p: f64 = last_block
        .lines()
        .find(|l| l.contains("Solving for p,"))
        .and_then(|l| l.split("Initial residual = ").nth(1))
        .and_then(|r| r.split(',').next())
        .and_then(|v| v.trim().parse().ok())
        .expect("the last step solves p");
    assert_eq!(samples.last().unwrap().fields["p"], first_p);
}
