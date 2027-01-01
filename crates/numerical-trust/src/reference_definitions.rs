//! NUM-20: the written definition of every reference case, and the check that reads them.
//!
//! The definitions live in `docs/verification/reference-cases.toml` and are embedded in the
//! binary. Each case names an open data source, a citation, the quantity compared, the
//! tolerance with its unit, and the basis of the tolerance. [`check_phase`] is the script that
//! reads the definitions of one phase and lists every field that is blank.

use serde::Deserialize;

/// The definitions file, embedded so the binary needs no docs folder.
pub const DEFINITIONS_TOML: &str = include_str!("../../../docs/verification/reference-cases.toml");

/// Phases a reference case can belong to, as written in `docs/implementation-plan.md`.
pub const PHASES: &[&str] = &["0", "1", "2", "3", "4", "5", "6", "7", "8a", "8b", "9"];

/// The five fields NUM-20 requires, in the order the report lists them.
pub const REQUIRED_FIELDS: [&str; 5] = [
    "open_data_source",
    "citation",
    "quantity",
    "tolerance",
    "tolerance_basis",
];

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ReferenceCaseDefinition {
    pub id: String,
    pub name: String,
    /// The first column of the section 7.1 catalogue row this entry covers, if any.
    pub catalogue_row: String,
    pub phases: Vec<String>,
    pub open_data_source: String,
    pub citation: String,
    pub quantity: String,
    pub tolerance: Option<f64>,
    pub tolerance_unit: String,
    pub tolerance_basis: String,
    pub requirement_ids: Vec<String>,
    /// A note when the specification gives no number or a source needs a check.
    pub review: String,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    case: Vec<ReferenceCaseDefinition>,
}

/// The fields of one case that are blank, and how many of the 5 are filled.
#[derive(Clone, Debug, PartialEq)]
pub struct CaseCheck {
    pub id: String,
    pub name: String,
    pub missing: Vec<&'static str>,
}

impl CaseCheck {
    pub fn filled(&self) -> usize {
        REQUIRED_FIELDS.len() - self.missing.len()
    }
}

/// The result of reading the definitions of one phase.
#[derive(Clone, Debug, PartialEq)]
pub struct PhaseReport {
    pub phase: Option<String>,
    pub cases: Vec<CaseCheck>,
}

impl PhaseReport {
    pub fn is_complete(&self) -> bool {
        self.cases.iter().all(|c| c.missing.is_empty())
    }
    /// Percent of the required fields that are filled, over every case (100 when no case).
    pub fn percent_filled(&self) -> f64 {
        let total = self.cases.len() * REQUIRED_FIELDS.len();
        if total == 0 {
            return 100.0;
        }
        let filled: usize = self.cases.iter().map(CaseCheck::filled).sum();
        100.0 * filled as f64 / total as f64
    }
}

pub fn parse(text: &str) -> Result<Vec<ReferenceCaseDefinition>, String> {
    toml::from_str::<File>(text).map(|f| f.case).map_err(|e| {
        ui_text::tr!(
            "numerical_trust.reference_definitions.the_reference_case_definitions_are_not",
            message = e.message()
        )
    })
}

/// The definitions embedded in the binary.
pub fn embedded() -> Result<Vec<ReferenceCaseDefinition>, String> {
    parse(DEFINITIONS_TOML)
}

pub fn is_known_phase(phase: &str) -> bool {
    PHASES.contains(&phase)
}

fn blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// The required fields of one case that are blank. The tolerance counts as filled only with a
/// finite number that is not negative and a unit.
pub fn missing_fields(case: &ReferenceCaseDefinition) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if blank(&case.open_data_source) {
        missing.push("open_data_source");
    }
    if blank(&case.citation) {
        missing.push("citation");
    }
    if blank(&case.quantity) {
        missing.push("quantity");
    }
    let tolerance_ok = case.tolerance.is_some_and(|t| t.is_finite() && t >= 0.0);
    if !tolerance_ok || blank(&case.tolerance_unit) {
        missing.push("tolerance");
    }
    if blank(&case.tolerance_basis) {
        missing.push("tolerance_basis");
    }
    missing
}

