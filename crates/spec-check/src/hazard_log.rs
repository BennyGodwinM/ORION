//! MIL-13: the hazard log for the result-integrity hazards of the application, after the hazard
//! analysis of MIL-STD-882E. Reads the table in `docs/hazard-log.md` and reports each hazard
//! without a severity, a likelihood, a software criticality index (SwCI), or a mitigating
//! requirement that exists in the specification and has a test in the traceability table.
//!
//! The SwCI is the 882E software criticality matrix (Table V) for the software control category
//! the log declares; the log's SwCI must equal the matrix value for its severity, so a severity
//! edited without the index is found.

use crate::check;
use crate::qualification_kit::traceability_status;

/// The severity categories of MIL-STD-882E.
pub const SEVERITIES: [&str; 4] = ["I", "II", "III", "IV"];
/// The probability levels of MIL-STD-882E (F is "eliminated").
pub const LIKELIHOODS: [&str; 6] = ["A", "B", "C", "D", "E", "F"];

/// The software criticality index for a software control category (1 autonomous ... 5 no safety
/// impact) and a severity (`I` to `IV`), after MIL-STD-882E Table V.
pub fn swci(control_category: u8, severity: &str) -> Option<u8> {
    let col = SEVERITIES.iter().position(|s| *s == severity)?;
    let row: [u8; 4] = match control_category {
        1 => [1, 1, 3, 4],
        2 => [1, 2, 3, 4],
        3 => [2, 3, 4, 4],
        4 => [3, 4, 4, 4],
        5 => [5, 5, 5, 5],
        _ => return None,
    };
    Some(row[col])
}

/// One hazard row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hazard {
    pub id: String,
    pub hazard: String,
    pub severity: String,
    pub likelihood: String,
    pub swci: String,
    pub mitigations: Vec<String>,
}

/// The software control category the log declares (`Software control category: 4`), if any.
pub fn declared_control_category(log: &str) -> Option<u8> {
    log.lines().find_map(|l| {
        l.trim()
            .strip_prefix("Software control category:")
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
    })
}

/// The hazards in the log (rows whose first cell is `HAZ-nn`).
pub fn parse(log: &str) -> Vec<Hazard> {
    let mut out = Vec::new();
    for line in log.lines() {
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
        if cells.len() != 6 || !cells[0].trim().starts_with("HAZ-") {
            continue;
        }
        let c: Vec<String> = cells.iter().map(|s| s.trim().to_string()).collect();
        out.push(Hazard {
            id: c[0].clone(),
            hazard: c[1].clone(),
            severity: c[2].clone(),
            likelihood: c[3].clone(),
            swci: c[4].clone(),
            mitigations: c[5]
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        });
    }
    out
}

