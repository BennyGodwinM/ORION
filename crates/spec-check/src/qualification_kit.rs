//! FAA-09: the tool qualification kit. For each of the 4 functions whose results are used for
//! compliance (force and moment integration, the convergence report, the mesh convergence study,
//! and the validation comparison) the kit holds the tool operational requirements (the
//! specification rows that define the function, with their pass criteria), the test cases that
//! check them, and the latest result of each test case from a `cargo test` run (VER-02).
//!
//! The layout follows the tool qualification data of RTCA DO-330 (tool operational
//! requirements, verification cases and procedures, verification results). The kit is made from
//! the specification, the traceability table and the source tree, so it cannot drift from them:
//! a function with no requirement, no test case, or no result is reported as a problem.
//! A development tool (`cargo run -p spec-check -- qualification-kit`); the kit it writes ships
//! with a release.

use crate::{check, Requirement};
use std::collections::HashMap;
use std::path::Path;

/// One function of the application whose results are used for compliance.
pub struct FunctionSpec {
    pub name: &'static str,
    /// What the function does, in one sentence.
    pub summary: &'static str,
    /// The specification rows that are its tool operational requirements.
    pub requirements: &'static [&'static str],
    /// Test-function name prefixes that belong to the function but carry no requirement ID
    /// (tests written under a task ID before the requirement IDs were used in names).
    pub extra_test_prefixes: &'static [&'static str],
}

/// The 4 functions of FAA-09.
pub const FUNCTIONS: [FunctionSpec; 4] = [
    FunctionSpec {
        name: "Force and moment integration",
        summary: "Integrates surface pressure and shear into forces and moments, per patch and \
                  for the whole model, in a chosen axis system about a chosen moment centre.",
        requirements: &["PST-04", "PST-08", "MIL-09", "MIL-11"],
        extra_test_prefixes: &[],
    },
    FunctionSpec {
        name: "Convergence report",
        summary: "Decides whether a run converged, with the drift of each monitored quantity, \
                  and suggests the start of the averaging window.",
        requirements: &["NUM-01", "NUM-02", "NUM-07"],
        extra_test_prefixes: &[],
    },
    FunctionSpec {
        name: "Mesh convergence study",
        summary: "Runs a case on 3 or more refinements and gives the Richardson extrapolation, \
                  the observed order, and the Grid Convergence Index, with the numerical \
                  uncertainty.",
        requirements: &["MSH-39", "MSH-40", "NUM-09"],
        extra_test_prefixes: &["test_tor_07_m4g4len_"],
    },
    FunctionSpec {
        name: "Validation comparison",
        summary: "Loads measured data and gives the difference to the result, the validation \
                  uncertainty (ASME V&V 20), and whether the case is inside its validated range.",
        requirements: &["NUM-12", "MIL-12", "FAA-02", "FAA-03"],
        extra_test_prefixes: &[],
    },
];

/// A test function found in the source tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestCase {
    pub name: String,
    pub file: String,
}

/// What a `cargo test` run said about a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Passed,
    Ignored,
    Failed,
}

impl Outcome {
    fn label(self) -> &'static str {
        match self {
            Outcome::Passed => "passed",
            Outcome::Ignored => "ignored (opt-in, needs a real solver)",
            Outcome::Failed => "FAILED",
        }
    }
}

/// The test functions in one source file: every `fn` that follows a `#[test]` attribute.
pub fn scan_source(text: &str, file: &str) -> Vec<TestCase> {
    let mut out = Vec::new();
    let mut after_attr = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("#[test]") || t.starts_with("#[tokio::test") {
            after_attr = true;
            continue;
        }
        if after_attr {
            if let Some(rest) = t
                .strip_prefix("fn ")
                .or_else(|| t.strip_prefix("pub fn "))
                .or_else(|| t.strip_prefix("async fn "))
            {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                out.push(TestCase {
                    name,
                    file: file.to_string(),
                });
                after_attr = false;
            } else if !t.starts_with("#[") && !t.is_empty() && !t.starts_with("//") {
                after_attr = false;
            }
        }
    }
    out
}

