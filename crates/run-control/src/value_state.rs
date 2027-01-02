//! MON-08: the convergence state of each plotted value (a field's residual, a force
//! coefficient): converged, not converged, or diverging, judged on its latest samples against
//! the criterion the user set for it.
//!
//! A residual is converged once its latest value is at or under its target, so a run that
//! reaches the target shows converged in that same iteration. It is diverging when it is
//! growing: over the last [`GROWTH_WINDOW`] iterations it rose in at least
//! [`GROWTH_RISES`] of the steps and ended at least [`GROWTH_FACTOR`] times where the window
//! started, or it is [`JUMP_FACTOR`] times the lowest value of the last [`JUMP_WINDOW`]
//! iterations, or it is not a number. A steady growth of 5 percent per iteration is caught
//! within 10 iterations of its start, a faster one sooner.
//!
//! A coefficient is converged once its spread over the criterion's window is under the
//! criterion's tolerance (`convergence::spread_percent`), and diverging when it is not a number
//! or grows the same way a residual does in magnitude.

use crate::convergence::spread_percent;

pub const GROWTH_WINDOW: usize = 10;
pub const GROWTH_RISES: usize = 8;
pub const GROWTH_FACTOR: f64 = 1.5;
pub const JUMP_WINDOW: usize = 20;
pub const JUMP_FACTOR: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueState {
    Converged,
    NotConverged,
    Diverging,
}

impl ValueState {
    pub fn label(self) -> &'static str {
        match self {
            ValueState::Converged => ui_text::tr!("run_control.value_state.converged"),
            ValueState::NotConverged => ui_text::tr!("run_control.value_state.not_converged"),
            ValueState::Diverging => ui_text::tr!("run_control.value_state.diverging"),
        }
    }
}

/// Whether the (positive) values in `history`, oldest first, are growing (see the module doc).
fn growing(history: &[f64]) -> bool {
    let Some(&last) = history.last() else {
        return false;
    };
    if !last.is_finite() {
        return true;
    }
    if history.len() > GROWTH_WINDOW {
        let w = &history[history.len() - GROWTH_WINDOW - 1..];
        let rises = w.windows(2).filter(|p| p[1] > p[0]).count();
        if rises >= GROWTH_RISES && w[0] > 0.0 && last >= GROWTH_FACTOR * w[0] {
            return true;
        }
    }
    let tail = &history[history.len().saturating_sub(JUMP_WINDOW)..];
    let low = tail.iter().cloned().fold(f64::INFINITY, f64::min);
    tail.len() > 1 && low > 0.0 && last >= JUMP_FACTOR * low
}

/// A residual's state: `history` is its values, oldest first; `target` the residual it must
/// reach (`None` when no target is set: then it is never converged, only not converged or
/// diverging).
pub fn residual_state(history: &[f64], target: Option<f64>) -> ValueState {
    if growing(history) {
        return ValueState::Diverging;
    }
    match (history.last(), target) {
        (Some(&v), Some(t)) if v <= t => ValueState::Converged,
        _ => ValueState::NotConverged,
    }
}

/// A coefficient's state: converged when the spread of its last `window` values is under
/// `tolerance_percent` (`None`: no criterion set, so never converged).
pub fn coefficient_state(history: &[f64], criterion: Option<(f64, usize)>) -> ValueState {
    let magnitudes: Vec<f64> = history[history.len().saturating_sub(JUMP_WINDOW + 1)..]
        .iter()
        .map(|v| v.abs())
        .collect();
    if growing(&magnitudes) {
        return ValueState::Diverging;
    }
    match criterion {
        Some((tolerance, window)) if window > 0 && history.len() >= window => {
            match spread_percent(&history[history.len() - window..]) {
                Some(s) if s < tolerance => ValueState::Converged,
                _ => ValueState::NotConverged,
            }
        }
        _ => ValueState::NotConverged,
    }
}

