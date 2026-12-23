//! VER-12: every requirement has a test and a code module in the generated traceability table.
//! The invariant held now is for the rows marked Passing. The list below holds the Passing rows
//! that still lack one, because their tests or their code cite TOR ids (or nothing) instead of the
//! requirement ID (2026-12-23, `cargo run -p spec-check -- traceability --check`). A Passing row
//! not on the list that lacks either fails this test; a waived row that gains both is reported,
//! and should then be removed from the list. VER-12 is not met while the list has entries or a
//! requirement has no test.

use spec_check::traceability::{build, read_tree, render, requirement_rows, Row};

/// Passing rows with no test or no code module, and why.
const WAIVED: &[(&str, &str)] = &[
    ("BAS-03", "implemented under TOR ids; neither tests nor product code cite the ID"),
    ("BAS-12", "product code cites the ID; its tests cite TOR or issue ids only"),
    ("BAS-14", "product code cites the ID; its tests cite TOR or issue ids only"),
    ("REL-03", "implemented under TOR ids; neither tests nor product code cite the ID"),
    ("REL-04", "only test code cites the ID; product code does not"),
    ("REL-13", "only test code cites the ID; product code does not"),
    ("PRJ-04", "only test code cites the ID; product code does not"),
    ("PRJ-12", "the locked-run tests cite TOR-08 ids; no source file cites PRJ-12"),
    ("GEO-01", "only test code cites the ID; product code does not"),
    ("MSH-01", "only test code cites the ID; product code does not"),
    ("MSH-09", "product code cites the ID; its tests cite TOR or issue ids only"),
    ("MSH-10", "product code cites the ID; its tests cite TOR or issue ids only"),
    ("MSH-15", "only test code cites the ID; product code does not"),
    ("MSH-31", "only test code cites the ID; product code does not"),
    ("MSH-38", "only test code cites the ID; product code does not"),
    ("MSH-39", "only test code cites the ID; product code does not"),
    ("MSH-43", "only test code cites the ID; product code does not"),
    ("PHY-09", "only test code cites the ID; product code does not"),
    ("PHY-20", "only test code cites the ID; product code does not"),
    ("PHY-36", "product code cites the ID; its tests cite TOR or issue ids only"),
    ("PHY-37", "implemented under TOR ids; neither tests nor product code cite the ID"),
    ("PHY-38", "implemented under TOR ids; neither tests nor product code cite the ID"),
    ("PHY-42", "only test code cites the ID; product code does not"),
    ("RUN-03", "product code cites the ID; its tests cite TOR or issue ids only"),
    ("RUN-04", "product code cites the ID; its tests cite TOR or issue ids only"),
    ("MON-05", "implemented under TOR ids; neither tests nor product code cite the ID"),
    ("MON-19", "only test code cites the ID; product code does not"),
    ("UIX-10", "only test code cites the ID; product code does not"),
    ("UIX-11", "implemented under TOR ids; neither tests nor product code cite the ID"),
    ("UIX-13", "only test code cites the ID; product code does not"),
    ("NUM-14", "only test code cites the ID; product code does not"),
    ("INT-01", "only test code cites the ID; product code does not"),
    ("INT-02", "only test code cites the ID; product code does not"),
    ("INT-03", "implemented under TOR ids; neither tests nor product code cite the ID"),
    ("INT-23", "only test code cites the ID; product code does not"),
    ("VER-19", "checked by .github/workflows/reproducible.yml and scripts/reproducible-build.*, not by Rust code"),
    ("FAA-05", "only test code cites the ID; product code does not"),
    ("FAA-07", "only test code cites the ID; product code does not"),
];

const TABLE: &str = "| ID | Pri | Ph | Test | Reference case | Status |\n\
    |---|---|---|---|---|---|\n\
    | ARC-07 | P0 | 0 | U | - | Passing |\n\
    | ARC-08 | P1 | 0 | U | - | Not started |\n\
    | VER-02 | P0 | 0 | A | - | Passing (see 7.4) |\n\
    | MSH-17.1 | a note | b | c |\n";

fn rows_for(files: &[(&str, &str)]) -> Vec<Row> {
    let files: Vec<(String, String)> = files
        .iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect();
    build(TABLE, &files)
}

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn test_ver_12_rows_are_the_six_column_requirement_rows() {
    let rows = requirement_rows(TABLE);
    let ids: Vec<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["ARC-07", "ARC-08", "VER-02"]);
    assert_eq!(rows[2].1, "Passing (see 7.4)");
}

