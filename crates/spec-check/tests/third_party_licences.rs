//! INT-19: the About window lists every library the shipped build uses, with its licence. The
//! list is `crates/app/src/third_party_licences.txt` (compiled into the app); this test
//! rebuilds it from the real dependency graph — every crate the `app` package reaches through
//! normal (not dev or build) dependencies on the shipping target, x86_64-pc-windows-msvc — and
//! fails when the file differs, so a dependency added or bumped without updating the About
//! window fails the build.
//!
//! To update the file after a dependency change: `ORION_UPDATE_LICENCES=1 cargo test -p
//! spec-check --test third_party_licences`. On a non-Windows machine run `cargo fetch` first,
//! so the Windows-only crates are on disk for the offline `cargo metadata`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;

const SHIPPING_TARGET: &str = "x86_64-pc-windows-msvc";
const HEADER: &str = "\
# INT-19: every library the shipped ORION build uses, with its licence (name, version, SPDX
# licence expression; tab-separated). Generated from cargo metadata for x86_64-pc-windows-msvc
# by `ORION_UPDATE_LICENCES=1 cargo test -p spec-check --test third_party_licences`; that test
# fails when this file is out of date. Do not edit by hand.
";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn list_path() -> PathBuf {
    repo_root().join("crates/app/src/third_party_licences.txt")
}

/// The list as it should be, from `cargo metadata`.
fn expected_list() -> String {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let out = Command::new(cargo)
        .args([
            "metadata",
            "--format-version",
            "1",
            "--offline",
            "--filter-platform",
            SHIPPING_TARGET,
        ])
        // Flags set for this machine's own build (a gnu toolchain's linker flags) are rejected
        // when cargo asks rustc about the shipping target, and change nothing listed here.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .current_dir(repo_root())
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "cargo metadata failed (on a non-Windows machine, run `cargo fetch` first): {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let packages: BTreeMap<&str, &serde_json::Value> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p))
        .collect();
    let nodes: BTreeMap<&str, &serde_json::Value> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n))
        .collect();
    let workspace: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m.as_str())
        .collect();
    let app = workspace
        .iter()
        .copied()
        .find(|id| packages[id]["name"] == "app")
        .expect("the app package");

    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut stack = vec![app];
    while let Some(id) = stack.pop() {
        for dep in nodes[id]["deps"].as_array().unwrap() {
            let normal = dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null());
            let pkg = dep["pkg"].as_str().unwrap();
            if normal && reached.insert(pkg) {
                stack.push(pkg);
            }
        }
    }
    let mut rows: Vec<(String, String, String)> = reached
        .iter()
        .filter(|id| !workspace.contains(*id))
        .map(|id| {
            let p = packages[id];
            (
                p["name"].as_str().unwrap().to_string(),
                p["version"].as_str().unwrap().to_string(),
                p["license"]
                    .as_str()
                    .unwrap_or("(no licence declared)")
                    .to_string(),
            )
        })
        .collect();
    rows.sort();
    let mut text = HEADER.to_string();
    for (name, version, licence) in rows {
        text.push_str(&format!("{name}\t{version}\t{licence}\n"));
    }
    text
}

/// VER-15: the licence scan lists all libraries with their licences.
#[test]
fn test_int_19_about_window_licence_list_matches_the_dependency_graph() {
    let expected = expected_list();
    if std::env::var_os("ORION_UPDATE_LICENCES").is_some() {
        std::fs::write(list_path(), &expected).unwrap();
    }
    // A Windows checkout may turn line ends into CRLF; the content is what matters.
    let actual = std::fs::read_to_string(list_path())
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        expected.lines().count() > 100,
        "the shipped build uses more than 100 crates"
    );
    assert!(
        !expected.contains("(no licence declared)"),
        "every library declares a licence"
    );
    assert!(
        actual == expected,
        "crates/app/src/third_party_licences.txt is out of date with the dependency graph. \
         Run `ORION_UPDATE_LICENCES=1 cargo test -p spec-check --test third_party_licences` \
         and commit the file."
    );
}
