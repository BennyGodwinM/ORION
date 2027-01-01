//! MIL-02: a study's intended use and its acceptability criteria. A criterion is a quantity, a
//! tolerance and the tolerance's unit — for example "CD within 2 % of 0.0300". The credibility
//! record shows pass or fail for each, with the measured value, and names every failed one.
//!
//! The measured value of a force coefficient is its mean over the last 10 % of the run's
//! force-coefficient samples (at least the last one): the settled value the convergence report
//! (NUM-01) also judges.

use run_control::force_coeffs::{find_force_coeffs_file, read_force_coeffs_samples};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The quantities a criterion can be set on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    Cl,
    Cd,
    Cm,
}

impl Quantity {
    pub const ALL: [Quantity; 3] = [Quantity::Cl, Quantity::Cd, Quantity::Cm];

    pub fn label(self) -> &'static str {
        match self {
            Quantity::Cl => "CL",
            Quantity::Cd => "CD",
            // not-ui-text: coefficient symbol
            Quantity::Cm => "Cm",
        }
    }
}

/// How a criterion's tolerance is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToleranceUnit {
    /// Percent of the reference value.
    PercentOfReference,
    /// In the quantity's own unit (a coefficient: dimensionless).
    Absolute,
}

impl ToleranceUnit {
    pub const ALL: [ToleranceUnit; 2] =
        [ToleranceUnit::PercentOfReference, ToleranceUnit::Absolute];

    pub fn label(self) -> &'static str {
        match self {
            ToleranceUnit::PercentOfReference => {
                ui_text::tr!("numerical_trust.criteria.of_reference")
            }
            ToleranceUnit::Absolute => "absolute",
        }
    }
}

/// One acceptability criterion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Criterion {
    pub quantity: Quantity,
    pub reference: f64,
    pub tolerance: f64,
    pub unit: ToleranceUnit,
}

impl Criterion {
    /// "CD within 2 % of 0.03" / "CL within 0.01 of 0.45".
    pub fn describe(&self) -> String {
        match self.unit {
            ToleranceUnit::PercentOfReference => ui_text::tr!(
                "numerical_trust.criteria.within_of",
                label = self.quantity.label(),
                tolerance = number(self.tolerance),
                reference = number(self.reference)
            ),
            ToleranceUnit::Absolute => ui_text::tr!(
                "numerical_trust.criteria.within_of_2",
                label = self.quantity.label(),
                tolerance = number(self.tolerance),
                reference = number(self.reference)
            ),
        }
    }

    /// The largest allowed difference from the reference.
    pub fn allowed(&self) -> f64 {
        match self.unit {
            ToleranceUnit::PercentOfReference => self.tolerance / 100.0 * self.reference.abs(),
            ToleranceUnit::Absolute => self.tolerance,
        }
    }

    /// The criterion judged against the run's measured coefficients.
    pub fn judge(&self, measured: Option<&Measured>) -> CriterionResult {
        let value = measured.map(|m| m.get(self.quantity));
        CriterionResult {
            criterion: self.clone(),
            measured: value,
            pass: value.map(|v| (v - self.reference).abs() <= self.allowed() * (1.0 + 1e-12)),
        }
    }
}

fn number(v: f64) -> String {
    let r: f64 = format!("{v:.6e}").parse().unwrap_or(v);
    r.to_string()
}

/// The run's settled force coefficients.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub cl: f64,
    pub cd: f64,
    pub cm: f64,
}

impl Measured {
    pub fn get(&self, q: Quantity) -> f64 {
        match q {
            Quantity::Cl => self.cl,
            Quantity::Cd => self.cd,
            Quantity::Cm => self.cm,
        }
    }
}

/// The measured coefficients of the run in `case_dir`: the mean of the last 10 % of its
/// force-coefficient samples. `None` when the case wrote none.
pub fn measured_coefficients(case_dir: &Path) -> Option<Measured> {
    let samples = read_force_coeffs_samples(&find_force_coeffs_file(case_dir)?)?;
    if samples.is_empty() {
        return None;
    }
    let n = ((samples.len() as f64 * 0.1).ceil() as usize).clamp(1, samples.len());
    let tail = &samples[samples.len() - n..];
    let mean = |f: fn(&run_control::force_coeffs::ForceCoeffSample) -> f64| {
        tail.iter().map(f).sum::<f64>() / n as f64
    };
    Some(Measured {
        cl: mean(|s| s.cl),
        cd: mean(|s| s.cd),
        cm: mean(|s| s.cm),
    })
}

