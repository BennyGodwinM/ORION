//! INT-01: every Rust crate in the build is under an open-source licence listed in
//! `docs/bill-of-materials.md`, read from the real dependency graph (`cargo metadata` for this
//! machine's platform, offline: the crates are already downloaded by the build).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn host_triple() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let out = Command::new(rustc).arg("-vV").output().expect("rustc runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: ").map(str::to_string))
        .expect("rustc names its host")
}

/// The SPDX identifiers in a licence expression (`MIT OR Apache-2.0`, `MIT/Apache-2.0`,
/// `Apache-2.0 WITH LLVM-exception`, `(MIT OR Apache-2.0) AND Unicode-3.0`).
fn identifiers(expression: &str) -> Vec<String> {
    expression
        .split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == '/')
        .filter(|t| !t.is_empty() && !matches!(*t, "OR" | "AND" | "WITH"))
        .map(str::to_string)
        .collect()
}

/// The identifiers the bill of materials lists (its "Rust crates" table, first column).
fn listed_identifiers(bom: &str) -> BTreeSet<String> {
    let section = &bom[bom.find("## Rust crates").expect("a Rust crates section")..];
    section
        .lines()
        .filter_map(|l| l.strip_prefix("| `"))
        .filter_map(|l| l.split_once('`').map(|(id, _)| id.to_string()))
        .collect()
}

#[test]
fn test_int_01_identifiers_parse_every_expression_form() {
    assert_eq!(identifiers("MIT OR Apache-2.0"), ["MIT", "Apache-2.0"]);
    assert_eq!(identifiers("MIT/Apache-2.0"), ["MIT", "Apache-2.0"]);
    assert_eq!(
        identifiers("(MIT OR Apache-2.0) AND Unicode-3.0"),
        ["MIT", "Apache-2.0", "Unicode-3.0"]
    );
    assert_eq!(
        identifiers("Apache-2.0 WITH LLVM-exception"),
        ["Apache-2.0", "LLVM-exception"]
    );
}

#[test]
fn test_int_01_every_dependency_licence_is_in_the_bill_of_materials() {
    let bom = std::fs::read_to_string(repo_root().join("docs/bill-of-materials.md"))
        .expect("docs/bill-of-materials.md");
    let listed = listed_identifiers(&bom);
    assert!(listed.contains("MIT") && listed.contains("Apache-2.0"));
    for tool in [
        "OpenFOAM v2406",
        "OpenFOAM 11",
        "OpenCASCADE",
        "VTK",
        "Gmsh",
        "ParaView",
    ] {
        assert!(bom.contains(tool), "the bill of materials names {tool}");
    }

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let out = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--offline",
            "--filter-platform",
        ])
        .arg(host_triple())
        // Flags set for this machine's own build (a gnu toolchain's linker flags) are rejected
        // when cargo asks rustc about the shipping target, and change nothing listed here.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .current_dir(repo_root())
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let workspace: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m.as_str())
        .collect();
    let mut checked = 0;
    let mut problems = Vec::new();
    for package in metadata["packages"].as_array().unwrap() {
        if workspace.contains(package["id"].as_str().unwrap()) {
            continue;
        }
        let name = package["name"].as_str().unwrap();
        match package["license"].as_str() {
            None => problems.push(format!("{name}: no licence declared")),
            Some(expression) => {
                for id in identifiers(expression) {
                    if !listed.contains(&id) {
                        problems.push(format!("{name}: {id} ({expression}) is not listed"));
                    }
                }
            }
        }
        checked += 1;
    }
    assert!(checked > 100, "only {checked} dependencies found");
    assert!(
        problems.is_empty(),
        "dependencies whose licence docs/bill-of-materials.md does not list: {problems:#?}"
    );
}
