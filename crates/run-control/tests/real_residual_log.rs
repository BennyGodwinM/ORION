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
