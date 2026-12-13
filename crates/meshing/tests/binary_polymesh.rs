//! Issue #112: failed-cell highlighting reads a case OpenFOAM wrote in binary format.
//!
//! The four cases under `tests/golden/issue-112/` are real output, copied unchanged from
//! OpenFOAM v2406 and OpenFOAM 11 (WSL2 `Ubuntu`): the same 4 x 4 x 1 hex block sheared 80.5
//! degrees (16 cells), meshed by `blockMesh` and checked by `checkMesh -allGeometry`, once with
//! `writeFormat ascii` and once with `writeFormat binary`. Their `constant/polyMesh` holds
//! `points`, `faces`, `owner`, `neighbour`, and the `nonOrthoFaces` and `skewFaces` sets that
//! the Non-orthogonality and Skewness checks wrote. `real_mesh_gate.rs` repeats the whole thing
//! live on the installed solvers.

use meshing::poly_topology::{failed_cells_for_check, PolyTopology};
use meshing::quality_parser::{QualityCheck, NON_ORTHOGONALITY, SKEWNESS};
use std::path::PathBuf;

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/issue-112")
        .join(name)
}

fn check(name: &str) -> QualityCheck {
    QualityCheck {
        name: name.to_string(),
        passed: false,
        ..QualityCheck::default()
    }
}

/// For each version, the binary case loads and its failed cells equal the ascii case's: both
/// non-empty, both of the 16 cells, with the face sets mapped through the same topology.
#[test]
fn test_issue_112_binary_polymesh_loads_and_highlights_like_ascii() {
    for version in ["v2406", "of11"] {
        let ascii_dir = golden(&format!("sheared-asc-{version}"));
        let binary_dir = golden(&format!("sheared-bin-{version}"));
        // The binary golden files really are binary.
        let owner = std::fs::read(binary_dir.join("constant/polyMesh/owner")).unwrap();
        assert!(
            String::from_utf8_lossy(&owner[..owner.len().min(1200)])
                .contains("format      binary;"),
            "{version}: the golden owner file is not binary"
        );
        // The raw doubles of `points` are not valid UTF-8: the failure #112 reported.
        let points = std::fs::read(binary_dir.join("constant/polyMesh/points")).unwrap();
        assert!(
            std::str::from_utf8(&points).is_err(),
            "{version}: binary points are not valid UTF-8"
        );

        let ascii = PolyTopology::load(&ascii_dir).unwrap();
        let binary = PolyTopology::load(&binary_dir)
            .unwrap_or_else(|e| panic!("{version}: the binary case did not load: {e}"));
        assert_eq!(binary.n_cells(), 16, "{version}");
        assert_eq!(ascii.faces, binary.faces, "{version}: faces");
        assert_eq!(ascii.owner, binary.owner, "{version}: owner");
        assert_eq!(ascii.neighbour, binary.neighbour, "{version}: neighbour");
        for (a, b) in ascii.points.iter().zip(&binary.points) {
            for i in 0..3 {
                assert!((a[i] - b[i]).abs() < 1e-5, "{version}: {a:?} vs {b:?}");
            }
        }

        for name in [NON_ORTHOGONALITY, SKEWNESS] {
            let from_ascii = failed_cells_for_check(&ascii_dir, &ascii, &check(name)).unwrap();
            let from_binary = failed_cells_for_check(&binary_dir, &binary, &check(name))
                .unwrap_or_else(|e| panic!("{version}: {name} cells from binary sets: {e}"));
            assert!(!from_binary.is_empty(), "{version}: {name}");
            assert_eq!(from_ascii, from_binary, "{version}: {name}");
        }
    }
}

/// The failures that are named, not guessed at: a compressed set (`.gz` with no plain file)
/// says so and what to do.
#[test]
fn test_issue_112_compressed_mesh_files_are_refused_with_the_fix() {
    let dir = std::env::temp_dir().join(format!("orion-issue-112-{}", std::process::id()));
    let poly = dir.join("constant/polyMesh");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&poly).unwrap();
    for name in ["points.gz", "faces.gz", "owner.gz", "neighbour.gz"] {
        std::fs::write(poly.join(name), b"\x1f\x8b").unwrap();
    }
    let err = PolyTopology::load(&dir).unwrap_err();
    assert!(
        err.starts_with("constant/polyMesh/points: it exists only as a compressed .gz file")
            && err.contains("writeCompression off")
            && !err.contains(dir.to_str().unwrap()),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
