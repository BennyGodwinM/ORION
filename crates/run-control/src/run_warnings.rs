//! MON-22: warnings in the monitoring view when a run has a problem: an initial residual that
//! keeps growing, a high Courant number, and a variable that must stay positive going negative.
//! Each is found from the solver log as it streams in, within a few iterations of the problem
//! starting, and is raised once per field for the run.
//!
//! - Residual growth: a field's initial residual rose at each of the last
//!   `GROWTH_ITERATIONS` iterations, to at least `GROWTH_FACTOR` times where the climb began,
//!   and is above `GROWTH_FLOOR` (below that, residuals are noise on a converged solution).
//! - High Courant number: `Courant Number mean: .. max: X` with X above the limit (the
//!   default is 1, the usual bound for PISO and PIMPLE with a fixed time step).
//! - Negative values: OpenFOAM prints `bounding k, min: -1e-05 max: 3 average: 0.1` when it
//!   clips a field that must be positive (`k`, `epsilon`, `omega`, `nut`, `T`, ...); a negative
//!   `min` there raises the warning.

use crate::residual::ResidualSample;
use std::collections::BTreeMap;

/// Consecutive rising iterations that count as growth.
pub const GROWTH_ITERATIONS: usize = 5;
/// The rise over those iterations that counts as growth.
pub const GROWTH_FACTOR: f64 = 2.0;
/// Residuals below this are not flagged (converged noise).
pub const GROWTH_FLOOR: f64 = 1e-4;
/// In a transient run a time step's initial residual measures the change over that step, so
/// it climbs and falls as the flow develops: a healthy rhoPimpleFoam step case (OpenFOAM v2406)
/// climbed to 0.66 in its start-up. Growth there is flagged only once the residual is back at
/// the level of a first time step (the step's start field is nothing like its solution).
pub const TRANSIENT_GROWTH_FLOOR: f64 = 1.0;
/// Full-app test item 2: a climb counts as growth only once it ends above every value of the
/// `NOISE_WINDOW` iterations before it began. A residual that has stalled in a noise band (the
/// p_rgh of a 40-cell conjugate-heat case swings between 0.2 and 1 for all of its 2000
/// iterations while its result is right) climbs five times in a row now and then without ever
/// leaving the band; a diverging one leaves it.
pub const NOISE_WINDOW: usize = 50;
/// The Courant number above which the warning is raised.
pub const DEFAULT_COURANT_LIMIT: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningKind {
    ResidualGrowth,
    HighCourant,
    NegativeValues,
}

impl WarningKind {
    pub fn label(self) -> &'static str {
        match self {
            WarningKind::ResidualGrowth => ui_text::tr!("run_control.run_warnings.residual_growth"),
            WarningKind::HighCourant => {
                ui_text::tr!("run_control.run_warnings.high_courant_number")
            }
            WarningKind::NegativeValues => ui_text::tr!("run_control.run_warnings.negative_values"),
        }
    }
}

/// One warning: what, where in the run, and what to do.
#[derive(Clone, Debug, PartialEq)]
pub struct RunWarning {
    pub kind: WarningKind,
    /// The field it concerns (empty for the Courant number).
    pub field: String,
    /// The solver's `Time = ` when it was raised.
    pub time: String,
    /// The warning's text: the problem and the next step.
    pub message: String,
}

/// Follows a run's log and residuals and collects the warnings.
#[derive(Clone, Debug)]
pub struct WarningTracker {
    courant_limit: f64,
    time: String,
    warnings: Vec<RunWarning>,
    /// Per field: the value at the start of the current climb, the last value, and how many
    /// iterations in a row it has risen.
    climbs: BTreeMap<String, (f64, f64, usize)>,
    /// Per field: its last `NOISE_WINDOW` values, oldest first (the noise-band check).
    recent: BTreeMap<String, std::collections::VecDeque<f64>>,
    /// The run is transient (`TRANSIENT_GROWTH_FLOOR` applies).
    transient: bool,
}

impl Default for WarningTracker {
    fn default() -> Self {
        Self::new(DEFAULT_COURANT_LIMIT)
    }
}

impl WarningTracker {
    pub fn new(courant_limit: f64) -> Self {
        Self {
            courant_limit,
            time: String::new(),
            warnings: Vec::new(),
            climbs: BTreeMap::new(),
            recent: BTreeMap::new(),
            transient: false,
        }
    }

    /// Sets whether the run is transient, so normal start-up growth is not flagged.
    pub fn set_transient(&mut self, transient: bool) {
        self.transient = transient;
    }

    /// The warnings raised so far, oldest first.
    pub fn warnings(&self) -> &[RunWarning] {
        &self.warnings
    }

    fn raise(&mut self, kind: WarningKind, field: &str, message: String) {
        if self
            .warnings
            .iter()
            .any(|w| w.kind == kind && w.field == field)
        {
            return;
        }
        self.warnings.push(RunWarning {
            kind,
            field: field.to_string(),
            time: self.time.clone(),
            message,
        });
    }

