//! MSH-42: statistical convergence of the time average of an unsteady or LES signal (a force
//! coefficient's history): the running mean, the standard error of the mean, and the effective
//! sample size from the signal's autocorrelation.
//!
//! The samples are taken as evenly spaced (a transient run's coefficient file is written at a
//! fixed interval). Successive samples of a flow are correlated, so the `n` samples carry the
//! information of fewer independent ones:
//!
//! `ESS = n / (1 + 2 Σ ρₖ)`
//!
//! with ρₖ the sample autocorrelation at lag k. The sum is cut off by Geyer's initial positive
//! sequence rule: lags are added in pairs (ρ₂ₘ + ρ₂ₘ₊₁) until a pair is not positive, because
//! beyond that the estimate is noise. The standard error of the mean is then
//! `s / √ESS` with `s` the sample standard deviation.
//!
//! A standard error is a one-sigma figure: the true mean lies within it of the estimate about
//! 68 percent of the time. MSH-42's "95 percent of 1,000 trials" is therefore met by the
//! [`CONFIDENCE_FACTOR`] (two) standard errors reported as `half_width`, the 95 percent
//! interval, not by `standard_error` itself.

/// How many standard errors make the reported 95 percent half-width.
pub const CONFIDENCE_FACTOR: f64 = 2.0;

/// The least number of samples a statistic is given for.
pub const MIN_SAMPLES: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct StatConvergence {
    /// The number of samples.
    pub samples: usize,
    pub mean: f64,
    /// The sample standard deviation (n − 1 in the divisor).
    pub std_dev: f64,
    /// The effective number of independent samples, between 1 and `samples`.
    pub effective_sample_size: f64,
    /// `std_dev / √effective_sample_size`: the standard error of `mean`.
    pub standard_error: f64,
    /// `CONFIDENCE_FACTOR × standard_error`: the true mean lies within it of `mean` with 95
    /// percent confidence.
    pub half_width: f64,
}

/// The running mean: element `i` is the mean of the first `i + 1` samples.
pub fn running_mean(values: &[f64]) -> Vec<f64> {
    let mut sum = 0.0;
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            sum += v;
            sum / (i + 1) as f64
        })
        .collect()
}

/// The effective sample size of `values` (see the module doc); `n` for a signal with no positive
/// autocorrelation and 1 at the least.
pub fn effective_sample_size(values: &[f64]) -> f64 {
    let n = values.len();
    if n < MIN_SAMPLES {
        return n as f64;
    }
    let mean = values.iter().sum::<f64>() / n as f64;
    let dev: Vec<f64> = values.iter().map(|v| v - mean).collect();
    let c0: f64 = dev.iter().map(|d| d * d).sum();
    if c0 <= 0.0 {
        return 1.0;
    }
    // ρₖ = Σ dᵢ dᵢ₊ₖ / Σ dᵢ²
    let rho = |k: usize| -> f64 {
        if k >= n {
            return 0.0;
        }
        dev[..n - k]
            .iter()
            .zip(&dev[k..])
            .map(|(a, b)| a * b)
            .sum::<f64>()
            / c0
    };
    let mut sum = 0.0;
    let mut k = 1;
    while k + 1 < n {
        let pair = rho(k) + rho(k + 1);
        if pair <= 0.0 {
            break;
        }
        sum += pair;
        k += 2;
    }
    (n as f64 / (1.0 + 2.0 * sum)).clamp(1.0, n as f64)
}

