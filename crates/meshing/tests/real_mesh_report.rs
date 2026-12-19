//! MSH-31 / MSH-33, opt-in: the Mesh Check report and the failed-cell selection on real
//! OpenFOAM v2406 meshes, against OpenFOAM's own results.
//!
//! Three `blockMesh` meshes: a skewed block that checkMesh fails on skewness only (2 faces
//! above 4; it also has faces above 70 degrees non-orthogonality),
//! a distorted block that fails 5 checks (aspect ratio, negative volumes, non-orthogonality,
//! face pyramids, skewness), and a good graded, curved block (`Mesh OK.`). For each:
//!
//! - MSH-31.1 / 31.2: ORION runs `checkMesh -allGeometry` as its mesh runner does and parses
//!   it with `quality_parser`. Its failed (gating) rows must be exactly the checks checkMesh
//!   flags with `***` (checkMesh's own count, `Failed N mesh checks`, is checked too), except
//!   ORION's two documented differences (`quality_parser`, issue #81): the four advisory
//!   `-allGeometry` checks never fail, and severe non-orthogonality (a `*` warning above 70
//!   degrees) does. The good mesh has zero failures and plain `checkMesh` says `Mesh OK.`.
//! - MSH-33.1: for every failed row, the cells ORION highlights (`failed_cells_for_check`,
//!   from the set checkMesh wrote) must equal the cell set OpenFOAM's `topoSet` makes from the
//!   same set (`faceToCell` with option `any` for a face set: the owner and neighbour of every
//!   flagged face; the set itself for a cell set).
//!
//! Needs OpenFOAM v2406 on PATH (source its `etc/bashrc`). Run with
//! `cargo test -p meshing --test real_mesh_report -- --ignored --nocapture`.

use meshing::poly_topology::{failed_cells_for_check, PolyTopology};
use meshing::quality_parser::{self, parse_checkmesh_output, set_for_check, SetKind};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const HDR: &str = "FoamFile { version 2.0; format ascii; class dictionary; object x; }\n";

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap_or_else(|e| panic!("{app} did not start (source OpenFOAM's etc/bashrc): {e}"));
    // checkMesh exits 0 even when checks fail.
    assert!(
        out.status.success(),
        "{app} failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn block_case(name: &str, vertices: &str, cells: &str, grading: &str, edges: &str) -> PathBuf {
    let case =
        std::env::temp_dir().join(format!("orion-real-report-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        format!("{HDR}application blockMesh; startFrom startTime; startTime 0; stopAt endTime; endTime 1; deltaT 1; writeControl timeStep; writeInterval 1;\n"),
    )
    .unwrap();
    std::fs::write(
        case.join("system/blockMeshDict"),
        format!(
            "{HDR}scale 1;\nvertices ( (0 0 0) (1 0 0) {vertices} );\nblocks ( hex (0 1 2 3 4 5 6 7) \
             {cells} simpleGrading {grading} );\nedges ( {edges} );\nboundary ( walls {{ type wall; \
             faces ( (0 3 2 1) (4 5 6 7) (0 4 7 3) (1 2 6 5) (0 1 5 4) (3 7 6 2) ); }} );\n"
        ),
    )
    .unwrap();
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("FOAM_TUTORIALS (source etc/bashrc)");
    for dict in ["fvSchemes", "fvSolution"] {
        std::fs::copy(
            Path::new(&tutorials)
                .join("incompressible/simpleFoam/pitzDaily/system")
                .join(dict),
            case.join("system").join(dict),
        )
        .unwrap();
    }
    run("blockMesh", &[], &case);
    case
}

/// The ORION row names of the checks plain checkMesh flags with `***`.
fn checkmesh_failures(log: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in log.lines().filter(|l| l.trim_start().starts_with("***")) {
        let name = if line.contains("aspect ratio") {
            quality_parser::ASPECT_RATIO
        } else if line.contains("negative cell volume") {
            quality_parser::MIN_VOLUME
        } else if line.contains("non-orthogonality") {
            quality_parser::NON_ORTHOGONALITY
        } else if line.contains("face pyramids") {
            quality_parser::FACE_PYRAMIDS
        } else if line.contains("skewness") {
            quality_parser::SKEWNESS
        } else if line.contains("volume ratio") {
            quality_parser::VOLUME_RATIO
        } else if line.contains("face tets") {
            quality_parser::FACE_TETS
        } else if line.contains("small determinant") {
            quality_parser::CELL_DETERMINANT
        } else if line.contains("Concave cells") {
            quality_parser::CONCAVE_CELLS
        } else if line.contains("interpolation weight") {
            quality_parser::INTERPOLATION_WEIGHT
        } else {
            quality_parser::OTHER_CHECKMESH_FAILURES
        };
        out.insert(name.to_string());
    }
    let summary = log
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("Failed ")
                .and_then(|r| r.split_whitespace().next()?.parse::<usize>().ok())
        })
        .unwrap_or(0);
    assert_eq!(summary, out.len(), "checkMesh's own count of failed checks");
    // ORION's documented differences (quality_parser, issue #81): the four `-allGeometry`
    // advisory checks never fail the gate ...
    for advisory in [
        quality_parser::FACE_TETS,
        quality_parser::CELL_DETERMINANT,
        quality_parser::CONCAVE_CELLS,
        quality_parser::INTERPOLATION_WEIGHT,
    ] {
        out.remove(advisory);
    }
    // ... and severe non-orthogonality (above 70 degrees) is only a `*` warning to checkMesh
    // but fails the gate.
    if log.contains("*Number of severely non-orthogonal") {
        out.insert(quality_parser::NON_ORTHOGONALITY.to_string());
    }
    out
}