    /// Reads newly arrived log lines.
    pub fn feed_lines(&mut self, lines: &[String]) {
        for line in lines {
            let line = line.trim();
            if let Some(time) = line.strip_prefix("Time = ") {
                self.time = time.trim().to_string();
            } else if let Some((_mean, max)) = case_writer::compressible::courant_from_line(line) {
                if max > self.courant_limit {
                    let message = ui_text::tr!(
                        "run_control.run_warnings.the_courant_number_reached_at_time",
                        max = max,
                        time = self.time,
                        courant_limit = self.courant_limit
                    );
                    self.raise(WarningKind::HighCourant, "", message);
                }
            } else if let Some(rest) = line.strip_prefix("bounding ") {
                if let Some((field, values)) = rest.split_once(", min: ") {
                    let min = values
                        .split_whitespace()
                        .next()
                        .and_then(|v| v.parse::<f64>().ok());
                    if let Some(min) = min.filter(|m| *m < 0.0) {
                        let field = field.trim();
                        let message = ui_text::tr!(
                            "run_control.run_warnings.went_negative_minimum_at_time_and",
                            field = field,
                            min = readable_number(min),
                            time = self.time
                        );
                        self.raise(WarningKind::NegativeValues, field, message);
                    }
                }
            }
        }
    }

    /// Looks at one finished iteration's initial residuals for growth.
    pub fn observe_sample(&mut self, sample: &ResidualSample) {
        for (field, &value) in &sample.fields {
            if !value.is_finite() {
                continue;
            }
            let entry = self
                .climbs
                .entry(field.clone())
                .or_insert((value, value, 0));
            if value > entry.1 {
                entry.2 += 1;
                entry.1 = value;
            } else {
                *entry = (value, value, 0);
            }
            let (start, last, rises) = *entry;
            let recent = self.recent.entry(field.clone()).or_default();
            recent.push_back(value);
            if recent.len() > NOISE_WINDOW + rises + 1 {
                recent.pop_front();
            }
            // The values before this climb began (the climb is the last `rises + 1`).
            let before = recent.len().saturating_sub(rises + 1);
            let band_top = recent
                .iter()
                .take(before)
                .cloned()
                .fold(f64::NEG_INFINITY, f64::max);
            let floor = if self.transient {
                TRANSIENT_GROWTH_FLOOR
            } else {
                GROWTH_FLOOR
            };
            if rises >= GROWTH_ITERATIONS
                && last >= GROWTH_FACTOR * start
                && last >= floor
                && last > band_top
            {
                let message = ui_text::tr!(
                    "run_control.run_warnings.the_initial_residual_has_risen_for",
                    field = field,
                    rises = rises,
                    start = format!("{:.3e}", start),
                    last = format!("{:.3e}", last),
                    iteration = sample.iteration
                );
                self.raise(WarningKind::ResidualGrowth, field, message);
            }
        }
    }
}

