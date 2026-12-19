//! MSH-41, opt-in: the mesh statistics equal OpenFOAM's own per-cell quality fields.
//!
//! Two real meshes are made with OpenFOAM v2406's `blockMesh`: a skewed, graded, curved 3D
//! block (960 cells; non-orthogonality up to 60 degrees, skewness up to 2) and the 2D
//! `pitzDaily` tutorial (12,225 cells, `empty` front and back). `checkMesh -writeFields
//! '(nonOrthoAngle skewness aspectRatio cellVolumeRatio)'` writes OpenFOAM's per-cell values,
//! the independent calculation. `quality_stats` must give, for every measure:
//!
//! - MSH-41.1: histogram counts that add up to the cell count;
//! - MSH-41.2: percentiles within 0.1 percent of the same percentiles of checkMesh's field
//!   (checkMesh writes 6 significant digits, so every cell also agrees to 1e-5 relative, or
//!   1e-6 of the field's largest value near 0). checkMesh writes the volume ratio as min/max; ORION as max/min.
//!
//! With `ORION_REAL_STATS_CASE` and `ORION_REAL_STATS_CELLS` set, a meshed case of your own
//! (the snappyHexMesh motorBike tutorial; set its controlDict `writeFormat ascii` so checkMesh
//! writes readable fields) is compared the same way.
//!
//! Needs OpenFOAM v2406 on PATH (source its `etc/bashrc`). Run with
//! `cargo test -p meshing --test real_mesh_statistics -- --ignored --nocapture`.

use meshing::poly_topology::PolyTopology;
use meshing::quality_stats::{analyse_case, geometric_directions, per_cell_in, Measure};
use std::path::{Path, PathBuf};
use std::process::Command;

const HDR: &str = "FoamFile { version 2.0; format ascii; class dictionary; object x; }\n";
const FIELDS: [&str; 4] = [
    "nonOrthoAngle",
    "skewness",
    "aspectRatio",
    "cellVolumeRatio",
];