/// Checks one mesh; returns ORION's failed rows.
fn check(case: &Path) -> BTreeSet<String> {
    // What ORION's mesh runner runs and parses.
    let all_geometry = run("checkMesh", &["-allGeometry"], case);
    let expected = checkmesh_failures(&all_geometry);
    let rows = parse_checkmesh_output(&all_geometry).unwrap();
    let failed: BTreeSet<String> = rows
        .iter()
        .filter(|r| !r.passed)
        .map(|r| r.name.clone())
        .collect();
    println!("checkMesh fails {expected:?}; ORION fails {failed:?}");
    assert_eq!(failed, expected, "MSH-31.1: ORION's failed rows");

    let topology = PolyTopology::load(case).unwrap();
    for row in rows.iter().filter(|r| !r.passed) {
        let Some((set, kind)) = set_for_check(&row.name) else {
            continue;
        };
        let ours = failed_cells_for_check(case, &topology, row).unwrap();
        // OpenFOAM's own cells of the set.
        let action = match kind {
            SetKind::Face => format!("source faceToCell; set {set}; option any;"),
            SetKind::Cell => format!("source cellToCell; set {set};"),
        };
        std::fs::write(
            case.join("system/topoSetDict"),
            format!(
                "{HDR}actions ( {{ name {set}_cells; type cellSet; action new; {action} }} );\n"
            ),
        )
        .unwrap();
        run("topoSet", &[], case);
        let theirs = meshing::foam_files::read_set(
            &case
                .join("constant/polyMesh/sets")
                .join(format!("{set}_cells")),
        )
        .unwrap();
        let theirs: BTreeSet<usize> = theirs.into_iter().collect();
        let ours_set: BTreeSet<usize> = ours.iter().copied().collect();
        println!(
            "{}: {} cells highlighted, topoSet {}",
            row.name,
            ours.len(),
            theirs.len()
        );
        assert!(!theirs.is_empty());
        assert_eq!(ours_set, theirs, "MSH-33.1: {} cells", row.name);
        assert_eq!(ours.len(), ours_set.len(), "no cell highlighted twice");
    }
    failed
}

#[test]
#[ignore = "needs OpenFOAM v2406 (blockMesh, checkMesh, topoSet) on PATH"]
fn real_msh_31_33_report_and_failed_cells_match_checkmesh() {
    let skew_only = block_case(
        "skew",
        "(1.3 1 0) (0.6 1.2 0) (0 0 1) (1.2 0.1 1) (2.4 1.1 1.3) (0.2 0.9 1)",
        "(12 10 8)",
        "(8 ((0.5 0.5 6) (0.5 0.5 0.16)) 1)",
        "arc 0 1 (0.5 -0.45 0)",
    );
    let failed = check(&skew_only);
    assert!(
        failed.contains(quality_parser::SKEWNESS),
        "the skewed mesh fails skewness"
    );

    let distorted = block_case(
        "distorted",
        "(2.2 1 0) (0.3 1.0 0) (0 0 1) (1.0 0.0 1) (1.0 1 1) (1.7 1.0 1)",
        "(10 10 10)",
        "(1 1 1)",
        "arc 0 1 (0.5 -0.2 0)",
    );
    assert_eq!(
        check(&distorted).len(),
        6,
        "the distorted mesh fails 6 gating checks"
    );

    let good = block_case(
        "good",
        "(1.3 1 0) (0.6 1.2 0) (0 0 1) (1.2 0.1 1) (1.6 1.1 1.3) (0.2 0.9 1)",
        "(12 10 8)",
        "(4 ((0.5 0.5 3) (0.5 0.5 0.33)) 1)",
        "arc 0 1 (0.5 -0.25 0) arc 4 5 (0.6 -0.2 1.0)",
    );
    assert!(
        check(&good).is_empty(),
        "MSH-31.2: a good mesh has zero failures"
    );
    assert!(run("checkMesh", &[], &good).contains("Mesh OK."));
    for case in [skew_only, distorted, good] {
        let _ = std::fs::remove_dir_all(case);
    }
}
