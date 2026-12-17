//! MON-04, opt-in: parses a real solver log (`ORION_REAL_LOG=<log file>`) and checks, for every
//! iteration, that each field's initial and final residual equal the numbers printed in the log
//! (found by plain text search, not by the parser).
//! Run with `ORION_REAL_LOG=<log> cargo test -p run-control --test real_residual_log -- --ignored --nocapture`.

use run_control::residual::ResidualAccumulator;

fn time_of(line: &str) -> Option<u32> {
    line.trim().strip_prefix("Time = ")?.trim().parse().ok()
}

#[test]
#[ignore = "needs a real solver log (ORION_REAL_LOG)"]
fn real_log_initial_and_final_residuals_equal_the_log() {
    let path = std::env::var("ORION_REAL_LOG").expect("set ORION_REAL_LOG");
    let text = std::fs::read_to_string(path).expect("the log is readable");
    let all: Vec<String> = text.lines().map(str::to_string).collect();
    let mut acc = ResidualAccumulator::default();
    let mut samples = acc.feed(&all);
    samples.extend(acc.finish());
    let mut checked = 0;
    for sample in &samples {
        let start = all
            .iter()
            .position(|l| time_of(l) == Some(sample.iteration))
            .unwrap();
        let block: Vec<&String> = all[start + 1..]
            .iter()
            .take_while(|l| time_of(l).is_none())
            .collect();
        for (field, initial) in &sample.fields {
            let marker = format!("Solving for {field}, Initial residual = ");
            let line = block.iter().find(|l| l.contains(&marker)).unwrap();
            let after = line.split(&marker).nth(1).unwrap();
            let (init_text, rest) = after.split_once(", Final residual = ").unwrap();
            let final_text = rest.split(',').next().unwrap();
            assert_eq!(*initial, init_text.parse::<f64>().unwrap());
            assert_eq!(
                sample.final_fields[field],
                final_text.parse::<f64>().unwrap(),
                "{field} at iteration {}",
                sample.iteration
            );
            checked += 1;
        }
    }
    println!(
        "{} iterations, {checked} initial/final pairs match",
        samples.len()
    );
    assert!(samples.len() >= 100, "needs at least 100 iterations");
}

/// MON-07, opt-in: the continuity errors and the bounded fields' minimum and maximum read from a
/// real log are, point for point, the numbers the log prints (found by plain text search).
#[test]
#[ignore = "needs a real solver log (ORION_REAL_LOG)"]
fn real_log_continuity_and_bounds_equal_the_log() {
    let path = std::env::var("ORION_REAL_LOG").expect("set ORION_REAL_LOG");
    let text = std::fs::read_to_string(path).expect("the log is readable");
    let all: Vec<String> = text.lines().map(str::to_string).collect();
    let mut tracker = run_control::log_quantities::QuantityTracker::default();
    tracker.feed_lines(&all);
    // Plain search: the n-th continuity line's `global =` value is the n-th point.
    let globals: Vec<f64> = text
        .lines()
        .filter(|l| l.starts_with("time step continuity errors"))
        .map(|l| {
            l.split("global = ")
                .nth(1)
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        })
        .collect();
    let series = &tracker.series()[run_control::log_quantities::CONTINUITY_GLOBAL];
    assert_eq!(series.len(), globals.len());
    assert!(series.len() >= 100);
    for (point, want) in series.iter().zip(&globals) {
        assert_eq!(point[1], *want);
    }
    // Every bounding line's min and max for each field.
    let mut checked = 0;
    for (name, points) in tracker
        .series()
        .iter()
        .filter(|(n, _)| n.starts_with("min "))
    {
        let field = &name[4..];
        let marker = format!("bounding {field}, min: ");
        let lines: Vec<&str> = text.lines().filter(|l| l.starts_with(&marker)).collect();
        assert_eq!(points.len(), lines.len(), "{field}");
        let maxes = &tracker.series()[&format!("max {field}")];
        for ((min, max), line) in points.iter().zip(maxes).zip(&lines) {
            let rest = line.strip_prefix(&marker).unwrap();
            let want_min: f64 = rest.split_whitespace().next().unwrap().parse().unwrap();
            let want_max: f64 = rest
                .split("max: ")
                .nth(1)
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!((min[1], max[1]), (want_min, want_max));
            checked += 1;
        }
    }
    println!(
        "{} continuity points, {checked} bounded min/max pairs match",
        series.len()
    );
}
