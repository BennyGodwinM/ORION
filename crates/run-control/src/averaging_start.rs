//! NUM-07: has a transient run passed its start-up transient, and when should averaging start?
//!
//! The signal (a force coefficient's history, sampled at the solver's time steps) is cut into
//! `BLOCKS` blocks of equal time. The last half of the run is taken as settled: its block means
//! give the settled mean and how much a block mean varies once settled (their standard
//! deviation). Working forward from the start, the transient is over at the first block from
//! which no two neighbouring block means lie outside `TOLERANCE_SIGMAS` of those deviations of
//! the settled mean (one block outside on its own is the flow's own noise). A block mean smooths the flow's own oscillation, so only the slow start-up drift is
//! measured.
//!
//! Where that block starts is when the signal *looks* settled to within its own scatter; the
//! drift has not quite gone there (it was just small enough to hide in the scatter). Averaging
//! that starts right there still carries some of it, so the suggestion adds a margin of
//! `MARGIN_BLOCKS` blocks after it (the "margin rule"; a cut by itself tends to start too early,
//! as MSER does too).
//!
//! A transient whose mean barely moves (an oscillation that dies away about the settled mean)
//! hides in the scatter and is cut early; its effect on the average is as small as its mean
//! shift.
//!
//! A run whose second half still drifts (a straight line through its block means has a slope
//! more than `DRIFT_SIGMAS` standard errors from zero), or whose settled point falls in its last
//! half, has not shown a settled stretch long enough
//! to judge by: no start is suggested, and the result says to run longer.

/// The run is cut into this many blocks of equal time.
pub const BLOCKS: usize = 20;
/// Fewer blocks than this (a slow oscillation in a short run) cannot be judged.
pub const MIN_BLOCKS: usize = 8;
/// A block mean further than this many settled block-mean deviations from the settled mean is
/// still in the transient.
pub const TOLERANCE_SIGMAS: f64 = 3.0;
/// A straight line through the second half's block means whose slope is more than this many of
/// its standard errors from zero is a drift: the run has not settled.
pub const DRIFT_SIGMAS: f64 = 4.0;
/// The margin added after the settled point, in blocks.
pub const MARGIN_BLOCKS: usize = 1;
/// The fewest samples a suggestion is made from.
pub const MIN_SAMPLES: usize = 4 * BLOCKS;

