//! FAA-04: the validation and analysis report for a compliance claim (the pattern of AC 20-146A
//! for certification by analysis). It joins four parts made from the credibility record: the
//! model, the validation tests with their results against the acceptance criteria, the limits of
//! the model, and the analysis results with their uncertainty. A part with no data says so, and
//! a missing validation comparison is stated, never left out.

use crate::vv_report::NOT_PROVIDED;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FaaInputs {
    pub subject: String,
    pub generated_on: String,
    /// The compliance claim lines (`ComplianceLink::lines`); empty for none.
    pub compliance: Vec<String>,
    /// The model: ORION and solver versions, the turbulence model, the setup.
    pub model: Vec<String>,
    /// The validation basis the run cites (`None`: no validation comparison was done).
    pub validation_basis: Option<String>,
    /// The acceptability criteria with their pass or fail.
    pub criteria: Vec<String>,
    /// The validation ranges of the study (FAA-02), when set.
    pub validation_ranges: Vec<String>,
    /// The limitations and assumptions of the model, and the risks.
    pub limits: Vec<String>,
    /// The analysis results with their uncertainty.
    pub analysis: Vec<String>,
}

/// The four parts, in order.
pub const PARTS: [&str; 4] = [
    "The model",
    "Validation tests and results against the acceptance criteria",
    "Limits of the model",
    "Analysis results and their uncertainty",
];

/// What the report says when no validation comparison exists.
pub const NO_VALIDATION: &str = "No validation comparison was done for this run: it cites no \
    validation reference case, so the model is not shown to match test data here.";

fn bullets(lines: &[String]) -> String {
    if lines.is_empty() {
        NOT_PROVIDED.to_string()
    } else {
        lines
            .iter()
            .map(|l| format!("- {}", l.trim_start_matches("- ")))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn render(inputs: &FaaInputs) -> String {
    let mut out = String::from("# Validation and Analysis Report\n\n");
    out.push_str(
        "Pattern: AC 20-146A with Change 1 (certification by analysis). Made from the \
         credibility record; no manual assembly.\n\n",
    );
    out.push_str(&format!(
        "- Subject: {}\n- Date of this report: {}\n\n",
        inputs.subject, inputs.generated_on
    ));
    out.push_str("## Compliance claim\n\n");
    let claim: Vec<String> = inputs
        .compliance
        .iter()
        .filter(|l| !l.ends_with(':'))
        .cloned()
        .collect();
    if claim.is_empty() {
        out.push_str(
            "No compliance claim is linked to this run. Link it in the credibility record to \
             name the 14 CFR section and the plan item.\n\n",
        );
    } else {
        out.push_str(&bullets(&claim));
        out.push_str("\n\n");
    }
    let mut part = |n: usize, body: String| {
        out.push_str(&format!("## {n}. {}\n\n{body}\n\n", PARTS[n - 1]));
    };
    part(1, bullets(&inputs.model));
    let mut validation = Vec::new();
    match &inputs.validation_basis {
        Some(basis) => validation.push(format!("Validation basis: {basis}")),
        None => validation.push(NO_VALIDATION.to_string()),
    }
    validation.extend(inputs.criteria.iter().cloned());
    if inputs.criteria.is_empty() {
        validation.push("No acceptability criteria were set for this run.".to_string());
    }
    validation.extend(inputs.validation_ranges.iter().cloned());
    part(2, bullets(&validation));
    part(3, bullets(&inputs.limits));
    part(4, bullets(&inputs.analysis));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FAA-04: all four parts are present; a missing validation comparison is stated, not left
    /// out; a run with no link says so.
    #[test]
    fn test_faa_04_four_parts_and_a_stated_missing_validation() {
        let text = render(&FaaInputs {
            subject: "Run run-1".into(),
            generated_on: "2026-12-17".into(),
            model: vec!["ORION v0.1.0".into()],
            analysis: vec!["CD 0.0312 (numerical uncertainty 0.0004)".into()],
            ..Default::default()
        });
        for (i, part) in PARTS.iter().enumerate() {
            assert!(text.contains(&format!("## {}. {part}", i + 1)), "{part}");
        }
        assert!(text.contains(NO_VALIDATION), "{text}");
        assert!(text.contains("No compliance claim is linked"), "{text}");
        assert!(text.contains("CD 0.0312 (numerical uncertainty 0.0004)"));
        assert!(
            text.contains("Limits of the model\n\nNot provided."),
            "{text}"
        );
    }

    #[test]
    fn test_faa_04_a_linked_run_shows_the_claim_and_the_basis() {
        let text = render(&FaaInputs {
            compliance: vec![
                "Compliance claim:".into(),
                "- Regulation: 14 CFR 25.301(b)".into(),
            ],
            validation_basis: Some("Flat plate force coefficients".into()),
            criteria: vec!["PASS — CD within 2 % of 0.03: measured 0.0305".into()],
            ..Default::default()
        });
        assert!(text.contains("- Regulation: 14 CFR 25.301(b)"));
        assert!(text.contains("- Validation basis: Flat plate force coefficients"));
        assert!(text.contains("PASS — CD within 2 %"));
        assert!(!text.contains(NO_VALIDATION));
    }
}
