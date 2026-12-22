//! VER-02: the traceability script. Lists the P0 requirements that no test in the suite cites
//! (pass criterion VER-02.1: "P0 requirements with no test in the suite equal 0").
//!
//! A P0 requirement is covered when the text of some test code names it: its ID (`PST-08`,
//! `pst_08`) in a test function name, a test's doc comment, or the test file's header. Test code
//! is a file under a `tests` folder, a file called `tests.rs` or `*_tests.rs`, or the part of any
//! source file from its first `#[cfg(test)]` (the check's own `p0_coverage.rs` files, which list
//! IDs, are skipped). The traceability table's `P0` rows are the list.

use std::collections::BTreeSet;
use std::path::Path;

/// The P0 requirement IDs of the traceability table (`| ID | P0 | ...` rows), sorted.
pub fn p0_ids(traceability: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    for line in traceability.lines() {
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
        if cells.len() >= 3 && crate::is_requirement_id(cells[0].trim()) && cells[1].trim() == "P0"
        {
            out.insert(cells[0].trim().to_string());
        }
    }
    out.into_iter().collect()
}

/// The test code of a source file (see the module comment), empty when it has none.
pub fn test_code<'a>(path: &str, text: &'a str) -> &'a str {
    let file = path.rsplit('/').next().unwrap_or(path);
    let whole = path.contains("/tests/") || file == "tests.rs" || file.ends_with("_tests.rs");
    if whole {
        text
    } else {
        text.find("#[cfg(test)]").map_or("", |at| &text[at..])
    }
}

/// Every test-code text under `root` (`.rs` files; `target` and hidden folders are skipped).
pub fn scan_tree(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if name != "target" && !name.starts_with('.') {
                    walk(&path, root, out);
                }
            } else if name.ends_with(".rs") && name != "p0_coverage.rs" {
                // This check's own files name every waived ID and must not count as tests of it.
                if let Ok(text) = std::fs::read_to_string(&path) {
                    let rel = path.strip_prefix(root).unwrap_or(&path);
                    // path-ok: a source file path relative to the repository, used to pick test code
                    let rel = format!("/{}", rel.to_string_lossy().replace('\\', "/"));
                    let code = test_code(&rel, &text);
                    if code.contains("#[test]") {
                        out.push(code.to_string());
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

/// Whether `text` names requirement `id` as `ID-NN` or `id_nn`, not as part of a longer number.
pub fn mentions(text: &str, id: &str) -> bool {
    let (prefix, number) = id.split_once('-').unwrap_or((id, ""));
    for sep in ['-', '_'] {
        let needle_upper = format!("{prefix}{sep}{number}");
        let needle_lower = needle_upper.to_lowercase();
        for needle in [needle_upper, needle_lower] {
            let mut from = 0;
            while let Some(at) = text[from..].find(&needle) {
                let start = from + at;
                let end = start + needle.len();
                let before = text[..start].chars().next_back();
                let after = text[end..].chars().next();
                // `ARC-07` is not in `PARC-07` or `ARC-070`.
                let word_before = before.is_some_and(|c| c.is_ascii_alphanumeric());
                let digit_after = after.is_some_and(|c| c.is_ascii_digit());
                if !word_before && !digit_after {
                    return true;
                }
                from = end;
            }
        }
    }
    false
}

/// The P0 requirements no test text names.
pub fn uncovered(p0: &[String], tests: &[String]) -> Vec<String> {
    p0.iter()
        .filter(|id| !tests.iter().any(|t| mentions(t, id)))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ver_02_p0_ids_come_from_the_p0_rows_only() {
        let table = "| ID | Pri | Ph | Test | Ref | Status |\n|---|---|---|---|---|---|\n\
                     | ARC-01 | P0 | 0 | A | x | In progress |\n| ARC-02 | P1 | 0 | A | x | Passing |\n\
                     | BAS-03 | P0 | 1 | A | x | Passing |\n";
        assert_eq!(p0_ids(table), ["ARC-01", "BAS-03"]);
    }

    #[test]
    fn test_ver_02_mentions_match_whole_ids_in_either_spelling() {
        assert!(mentions("fn test_arc_07_runs() {}", "ARC-07"));
        assert!(mentions("// ARC-07 against the solver", "ARC-07"));
        assert!(!mentions("fn test_arc_070_runs() {}", "ARC-07"));
        assert!(!mentions("fn test_sparc_07() {}", "ARC-07"));
        assert!(!mentions("ARC-0", "ARC-07"));
    }

    #[test]
    fn test_ver_02_only_test_code_counts() {
        let src = "// ARC-07 in a doc comment of production code\nfn f() {}\n#[cfg(test)]\nmod tests { // BAS-03\n #[test] fn t() {} }";
        let code = test_code("/crates/app/src/x.rs", src);
        assert!(mentions(code, "BAS-03") && !mentions(code, "ARC-07"));
        assert_eq!(test_code("/crates/app/src/y.rs", "fn f() {}"), "");
        assert_eq!(
            test_code("/crates/app/tests/z.rs", "ARC-07 #[test]"),
            "ARC-07 #[test]"
        );
    }

    #[test]
    fn test_ver_02_an_uncited_requirement_is_listed() {
        let p0 = vec!["ARC-01".to_string(), "ARC-02".to_string()];
        let tests = vec!["fn test_arc_01_a() {} #[test]".to_string()];
        assert_eq!(uncovered(&p0, &tests), ["ARC-02"]);
    }
}
