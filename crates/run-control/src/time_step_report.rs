//! NUM-05: the time-step check of a transient run, shown when the run ends — the largest and the
//! mean Courant number over the run, read from the solver log, and the time step against the
//! smallest physical time scale of the case.
//!
//! - Courant numbers: every step's `Courant Number mean: A max: B` line (or `rhoCentralFoam`'s
//!   `Mean and max Courant Numbers = A B`). The run's maximum is the largest `B`; the run's mean
//!   is the average of the per-step `A` values. Both are the solver's own numbers, unrounded.
//! - Physical time scale: the convective time `lRef / magUInf` of the case's `forceCoeffs`
//!   object — the time the flow takes to pass the body's reference length. It is the shortest
//!   scale ORION can know without solving (a bluff body's shedding period is about five times
//!   longer, at Strouhal number 0.2). A time step resolves it with at least
//!   `STEPS_PER_TIME_SCALE` steps.
//!
//! A steady log has no Courant line, so `TimeStepReport::from_log` gives `None` for it.

use crate::polar::read_references;
use case_writer::compressible::courant_from_line;
use std::path::Path;

/// The fewest time steps that resolve one physical time scale.
pub const STEPS_PER_TIME_SCALE: f64 = 20.0;

/// The smallest physical time scale of a case and where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct PhysicalTimeScale {
    /// Seconds.
    pub seconds: f64,
    /// How it was found, for the report, e.g. `lRef 1 m / magUInf 10 m/s`.
    pub source: String,
}

impl PhysicalTimeScale {
    /// The convective time `length / speed`; `None` unless both are positive and finite.
    pub fn convective(length_m: f64, speed_mps: f64) -> Option<Self> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        (ok(length_m) && ok(speed_mps)).then(|| Self {
            seconds: length_m / speed_mps,
            source: ui_text::tr!(
                "run_control.time_step_report.lref_m_maguinf_m_s",
                length_m = length_m,
                speed_mps = speed_mps
            ),
        })
    }

    /// The case's convective time from its `forceCoeffs` object; `None` when the case has none.
    pub fn for_case(case_dir: &Path) -> Option<Self> {
        let refs = read_references(case_dir).ok()?;
        Self::convective(refs.l_ref_m, refs.mag_u_inf_mps)
    }
}

/// NUM-05: the Courant numbers and time steps of a transient run.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeStepReport {
    /// Time steps with a Courant line.
    pub steps: usize,
    /// The largest per-step maximum Courant number.
    pub max_courant: f64,
    /// The solver's `Time = ` of the step that reached `max_courant` (empty if none was printed).
    pub max_courant_time: String,
    /// The average of the per-step mean Courant numbers.
    pub mean_courant: f64,
    /// The smallest and largest `deltaT` the log printed (`None` when it printed none).
    pub delta_t_range: Option<(f64, f64)>,
    /// The Courant number above which the run gets a warning.
    pub courant_limit: f64,
    /// The case's smallest physical time scale, when known.
    pub time_scale: Option<PhysicalTimeScale>,
}