/// A criterion and its outcome.
#[derive(Clone, Debug, PartialEq)]
pub struct CriterionResult {
    pub criterion: Criterion,
    pub measured: Option<f64>,
    /// `None` when there is no measured value to judge.
    pub pass: Option<bool>,
}

impl CriterionResult {
    /// "PASS — CD within 2 % of 0.03: measured 0.0305".
    pub fn line(&self) -> String {
        let verdict = match self.pass {
            Some(true) => "PASS",
            Some(false) => "FAIL",
            None => ui_text::tr!("numerical_trust.criteria.not_judged"),
        };
        match self.measured {
            Some(m) => ui_text::tr!(
                "numerical_trust.criteria.measured",
                verdict = verdict,
                describe = self.criterion.describe(),
                m = number(m)
            ),
            None => ui_text::tr!(
                "numerical_trust.criteria.the_run_wrote_no_force_coefficients",
                verdict = verdict,
                describe = self.criterion.describe()
            ),
        }
    }
}

/// The study's intended use and criteria, as stored with the project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Acceptability {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub intended_use: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<Criterion>,
}

impl Acceptability {
    pub fn is_empty(&self) -> bool {
        self.intended_use.trim().is_empty() && self.criteria.is_empty()
    }

    pub fn judge(&self, measured: Option<&Measured>) -> Vec<CriterionResult> {
        self.criteria.iter().map(|c| c.judge(measured)).collect()
    }

    /// The report lines: intended use, a summary ("2 of 3 criteria pass; failed: CD …"), then
    /// one line per criterion.
    pub fn report_lines(&self, measured: Option<&Measured>) -> Vec<String> {
        let mut lines = vec![ui_text::tr!(
            "numerical_trust.criteria.intended_use",
            intended_use = if self.intended_use.trim().is_empty() {
                ui_text::tr!("numerical_trust.criteria.not_stated")
            } else {
                self.intended_use.trim()
            }
        )];
        let results = self.judge(measured);
        if results.is_empty() {
            lines.push(
                ui_text::tr!("numerical_trust.criteria.acceptability_criteria_none_set")
                    .to_string(),
            );
            return lines;
        }
        let passed = results.iter().filter(|r| r.pass == Some(true)).count();
        let failed: Vec<String> = results
            .iter()
            .filter(|r| r.pass == Some(false))
            .map(|r| {
                ui_text::tr!(
                    "numerical_trust.criteria.measured_2",
                    describe = r.criterion.describe(),
                    number = r.measured.map(number).unwrap_or_default()
                )
            })
            .collect();
        let mut summary = ui_text::tr!(
            "numerical_trust.criteria.acceptability_criteria_of_pass",
            passed = passed,
            results = results.len()
        );
        if !failed.is_empty() {
            summary.push_str(&ui_text::tr!(
                "numerical_trust.criteria.failed",
                failed = failed.join("; ")
            ));
        }
        summary.push('.');
        lines.push(summary);
        lines.extend(results.iter().map(|r| format!("- {}", r.line())));
        lines
    }
}

/// Reads a criterion typed into the form: reference and tolerance as text. Each problem names
/// its field and the fix.
pub fn parse_criterion(
    quantity: Quantity,
    reference: &str,
    tolerance: &str,
    unit: ToleranceUnit,
) -> Result<Criterion, Vec<(CriterionField, String)>> {
    let mut errors = Vec::new();
    let reference_value = reference
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite());
    if reference_value.is_none() {
        errors.push((
            CriterionField::Reference,
            ui_text::tr!("numerical_trust.criteria.enter_the_reference_value_as_a").to_string(),
        ));
    }
    let tolerance_value = tolerance
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0);
    if tolerance_value.is_none() {
        errors.push((
            CriterionField::Tolerance,
            ui_text::tr!("numerical_trust.criteria.enter_the_tolerance_as_a_number").to_string(),
        ));
    }
    if let (Some(r), ToleranceUnit::PercentOfReference) = (reference_value, unit) {
        if r == 0.0 {
            errors.push((
                CriterionField::Reference,
                ui_text::tr!("numerical_trust.criteria.a_percent_tolerance_needs_a_reference")
                    .to_string(),
            ));
        }
    }
    match (reference_value, tolerance_value, errors.is_empty()) {
        (Some(reference), Some(tolerance), true) => Ok(Criterion {
            quantity,
            reference,
            tolerance,
            unit,
        }),
        _ => Err(errors),
    }
}

