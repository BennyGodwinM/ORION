//! FAA-03: the validation comparison of ASME V&V 20. The comparison error is `E = S - D` (the
//! CFD value minus the measured one). The validation uncertainty is the root sum of squares of
//! the numerical (`u_num`), input (`u_input`) and measurement (`u_D`) standard uncertainties:
//! `u_val = sqrt(u_num^2 + u_input^2 + u_D^2)`. The model-form error lies in `E +/- u_val`. When
//! `|E| <= u_val` the comparison cannot resolve a model error; when `|E| > u_val` it can, and
//! the error is reported as larger than the validation uncertainty.

/// The three standard uncertainties, in the units of the compared quantity (absolute). A part
/// that is not known is 0 and is named so in the statement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UncertaintyParts {
    pub numerical: f64,
    pub input: f64,
    pub measurement: f64,
}

impl UncertaintyParts {
    /// `u_val`, the root sum of squares of the three parts.
    pub fn validation_uncertainty(&self) -> f64 {
        (self.numerical.powi(2) + self.input.powi(2) + self.measurement.powi(2)).sqrt()
    }

    /// Whether every part is a finite, non-negative number.
    pub fn is_valid(&self) -> bool {
        [self.numerical, self.input, self.measurement]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
    }
}

/// The comparison of one simulated value with one measured value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comparison {
    /// `E = S - D`.
    pub error: f64,
    pub validation_uncertainty: f64,
    /// `|E| <= u_val`.
    pub within: bool,
}

impl Comparison {
    /// The statement the report gives.
    pub fn statement(&self) -> String {
        if self.within {
            format!(
                "The comparison error {} is within the validation uncertainty {}: the \
                 comparison cannot resolve a model error.",
                num(self.error),
                num(self.validation_uncertainty)
            )
        } else {
            format!(
                "The comparison error {} is larger than the validation uncertainty {}: the \
                 model error is between {} and {} in size.",
                num(self.error),
                num(self.validation_uncertainty),
                num(self.error.abs() - self.validation_uncertainty),
                num(self.error.abs() + self.validation_uncertainty)
            )
        }
    }
}

fn num(v: f64) -> String {
    format!("{v:.6}")
}

/// ASME V&V 20 comparison of `simulated` with `measured`.
pub fn compare(simulated: f64, measured: f64, parts: &UncertaintyParts) -> Comparison {
    let error = simulated - measured;
    let validation_uncertainty = parts.validation_uncertainty();
    Comparison {
        error,
        validation_uncertainty,
        within: error.abs() <= validation_uncertainty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FAA-03: for a reference data set with known parts, u_val equals the hand calculation.
    /// u_num 0.003, u_input 0.004, u_D 0.012: sqrt(9e-6 + 16e-6 + 144e-6) = sqrt(169e-6) = 0.013.
    #[test]
    fn test_faa_03_validation_uncertainty_matches_a_hand_calculation() {
        let parts = UncertaintyParts {
            numerical: 0.003,
            input: 0.004,
            measurement: 0.012,
        };
        assert!((parts.validation_uncertainty() - 0.013).abs() < 1e-9);
        // CFD 0.452, measured 0.45: E = 0.002 <= 0.013, within.
        let c = compare(0.452, 0.45, &parts);
        assert!((c.error - 0.002).abs() < 1e-12 && c.within);
        assert!(c.statement().contains("within the validation uncertainty"));
    }

    /// FAA-03: a comparison error larger than the validation uncertainty is reported as such,
    /// for either sign of the error.
    #[test]
    fn test_faa_03_a_larger_error_is_reported_as_larger() {
        let parts = UncertaintyParts {
            numerical: 0.003,
            input: 0.004,
            measurement: 0.012,
        };
        for simulated in [0.48, 0.42] {
            let c = compare(simulated, 0.45, &parts);
            assert!(!c.within, "{c:?}");
            let text = c.statement();
            assert!(
                text.contains("larger than the validation uncertainty"),
                "{text}"
            );
            // |E| = 0.03: the model error is between 0.03 - 0.013 and 0.03 + 0.013.
            assert!(text.contains("between 0.017000 and 0.043000"), "{text}");
        }
        assert!(!UncertaintyParts {
            numerical: -1.0,
            ..Default::default()
        }
        .is_valid());
    }
}