impl TimeStepReport {
    /// Reads `log`; `None` for a log with no Courant line (a steady run).
    ///
    /// Solvers print a step's lines in one of two orders: `icoFoam` and a fixed-step
    /// `pimpleFoam` print `Time = ` first and the Courant line after it; a solver with
    /// `adjustTimeStep` prints the Courant line, then `deltaT = `, then `Time = `. The order is
    /// taken from whichever of the two comes first in the log, and the time of the largest
    /// Courant number is the `Time = ` of its own step. A fixed-step solver prints no
    /// `deltaT = ` line; the time step is then the difference between consecutive times.
    pub fn from_log(
        log: &str,
        courant_limit: f64,
        time_scale: Option<PhysicalTimeScale>,
    ) -> Option<Self> {
        enum Event<'a> {
            Time(&'a str),
            Courant(f64, f64),
            DeltaT(f64),
        }
        let events: Vec<Event> = log
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if let Some((mean, max)) = courant_from_line(line) {
                    Some(Event::Courant(mean, max))
                } else if let Some(time) = line.strip_prefix("Time = ") {
                    Some(Event::Time(time.trim()))
                } else {
                    line.strip_prefix("deltaT = ")
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .map(Event::DeltaT)
                }
            })
            .collect();
        let courant_first = events
            .iter()
            .find(|e| matches!(e, Event::Time(_) | Event::Courant(..)))
            .is_some_and(|e| matches!(e, Event::Courant(..)));
        let mut steps = 0usize;
        let mut max_courant = f64::NEG_INFINITY;
        let mut max_at = 0usize;
        let mut mean_sum = 0.0;
        let mut printed_dt: Option<(f64, f64)> = None;
        let mut times: Vec<f64> = Vec::new();
        let widen = |range: Option<(f64, f64)>, v: f64| {
            Some(range.map_or((v, v), |(lo, hi): (f64, f64)| (lo.min(v), hi.max(v))))
        };
        for (i, event) in events.iter().enumerate() {
            match event {
                Event::Courant(mean, max) => {
                    steps += 1;
                    mean_sum += mean;
                    if *max > max_courant {
                        max_courant = *max;
                        max_at = i;
                    }
                }
                Event::DeltaT(dt) => printed_dt = widen(printed_dt, *dt),
                Event::Time(t) => {
                    if let Ok(t) = t.parse::<f64>() {
                        times.push(t);
                    }
                }
            }
        }
        if steps == 0 {
            return None;
        }
        let time_text = |e: &Event| match e {
            Event::Time(t) => Some(t.to_string()),
            _ => None,
        };
        let max_courant_time = if courant_first {
            events[max_at..].iter().find_map(time_text)
        } else {
            events[..max_at].iter().rev().find_map(time_text)
        }
        .unwrap_or_default();
        let delta_t_range = printed_dt.or_else(|| {
            times.windows(2).fold(None, |range, w| {
                // Round away the last digits of the printed times.
                let dt = format!("{:.6e}", w[1] - w[0])
                    .parse::<f64>()
                    .unwrap_or(w[1] - w[0]);
                if dt > 0.0 {
                    widen(range, dt)
                } else {
                    range
                }
            })
        });
        Some(Self {
            steps,
            max_courant,
            max_courant_time,
            mean_courant: mean_sum / steps as f64,
            delta_t_range,
            courant_limit,
            time_scale,
        })
    }

    /// The time step's share of the physical time scale is too large: fewer than
    /// `STEPS_PER_TIME_SCALE` of the largest time step fit in it.
    pub fn time_step_too_large(&self) -> Option<bool> {
        let (_, largest) = self.delta_t_range?;
        let scale = self.time_scale.as_ref()?;
        Some(largest * STEPS_PER_TIME_SCALE > scale.seconds)
    }

    /// The warnings: each names the problem and the next step.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.max_courant > self.courant_limit {
            out.push(ui_text::tr!(
                "run_control.time_step_report.warning_the_maximum_courant_number_at",
                max_courant = self.max_courant,
                max_courant_time = if self.max_courant_time.is_empty() {
                    "unknown"
                } else {
                    &self.max_courant_time
                },
                courant_limit = self.courant_limit
            ));
        }
        if self.time_step_too_large() == Some(true) {
            let (_, largest) = self.delta_t_range.expect("checked by time_step_too_large");
            let scale = self
                .time_scale
                .as_ref()
                .expect("checked by time_step_too_large");
            out.push(ui_text::tr!(
                "run_control.time_step_report.warning_the_time_step_s_is",
                largest = largest,
                value = STEPS_PER_TIME_SCALE,
                seconds = format!("{:.4e}", scale.seconds),
                source = scale.source,
                seconds2 = format!("{:.3e}", scale.seconds / STEPS_PER_TIME_SCALE)
            ));
        }
        out
    }

    /// The report's text, first line the heading.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![ui_text::tr!(
            "run_control.time_step_report.time_step_check_time_steps",
            steps = self.steps
        )];
        lines.push(ui_text::tr!(
            "run_control.time_step_report.courant_number_maximum_at_time_mean",
            max_courant = self.max_courant,
            max_courant_time = if self.max_courant_time.is_empty() {
                "unknown"
            } else {
                &self.max_courant_time
            },
            mean_courant = format!("{:.6}", self.mean_courant)
        ));
        match self.delta_t_range {
            Some((lo, hi)) if lo == hi => lines.push(ui_text::tr!(
                "run_control.time_step_report.time_step_s",
                lo = lo
            )),
            Some((lo, hi)) => lines.push(ui_text::tr!(
                "run_control.time_step_report.time_step_s_to_s",
                lo = lo,
                hi = hi
            )),
            None => lines.push(
                ui_text::tr!("run_control.time_step_report.time_step_not_printed_by_the")
                    .to_string(),
            ),
        }
        match (&self.time_scale, self.delta_t_range) {
            (Some(scale), Some((_, hi))) => lines.push(ui_text::tr!(
                "run_control.time_step_report.smallest_physical_time_scale_s_time",
                seconds = format!("{:.4e}", scale.seconds),
                source = scale.source,
                hi = format!("{:.1}", scale.seconds / hi),
                value = STEPS_PER_TIME_SCALE
            )),
            (Some(scale), None) => lines.push(ui_text::tr!(
                "run_control.time_step_report.smallest_physical_time_scale_s",
                seconds = format!("{:.4e}", scale.seconds),
                source = scale.source
            )),
            (None, _) => lines.push(
                ui_text::tr!(
                    "run_control.time_step_report.smallest_physical_time_scale_unknown_turn"
                )
                .to_string(),
            ),
        }
        for w in self.warnings() {
            lines.push(format!("  {w}"));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "Courant Number mean: 0 max: 0\ndeltaT = 0.005\nTime = 0.005\n\
        Courant Number mean: 0.2 max: 0.8\ndeltaT = 0.005\nTime = 0.01\n\
        Courant Number mean: 0.4 max: 0.95\ndeltaT = 0.005\nTime = 0.015\n\
        Courant Number mean: 0.3 max: 0.9\ndeltaT = 0.005\nTime = 0.02\n";

    #[test]
    fn test_num_05_reports_max_and_mean_courant_from_the_log() {
        let r = TimeStepReport::from_log(LOG, 1.0, None).unwrap();
        assert_eq!(r.steps, 4);
        assert_eq!(r.max_courant, 0.95);
        assert_eq!(r.max_courant_time, "0.015");
        assert!((r.mean_courant - 0.225).abs() < 1e-12);
        assert_eq!(r.delta_t_range, Some((0.005, 0.005)));
        assert!(r.warnings().is_empty(), "{:?}", r.warnings());
        let text = r.lines().join("\n");
        assert!(
            text.contains("maximum 0.95 at time 0.015, mean 0.225000"),
            "{text}"
        );
        assert!(
            text.contains("smallest physical time scale: unknown"),
            "{text}"
        );
    }

    /// icoFoam prints `Time = ` before the step's Courant line and no `deltaT = ` line.
    #[test]
    fn test_num_05_fixed_step_order_and_step_from_times() {
        let log = "Starting time loop\n\nTime = 0.005\n\nCourant Number mean: 0 max: 0\n\
                   Time = 0.01\n\nCourant Number mean: 0.1 max: 0.9\n\
                   Time = 0.015\n\nCourant Number mean: 0.1 max: 0.4\n";
        let r = TimeStepReport::from_log(log, 1.0, None).unwrap();
        assert_eq!(r.max_courant_time, "0.01");
        assert_eq!(r.delta_t_range, Some((0.005, 0.005)));
    }

    #[test]
    fn test_num_05_steady_log_has_no_report() {
        let log = "Time = 1\nsmoothSolver:  Solving for Ux, Initial residual = 1\n";
        assert_eq!(TimeStepReport::from_log(log, 1.0, None), None);
    }

    #[test]
    fn test_num_05_rhocentralfoam_form_counts() {
        let log = "Mean and max Courant Numbers = 0.1 0.3\ndeltaT = 1e-06\nTime = 1e-06\n";
        let r = TimeStepReport::from_log(log, 1.0, None).unwrap();
        assert_eq!((r.mean_courant, r.max_courant), (0.1, 0.3));
    }

    #[test]
    fn test_num_05_oversize_step_warns_on_courant_and_time_scale() {
        let log = "Courant Number mean: 1.2 max: 4.5\ndeltaT = 0.025\nTime = 0.025\n";
        // lRef 0.1 m at 1 m/s: 0.1 s, so 20 steps need 0.005 s or less.
        let scale = PhysicalTimeScale::convective(0.1, 1.0);
        let r = TimeStepReport::from_log(log, 1.0, scale).unwrap();
        assert_eq!(r.time_step_too_large(), Some(true));
        let w = r.warnings();
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(
            w[0].contains("maximum Courant number 4.5 (at time 0.025)"),
            "{}",
            w[0]
        );
        assert!(w[1].contains("time step 0.025 s"), "{}", w[1]);
        assert!(w[1].contains("5.000e-3 s or less"), "{}", w[1]);
    }

    #[test]
    fn test_num_05_small_step_resolves_the_time_scale() {
        let scale = PhysicalTimeScale::convective(0.1, 1.0);
        let r = TimeStepReport::from_log(LOG, 1.0, scale).unwrap();
        assert_eq!(r.time_step_too_large(), Some(false));
        assert!(r.lines().join("\n").contains("20.0 time steps per scale"));
    }

    #[test]
    fn test_num_05_adjustable_step_reports_range() {
        let log = "Courant Number mean: 0.1 max: 0.5\ndeltaT = 0.001\nTime = 0.001\n\
                   Courant Number mean: 0.1 max: 0.6\ndeltaT = 0.0012\nTime = 0.0022\n";
        let r = TimeStepReport::from_log(log, 1.0, None).unwrap();
        assert_eq!(r.delta_t_range, Some((0.001, 0.0012)));
        assert!(r
            .lines()
            .join("\n")
            .contains("time step: 0.001 s to 0.0012 s"));
    }

    #[test]
    fn test_num_05_time_scale_rejects_nonpositive() {
        assert_eq!(PhysicalTimeScale::convective(0.0, 1.0), None);
        assert_eq!(PhysicalTimeScale::convective(1.0, f64::NAN), None);
    }
}