/// The problems of the log: one line each, naming the hazard and the fix.
pub fn problems(log: &str, spec_text: &str, traceability_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let hazards = parse(log);
    if hazards.is_empty() {
        out.push("the log has no hazard rows. Add rows like '| HAZ-01 | ... |'.".to_string());
    }
    let category = declared_control_category(log);
    if category.is_none() {
        out.push(
            "the log does not declare its 'Software control category: <1-5>'. Add the line."
                .to_string(),
        );
    }
    let requirements = check(spec_text).requirements;
    let status = traceability_status(traceability_text);
    // The traceability rows with a non-empty test description.
    let has_test = |id: &str| {
        traceability_text.lines().any(|l| {
            let c: Vec<&str> = l.trim().trim_matches('|').split('|').collect();
            c.len() == 6 && c[0].trim() == id && !c[4].trim().is_empty() && !c[3].trim().is_empty()
        })
    };
    let mut seen = std::collections::HashSet::new();
    for h in &hazards {
        let id = &h.id;
        if !seen.insert(id.clone()) {
            out.push(format!("{id}: listed twice. Give each hazard its own ID."));
        }
        if h.hazard.is_empty() {
            out.push(format!(
                "{id}: no hazard description. Say how the result looks credible but is wrong."
            ));
        }
        if !SEVERITIES.contains(&h.severity.as_str()) {
            out.push(format!(
                "{id}: severity '{}' is not I, II, III or IV. Set it.",
                h.severity
            ));
        }
        if !LIKELIHOODS.contains(&h.likelihood.as_str()) {
            out.push(format!(
                "{id}: likelihood '{}' is not A to F. Set it.",
                h.likelihood
            ));
        }
        match (category.and_then(|c| swci(c, &h.severity)), h.swci.parse::<u8>()) {
            (Some(want), Ok(got)) if want == got => {}
            (Some(want), _) => out.push(format!(
                "{id}: software criticality index '{}' does not match the matrix value {want} for severity {} and control category {}. Fix the index.",
                h.swci,
                h.severity,
                category.unwrap_or(0)
            )),
            (None, _) => {}
        }
        if h.mitigations.is_empty() {
            out.push(format!(
                "{id}: no mitigating requirement. Name at least one requirement ID."
            ));
        }
        for m in &h.mitigations {
            if !requirements.iter().any(|r| &r.id == m) {
                out.push(format!(
                    "{id}: mitigating requirement {m} is not in the specification. Fix the ID."
                ));
            } else if !status.contains_key(m) || !has_test(m) {
                out.push(format!("{id}: mitigating requirement {m} has no test in the traceability table. Add its row."));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "| ID | Requirement | Pri | Pass criterion |\n| --- | --- | --- | --- |\n\
        | GEO-04 | Units. | P0 | 1000 mm. |\n| PHY-23 | Check. | P0 | Missing BC. |\n";
    const TRACE: &str = "| GEO-04 | P0 | 2 | U | 1000 mm part | Passing |\n| PHY-23 | P0 | 2 | U | Missing BC | Not started |\n";
    const HEAD: &str = "Software control category: 4 (influential)\n\n| ID | Hazard | Severity | Likelihood | SwCI | Mitigation |\n| --- | --- | --- | --- | --- | --- |\n";

    #[test]
    fn test_mil_13_matrix_gives_the_882e_index() {
        assert_eq!(swci(4, "I"), Some(3));
        assert_eq!(swci(4, "II"), Some(4));
        assert_eq!(swci(1, "I"), Some(1));
        assert_eq!(swci(5, "II"), Some(5));
        assert_eq!(swci(6, "I"), None);
        assert_eq!(swci(4, "V"), None);
    }

    #[test]
    fn test_mil_13_a_complete_log_has_no_problems() {
        let log = format!("{HEAD}| HAZ-01 | Unit scaled wrongly. | I | D | 3 | GEO-04, PHY-23 |\n");
        assert_eq!(problems(&log, SPEC, TRACE), Vec::<String>::new());
    }

    #[test]
    fn test_mil_13_each_missing_part_is_named() {
        let log = format!(
            "{HEAD}| HAZ-01 | x | | D | 3 | GEO-04 |\n| HAZ-02 | x | II | | 4 | GEO-04 |\n\
             | HAZ-03 | x | II | D | 3 | GEO-04 |\n| HAZ-04 | x | II | D | 4 | |\n\
             | HAZ-05 | x | II | D | 4 | NOPE-01 |\n"
        );
        let found = problems(&log, SPEC, TRACE).join("\n");
        assert!(found.contains("HAZ-01: severity"), "{found}");
        assert!(found.contains("HAZ-02: likelihood"), "{found}");
        assert!(
            found.contains(
                "HAZ-03: software criticality index '3' does not match the matrix value 4"
            ),
            "{found}"
        );
        assert!(
            found.contains("HAZ-04: no mitigating requirement"),
            "{found}"
        );
        assert!(
            found.contains("HAZ-05: mitigating requirement NOPE-01 is not in the specification"),
            "{found}"
        );
    }

    #[test]
    fn test_mil_13_a_mitigation_without_a_traceability_row_is_a_problem() {
        let log = format!("{HEAD}| HAZ-01 | x | II | D | 4 | PHY-23 |\n");
        assert!(problems(&log, SPEC, "")
            .iter()
            .any(|p| p.contains("has no test in the traceability table")));
    }
}
