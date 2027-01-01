//! FAA-01: the link from a run to the compliance claim it supports — the 14 CFR section and
//! paragraph, the means of compliance (analysis), the certification plan or compliance checklist
//! item, and a short statement of what the result shows. The link goes into the credibility
//! record (NUM-15), the V&V report (MIL-01) and the evidence package (MIL-06) as the same lines.
//! A run with no link shows no compliance claim.

use serde::{Deserialize, Serialize};

/// The means of compliance the application records. Analysis is what a CFD result is; the field
/// stays text so a program that names it otherwise (for example "similarity") can say so.
pub const DEFAULT_MEANS: &str = "analysis";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplianceLink {
    /// The 14 CFR section and paragraph, for example `14 CFR 25.301(b)`.
    pub section: String,
    /// The means of compliance; empty reads as `analysis`.
    #[serde(default)]
    pub means: String,
    /// The certification plan or compliance checklist item.
    pub plan_item: String,
    /// What the result shows, in a sentence.
    pub statement: String,
}

impl ComplianceLink {
    /// A link names a section; one with an empty section is no link.
    pub fn is_empty(&self) -> bool {
        self.section.trim().is_empty()
    }

    /// What is missing from a link that has a section: the plan item and the statement are
    /// required, so a half-filled link is refused by name.
    pub fn problem(&self) -> Option<String> {
        if self.section.trim().is_empty() {
            return Some(
                ui_text::tr!("numerical_trust.compliance.enter_the_14_cfr_section_and").into(),
            );
        }
        if self.plan_item.trim().is_empty() {
            return Some(
                ui_text::tr!("numerical_trust.compliance.enter_the_certification_plan_or").into(),
            );
        }
        if self.statement.trim().is_empty() {
            return Some(
                ui_text::tr!("numerical_trust.compliance.enter_a_short_statement_of_what").into(),
            );
        }
        None
    }

    /// The report lines every output shows, under one heading. No link, no lines.
    pub fn lines(&self) -> Vec<String> {
        if self.is_empty() {
            return Vec::new();
        }
        let means = if self.means.trim().is_empty() {
            DEFAULT_MEANS
        } else {
            self.means.trim()
        };
        vec![
            ui_text::tr!("numerical_trust.compliance.compliance_claim").to_string(),
            ui_text::tr!(
                "numerical_trust.compliance.regulation",
                section = self.section.trim()
            ),
            ui_text::tr!(
                "numerical_trust.compliance.means_of_compliance",
                means = means
            ),
            ui_text::tr!(
                "numerical_trust.compliance.plan_item",
                plan_item = self.plan_item.trim()
            ),
            ui_text::tr!(
                "numerical_trust.compliance.statement",
                statement = self.statement.trim()
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> ComplianceLink {
        ComplianceLink {
            section: "14 CFR 25.301(b)".into(),
            means: String::new(),
            plan_item: "CP-4.2 Wing loads".into(),
            statement: "The limit lift of the wing is 2.5 g within 2 percent.".into(),
        }
    }

    /// FAA-01: a link names the section, the plan item and the statement; a link with no
    /// section shows nothing.
    #[test]
    fn test_faa_01_lines_name_the_claim_and_an_empty_link_shows_none() {
        let lines = link().lines();
        assert_eq!(lines[0], "Compliance claim:");
        assert!(lines.iter().any(|i| i == "- Regulation: 14 CFR 25.301(b)"));
        assert!(lines.iter().any(|i| i == "- Means of compliance: analysis"));
        assert!(lines.iter().any(|i| i == "- Plan item: CP-4.2 Wing loads"));
        assert!(ComplianceLink::default().lines().is_empty());
        assert!(link().problem().is_none());
    }

    #[test]
    fn test_faa_01_a_half_filled_link_names_what_to_enter() {
        let mut l = link();
        l.plan_item.clear();
        assert!(l
            .problem()
            .unwrap()
            .contains("plan or compliance checklist"));
        l.plan_item = "x".into();
        l.statement = " ".into();
        assert!(l.problem().unwrap().contains("statement"));
        assert!(ComplianceLink::default()
            .problem()
            .unwrap()
            .contains("14 CFR"));
    }
}
