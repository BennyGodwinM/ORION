//! VER-11: "Each requirement in this document shall have a unique ID, a priority, and a test."
//!
//! Reads the requirement tables of `docs/requirements-specification.md` (every Markdown table
//! whose header is `| ID | Requirement | Pri | Pass criterion |`) and reports each duplicate ID,
//! missing or unknown priority, missing requirement text and missing pass criterion, by line.
//! A development tool (`cargo run -p spec-check`, and `cargo test -p spec-check` in CI); it is
//! not part of the shipped application.

pub mod dependency_scan;
pub mod hazard_log;
pub mod install_size;
pub mod p0_coverage;
pub mod qualification_kit;
pub mod release_docs;
pub mod traceability;

/// The priorities the specification defines.
pub const PRIORITIES: [&str; 3] = ["P0", "P1", "P2"];

/// One requirement row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub id: String,
    pub text: String,
    pub priority: String,
    pub pass_criterion: String,
    /// 1-based line in the document.
    pub line: usize,
}

/// One thing wrong with the document, by line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// The result of checking a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub requirements: Vec<Requirement>,
    pub problems: Vec<Problem>,
}

/// Splits a table row into its cells (`\|` is a literal pipe inside a cell).
fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|');
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => out.push(std::mem::take(&mut cell).trim().to_string()),
            _ => cell.push(c),
        }
    }
    out.push(cell.trim().to_string());
    out
}

/// Whether `s` looks like a requirement ID: 2–4 capital letters, '-', digits.
pub fn is_requirement_id(s: &str) -> bool {
    let Some((prefix, number)) = s.split_once('-') else {
        return false;
    };
    (2..=4).contains(&prefix.len())
        && prefix.chars().all(|c| c.is_ascii_uppercase())
        && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

fn is_requirement_header(cells: &[String]) -> bool {
    cells.len() == 4
        && cells[0] == "ID"
        && cells[1] == "Requirement"
        && (cells[2] == "Pri" || cells[2] == "Priority")
        && cells[3] == "Pass criterion"
}

/// Checks the specification text.
pub fn check(text: &str) -> Report {
    let mut report = Report::default();
    let mut in_table = false;
    let mut first_seen: std::collections::HashMap<String, usize> = Default::default();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            in_table = false;
            continue;
        }
        let row = cells(trimmed);
        if is_requirement_header(&row) {
            in_table = true;
            continue;
        }
        if !in_table
            || row
                .iter()
                .all(|c| c.chars().all(|ch| ch == '-' || ch == ':'))
        {
            continue;
        }
        let problem = |message: String| Problem {
            line: number,
            message,
        };
        let id = row[0].clone();
        if !is_requirement_id(&id) {
            report.problems.push(problem(format!(
                "'{id}' is not a requirement ID (like ARC-01). Give the row an ID."
            )));
            continue;
        }
        if row.len() != 4 {
            report.problems.push(problem(format!(
                "{id} has {} columns, not 4. Escape a '|' inside the text as '\\|'.",
                row.len()
            )));
            continue;
        }
        let requirement = Requirement {
            id: id.clone(),
            text: row[1].clone(),
            priority: row[2].clone(),
            pass_criterion: row[3].clone(),
            line: number,
        };
        if let Some(first) = first_seen.get(&id) {
            report.problems.push(problem(format!(
                "{id} is a duplicate ID (first used on line {first}). Give this requirement a new ID."
            )));
        } else {
            first_seen.insert(id.clone(), number);
        }
        if requirement.text.is_empty() {
            report
                .problems
                .push(problem(format!("{id} has no requirement text. Write it.")));
        }
        if requirement.priority.is_empty() {
            report
                .problems
                .push(problem(format!("{id} has no priority. Set P0, P1 or P2.")));
        } else if !PRIORITIES.contains(&requirement.priority.as_str()) {
            report.problems.push(problem(format!(
                "{id} has the priority '{}', which is not P0, P1 or P2. Use one of those.",
                requirement.priority
            )));
        }
        if requirement.pass_criterion.is_empty() {
            report.problems.push(problem(format!(
                "{id} has no pass criterion. Say how a test shows it is met."
            )));
        }
        report.requirements.push(requirement);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "| ID | Requirement | Pri | Pass criterion |\n| --- | --- | --- | --- |\n";

    #[test]
    fn test_clean_table_passes() {
        let text = format!(
            "# Spec\n\n{HEADER}| ARC-01 | It shall run. | P0 | It runs. |\n| ARC-02 | Pipe \\| ok. | P2 | Yes. |\n"
        );
        let report = check(&text);
        assert_eq!(report.problems, vec![]);
        assert_eq!(report.requirements.len(), 2);
        assert_eq!(report.requirements[1].text, "Pipe | ok.");
    }

    #[test]
    fn test_duplicate_missing_priority_and_missing_criterion_are_found() {
        let text = format!(
            "{HEADER}| ARC-01 | A. | P0 | T. |\n| ARC-01 | B. | P1 | T. |\n| ARC-03 | C. |  | T. |\n| ARC-04 | D. | P0 |  |\n| ARC-05 | E. | High | T. |\n"
        );
        let report = check(&text);
        let lines: Vec<(usize, &str)> = report
            .problems
            .iter()
            .map(|p| (p.line, p.message.as_str()))
            .collect();
        assert_eq!(
            lines,
            vec![
                (4, "ARC-01 is a duplicate ID (first used on line 3). Give this requirement a new ID."),
                (5, "ARC-03 has no priority. Set P0, P1 or P2."),
                (6, "ARC-04 has no pass criterion. Say how a test shows it is met."),
                (7, "ARC-05 has the priority 'High', which is not P0, P1 or P2. Use one of those."),
            ]
        );
    }

    #[test]
    fn test_wrong_column_count_and_bad_id() {
        let text = format!("{HEADER}| ARC-01 | A | b | P0 | T. |\n| arc1 | A. | P0 | T. |\n");
        let report = check(&text);
        assert_eq!(report.problems.len(), 2);
        assert!(report.problems[0].message.contains("5 columns"));
        assert!(report.problems[1].message.contains("not a requirement ID"));
    }

    #[test]
    fn test_other_tables_are_ignored() {
        let text = "| Phase | Scope |\n| --- | --- |\n| 1 | x |\n";
        assert_eq!(check(text), Report::default());
    }
}