fn run(app: &str, args: &[&str], case: &Path) {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap_or_else(|e| panic!("{app} did not start (source OpenFOAM's etc/bashrc): {e}"));
    assert!(
        out.status.success(),
        "{app} failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-stats-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("system")).unwrap();
    dir
}

/// A checkMesh field: written to `0/` when the case has one, else to `constant/`.
fn checkmesh_field(case: &Path, name: &str) -> Vec<f64> {
    let path = ["0", "constant"]
        .iter()
        .map(|d| case.join(d).join(name))
        .find(|p| p.exists())
        .unwrap_or_else(|| panic!("checkMesh wrote no {name}"));
    let text = std::fs::read_to_string(path).unwrap();
    let at = text.find("internalField").unwrap();
    let open = at + text[at..].find("\n(").expect("a non-uniform field");
    let close = open + text[open..].find("\n)").unwrap();
    text[open + 2..close]
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect()
}

/// Compares ORION's statistics of `case` with checkMesh's fields; returns the largest
/// percentile difference, percent.
fn compare(case: &Path, cells: usize, two_d: bool) -> f64 {
    run(
        "checkMesh",
        &[
            "-writeFields",
            "(nonOrthoAngle skewness aspectRatio cellVolumeRatio)",
        ],
        case,
    );
    let topology = PolyTopology::load(case).unwrap();
    assert_eq!(topology.n_cells(), cells);
    let boundary = meshing::patch_faces::read_boundary(case).unwrap();
    let directions = geometric_directions(&topology, &boundary);
    assert_eq!(directions, [true, true, !two_d], "geometric directions");
    let (values, _) = per_cell_in(&topology, directions);
    let stats = analyse_case(&topology, case);
    assert_eq!(stats.cells, cells);
    let mut worst = 0.0f64;
    for (i, name) in FIELDS.iter().enumerate() {
        let mut theirs = checkmesh_field(case, name);
        if *name == "cellVolumeRatio" {
            theirs = theirs.iter().map(|v| 1.0 / v).collect();
        }
        assert_eq!(theirs.len(), cells, "{name}");
        // acos near 1 (an angle near 0) loses digits: an absolute floor of 1e-6 of the field's
        // largest value covers it.
        let floor = 1e-6 * theirs.iter().cloned().fold(0.0, f64::max);
        for (cell, (a, b)) in values[i].iter().zip(&theirs).enumerate() {
            assert!(
                (a - b).abs() <= 1e-5 * b.abs() + floor,
                "{name}: cell {cell} ORION {a}, checkMesh {b}"
            );
        }
        let ours = &stats.measures[i];
        assert_eq!(ours.measure, Measure::ALL[i]);
        // MSH-41.1
        assert_eq!(ours.counts.iter().sum::<usize>(), cells, "{name} histogram");
        // MSH-41.2: nearest-rank percentiles of checkMesh's own values.
        theirs.sort_by(f64::total_cmp);
        for &(p, got) in &ours.percentiles {
            let rank = ((p / 100.0) * cells as f64).ceil() as usize;
            let want = theirs[rank.clamp(1, cells) - 1];
            let diff = if want.abs() > 1e-9 {
                100.0 * (got - want).abs() / want.abs()
            } else {
                assert!(got.abs() < 1e-9, "{name} P{p}: {got} vs 0");
                0.0
            };
            println!("{name} P{p}: ORION {got:.6}, checkMesh {want:.6} ({diff:.2e} %)");
            worst = worst.max(diff);
            assert!(diff < 0.1, "{name} P{p}: {got} vs {want}");
        }
    }
    worst
}

#[test]
#[ignore = "needs OpenFOAM v2406 (blockMesh, checkMesh) on PATH"]
fn real_msh_41_statistics_equal_checkmesh_fields() {
    // A skewed, graded 3D block with two curved edges.
    let skewed = scratch("skewed");
    std::fs::write(
        skewed.join("system/controlDict"),
        format!("{HDR}application blockMesh; startFrom startTime; startTime 0; stopAt endTime; endTime 1; deltaT 1; writeControl timeStep; writeInterval 1;\n"),
    )
    .unwrap();
    std::fs::write(
        skewed.join("system/blockMeshDict"),
        format!(
            "{HDR}scale 1;\nvertices ( (0 0 0) (1 0 0) (1.3 1 0) (0.6 1.2 0) (0 0 1) (1.2 0.1 1) \
             (1.6 1.1 1.3) (0.2 0.9 1) );\nblocks ( hex (0 1 2 3 4 5 6 7) (12 10 8) simpleGrading \
             (4 ((0.5 0.5 3) (0.5 0.5 0.33)) 1) );\nedges ( arc 0 1 (0.5 -0.25 0) arc 4 5 \
             (0.6 -0.2 1.0) );\nboundary ( walls {{ type wall; faces ( (0 3 2 1) (4 5 6 7) \
             (0 4 7 3) (1 2 6 5) (0 1 5 4) (3 7 6 2) ); }} );\n"
        ),
    )
    .unwrap();
    let tutorials = std::env::var("FOAM_TUTORIALS").expect("FOAM_TUTORIALS (source etc/bashrc)");
    for dict in ["fvSchemes", "fvSolution"] {
        std::fs::copy(
            Path::new(&tutorials)
                .join("incompressible/simpleFoam/pitzDaily/system")
                .join(dict),
            skewed.join("system").join(dict),
        )
        .unwrap();
    }
    run("blockMesh", &[], &skewed);
    let worst_3d = compare(&skewed, 960, false);

    // The 2D pitzDaily tutorial (empty front and back).
    let pitz = scratch("pitzdaily");
    let source = Path::new(&tutorials).join("incompressible/simpleFoam/pitzDaily");
    for dir in ["system", "constant", "0"] {
        std::fs::create_dir_all(pitz.join(dir)).unwrap();
        for entry in std::fs::read_dir(source.join(dir)).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() {
                std::fs::copy(entry.path(), pitz.join(dir).join(entry.file_name())).unwrap();
            }
        }
    }
    run("blockMesh", &[], &pitz);
    let worst_2d = compare(&pitz, 12_225, true);
    println!("largest percentile difference: 3D {worst_3d:.2e} %, 2D {worst_2d:.2e} %");
    // A snappyHexMesh mesh, when given: ORION_REAL_STATS_CASE=<meshed case>,
    // ORION_REAL_STATS_CELLS=<its cell count> (the motorBike tutorial: 354,100 cells on v2406
    // with 4 scotch subdomains). The case's own 0/ is not touched when it has none.
    if let (Ok(case), Ok(cells)) = (
        std::env::var("ORION_REAL_STATS_CASE"),
        std::env::var("ORION_REAL_STATS_CELLS"),
    ) {
        let worst = compare(Path::new(&case), cells.parse().unwrap(), false);
        println!("snappyHexMesh case: largest percentile difference {worst:.2e} %");
    }
    let _ = std::fs::remove_dir_all(&skewed);
    let _ = std::fs::remove_dir_all(&pitz);
}