/// Every test function under `root` (`.rs` files; `target` and hidden folders are skipped).
pub fn scan_tree(root: &Path) -> Vec<TestCase> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<TestCase>) {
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
            } else if name.ends_with(".rs") {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    let rel = path.strip_prefix(root).unwrap_or(&path);
                    // path-ok: a source file path relative to the repository, shown in the kit table
                    let rel = rel.to_string_lossy().replace('\\', "/");
                    out.extend(scan_source(&text, &rel));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

/// The outcome of each test in the output of `cargo test` (`test <path> ... ok`), keyed by the
/// last segment of the test path. A name that occurs twice keeps the worse outcome.
pub fn parse_results(text: &str) -> HashMap<String, Outcome> {
    let mut out: HashMap<String, Outcome> = HashMap::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("test ") else {
            continue;
        };
        let Some((path, verdict)) = rest.split_once(" ... ") else {
            continue;
        };
        let outcome = match verdict
            .split_whitespace()
            .next()
            .map(|v| v.trim_end_matches(','))
        {
            Some("ok") => Outcome::Passed,
            Some("ignored") => Outcome::Ignored,
            Some("FAILED") => Outcome::Failed,
            _ => continue,
        };
        let name = path.rsplit("::").next().unwrap_or(path).to_string();
        out.entry(name)
            .and_modify(|o| *o = (*o).max(outcome))
            .or_insert(outcome);
    }
    out
}

/// Whether the test `name` checks requirement `id` (`PST-08` is `test_pst_08_...`, `real_pst_08_`
/// or `pst_08_...`).
pub fn test_is_for(name: &str, id: &str) -> bool {
    let id = id.to_lowercase().replace('-', "_");
    let bare = name
        .strip_prefix("test_")
        .or_else(|| name.strip_prefix("real_"))
        .unwrap_or(name);
    bare.starts_with(&format!("{id}_"))
}

/// The status of each requirement in the traceability table (`| ID | Pn | Ph | Test | Ref |
/// Status |` rows).
pub fn traceability_status(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
        if cells.len() == 6 && crate::is_requirement_id(cells[0].trim()) {
            out.insert(cells[0].trim().to_string(), cells[5].trim().to_string());
        }
    }
    out
}

/// The test cases of one function, with the requirement each checks (`None` for an extra prefix).
pub fn cases_for<'a>(
    function: &FunctionSpec,
    tests: &'a [TestCase],
) -> Vec<(Option<&'static str>, &'a TestCase)> {
    let mut out = Vec::new();
    for t in tests {
        if let Some(id) = function
            .requirements
            .iter()
            .find(|id| test_is_for(&t.name, id))
        {
            out.push((Some(*id), t));
        } else if function
            .extra_test_prefixes
            .iter()
            .any(|p| t.name.starts_with(p))
        {
            out.push((None, t));
        }
    }
    out
}

/// What is missing from the kit: a requirement not in the specification, a function with no test
/// case, or (when `results` is given) a function with no test result.
pub fn problems(
    spec_text: &str,
    tests: &[TestCase],
    results: Option<&HashMap<String, Outcome>>,
) -> Vec<String> {
    let reqs: Vec<Requirement> = check(spec_text).requirements;
    let mut out = Vec::new();
    for f in &FUNCTIONS {
        for id in f.requirements {
            if !reqs.iter().any(|r| r.id == *id) {
                out.push(format!(
                    "{}: requirement {id} is not in the specification. Fix the function's \
                     requirement list in spec-check's qualification_kit.rs.",
                    f.name
                ));
            }
        }
        let cases = cases_for(f, tests);
        if cases.is_empty() {
            out.push(format!(
                "{}: no test case found. Name a test for one of its requirements.",
                f.name
            ));
        } else if let Some(results) = results {
            if !cases.iter().any(|(_, t)| results.contains_key(&t.name)) {
                out.push(format!(
                    "{}: none of its test cases is in the test results. Run `cargo test \
                     --workspace --no-fail-fast` and pass its output with --results.",
                    f.name
                ));
            }
        }
    }
    out
}