/// The statistics of `values`, or why there are none.
pub fn stat_convergence(values: &[f64]) -> Result<StatConvergence, String> {
    if values.len() < MIN_SAMPLES {
        return Err(ui_text::tr!(
            "run_control.stat_convergence.at_least_samples_are_needed_there",
            MIN_SAMPLES = MIN_SAMPLES,
            values = values.len()
        ));
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(ui_text::tr!("run_control.stat_convergence.a_sample_is_not_a_number").into());
    }
    let n = values.len();
    let mean = values.iter().sum::<f64>() / n as f64;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
    let std_dev = var.sqrt();
    let ess = effective_sample_size(values);
    let standard_error = std_dev / ess.sqrt();
    Ok(StatConvergence {
        samples: n,
        mean,
        std_dev,
        effective_sample_size: ess,
        standard_error,
        half_width: CONFIDENCE_FACTOR * standard_error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SplitMix64: a small seeded generator, so the trials repeat.
    struct Rng(u64);
    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        fn uniform(&mut self) -> f64 {
            ((self.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        }
        fn normal(&mut self) -> f64 {
            (-2.0 * self.uniform().ln()).sqrt()
                * (2.0 * std::f64::consts::PI * self.uniform()).cos()
        }
    }

    /// A noisy signal with a known mean: AR(1) noise (each sample keeps `phi` of the last one)
    /// about `mean`, started from its stationary distribution.
    fn ar1(rng: &mut Rng, n: usize, mean: f64, phi: f64) -> Vec<f64> {
        let sigma = (1.0 - phi * phi).sqrt();
        let mut x = rng.normal();
        (0..n)
            .map(|_| {
                x = phi * x + sigma * rng.normal();
                mean + x
            })
            .collect()
    }

    #[test]
    fn test_msh_42_running_mean_is_the_mean_of_the_first_samples() {
        let m = running_mean(&[1.0, 3.0, 5.0, 7.0]);
        assert_eq!(m, vec![1.0, 2.0, 3.0, 4.0]);
        assert!(running_mean(&[]).is_empty());
    }

    #[test]
    fn test_msh_42_white_noise_keeps_nearly_all_its_samples() {
        let mut rng = Rng(7);
        let v: Vec<f64> = (0..4000).map(|_| rng.normal()).collect();
        let ess = effective_sample_size(&v);
        assert!(ess > 0.8 * 4000.0, "ess {ess}");
    }

    /// AR(1) noise with φ = 0.9 has the exact effective sample size n (1 − φ)/(1 + φ) = n/19.
    #[test]
    fn test_msh_42_correlated_noise_has_the_theoretical_effective_sample_size() {
        let mut rng = Rng(11);
        let n = 20_000;
        let mut total = 0.0;
        let runs = 20;
        for _ in 0..runs {
            total += effective_sample_size(&ar1(&mut rng, n, 0.0, 0.9));
        }
        let ess = total / runs as f64;
        let expected = n as f64 / 19.0;
        assert!(
            (ess - expected).abs() < 0.15 * expected,
            "ess {ess}, expected {expected}"
        );
    }

    #[test]
    fn test_msh_42_a_constant_signal_has_one_sample_and_no_error() {
        let s = stat_convergence(&[2.5; 50]).unwrap();
        assert_eq!(s.mean, 2.5);
        assert_eq!(s.effective_sample_size, 1.0);
        assert_eq!(s.standard_error, 0.0);
    }

    #[test]
    fn test_msh_42_too_few_or_bad_samples_are_refused_with_the_reason() {
        assert!(stat_convergence(&[1.0, 2.0])
            .unwrap_err()
            .contains("at least 4"));
        assert!(stat_convergence(&[1.0, f64::NAN, 2.0, 3.0])
            .unwrap_err()
            .contains("not a number"));
    }

    /// MSH-42: for a synthetic noisy signal with a known mean, the true mean is within the
    /// reported error of the estimate in at least 95 percent of 1,000 trials; the one-sigma
    /// standard error alone holds about two trials in three, as statistics says it must.
    #[test]
    fn test_msh_42_true_mean_is_within_the_reported_error_in_95_percent_of_1000_trials() {
        let mut rng = Rng(2026);
        let (mut within_half_width, mut within_se) = (0, 0);
        for _ in 0..1000 {
            let s = stat_convergence(&ar1(&mut rng, 4000, 5.0, 0.8)).unwrap();
            let err = (s.mean - 5.0).abs();
            within_half_width += (err <= s.half_width) as usize;
            within_se += (err <= s.standard_error) as usize;
        }
        assert!(
            within_half_width >= 950,
            "within the 95 % interval: {within_half_width}/1000"
        );
        assert!(
            (600..=760).contains(&within_se),
            "within one standard error: {within_se}/1000"
        );
    }
}