#[test]
fn test_ver_12_a_test_is_found_by_its_name_or_its_doc_comment() {
    let rows = rows_for(&[(
        "crates/a/tests/x.rs",
        "#[test]\nfn test_arc_07_runs() {}\n\
         /// Also ARC-08.\n#[test]\n#[ignore = \"needs\n a solver\"]\nfn slow() {}\n\
         /// ARC-07 belongs to a helper, not to the next test.\nfn helper() {}\n\
         #[test]\nfn test_arc_070_other() {}\n",
    )]);
    assert_eq!(rows[0].tests, ["crates/a/tests/x.rs::test_arc_07_runs"]);
    assert_eq!(rows[1].tests, ["crates/a/tests/x.rs::slow"]);
    assert!(rows[0].modules.is_empty(), "a test file is not a module");
}

#[test]
fn test_ver_12_a_test_file_header_counts_for_each_of_its_tests() {
    let rows = rows_for(&[(
        "crates/a/src/x_tests.rs",
        "//! ARC-08: two checks.\n#[test]\nfn one() {}\n#[test]\nfn two() {}\n",
    )]);
    assert_eq!(
        rows[1].tests,
        [
            "crates/a/src/x_tests.rs::one",
            "crates/a/src/x_tests.rs::two"
        ]
    );
    assert!(rows[0].tests.is_empty());
}

#[test]
fn test_ver_12_a_module_is_product_code_that_names_the_id() {
    let rows = rows_for(&[(
        "crates/a/src/lib.rs",
        "#[cfg(test)]\nmod more_tests;\n\
         fn f() {\n    #[cfg(test)]\n    let _g = lock();\n}\n\
         /// ARC-07 is done here.\nfn g() {}\n\
         #[cfg(test)]\nmod tests {\n    // ARC-08\n    #[test]\n    fn t() {}\n}\n",
    )]);
    assert_eq!(rows[0].modules, ["crates/a/src/lib.rs"]);
    assert!(rows[1].modules.is_empty());
    assert!(rows[0].tests.is_empty());
    assert_eq!(rows[0].gap(), Some("no test"));
}

#[test]
fn test_ver_12_a_file_of_id_lists_counts_only_for_its_own_requirement() {
    let rows = rows_for(&[
        (
            "crates/spec-check/src/p0_coverage.rs",
            "// VER-02 lists ARC-07\n",
        ),
        (
            "crates/spec-check/tests/p0_coverage.rs",
            "//! VER-02: ARC-07.\n#[test]\nfn t() {}\n",
        ),
    ]);
    assert!(rows[0].tests.is_empty() && rows[0].modules.is_empty());
    assert_eq!(rows[2].modules, ["crates/spec-check/src/p0_coverage.rs"]);
    assert_eq!(rows[2].tests, ["crates/spec-check/tests/p0_coverage.rs::t"]);
}

#[test]
fn test_ver_12_the_document_cuts_long_lists_and_escapes_pipes() {
    let names: Vec<String> = (0..6).map(|n| format!("crates/a/src/m{n}.rs")).collect();
    let md = render(&[Row {
        id: "ARC-07".to_string(),
        status: "Passing (a | b)".to_string(),
        tests: Vec::new(),
        modules: names,
    }]);
    assert!(md.contains("| ARC-07 | Passing (a \\| b) | none |"), "{md}");
    assert!(md.contains("`crates/a/src/m3.rs` and 2 more |"), "{md}");
    assert!(md.contains("- ARC-07 (Passing (a | b)): no test\n"), "{md}");
}

#[test]
fn test_ver_12_every_passing_requirement_has_a_test_and_a_module_or_is_waived() {
    let table = std::fs::read_to_string(repo_root().join("docs/traceability-table.md")).unwrap();
    let rows = build(&table, &read_tree(&repo_root()).unwrap());
    assert!(rows.len() > 360, "{} rows", rows.len());
    let unwaived: Vec<(&str, &str)> = rows
        .iter()
        .filter(|r| r.is_passing() && !WAIVED.iter().any(|(id, _)| *id == r.id))
        .filter_map(|r| r.gap().map(|gap| (r.id.as_str(), gap)))
        .collect();
    assert!(
        unwaived.is_empty(),
        "Passing requirements with a gap: {unwaived:?}. Name the ID in a test's name or doc \
         comment and in the code that implements it, as VER-12 requires."
    );
    let stale: Vec<&str> = WAIVED
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| {
            !rows
                .iter()
                .any(|r| r.id == *id && r.is_passing() && r.gap().is_some())
        })
        .collect();
    if !stale.is_empty() {
        eprintln!("VER-12: no longer needs a waiver, remove from WAIVED: {stale:?}");
    }
}