/// The residual target of `field` from the case's targets: velocity components for `U`,
/// pressure for `p`/`p_rgh`, the turbulence target for turbulence fields; `None` for any other
/// field (energy, species), which has no target until the user sets one.
pub fn default_target(field: &str, targets: &crate::residual::ResidualTargets) -> Option<f64> {
    match field {
        "Ux" | "Uy" | "Uz" | "U" => Some(targets.u),
        "p" | "p_rgh" => Some(targets.p),
        "k" | "epsilon" | "omega" | "nuTilda" | "v2" | "f" => Some(targets.turbulence),
        _ => None,
    }
    // Full-app test item 3: a field the case's residualControl leaves out has no target.
    .filter(|t| crate::residual::ResidualTargets::is_judged(*t))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MON-08: a scripted converging log (residuals falling by 10 % per iteration from 1)
    /// shows not converged until the iteration whose residual first reaches the 1e-4 target,
    /// and converged in that same iteration; it is never diverging on the way.
    #[test]
    fn test_mon_08_converging_log_shows_converged_in_the_same_iteration() {
        let target = 1e-4;
        let log: Vec<f64> = (0..200).map(|i| 0.9f64.powi(i)).collect();
        let first = log.iter().position(|v| *v <= target).unwrap();
        for i in 0..log.len() {
            let state = residual_state(&log[..=i], Some(target));
            let want = if i >= first {
                ValueState::Converged
            } else {
                ValueState::NotConverged
            };
            assert_eq!(state, want, "iteration {i}");
        }
    }

    /// MON-08: scripted diverging logs: after 50 falling iterations the residual grows by 5 %,
    /// 20 % or 100 % per iteration; each shows diverging within 20 iterations of the growth
    /// starting, and not before it starts. Noisy but falling residuals are never diverging.
    #[test]
    fn test_mon_08_growing_residuals_show_diverging_within_20_iterations() {
        for rate in [1.05, 1.2, 2.0] {
            let mut log: Vec<f64> = (0..50).map(|i| 0.95f64.powi(i)).collect();
            let start = log.len();
            let mut v = *log.last().unwrap();
            for _ in 0..40 {
                v *= rate;
                log.push(v);
            }
            for i in 0..start {
                assert_ne!(
                    residual_state(&log[..=i], Some(1e-6)),
                    ValueState::Diverging
                );
            }
            let flagged = (start..log.len())
                .find(|&i| residual_state(&log[..=i], Some(1e-6)) == ValueState::Diverging)
                .unwrap();
            assert!(
                flagged - start < 20,
                "rate {rate}: after {}",
                flagged - start + 1
            );
        }
        // Falling with noise (every third iteration up by 30 %).
        let mut v = 1.0;
        let noisy: Vec<f64> = (0..300)
            .map(|i| {
                v *= if i % 3 == 0 { 1.3 } else { 0.8 };
                v
            })
            .collect();
        for i in 0..noisy.len() {
            assert_ne!(
                residual_state(&noisy[..=i], None),
                ValueState::Diverging,
                "{i}"
            );
        }
        assert_eq!(
            residual_state(&[1e-3, f64::NAN], Some(1.0)),
            ValueState::Diverging
        );
    }

    /// MON-08: a coefficient settles under its tolerance (converged), has no criterion (not
    /// converged), or blows up (diverging).
    #[test]
    fn test_mon_08_coefficient_states() {
        let settled: Vec<f64> = (0..200).map(|i| 0.5 + 0.1 * 0.9f64.powi(i)).collect();
        assert_eq!(
            coefficient_state(&settled, Some((0.1, 100))),
            ValueState::Converged
        );
        assert_eq!(coefficient_state(&settled, None), ValueState::NotConverged);
        assert_eq!(
            coefficient_state(&settled[..50], Some((0.1, 100))),
            ValueState::NotConverged
        );
        let mut blowing = settled.clone();
        let mut v = 0.5;
        for _ in 0..15 {
            v *= 1.3;
            blowing.push(v);
        }
        assert_eq!(
            coefficient_state(&blowing, Some((0.1, 100))),
            ValueState::Diverging
        );
        let t = crate::residual::ResidualTargets::default();
        assert_eq!(default_target("Uy", &t), Some(t.u));
        assert_eq!(default_target("omega", &t), Some(t.turbulence));
        assert_eq!(default_target("h", &t), None);
    }
}
