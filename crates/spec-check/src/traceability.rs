//! VER-12: "The project shall keep a traceability table from each requirement to its test and
//! its code module."
//!
//! For every requirement row of `docs/traceability-table.md` this finds, in `crates/`:
//!
//! - its tests: each `#[test]` function named for it (`test_pst_08_...`), or whose `///` doc
//!   comment names it, and each test function of a test file whose `//!` header names it;
//! - its code modules: each source file whose code before the inline test module names it.
//!
//! `cargo run -p spec-check -- traceability` writes the result as `docs/traceability-tests.md`.
//! A development tool; it is not part of the shipped application.

use crate::qualification_kit::test_is_for;
use std::collections::BTreeSet;
use std::path::Path;

/// Files that name requirement IDs as data. Each counts only for the requirement it implements,
/// so that its lists do not become tests or modules of every ID it names.
const ID_LISTS: [(&str, &str); 5] = [
    ("crates/spec-check/src/p0_coverage.rs", "VER-02"),
    ("crates/spec-check/tests/p0_coverage.rs", "VER-02"),
    ("crates/spec-check/src/traceability.rs", "VER-12"),
    ("crates/spec-check/tests/traceability.rs", "VER-12"),
    ("crates/spec-check/src/qualification_kit.rs", "FAA-09"),
];

/// One requirement with what was found for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub status: String,
    /// `file::fn_name`, file relative to the repository root.
    pub tests: Vec<String>,
    /// Source files relative to the repository root.
    pub modules: Vec<String>,
}

impl Row {
    /// Whether the row's status is `Passing`, with or without a note after it.
    pub fn is_passing(&self) -> bool {
        self.status.starts_with("Passing")
    }

    /// What the row lacks, `None` when it has both a test and a code module.
    pub fn gap(&self) -> Option<&'static str> {
        match (self.tests.is_empty(), self.modules.is_empty()) {
            (true, true) => Some("no test and no code module"),
            (true, false) => Some("no test"),
            (false, true) => Some("no code module"),
            (false, false) => None,
        }
    }
}

/// The requirement rows (`| ID | Pri | Ph | Test | Ref | Status |`) as (ID, status).
pub fn requirement_rows(table: &str) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    table
        .lines()
        .filter(|l| l.trim().starts_with('|'))
        .map(crate::cells)
        .filter(|c| c.len() == 6 && crate::is_requirement_id(&c[0]))
        .filter(|c| seen.insert(c[0].clone()))
        .map(|c| (c[0].clone(), c[5].clone()))
        .collect()
}

/// Every requirement ID `text` names, by the rule of [`crate::p0_coverage::mentions`], in one
/// pass over the text.
fn ids_in(text: &str) -> BTreeSet<String> {
    let b = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_alphanumeric() {
            i += 1;
        }
        let word = &b[start..i];
        let one_case =
            word.iter().all(u8::is_ascii_uppercase) || word.iter().all(u8::is_ascii_lowercase);
        if !(2..=4).contains(&word.len()) || !one_case || !matches!(b.get(i), Some(b'-' | b'_')) {
            continue;
        }
        let digits = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            out.insert(format!(
                "{}-{}",
                text[start..i].to_ascii_uppercase(),
                &text[i + 1..i + 1 + digits]
            ));
        }
    }
    out
}

/// Each `#[test]` function of a source file, with the IDs its `///` doc comment names.
fn test_fns(text: &str) -> Vec<(String, BTreeSet<String>)> {
    let mut out = Vec::new();
    let mut doc = String::new();
    let mut is_test = false;
    let mut in_attribute = false;
    for line in text.lines() {
        let t = line.trim();
        if in_attribute {
            in_attribute = !t.ends_with(']');
        } else if let Some(comment) = t.strip_prefix("///") {
            doc.push_str(comment);
            doc.push('\n');
        } else if t.starts_with("#[") {
            is_test |= t.starts_with("#[test]") || t.starts_with("#[tokio::test");
            // An attribute that goes on over the next lines.
            in_attribute = !t.contains(']');
        } else if t.starts_with("//") {
            continue;
        } else {
            let item = t
                .strip_prefix("pub ")
                .unwrap_or(t)
                .trim_start_matches("async ");
            if let (true, Some(rest)) = (is_test, item.strip_prefix("fn ")) {
                let name = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                out.push((name, ids_in(&doc)));
            }
            doc.clear();
            is_test = false;
        }
    }
    out
}

fn is_test_file(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path);
    path.contains("/tests/") || file == "tests.rs" || file.ends_with("_tests.rs")
}

/// The part of a source file before its inline test module. A `#[cfg(test)]` on a single item or
/// on a `mod x;` line does not end the product code: some files have one near the top.
fn product_code(text: &str) -> &str {
    let mut test_attribute = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with("#[cfg(test)]") || t.starts_with("#[cfg(all(test") {
            test_attribute = Some(at);
        } else if !t.starts_with("#[") && !t.starts_with("//") {
            let inline_module =
                (t.starts_with("mod ") || t.starts_with("pub mod ")) && t.ends_with('{');
            if let (Some(start), true) = (test_attribute, inline_module) {
                return &text[..start];
            }
            test_attribute = None;
        }
        at += line.len();
    }
    text
}

