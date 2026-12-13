//! VER-11 pass criterion: the check of the real specification finds no duplicate ID, no
//! missing priority and no missing pass criterion.

#[test]
fn test_ver11_requirements_specification_is_clean() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/requirements-specification.md");
    let text = std::fs::read_to_string(path).expect("the specification exists");
    let report = spec_check::check(&text);
    let problems: Vec<String> = report.problems.iter().map(|p| p.to_string()).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    // Every requirement table was read (the traceability table counts 364).
    assert_eq!(report.requirements.len(), 364);
}