/// A value as a person reads it: plain when it is of ordinary size, else in e-notation (a
/// diverging k went negative "minimum -36267300000000000000000000").
fn readable_number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude != 0.0 && !(1e-3..1e6).contains(&magnitude) {
        format!("{value:.3e}")
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn sample(iteration: u32, p: f64) -> ResidualSample {
        ResidualSample {
            iteration,
            fields: [("p".to_string(), p)].into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_transient_start_up_climb_is_not_flagged_but_a_climb_to_one_is() {
        let mut tracker = WarningTracker::default();
        tracker.set_transient(true);
        for (i, p) in [0.02, 0.04, 0.08, 0.16, 0.32, 0.64].into_iter().enumerate() {
            tracker.observe_sample(&sample(i as u32 + 1, p));
        }
        assert!(tracker.warnings().is_empty());
        tracker.observe_sample(&sample(7, 1.2));
        assert_eq!(tracker.warnings().len(), 1);
    }

    #[test]
    fn growing_residual_warns_within_ten_iterations_of_the_growth_starting() {
        let mut t = WarningTracker::default();
        // 20 quiet iterations, then growth from iteration 21 by 1.5x each.
        for i in 1..=20 {
            t.observe_sample(&sample(i, 1e-2 * 0.9_f64.powi(i as i32)));
        }
        assert!(t.warnings().is_empty());
        let mut raised_at = None;
        let mut v = 1e-3;
        for i in 21..=40 {
            v *= 1.5;
            t.observe_sample(&sample(i, v));
            if raised_at.is_none() && !t.warnings().is_empty() {
                raised_at = Some(i);
            }
        }
        let at = raised_at.expect("a warning");
        assert!(at - 20 < 10, "raised at iteration {at}");
        let w = &t.warnings()[0];
        assert_eq!(w.kind, WarningKind::ResidualGrowth);
        assert_eq!(w.field, "p");
        assert!(
            w.message.contains("lower the relaxation factors"),
            "{}",
            w.message
        );
        // Raised once only.
        assert_eq!(t.warnings().len(), 1);
    }

    #[test]
    fn noise_and_converged_residuals_do_not_warn() {
        let mut t = WarningTracker::default();
        // A noisy but flat residual.
        for (i, v) in [1e-3, 2e-3, 1e-3, 2e-3, 1e-3, 2e-3, 1e-3, 2e-3]
            .iter()
            .enumerate()
        {
            t.observe_sample(&sample(i as u32, *v));
        }
        assert!(t.warnings().is_empty(), "{:?}", t.warnings());
        // A rise of many iterations, but all below the converged-noise floor.
        let mut t = WarningTracker::default();
        for i in 0..10 {
            t.observe_sample(&sample(100 + i, 1e-9 * 1.5_f64.powi(i as i32)));
        }
        assert!(t.warnings().is_empty(), "{:?}", t.warnings());
        // A slow rise that never doubles.
        let mut t = WarningTracker::default();
        for i in 0..8 {
            t.observe_sample(&sample(200 + i, 0.01 * (1.0 + 0.01 * f64::from(i))));
        }
        assert!(t.warnings().is_empty(), "{:?}", t.warnings());
    }

    /// Full-app test item 2: a residual stalled in a noise band (as the p_rgh of the 40-cell
    /// heated-plate case on OpenFOAM v2406) is not flagged when it climbs inside the band.
    #[test]
    fn a_climb_inside_a_stalled_noise_band_is_not_flagged() {
        let mut t = WarningTracker::default();
        let band = [0.9, 0.5, 0.7, 0.3, 1.0, 0.6, 0.4, 0.8, 0.5, 0.95];
        for i in 0..60u32 {
            t.observe_sample(&sample(i, band[i as usize % band.len()]));
        }
        for (i, p) in [0.2275, 0.3, 0.42, 0.55, 0.7, 0.8229]
            .into_iter()
            .enumerate()
        {
            t.observe_sample(&sample(60 + i as u32, p));
        }
        assert!(t.warnings().is_empty(), "{:?}", t.warnings());
        // Leaving the band upwards is growth.
        for (i, p) in [1.5, 2.5, 4.0].into_iter().enumerate() {
            t.observe_sample(&sample(66 + i as u32, p));
        }
        assert_eq!(t.warnings().len(), 1, "{:?}", t.warnings());
    }

    #[test]
    fn high_courant_number_warns_once_with_the_time() {
        let mut t = WarningTracker::default();
        t.feed_lines(&lines(
            "Time = 0.1\nCourant Number mean: 0.1 max: 0.6\nTime = 0.2\n\
             Courant Number mean: 0.3 max: 2.5\nTime = 0.3\nCourant Number mean: 0.3 max: 3.5",
        ));
        assert_eq!(t.warnings().len(), 1);
        let w = &t.warnings()[0];
        assert_eq!(w.kind, WarningKind::HighCourant);
        assert_eq!(w.time, "0.2");
        assert!(w.message.contains("2.5") && w.message.contains("Reduce the time step"));
    }

    /// PHY-06: `rhoCentralFoam`'s form of the Courant line warns too.
    #[test]
    fn test_phy_06_rho_central_foam_courant_line_warns() {
        let mut t = WarningTracker::default();
        t.feed_lines(&lines(
            "Time = 1e-06\nMean and max Courant Numbers = 0.1 0.2\nTime = 2e-06\n\
             Mean and max Courant Numbers = 0.4 2.5",
        ));
        assert_eq!(t.warnings().len(), 1);
        assert_eq!(t.warnings()[0].time, "2e-06");
    }

    #[test]
    fn courant_limit_is_adjustable() {
        let mut t = WarningTracker::new(5.0);
        t.feed_lines(&lines("Courant Number mean: 0.1 max: 2.5"));
        assert!(t.warnings().is_empty());
        t.feed_lines(&lines("Courant Number mean: 0.1 max: 5.5"));
        assert_eq!(t.warnings().len(), 1);
    }

    #[test]
    fn negative_minimum_in_a_bounding_line_warns_per_field() {
        let mut t = WarningTracker::default();
        t.feed_lines(&lines(
            "Time = 7\nbounding k, min: 1e-9 max: 3 average: 0.1\n\
             bounding epsilon, min: -0.0123 max: 5 average: 0.2\n\
             bounding epsilon, min: -0.5 max: 5 average: 0.2\n\
             bounding k, min: -1e-05 max: 3 average: 0.1",
        ));
        let fields: Vec<&str> = t.warnings().iter().map(|w| w.field.as_str()).collect();
        assert_eq!(fields, ["epsilon", "k"]);
        assert!(t.warnings()[0].message.contains("-0.0123"));
        assert_eq!(t.warnings()[0].time, "7");
        assert!(t
            .warnings()
            .iter()
            .all(|w| w.kind == WarningKind::NegativeValues));
    }

    #[test]
    fn ordinary_lines_raise_nothing() {
        let mut t = WarningTracker::default();
        t.feed_lines(&lines(
            "Time = 1\nsmoothSolver:  Solving for Ux, Initial residual = 1, Final residual = 0.01, No Iterations 1\n\
             Courant Number mean: 0.1 max: 0.5\nExecutionTime = 1 s",
        ));
        assert!(t.warnings().is_empty());
    }
}
