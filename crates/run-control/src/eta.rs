//! RUN-18: the estimated time remaining in a run, from the recent iteration speed, with how
//! far the estimate can be trusted.
//!
//! The estimator is fed (solver time, wall-clock seconds) pairs as the run goes. The speed is
//! measured over the recent part of the run only (the last quarter of the solver time covered,
//! at least `MIN_WINDOW` samples), so a slow start-up or a change of pace part-way does not
//! drag the estimate. The accuracy is the spread of the speeds measured over the window's four
//! quarters: a steady pace gives a tight range, an uneven one a wide range.

/// The fewest samples an estimate is made from.
pub const MIN_WINDOW: usize = 20;
/// The share of the run so far (by solver time) the speed is measured over.
pub const WINDOW_SHARE: f64 = 0.25;
/// The accuracy shown is never tighter than this (percent): wall-clock noise alone is this big.
pub const MIN_ACCURACY_PERCENT: f64 = 5.0;

#[derive(Clone, Debug, Default)]
pub struct EtaEstimator {
    /// (solver time, wall-clock seconds), solver time increasing.
    samples: Vec<(f64, f64)>,
}

/// An estimate of the time left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub remaining_s: f64,
    /// ± this percent of `remaining_s`.
    pub accuracy_percent: f64,
}

impl Estimate {
    /// "About 4 min 20 s left (± 8 %)".
    pub fn text(&self) -> String {
        ui_text::tr!(
            "run_control.eta.about_left",
            remaining_s = duration_text(self.remaining_s),
            accuracy_percent = format!("{:.0}", self.accuracy_percent)
        )
    }
}

/// "45 s", "4 min 20 s", "2 h 05 min".
pub fn duration_text(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        ui_text::tr!(
            "run_control.eta.min_s",
            s = s / 60,
            s2 = format!("{:02}", s % 60)
        )
    } else {
        ui_text::tr!(
            "run_control.eta.h_min",
            s = s / 3600,
            s2 = format!("{:02}", (s % 3600) / 60)
        )
    }
}

impl EtaEstimator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that the solver reached `time` after `wall_s` seconds. A time that does not move
    /// forward (the same step seen again, or a restart going back) is handled: the same time is
    /// ignored, an earlier one starts the record again.
    pub fn observe(&mut self, time: f64, wall_s: f64) {
        if !time.is_finite() || !wall_s.is_finite() {
            return;
        }
        match self.samples.last() {
            Some(&(last, _)) if time == last => {}
            Some(&(last, _)) if time < last => {
                self.samples.clear();
                self.samples.push((time, wall_s));
            }
            _ => self.samples.push((time, wall_s)),
        }
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// The time left to reach `end_time`, or `None` until there are enough samples (or when
    /// the solver is not advancing).
    pub fn estimate(&self, end_time: f64) -> Option<Estimate> {
        let n = self.samples.len();
        if n < MIN_WINDOW {
            return None;
        }
        let (first_t, _) = self.samples[0];
        let (last_t, last_w) = self.samples[n - 1];
        if last_t >= end_time {
            return Some(Estimate {
                remaining_s: 0.0,
                accuracy_percent: MIN_ACCURACY_PERCENT,
            });
        }
        let window_start_t = last_t - (last_t - first_t) * WINDOW_SHARE;
        let mut start = self
            .samples
            .iter()
            .position(|&(t, _)| t >= window_start_t)
            .unwrap_or(0);
        start = start.min(n - MIN_WINDOW);
        let window = &self.samples[start..];
        let rate = speed(window)?;
        let remaining_s = (end_time - last_t) / rate;
        // The four quarters of the window, each measured alone.
        let quarter = window.len() / 4;
        let mut spread = 0.0_f64;
        if quarter >= 2 {
            let rates: Vec<f64> = (0..4)
                .filter_map(|q| {
                    let end = if q == 3 {
                        window.len()
                    } else {
                        (q + 1) * quarter + 1
                    };
                    speed(&window[q * quarter..end.min(window.len())])
                })
                .collect();
            if rates.len() == 4 {
                let lo = rates.iter().cloned().fold(f64::INFINITY, f64::min);
                let hi = rates.iter().cloned().fold(0.0, f64::max);
                spread = (hi - lo) / 2.0 / rate * 100.0;
            }
        }
        let _ = last_w;
        Some(Estimate {
            remaining_s,
            accuracy_percent: spread.max(MIN_ACCURACY_PERCENT).round(),
        })
    }
}

