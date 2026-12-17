//! FAA-09: the tool qualification kit made from the real specification, traceability table and
//! source tree lists each of the 4 functions with its operational requirements and at least one
//! test case, and takes a result for the test cases from a `cargo test` output.

use spec_check::qualification_kit::{
    cases_for, parse_results, problems, render, scan_tree, FUNCTIONS,
};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).expect("repository file readable")
}

#[test]
fn test_faa_09_the_real_kit_has_four_functions_each_with_requirements_and_a_test_case() {
    let spec = read("docs/requirements-specification.md");
    let tests = scan_tree(&root().join("crates"));
    assert_eq!(problems(&spec, &tests, None), Vec::<String>::new());
    assert_eq!(FUNCTIONS.len(), 4);
    for f in &FUNCTIONS {
        assert!(!cases_for(f, &tests).is_empty(), "{}", f.name);
    }
    let md = render(
        &spec,
        &read("docs/traceability-table.md"),
        &tests,
        None,
        "0.0.0",
    );
    for f in &FUNCTIONS {
        assert!(md.contains(&format!("## {}", f.name)));
    }
    assert!(md.contains("Pass criterion:"));
    assert!(md.contains("not run"));
}

#[test]
fn test_faa_09_results_from_a_cargo_test_output_fill_the_result_column() {
    let spec = read("docs/requirements-specification.md");
    let tests = scan_tree(&root().join("crates"));
    // One passing result for each function's first test case.
    let output: String = FUNCTIONS
        .iter()
        .map(|f| {
            let (_, t) = cases_for(f, &tests).remove(0);
            format!("test some::path::{} ... ok\n", t.name)
        })
        .collect();
    let results = parse_results(&output);
    assert_eq!(
        problems(&spec, &tests, Some(&results)),
        Vec::<String>::new()
    );
    let md = render(
        &spec,
        &read("docs/traceability-table.md"),
        &tests,
        Some(&results),
        "0.0.0",
    );
    assert!(md.contains("| passed |"), "{md}");
}