/// The kit as Markdown.
pub fn render(
    spec_text: &str,
    traceability_text: &str,
    tests: &[TestCase],
    results: Option<&HashMap<String, Outcome>>,
    version: &str,
) -> String {
    let reqs = check(spec_text).requirements;
    let status = traceability_status(traceability_text);
    let mut md = String::new();
    md.push_str(&format!(
        "# ORION v{version} tool qualification kit\n\n\
         This kit supports an applicant who uses ORION results for compliance and wants to \
         show that the tool does what its requirements say (the pattern of RTCA DO-330, tool \
         qualification data). It covers the 4 functions whose results are used for compliance. \
         ORION is a ground analysis tool and is not airborne software. The kit does not qualify \
         the tool for any program; the applicant decides the tool qualification level with the \
         certification authority.\n\n\
         It is made from `docs/requirements-specification.md`, `docs/traceability-table.md` and \
         the test functions in `crates/`, by `cargo run -p spec-check -- qualification-kit`. \
         Each test result is the result of that test in the `cargo test` run named below.\n\n"
    ));
    md.push_str(&match results {
        Some(r) => format!("Test run: {} test results read.\n\n", r.len()),
        None => "Test run: none given. The result of each test case is 'not run' until the kit \
                 is made with `--results <cargo test output>`.\n\n"
            .to_string(),
    });
    md.push_str("## Summary\n\n| Function | Requirements | Test cases | Passed | Failed | Not run |\n| --- | --- | --- | --- | --- | --- |\n");
    let mut detail = String::new();
    for f in &FUNCTIONS {
        let cases = cases_for(f, tests);
        let outcome = |t: &TestCase| results.and_then(|r| r.get(&t.name)).copied();
        let passed = cases
            .iter()
            .filter(|(_, t)| outcome(t) == Some(Outcome::Passed))
            .count();
        let failed = cases
            .iter()
            .filter(|(_, t)| outcome(t) == Some(Outcome::Failed))
            .count();
        let not_run = cases
            .iter()
            .filter(|(_, t)| outcome(t).is_none() || outcome(t) == Some(Outcome::Ignored))
            .count();
        md.push_str(&format!(
            "| {} | {} | {} | {passed} | {failed} | {not_run} |\n",
            f.name,
            f.requirements.len(),
            cases.len()
        ));
        detail.push_str(&format!("## {}\n\n{}\n\n", f.name, f.summary));
        detail.push_str("### Tool operational requirements\n\n");
        for id in f.requirements {
            match reqs.iter().find(|r| r.id == *id) {
                Some(r) => detail.push_str(&format!(
                    "- **{id}** ({}; status: {}): {}\n  - Pass criterion: {}\n",
                    r.priority,
                    status
                        .get(*id)
                        .map(String::as_str)
                        .unwrap_or("not in the traceability table"),
                    r.text,
                    r.pass_criterion
                )),
                None => detail.push_str(&format!("- **{id}**: not in the specification.\n")),
            }
        }
        detail.push_str("\n### Test cases and results\n\n");
        if cases.is_empty() {
            detail.push_str("No test case found.\n");
        } else {
            detail.push_str(
                "Procedure: `cargo test --workspace --no-fail-fast`; tests marked opt-in run \
                 with their `ORION_*` variable set, against the real solver.\n\n\
                 | Test case | Checks | File | Result |\n| --- | --- | --- | --- |\n",
            );
            for (id, t) in &cases {
                let result = match outcome(t) {
                    Some(o) => o.label(),
                    None => "not run",
                };
                detail.push_str(&format!(
                    "| `{}` | {} | `{}` | {result} |\n",
                    t.name,
                    id.unwrap_or("GCI computation (task test)"),
                    t.file
                ));
            }
        }
        detail.push('\n');
    }
    md.push('\n');
    md.push_str(&detail);
    md
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "| ID | Requirement | Pri | Pass criterion |\n| --- | --- | --- | --- |\n\
        | PST-04 | Surface plots. | P0 | Within 0.5 percent. |\n\
        | PST-08 | Force totals. | P0 | Flat plate. |\n\
        | MIL-09 | Axes. | P1 | Hand calc. |\n\
        | MIL-11 | Sections. | P1 | Sum. |\n\
        | NUM-01 | Converged. | P0 | Synthetic. |\n\
        | NUM-02 | Error. | P1 | Within 20. |\n\
        | NUM-07 | Start. | P1 | 2 s. |\n\
        | MSH-39 | GCI. | P0 | Roache. |\n\
        | MSH-40 | Plot. | P0 | Table. |\n\
        | NUM-09 | Uncertainty. | P1 | Hand. |\n\
        | NUM-12 | CSV. | P0 | 100 points. |\n\
        | MIL-12 | Error. | P0 | Column. |\n\
        | FAA-02 | Range. | P1 | Mach. |\n\
        | FAA-03 | V&V 20. | P1 | Hand. |\n";
    const SRC: &str =
        "#[test]\nfn test_pst_08_totals() {}\n#[test]\n#[ignore]\nfn real_mil_11_wing() {}\n\
        #[test]\nfn num_01_converged() {}\n#[test]\nfn test_num_12_csv() {}\n\
        #[test]\nfn test_tor_07_m4g4len_celik() {}\nfn helper() {}\n";

    #[test]
    fn test_faa_09_source_scan_finds_tests_by_requirement_id() {
        let tests = scan_source(SRC, "a.rs");
        assert_eq!(tests.len(), 5);
        assert!(!tests.iter().any(|t| t.name == "helper"));
        for (f, n) in [(0, 2), (1, 1), (2, 1), (3, 1)] {
            assert_eq!(
                cases_for(&FUNCTIONS[f], &tests).len(),
                n,
                "{}",
                FUNCTIONS[f].name
            );
        }
    }

    #[test]
    fn test_faa_09_an_id_does_not_match_a_longer_number() {
        assert!(test_is_for("test_pst_08_totals", "PST-08"));
        assert!(test_is_for("num_01_x", "NUM-01"));
        assert!(!test_is_for("test_pst_081_totals", "PST-08"));
        assert!(!test_is_for("test_xpst_08_totals", "PST-08"));
    }

    #[test]
    fn test_faa_09_results_are_read_and_the_worse_outcome_wins() {
        let out = "test a::test_pst_08_totals ... ok\ntest b::num_01_converged ... FAILED\n\
                   test c::num_01_converged ... ok\ntest d::real_mil_11_wing ... ignored, needs solver\n\
                   test result: ok. 3 passed\n";
        let r = parse_results(out);
        assert_eq!(r["test_pst_08_totals"], Outcome::Passed);
        assert_eq!(r["num_01_converged"], Outcome::Failed);
        assert_eq!(r["real_mil_11_wing"], Outcome::Ignored);
        assert_eq!(r.len(), 3);
    }

    #[test]
    fn test_faa_09_kit_lists_each_function_with_requirements_tests_and_results() {
        let tests = scan_source(SRC, "a.rs");
        let r =
            parse_results("test t::test_pst_08_totals ... ok\ntest t::num_01_converged ... ok\n");
        assert!(!problems(SPEC, &tests, Some(&r)).is_empty()); // GCI and V&V have no result
        let r = parse_results(
            "test t::test_pst_08_totals ... ok\ntest t::num_01_converged ... ok\n\
             test t::test_tor_07_m4g4len_celik ... ok\ntest t::test_num_12_csv ... ok\n",
        );
        assert_eq!(problems(SPEC, &tests, Some(&r)), Vec::<String>::new());
        let md = render(
            SPEC,
            "| PST-08 | P0 | 7 | V | Flat plate | In progress |\n",
            &tests,
            Some(&r),
            "1.2.3",
        );
        for f in &FUNCTIONS {
            assert!(md.contains(&format!("## {}", f.name)));
        }
        assert!(md.contains("# ORION v1.2.3 tool qualification kit"));
        assert!(md.contains("**PST-08** (P0; status: In progress)"));
        assert!(md.contains("Pass criterion: Flat plate."));
        assert!(md.contains("| `test_pst_08_totals` | PST-08 | `a.rs` | passed |"));
        assert!(md.contains("| `real_mil_11_wing` | MIL-11 | `a.rs` | not run |"));
    }

    #[test]
    fn test_faa_09_a_function_without_a_test_or_requirement_is_a_problem() {
        let found = problems("", &[], None);
        assert!(found
            .iter()
            .any(|p| p.contains("PST-04 is not in the specification")));
        assert!(found
            .iter()
            .any(|p| p.contains("Convergence report: no test case")));
    }
}