/// The suggestion for one signal.
#[derive(Clone, Debug, PartialEq)]
pub enum AveragingStart {
    /// The transient is over: it settled at `settled_at`; averaging should start at
    /// `suggested_start` (the settled point plus the margin).
    Settled {
        settled_at: f64,
        suggested_start: f64,
    },
    /// The signal has not settled in a way that can be judged (still drifting in its second
    /// half, or too short); the text says why.
    NotSettled(String),
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn std_dev(values: &[f64], mu: f64) -> f64 {
    (values.iter().map(|v| (v - mu).powi(2)).sum::<f64>() / (values.len() - 1).max(1) as f64).sqrt()
}

/// NUM-07: the averaging start for a signal of `values` at `times` (ascending). Samples need not
/// be evenly spaced: blocks are equal in time.
pub fn suggest(times: &[f64], values: &[f64]) -> AveragingStart {
    let n = times.len().min(values.len());
    if n < MIN_SAMPLES {
        return AveragingStart::NotSettled(format!(
            "only {n} samples were written; at least {MIN_SAMPLES} are needed to judge the \
             start-up transient"
        ));
    }
    let (t0, t1) = (times[0], times[n - 1]);
    let span = t1 - t0;
    if !(span.is_finite() && span > 0.0) {
        return AveragingStart::NotSettled("the samples do not span any time".to_string());
    }
    let width = span / BLOCKS as f64;
    let blocks = (span / width).floor() as usize;
    if blocks < MIN_BLOCKS {
        return AveragingStart::NotSettled(
            "the run is too short for its oscillation period to judge the start-up transient; \
             run longer"
                .to_string(),
        );
    }
    // Blocks are laid from the end of the run backwards, so the settled stretch is cut into
    // whole blocks; the leftover at the start is part of the first block.
    let block_of = |t: f64| {
        let from_end = ((t1 - t) / width) as usize;
        blocks - 1 - from_end.min(blocks - 1)
    };
    let mut sums = vec![0.0; blocks];
    let mut counts = vec![0usize; blocks];
    for i in 0..n {
        if values[i].is_finite() {
            let b = block_of(times[i]);
            sums[b] += values[i];
            counts[b] += 1;
        }
    }
    let block_means: Vec<Option<f64>> = sums
        .iter()
        .zip(&counts)
        .map(|(s, &c)| (c > 0).then(|| s / c as f64))
        .collect();
    let settled: Vec<f64> = block_means[blocks / 2..]
        .iter()
        .flatten()
        .copied()
        .collect();
    if settled.len() < MIN_BLOCKS / 2 {
        return AveragingStart::NotSettled(
            "the second half of the run has too few samples to judge by".to_string(),
        );
    }
    let mu = mean(&settled);
    // Still drifting: a straight line through the second half's block means rises or falls by
    // more than their scatter about it allows.
    let k: Vec<f64> = (0..settled.len()).map(|i| i as f64).collect();
    let k_mean = mean(&k);
    let sxx: f64 = k.iter().map(|x| (x - k_mean).powi(2)).sum();
    let slope = k
        .iter()
        .zip(&settled)
        .map(|(x, y)| (x - k_mean) * (y - mu))
        .sum::<f64>()
        / sxx;
    let residuals: Vec<f64> = k
        .iter()
        .zip(&settled)
        .map(|(x, y)| y - (mu + slope * (x - k_mean)))
        .collect();
    let residual_sd = std_dev(&residuals, 0.0);
    let rounding = 1e-9 * mu.abs().max(1e-12);
    // The slope's own standard error: a slope more than `DRIFT_SIGMAS` of them from zero is a
    // drift, not scatter.
    let slope_error = residual_sd.max(rounding) / sxx.sqrt();
    if slope.abs() > DRIFT_SIGMAS * slope_error {
        return AveragingStart::NotSettled(
            "the signal is still drifting in the second half of the run; run longer before \
             averaging"
                .to_string(),
        );
    }
    let tolerance = (TOLERANCE_SIGMAS * std_dev(&settled, mu)).max(rounding);
    let outside = |m: &Option<f64>| m.is_some_and(|m| (m - mu).abs() > tolerance);
    // The transient ends after the last pair of neighbouring blocks that are both outside: a
    // single block outside on its own is a burst of the flow's own noise, not the start-up.
    let first_settled = (1..blocks)
        .rev()
        .find(|&b| outside(&block_means[b]) && outside(&block_means[b - 1]))
        .map_or(0, |b| b + 1);
    if first_settled >= blocks / 2 {
        return AveragingStart::NotSettled(
            "the signal is still drifting in the second half of the run; run longer before \
             averaging"
                .to_string(),
        );
    }
    let block_start = |b: usize| {
        if b == 0 {
            t0
        } else {
            t1 - (blocks - b) as f64 * width
        }
    };
    let settled_at = block_start(first_settled);
    let suggested_start = block_start((first_settled + MARGIN_BLOCKS).min(blocks - 1));
    AveragingStart::Settled {
        settled_at,
        suggested_start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic noise source (xorshift), uniform in [-1, 1].
    struct Noise(u64);
    impl Noise {
        fn new(seed: u64) -> Self {
            let mut noise = Noise(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            for _ in 0..32 {
                noise.next();
            }
            noise
        }

        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        }
    }

    /// A synthetic coefficient history: a settled mean of 1.2 with an oscillation of
    /// `amplitude` at `frequency` Hz and noise, plus a start-up transient `transient(t)` that is
    /// exactly zero from t = 2 s on. Sampled every `dt` to `end` s.
    fn signal(
        end: f64,
        dt: f64,
        amplitude: f64,
        frequency: f64,
        noise: f64,
        seed: u64,
        transient: impl Fn(f64) -> f64,
    ) -> (Vec<f64>, Vec<f64>) {
        let mut rng = Noise::new(seed);
        let n = (end / dt).round() as usize + 1;
        let times: Vec<f64> = (0..n).map(|i| i as f64 * dt).collect();
        let values = times
            .iter()
            .map(|&t| {
                1.2 + amplitude * (2.0 * std::f64::consts::PI * frequency * t).sin()
                    + noise * rng.next()
                    + if t < 2.0 { transient(t) } else { 0.0 }
            })
            .collect();
        (times, values)
    }

    fn start(times: &[f64], values: &[f64]) -> f64 {
        match suggest(times, values) {
            AveragingStart::Settled {
                suggested_start, ..
            } => suggested_start,
            other => panic!("expected a suggestion, got {other:?}"),
        }
    }

    /// NUM-07 acceptance: for a synthetic signal with a known transient of 2 seconds, the
    /// suggested start time is between 2 and 3 seconds.
    #[test]
    fn test_num_07_a_2_s_transient_gets_a_start_between_2_and_3_s() {
        let (t, v) = signal(10.0, 1e-3, 0.3, 5.0, 0.05, 7, |t| {
            2.0 * (1.0 - t / 2.0).powi(2)
        });
        let s = start(&t, &v);
        assert!((2.0..=3.0).contains(&s), "suggested {s}");
    }

    /// The same acceptance over transient shapes, oscillation frequencies (whole and partial
    /// periods per block), noise levels, record lengths and seeds.
    #[test]
    fn test_num_07_the_start_stays_between_2_and_3_s_across_signals() {
        type Shape = (&'static str, fn(f64) -> f64);
        let shapes: [Shape; 4] = [
            ("quadratic decay", |t| 2.0 * (1.0 - t / 2.0).powi(2)),
            ("linear ramp", |t| -(1.0 - t / 2.0)),
            ("cubic overshoot", |t| 3.0 * (1.0 - t / 2.0).powi(3)),
            ("smooth step", |t| {
                let x = t / 2.0;
                -1.5 * (1.0 - (3.0 * x * x - 2.0 * x * x * x))
            }),
        ];
        for (name, shape) in shapes {
            for (end, dt) in [(8.0, 2e-3), (10.0, 1e-3), (12.0, 5e-3)] {
                for (amplitude, frequency) in [(0.3, 5.0), (0.2, 3.3), (0.05, 11.7), (0.0, 1.0)] {
                    for (noise, seed) in [(0.0, 1), (0.05, 2), (0.02, 99), (0.05, 1234), (0.03, 77)]
                    {
                        let (t, v) = signal(end, dt, amplitude, frequency, noise, seed, shape);
                        let s = start(&t, &v);
                        assert!(
                            (2.0..=3.0).contains(&s),
                            "{name}, end {end}, A {amplitude} f {frequency}, noise {noise}: {s}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_num_07_a_run_still_drifting_gets_no_suggestion() {
        let times: Vec<f64> = (0..1000).map(|i| i as f64 * 0.01).collect();
        let values: Vec<f64> = times.iter().map(|t| 1.0 + 0.1 * t).collect();
        assert!(matches!(
            suggest(&times, &values),
            AveragingStart::NotSettled(why) if why.contains("still drifting")
        ));
    }

    #[test]
    fn test_num_07_too_few_samples_gets_no_suggestion() {
        let times: Vec<f64> = (0..10).map(f64::from).collect();
        assert!(matches!(
            suggest(&times, &times),
            AveragingStart::NotSettled(why) if why.contains("samples")
        ));
    }

    #[test]
    fn test_num_07_a_run_settled_from_the_start_starts_at_the_margin() {
        let (t, v) = signal(10.0, 1e-2, 0.2, 2.0, 0.01, 5, |_| 0.0);
        match suggest(&t, &v) {
            AveragingStart::Settled {
                settled_at,
                suggested_start,
            } => {
                assert_eq!(settled_at, 0.0);
                assert!(
                    suggested_start > 0.0 && suggested_start <= 0.5,
                    "{suggested_start}"
                );
            }
            other => panic!("{other:?}"),
        }
    }
}
