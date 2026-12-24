//! ARC-10: the code is in separate modules (geometry, meshing, case writer, job runner, log
//! parser and viewer), each with unit tests, and CI builds and tests each one alone. The CI
//! matrix itself runs on GitHub (`.github/workflows/ci.yml`, job `module-alone`); this check
//! runs everywhere and keeps the matrix, the crates and their unit tests in step.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The six modules of ARC-10 and the crate of each.
const MODULES: [(&str, &str); 6] = [
    ("geometry", "geometry"),
    ("meshing", "meshing"),
    ("case writer", "case-writer"),
    ("job runner", "run-control"),
    ("log parser", "log-parser"),
    ("viewer (mesh and field data)", "post-processing"),
];

/// Number of `#[test]` functions in the crate's `src` folder (its unit tests).
fn unit_tests(dir: &Path) -> usize {
    let mut n = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            n += unit_tests(&path);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            n += text.matches("#[test]").count();
        }
    }
    n
}

#[test]
fn test_arc_10_six_modules_build_and_test_alone_in_ci() {
    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    let job = ci
        .split("\n  module-alone:")
        .nth(1)
        .expect("ci.yml has a module-alone job");
    let job = job.split("\n  # ").next().unwrap();
    assert!(job.contains("cargo build -p ${{ matrix.module }}"), "{job}");
    assert!(job.contains("cargo test -p ${{ matrix.module }}"), "{job}");
    let matrix = job
        .lines()
        .find_map(|l| l.trim().strip_prefix("module: ["))
        .expect("a module matrix")
        .trim_end_matches(']');
    let listed: Vec<&str> = matrix.split(',').map(str::trim).collect();
    for (name, krate) in MODULES {
        assert!(
            listed.contains(&krate),
            "{name} ({krate}) is not in the CI matrix"
        );
        let dir = root().join("crates").join(krate);
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(manifest.contains(&format!("name = \"{krate}\"")), "{krate}");
        let n = unit_tests(&dir.join("src"));
        assert!(n >= 5, "{name} ({krate}) has {n} unit tests");
    }
    assert_eq!(listed.len(), MODULES.len(), "{listed:?}");
}
