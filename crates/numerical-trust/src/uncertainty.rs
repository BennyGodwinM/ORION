//! NUM-09: the numerical uncertainty of a coefficient, from its three parts and how they are
//! combined.
//!
//! The parts are the discretization (mesh) uncertainty, the iterative uncertainty and the
//! time-step uncertainty. Following ASME V&V 20 (and the way `asme_vv20` combines the
//! validation parts), independent parts add as a root sum of squares:
//! `u_num = sqrt(u_mesh^2 + u_iter^2 + u_dt^2)`.
//!
//! - `u_mesh` is the fine-mesh Grid Convergence Index of the coefficient's mesh study (the
//!   relative `gci_fine21`) times the magnitude of the coefficient's value.
//! - `u_iter` is the iterative error estimate of the coefficient's force-coefficient history
//!   (NUM-02, `run_control::convergence_report::estimate_iterative_error`).
//! - `u_dt` is the time-step uncertainty of a time-step study (NUM-06, `time_step_study`: its
//!   fine time-step GCI times the value), given in absolute units when a caller has one.
//!
//! A part that was not estimated is *not provided*, never silently 0: the combined value is the
//! root sum of the parts that were, and `explanation` names each missing part. A coefficient with
//! no part at all has no combined value (`combined` is `None`).

use crate::study::QuantityResult;
use run_control::convergence_report::{estimate_iterative_error, IterativeError};

/// The three numerical-uncertainty parts, in the units of the coefficient (absolute). `None`
/// is a part that was not estimated.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NumericalUncertainty {
    /// The coefficient's value, which the relative mesh part is scaled by.
    pub value: f64,
    pub mesh: Option<f64>,
    pub iteration: Option<f64>,
    pub time_step: Option<f64>,
}

/// The parts, in the order the report names them.
const PARTS: [ui_text::Text; 3] = [
    ui_text::text!("numerical_trust.uncertainty.mesh"),
    ui_text::text!("numerical_trust.uncertainty.iteration"),
    ui_text::text!("numerical_trust.uncertainty.time_step"),
];

impl NumericalUncertainty {
    /// The mesh part from a relative fine-mesh GCI (a fraction, 0.018 = 1.8 %): `|value| * gci`.
    pub fn with_mesh_gci(mut self, gci_fine21: f64) -> Self {
        self.mesh =
            (gci_fine21.is_finite() && gci_fine21 >= 0.0).then(|| (self.value * gci_fine21).abs());
        self
    }

    /// The iterative part from the coefficient's history (oldest first).
    pub fn with_history(mut self, history: &[f64]) -> Self {
        self.iteration = estimate_iterative_error(history)
            .error()
            .filter(|e| e.is_finite());
        self
    }

    /// The time-step part, absolute, from a time-step study.
    pub fn with_time_step(mut self, u_dt: f64) -> Self {
        self.time_step = (u_dt.is_finite() && u_dt >= 0.0).then_some(u_dt);
        self
    }

    fn parts(&self) -> [Option<f64>; 3] {
        [self.mesh, self.iteration, self.time_step]
    }

    /// The root sum of squares of the parts that were estimated; `None` when none was.
    pub fn combined(&self) -> Option<f64> {
        let known: Vec<f64> = self.parts().into_iter().flatten().collect();
        (!known.is_empty()).then(|| known.iter().map(|u| u * u).sum::<f64>().sqrt())
    }

    /// How the application combined the parts, as one line: each part's value or `not
    /// estimated`, then the formula and the result.
    pub fn explanation(&self) -> String {
        let named: Vec<String> = PARTS
            .iter()
            .zip(self.parts())
            .map(|(name, u)| match u {
                Some(u) => format!("{name} {}", number(u)),
                None => ui_text::tr!("numerical_trust.uncertainty.not_estimated", name = name),
            })
            .collect();
        match self.combined() {
            Some(c) => {
                let squares: Vec<String> = self
                    .parts()
                    .into_iter()
                    .flatten()
                    .map(|u| format!("{}^2", number(u)))
                    .collect();
                ui_text::tr!(
                    "numerical_trust.uncertainty.u_num_sqrt",
                    named = named.join(", "),
                    squares = squares.join(" + "),
                    c = number(c)
                )
            }
            None => ui_text::tr!(
                "numerical_trust.uncertainty.no_part_was_estimated_so_unquantified",
                named = named.join(", ")
            ),
        }
    }
}

