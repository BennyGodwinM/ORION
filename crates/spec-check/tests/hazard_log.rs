//! MIL-13: the project's hazard log (`docs/hazard-log.md`) has, for every hazard, a severity, a
//! likelihood, a software criticality index and at least one mitigating requirement that is in
//! the specification and has a test in the traceability table.

use spec_check::hazard_log::{parse, problems};

fn read(path: &str) -> String {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(p).expect("repository file readable")
}

#[test]
fn test_mil_13_every_hazard_has_severity_likelihood_index_and_a_tested_mitigation() {
    let log = read("docs/hazard-log.md");
    let found = problems(
        &log,
        &read("docs/requirements-specification.md"),
        &read("docs/traceability-table.md"),
    );
    assert_eq!(found, Vec::<String>::new());
    assert!(
        parse(&log).len() >= 10,
        "the log should name the result-integrity hazards"
    );
}
