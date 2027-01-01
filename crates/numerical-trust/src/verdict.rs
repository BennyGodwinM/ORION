//! The Pass/Fail verdict against a stated GCI tolerance, and the asymptotic-range check.
//! TOR-07-oj6yD5f.

use serde::{Deserialize, Serialize};

/// The asymptotic-range check passes when `GCI_32 / (r21^p · GCI_21)` is within this band of 1
/// (Roache: "approximately one"). A named, displayed constant — the band is shown next to the
/// check's result on screen, so a reviewer always sees what "Pass" meant.
pub const ASYMPTOTIC_BAND: f64 = 0.10;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub pass: bool,
    pub gci_percent: f64,
    pub tolerance_percent: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AsymptoticCheck {
    pub pass: bool,
    pub ratio: f64,
    pub band: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidTolerance;

impl std::fmt::Display for InvalidTolerance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            ui_text::tr!("numerical_trust.verdict.the_gci_tolerance_must_be_a")
        )
    }
}

/// Checks a tolerance the user typed: a finite percentage in (0, 100].
pub fn validate_tolerance(tolerance_percent: f64) -> Result<f64, InvalidTolerance> {
    if tolerance_percent.is_finite() && tolerance_percent > 0.0 && tolerance_percent <= 100.0 {
        Ok(tolerance_percent)
    } else {
        Err(InvalidTolerance)
    }
}

/// Pass when the fine-mesh GCI (a fraction) is at or below the stated tolerance (a percent).
/// (MSH-43: pass or fail against the user's tolerance.)
pub fn verdict(gci_fine21: f64, tolerance_percent: f64) -> Result<Verdict, InvalidTolerance> {
    let tolerance_percent = validate_tolerance(tolerance_percent)?;
    let gci_percent = gci_fine21 * 100.0;
    Ok(Verdict {
        pass: gci_percent.is_finite() && gci_percent <= tolerance_percent,
        gci_percent,
        tolerance_percent,
    })
}

pub fn asymptotic_range_check(asymptotic_ratio: f64) -> AsymptoticCheck {
    AsymptoticCheck {
        pass: asymptotic_ratio.is_finite() && (asymptotic_ratio - 1.0).abs() <= ASYMPTOTIC_BAND,
        ratio: asymptotic_ratio,
        band: ASYMPTOTIC_BAND,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-07-oj6yD5f: against a stated tolerance of 3 %, a 1.8 % GCI passes and a 3.4 % GCI
    /// fails; exactly 3 % passes (the tolerance is inclusive).
    #[test]
    fn test_tor_07_oj6yd5f_verdict_pass_and_fail_against_3_percent() {
        let pass = verdict(0.018, 3.0).unwrap();
        assert!(pass.pass);
        assert!((pass.gci_percent - 1.8).abs() < 1e-12);
        assert_eq!(pass.tolerance_percent, 3.0);

        assert!(!verdict(0.034, 3.0).unwrap().pass);
        assert!(verdict(0.03, 3.0).unwrap().pass);
    }

    /// MSH-43: the verdict on one measured GCI flips from pass to fail as soon as the
    /// tolerance the user sets is made smaller than the measured value.
    #[test]
    fn test_msh_43_verdict_flips_when_the_tolerance_drops_below_the_measured_value() {
        let measured = 0.0123; // 1.23 %
        for tolerance in [5.0, 2.0, 1.5, 1.24, 1.23] {
            assert!(verdict(measured, tolerance).unwrap().pass, "{tolerance}");
        }
        for tolerance in [1.22, 1.0, 0.5, 0.01] {
            assert!(!verdict(measured, tolerance).unwrap().pass, "{tolerance}");
        }
    }

    /// TOR-07-oj6yD5f: the asymptotic-range check passes inside the ±10 % band around 1 and
    /// fails outside it.
    #[test]
    fn test_tor_07_oj6yd5f_asymptotic_range_check_band() {
        let inside = asymptotic_range_check(1.02);
        assert!(inside.pass);
        assert_eq!(inside.band, ASYMPTOTIC_BAND);
        assert!(!asymptotic_range_check(1.35).pass);
        assert!(!asymptotic_range_check(0.7).pass);
        assert!(!asymptotic_range_check(f64::NAN).pass);
    }

    #[test]
    fn test_invalid_tolerance_is_rejected() {
        assert_eq!(verdict(0.01, 0.0), Err(InvalidTolerance));
        assert_eq!(verdict(0.01, -3.0), Err(InvalidTolerance));
        assert_eq!(verdict(0.01, f64::NAN), Err(InvalidTolerance));
        assert_eq!(verdict(0.01, 150.0), Err(InvalidTolerance));
    }
}