/// Maps the table's requirements to the tests and modules of `files` (path relative to the
/// repository root with forward slashes, text).
pub fn build(table: &str, files: &[(String, String)]) -> Vec<Row> {
    let mut rows: Vec<Row> = requirement_rows(table)
        .into_iter()
        .map(|(id, status)| Row {
            id,
            status,
            tests: Vec::new(),
            modules: Vec::new(),
        })
        .collect();
    for (path, text) in files {
        let only = ID_LISTS.iter().find(|(p, _)| p == path).map(|(_, id)| *id);
        let test_file = is_test_file(path);
        let header = if test_file {
            let lines: Vec<&str> = text
                .lines()
                .filter_map(|l| l.trim().strip_prefix("//!"))
                .collect();
            ids_in(&lines.join("\n"))
        } else {
            BTreeSet::new()
        };
        let module = if test_file {
            BTreeSet::new()
        } else {
            ids_in(product_code(text))
        };
        let tests = test_fns(text);
        for row in &mut rows {
            if only.is_some_and(|id| id != row.id) {
                continue;
            }
            if module.contains(&row.id) {
                row.modules.push(path.clone());
            }
            let in_header = header.contains(&row.id);
            for (name, doc) in &tests {
                if in_header || doc.contains(&row.id) || test_is_for(name, &row.id) {
                    row.tests.push(format!("{path}::{name}"));
                }
            }
        }
    }
    rows
}

/// The `.rs` files under `root/crates`, sorted, as [`build`] takes them (`target` and hidden
/// folders are skipped).
pub fn read_tree(root: &Path) -> std::io::Result<Vec<(String, String)>> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if name != "target" && !name.starts_with('.') {
                    walk(&path, root, out)?;
                }
            } else if name.ends_with(".rs") {
                let text = std::fs::read_to_string(&path)?;
                let rel = path.strip_prefix(root).unwrap_or(&path);
                // path-ok: a source file path relative to the repository, shown in the table
                out.push((rel.to_string_lossy().replace('\\', "/"), text));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(&root.join("crates"), root, &mut out)?;
    out.sort();
    Ok(out)
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// The first `shown` items and how many more there are.
fn some_of(items: &[String], shown: usize) -> String {
    let mut out = items
        .iter()
        .take(shown)
        .map(|s| format!("`{}`", cell(s)))
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > shown {
        out.push_str(&format!(" and {} more", items.len() - shown));
    }
    out
}

/// The rows as Markdown. The same rows give the same text.
pub fn render(rows: &[Row]) -> String {
    let count = |f: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| f(r)).count();
    let not_started = |r: &Row| r.status.starts_with("Not started");
    let mut md = format!(
        "# ORION Requirement-to-Test Traceability\n\n\
         Generated by `cargo run -p spec-check -- traceability --out docs/traceability-tests.md` \
         from `docs/traceability-table.md` and the source tree. Do not edit by hand.\n\n\
         - Requirements: {}\n\
         - With a test: {}\n\
         - With a code module: {}\n\
         - With a test and a code module: {}\n\
         - With neither: {} ({} of them Not started)\n\
         - With no test only: {} ({} of them Not started)\n\
         - With no code module only: {} ({} of them Not started)\n\n\
         | ID | Status | Tests | Code modules |\n| --- | --- | --- | --- |\n",
        rows.len(),
        count(&|r| !r.tests.is_empty()),
        count(&|r| !r.modules.is_empty()),
        count(&|r| r.gap().is_none()),
        count(&|r| r.gap() == Some("no test and no code module")),
        count(&|r| r.gap() == Some("no test and no code module") && not_started(r)),
        count(&|r| r.gap() == Some("no test")),
        count(&|r| r.gap() == Some("no test") && not_started(r)),
        count(&|r| r.gap() == Some("no code module")),
        count(&|r| r.gap() == Some("no code module") && not_started(r)),
    );
    for r in rows {
        let tests = if r.tests.is_empty() {
            "none".to_string()
        } else {
            let names: Vec<String> = r
                .tests
                .iter()
                .map(|t| t.rsplit("::").next().unwrap_or(t).to_string())
                .collect();
            format!("{}: {}", r.tests.len(), some_of(&names, 3))
        };
        let modules = if r.modules.is_empty() {
            "none".to_string()
        } else {
            some_of(&r.modules, 4)
        };
        md.push_str(&format!(
            "| {} | {} | {tests} | {modules} |\n",
            r.id,
            cell(&r.status)
        ));
    }
    md.push_str("\n## Requirements with no test or no code module\n\n");
    let mut any = false;
    for r in rows {
        if let Some(gap) = r.gap() {
            md.push_str(&format!("- {} ({}): {gap}\n", r.id, r.status));
            any = true;
        }
    }
    if !any {
        md.push_str("None.\n");
    }
    md
}