/// A number as written in the report and in the study table.
pub fn number(v: f64) -> String {
    if v != 0.0 && (v.abs() < 1e-4 || v.abs() >= 1e6) {
        format!("{v:.4e}")
    } else {
        let s = format!("{v:.6}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() || s == "-" {
            "0".to_string()
        } else {
            s.to_string()
        }
    }
}

/// The numerical uncertainty of the coefficient named `name` (`Cd`, `Cl`, `Cm`/`CmPitch`) whose
/// last value is `value`: the mesh part from the study's result for it, the iterative part from
/// `history`.
pub fn for_coefficient(
    value: f64,
    mesh_result: Option<&QuantityResult>,
    history: &[f64],
) -> NumericalUncertainty {
    let mut u = NumericalUncertainty {
        value,
        ..Default::default()
    };
    if let Some(r) = mesh_result {
        u = u.with_mesh_gci(r.gci.gci_fine21);
    }
    u.with_history(history)
}

/// Whether the iterative estimate of `history` is an estimate (and not "too short").
pub fn has_iterative_estimate(history: &[f64]) -> bool {
    !matches!(estimate_iterative_error(history), IterativeError::TooShort)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NUM-09: for a reference case with known parts, the combined uncertainty equals the hand
    /// calculation within 1 percent. Cd = 0.4, GCI 0.75 % gives u_mesh = 0.003; u_iter = 0.004
    /// (typed); u_dt = 0.012: sqrt(9e-6 + 16e-6 + 144e-6) = 0.013.
    #[test]
    fn test_num_09_combined_uncertainty_matches_a_hand_calculation() {
        let u = NumericalUncertainty {
            value: 0.4,
            iteration: Some(0.004),
            ..Default::default()
        }
        .with_mesh_gci(0.0075)
        .with_time_step(0.012);
        assert!((u.mesh.unwrap() - 0.003).abs() < 1e-12);
        let c = u.combined().unwrap();
        assert!((c - 0.013).abs() / 0.013 < 0.01, "{c}");
        let text = u.explanation();
        assert!(text.contains("mesh 0.003"), "{text}");
        assert!(text.contains("u_num = sqrt("), "{text}");
        assert!(text.contains("= 0.013"), "{text}");
    }

    /// NUM-09: a part that was not estimated is named as such and left out of the sum; with no
    /// part at all there is no value.
    #[test]
    fn test_num_09_missing_parts_are_named_and_never_counted_as_zero() {
        let u = NumericalUncertainty {
            value: 1.0,
            ..Default::default()
        }
        .with_mesh_gci(0.02);
        assert_eq!(u.combined(), Some(0.02));
        let text = u.explanation();
        assert!(text.contains("iteration not estimated"), "{text}");
        assert!(text.contains("time step not estimated"), "{text}");
        let none = NumericalUncertainty::default();
        assert_eq!(none.combined(), None);
        assert!(none.explanation().contains("unquantified"));
    }

    /// NUM-09: the iterative part comes from the history (a drifting signal gives a positive
    /// error), and a history too short to estimate gives no part.
    #[test]
    fn test_num_09_iterative_part_comes_from_the_history() {
        let drifting: Vec<f64> = (0..300).map(|i| 0.5 + 1e-4 * i as f64).collect();
        let u = NumericalUncertainty::default().with_history(&drifting);
        assert!(u.iteration.unwrap() > 0.0);
        let short = NumericalUncertainty::default().with_history(&[0.5, 0.5]);
        assert_eq!(short.iteration, None);
        assert!(!has_iterative_estimate(&[0.5, 0.5]));
    }

    #[test]
    fn number_formats_small_and_zero_values() {
        assert_eq!(number(0.0), "0");
        assert_eq!(number(0.0130), "0.013");
        assert_eq!(number(2.5e-6), "2.5000e-6");
    }
}
