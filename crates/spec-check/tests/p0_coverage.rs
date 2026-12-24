//! VER-02.1: P0 requirements with no test in the suite. The list below holds the P0
//! requirements that no test cites yet (2026-12-24, `cargo run -p spec-check -- p0-coverage`).
//! A P0 requirement not on the list that loses its last citing test fails this test; a waived
//! requirement that gains a test is reported, and its ID should then be removed from the list.
//! VER-02 stays In progress until the list is empty.

use spec_check::p0_coverage::{p0_ids, scan_tree, uncovered};

/// P0 requirements with no citing test yet, and why.
const WAIVED: &[(&str, &str)] = &[
    // Verified by hand on a reference machine or a real Windows install, not by the cloud suite.
    ("VER-05", "72-hour soak: needs the reference machine"),
    ("VER-06", "performance test on the reference hardware"),
    ("VER-07", "clean Windows 10 and 11 install"),
    (
        "VER-16",
        "signature check needs the code-signing certificate",
    ),
];

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn test_ver_02_every_p0_requirement_is_cited_by_a_test_or_is_waived() {
    let table = std::fs::read_to_string(repo_root().join("docs/traceability-table.md")).unwrap();
    let p0 = p0_ids(&table);
    assert!(p0.len() > 150, "{} P0 rows", p0.len());
    let tests = scan_tree(&repo_root().join("crates"));
    let missing = uncovered(&p0, &tests);
    let unwaived: Vec<&String> = missing
        .iter()
        .filter(|id| !WAIVED.iter().any(|(w, _)| w == id))
        .collect();
    assert!(
        unwaived.is_empty(),
        "P0 requirements no test cites: {unwaived:?}. Add a test whose name or doc comment \
         names the ID (for example test_arc_07_...), as VER-02 requires."
    );
    let stale: Vec<&str> = WAIVED
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !missing.iter().any(|m| m == id))
        .collect();
    if !stale.is_empty() {
        eprintln!("VER-02: now cited by a test, remove from WAIVED: {stale:?}");
    }
    eprintln!(
        "VER-02: {} of {} P0 requirements have no citing test ({} waived)",
        missing.len(),
        p0.len(),
        WAIVED.len()
    );
}