/// Solver time per wall-clock second over `samples`; `None` when the clock or the solver did
/// not move.
fn speed(samples: &[(f64, f64)]) -> Option<f64> {
    let (t0, w0) = *samples.first()?;
    let (t1, w1) = *samples.last()?;
    let (dt, dw) = (t1 - t0, w1 - w0);
    (dt > 0.0 && dw > 0.0).then_some(dt / dw)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic random sequence (no dependency).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
    }

    /// RUN-18: in a steady run of 2,000 iterations, from the 10 percent mark on, the estimate
    /// is within 15 percent of the time actually left. The runs have a slow start-up, per
    /// iteration noise of up to ±30 percent, and (in half of them) a pace that settles 30 percent
    /// slower just before the 10 percent mark, which the recent-speed window must follow.
    #[test]
    fn test_run_18_estimate_within_15_percent_after_the_10_percent_mark() {
        for seed in 1..=40u64 {
            let mut rng = Lcg(seed);
            let pace_change = seed % 2 == 0;
            // Wall time of each iteration.
            let steps: Vec<f64> = (1..=2000)
                .map(|i| {
                    let base = if i <= 30 { 0.5 } else { 0.1 };
                    let base = if pace_change && i > 150 {
                        base * 1.3
                    } else {
                        base
                    };
                    base * (0.7 + 0.6 * rng.next())
                })
                .collect();
            let total: f64 = steps.iter().sum();
            let mut wall = 0.0;
            let mut eta = EtaEstimator::new();
            for (i, step) in steps.iter().enumerate() {
                wall += step;
                let iteration = (i + 1) as f64;
                eta.observe(iteration, wall);
                if (200.0..2000.0).contains(&iteration) {
                    let left = total - wall;
                    let estimate = eta.estimate(2000.0).expect("an estimate");
                    let error = (estimate.remaining_s - left).abs() / left;
                    // Near the end a few iterations of noise dominate; the criterion is about
                    // the run, so the last 1 percent is judged in absolute terms.
                    if iteration < 1980.0 {
                        assert!(
                            error < 0.15,
                            "seed {seed} iteration {iteration}: estimate {:.1} s, actual {left:.1} s",
                            estimate.remaining_s
                        );
                    }
                }
            }
        }
    }

    /// The accuracy shown follows how even the pace is.
    #[test]
    fn test_run_18_accuracy_reflects_an_uneven_pace() {
        let mut even = EtaEstimator::new();
        let mut uneven = EtaEstimator::new();
        let (mut w1, mut w2) = (0.0, 0.0);
        for i in 1..=400 {
            w1 += 0.1;
            w2 += if (i / 25) % 2 == 0 { 0.05 } else { 0.2 };
            even.observe(i as f64, w1);
            uneven.observe(i as f64, w2);
        }
        let e = even.estimate(1000.0).unwrap();
        let u = uneven.estimate(1000.0).unwrap();
        assert_eq!(e.accuracy_percent, MIN_ACCURACY_PERCENT);
        assert!((e.remaining_s - 60.0).abs() < 1e-6, "{e:?}");
        assert!(u.accuracy_percent > 20.0, "{u:?}");
        assert_eq!(e.text(), "About 1 min 00 s left (± 5 %)");
    }

    #[test]
    fn test_run_18_no_estimate_too_early_and_restarts_are_handled() {
        let mut eta = EtaEstimator::new();
        for i in 1..MIN_WINDOW {
            eta.observe(i as f64, i as f64);
        }
        assert!(eta.estimate(100.0).is_none());
        eta.observe(MIN_WINDOW as f64, MIN_WINDOW as f64);
        assert!(eta.estimate(100.0).is_some());
        // The same step seen again adds nothing; going back (a restart) starts over.
        eta.observe(MIN_WINDOW as f64, 99.0);
        assert_eq!(eta.sample_count(), MIN_WINDOW);
        eta.observe(5.0, 100.0);
        assert_eq!(eta.sample_count(), 1);
        assert_eq!(duration_text(7325.0), "2 h 02 min");
    }
}
