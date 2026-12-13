//! The asymptotic, monitored-quantity convergence evaluator: a run is Converged once a chosen
//! quantity's spread over the last `window` samples falls under `tolerance_percent` of their
//! mean — independent of (and able to fire before) the residual-based convergence criterion
//! `residual.rs` already evaluates. TOR-04-vLvHbD1.

use crate::force_coeffs::MonitoredQuantity;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvergenceCriterion {
    pub quantity: MonitoredQuantity,
    pub tolerance_percent: f64,
    pub window: usize,
}

/// A monitored quantity (e.g. Cm) that oscillates around zero has a mean whose magnitude can be
/// far smaller than its spread, which would make `(max - min) / mean` explode or (at exactly
/// zero) be undefined — neither is a usable convergence signal. Dividing by at least this floor
/// instead means such a quantity is judged against its absolute spread rather than a relative
/// one that blows up near zero, while a quantity with a well-away-from-zero mean is unaffected
/// (the floor only ever makes the denominator *larger*, never smaller, than `|mean|`).
const SPREAD_DENOMINATOR_FLOOR: f64 = 1e-6;

/// `(max - min) / max(|mean|, SPREAD_DENOMINATOR_FLOOR)`, as a percentage, of `values` — `None`
/// only for an empty slice. A mean of exactly zero no longer makes this `None` (that would let a
/// quantity like Cm, which legitimately oscillates around zero, never converge); instead the
/// floor above keeps the ratio finite and meaningful.
pub fn spread_percent(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let max = values.iter().cloned().fold(f64::MIN, f64::max);
    let min = values.iter().cloned().fold(f64::MAX, f64::min);
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let denominator = mean.abs().max(SPREAD_DENOMINATOR_FLOOR);
    Some((max - min).abs() / denominator * 100.0)
}

/// `true` once at least `criterion.window` samples exist and the spread over exactly the last
/// `window` of them is under `criterion.tolerance_percent`.
pub fn is_converged(values: &[f64], criterion: &ConvergenceCriterion) -> bool {
    if criterion.window == 0 || values.len() < criterion.window {
        return false;
    }
    let tail = &values[values.len() - criterion.window..];
    spread_percent(tail)
        .map(|spread| spread < criterion.tolerance_percent)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn criterion(window: usize, tolerance_percent: f64) -> ConvergenceCriterion {
        ConvergenceCriterion {
            quantity: MonitoredQuantity::Cd,
            tolerance_percent,
            window,
        }
    }

    /// TOR-04-vLvHbD1: the literal example the TOR names — a 100-sample window whose spread is
    /// under 0.1% of the mean converges; the same window just over the tolerance does not.
    #[test]
    fn test_is_converged_once_spread_under_tolerance() {
        let mut values = vec![1.0; 99];
        values.push(1.0005); // ~0.05% spread over the mean — under 0.1%
        assert!(is_converged(&values, &criterion(100, 0.1)));

        let mut not_yet = vec![1.0; 99];
        not_yet.push(1.002); // ~0.2% spread — over 0.1%
        assert!(!is_converged(&not_yet, &criterion(100, 0.1)));
    }

    /// Fewer samples than the window never converges — there's nothing to evaluate it over yet.
    #[test]
    fn test_is_converged_requires_a_full_window() {
        let values = vec![1.0; 50];
        assert!(!is_converged(&values, &criterion(100, 0.1)));
    }

    /// Only the trailing `window` samples matter — an earlier, wildly different value must not
    /// affect whether the *current* window has converged.
    #[test]
    fn test_is_converged_only_considers_the_trailing_window() {
        let mut values = vec![1000.0]; // one wild outlier before the window
        values.extend(vec![1.0; 100]);
        assert!(is_converged(&values, &criterion(100, 0.1)));
    }

    #[test]
    fn test_spread_percent_of_empty_is_none() {
        assert_eq!(spread_percent(&[]), None);
    }

    /// A quantity that oscillates around (or sits exactly at) zero — Cm is the common case —
    /// must still be able to converge. Before the `SPREAD_DENOMINATOR_FLOOR`, a zero mean made
    /// `spread_percent` return `None`, which `is_converged` treats as "not converged" forever,
    /// so such a quantity could never be marked Converged no matter how tightly it had settled.
    #[test]
    fn test_near_zero_mean_quantity_can_still_converge() {
        let mut values = vec![0.0; 99];
        values.push(1e-9); // tiny absolute spread, mean effectively zero
        assert!(
            is_converged(&values, &criterion(100, 1.0)),
            "a tightly-settled near-zero-mean quantity must be able to converge, not be stuck \
             forever on an undefined relative spread"
        );
    }

    /// A zero mean does not report `None` any more — it falls back to the absolute-spread floor
    /// instead of silently refusing to evaluate.
    #[test]
    fn test_spread_percent_of_zero_mean_values_is_some() {
        assert!(spread_percent(&[-1.0, 1.0]).is_some());
        assert_eq!(spread_percent(&[0.0, 0.0]), Some(0.0));
    }
}