/// The form fields a criterion error belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriterionField {
    Reference,
    Tolerance,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn criterion(q: Quantity, reference: f64, tolerance: f64, unit: ToleranceUnit) -> Criterion {
        Criterion {
            quantity: q,
            reference,
            tolerance,
            unit,
        }
    }

    /// MIL-02 acceptance: a study with 3 criteria, of which 1 is set to fail, shows 2 pass and
    /// 1 fail; the record names the failed criterion and its measured value.
    #[test]
    fn test_mil_02_three_criteria_one_failing_shows_two_pass_one_fail() {
        let measured = Measured {
            cl: 0.452,
            cd: 0.0312,
            cm: -0.021,
        };
        let a = Acceptability {
            intended_use: "Cruise drag of the baseline wing for trade studies".to_string(),
            criteria: vec![
                criterion(Quantity::Cl, 0.45, 2.0, ToleranceUnit::PercentOfReference),
                criterion(Quantity::Cd, 0.0300, 2.0, ToleranceUnit::PercentOfReference),
                criterion(Quantity::Cm, -0.02, 0.005, ToleranceUnit::Absolute),
            ],
        };
        let results = a.judge(Some(&measured));
        assert_eq!(
            results.iter().map(|r| r.pass).collect::<Vec<_>>(),
            vec![Some(true), Some(false), Some(true)]
        );
        let lines = a.report_lines(Some(&measured));
        assert_eq!(
            lines[0],
            "Intended use: Cruise drag of the baseline wing for trade studies"
        );
        assert_eq!(
            lines[1],
            "Acceptability criteria: 2 of 3 pass; failed: CD within 2 % of 0.03 (measured \
             0.0312)."
        );
        assert_eq!(lines[3], "- FAIL — CD within 2 % of 0.03: measured 0.0312");
    }

    #[test]
    fn test_mil_02_no_force_coefficients_is_not_judged_and_says_why() {
        let a = Acceptability {
            intended_use: String::new(),
            criteria: vec![criterion(
                Quantity::Cd,
                0.03,
                2.0,
                ToleranceUnit::PercentOfReference,
            )],
        };
        let lines = a.report_lines(None);
        assert_eq!(lines[0], "Intended use: not stated");
        assert!(
            lines[1].starts_with("Acceptability criteria: 0 of 1 pass"),
            "{lines:?}"
        );
        assert!(lines[2].starts_with("- NOT JUDGED"), "{lines:?}");
    }

    #[test]
    fn test_mil_02_the_form_names_each_bad_field() {
        let errors = parse_criterion(Quantity::Cd, "abc", "-1", ToleranceUnit::PercentOfReference)
            .unwrap_err();
        assert_eq!(
            errors.iter().map(|(f, _)| *f).collect::<Vec<_>>(),
            vec![CriterionField::Reference, CriterionField::Tolerance]
        );
        let errors =
            parse_criterion(Quantity::Cd, "0", "2", ToleranceUnit::PercentOfReference).unwrap_err();
        assert!(errors[0].1.contains("absolute"));
        assert!(parse_criterion(Quantity::Cd, "0", "0.001", ToleranceUnit::Absolute).is_ok());
    }

    /// The measured value is the mean of the last 10 % of a real-format forceCoeffs file.
    #[test]
    fn test_mil_02_measured_coefficients_from_an_openfoam_11_file() {
        let dir = std::env::temp_dir().join(format!("orion-mil02-{}", std::process::id()));
        let out = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&out).unwrap();
        let mut text = String::from("# Time Cm Cd Cl Cl(f) Cl(r)\n");
        for i in 1..=100 {
            let cd = if i > 90 { 0.03 } else { 0.5 };
            text.push_str(&format!("{i} -0.02 {cd} 0.45 0.2 0.25\n"));
        }
        std::fs::write(out.join("forceCoeffs.dat"), text).unwrap();
        let m = measured_coefficients(&dir).unwrap();
        assert!((m.cd - 0.03).abs() < 1e-12, "{m:?}");
        assert!((m.cl - 0.45).abs() < 1e-12);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