/// Reads the definitions of the cases of `phase` (every case when `phase` is `None`).
pub fn check_phase(cases: &[ReferenceCaseDefinition], phase: Option<&str>) -> PhaseReport {
    let checks = cases
        .iter()
        .filter(|c| phase.is_none_or(|p| c.phases.iter().any(|x| x == p)))
        .map(|c| CaseCheck {
            id: c.id.clone(),
            name: c.name.clone(),
            missing: missing_fields(c),
        })
        .collect();
    PhaseReport {
        phase: phase.map(str::to_string),
        cases: checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_file(rel: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(rel);
        std::fs::read_to_string(path).unwrap()
    }

    /// NUM-20.1: all 5 fields are filled for 100 percent of the cases, for every phase.
    #[test]
    fn test_num_20_every_case_has_all_five_fields_in_every_phase() {
        let cases = embedded().unwrap();
        assert!(!cases.is_empty());
        for phase in PHASES {
            let report = check_phase(&cases, Some(phase));
            for c in &report.cases {
                assert!(c.missing.is_empty(), "{} lacks {:?}", c.id, c.missing);
            }
            assert_eq!(report.percent_filled(), 100.0);
        }
        assert!(check_phase(&cases, None).is_complete());
        let mut ids: Vec<_> = cases.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), cases.len(), "case ids must be unique");
        for c in &cases {
            assert!(!c.phases.is_empty(), "{} has no phase", c.id);
            assert!(!c.requirement_ids.is_empty(), "{} has no requirement", c.id);
            assert!(c.phases.iter().all(|p| is_known_phase(p)), "{}", c.id);
        }
    }

    /// NUM-20.2: every row of the section 7.1 catalogue has a definition, so a new row
    /// without one fails here.
    #[test]
    fn test_num_20_every_catalogue_row_has_a_definition() {
        let plan = repo_file("docs/implementation-plan.md");
        let section = plan
            .split("### 7.1 Reference Case Catalogue")
            .nth(1)
            .and_then(|s| s.split("### 7.2").next())
            .unwrap();
        let rows: Vec<String> = section
            .lines()
            .filter(|l| l.starts_with("| "))
            .map(|l| {
                l.trim_matches('|')
                    .split('|')
                    .next()
                    .unwrap()
                    .trim()
                    .to_string()
            })
            .filter(|n| n != "Reference case" && !n.starts_with("---"))
            .collect();
        assert_eq!(rows.len(), 21, "the catalogue has 21 rows");
        let cases = embedded().unwrap();
        for row in &rows {
            assert!(
                cases.iter().any(|c| &c.catalogue_row == row),
                "catalogue row '{row}' has no definition"
            );
        }
    }

    /// NUM-20: the Section 13 cases the requirement names are defined for Phase 8a or 8b.
    #[test]
    fn test_num_20_section_13_cases_are_defined() {
        let cases = embedded().unwrap();
        for (id, adv) in [
            ("propeller", "ADV-18"),
            ("ramp-inlet", "ADV-10"),
            ("nozzle", "ADV-11"),
            ("store-separation", "ADV-26"),
            ("flexible-flap", "ADV-28"),
        ] {
            let c = cases.iter().find(|c| c.id == id).unwrap_or_else(|| {
                panic!("case {id} is not defined");
            });
            assert!(c.requirement_ids.iter().any(|r| r == adv), "{id}");
            assert!(c.missing_none(), "{id}");
        }
    }

    impl ReferenceCaseDefinition {
        fn missing_none(&self) -> bool {
            missing_fields(self).is_empty()
        }
    }

    /// NUM-20: a blank field is reported by name, and a missing tolerance unit counts.
    #[test]
    fn test_num_20_blank_field_is_reported() {
        let text = r#"
[[case]]
id = "a"
name = "A"
phases = ["6"]
open_data_source = "  "
citation = "C"
quantity = "Q"
tolerance = 1.0
tolerance_unit = ""
tolerance_basis = ""
requirement_ids = ["X-1"]

[[case]]
id = "b"
name = "B"
phases = ["6"]
open_data_source = "S"
citation = "C"
quantity = "Q"
tolerance = 0
tolerance_unit = "cases"
tolerance_basis = "B"
requirement_ids = ["X-2"]
"#;
        let cases = parse(text).unwrap();
        let report = check_phase(&cases, Some("6"));
        assert!(!report.is_complete());
        assert_eq!(
            report.cases[0].missing,
            vec!["open_data_source", "tolerance", "tolerance_basis"]
        );
        assert!(
            report.cases[1].missing.is_empty(),
            "a tolerance of 0 is filled"
        );
        assert!((report.percent_filled() - 70.0).abs() < 1e-9);
        assert!(check_phase(&cases, Some("5")).cases.is_empty());
        assert!(parse("[[case]\nid=").is_err());
    }
}
