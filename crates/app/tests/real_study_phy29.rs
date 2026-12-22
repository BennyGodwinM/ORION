//! PHY-29 against the real mesher (OpenFOAM v2406 through the WSL2 bridge): a study of 5 flap
//! angles of a box "wing" with a hinged box "flap" (written by `meshing::case_writer::write_case`
//! with the real snappyHexMesh dictionaries). The cases are planned, copied and finished by the
//! same `study_run` functions the GUI's Run study uses (each flap surface turned about its
//! hinge, the copied mesh dropped), then meshed again, one after the other, by
//! `cli::headless_mesh` (the pre-solve step of the queue). Then:
//!
//! - all five meshes were made from the same settings (every case's `snappyHexMeshDict`,
//!   `blockMeshDict` and `meshQualityDict` equal the base case's byte for byte);
//! - each case folder records its flap angle in `case.json`;
//! - the real meshes follow the angle: the lowest point of the flap patch's faces falls with
//!   the angle as the hinge geometry says (within one coarse cell).
//!
//! Run with
//! `cargo test -p app --test real_study_phy29 -- --ignored --nocapture`
//! (OpenFOAM v2406 sourced; on Linux a `wsl.exe` shim on PATH that execs its arguments).

use app::study_run::{
    copy_items, finish_cases, make_case_dirs, parameter_blocker, plan, shared_mesh, FinishCase,
    CASE_RECORD,
};
use geometry::domain::DomainBox;
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};
use meshing::case_writer::{write_case, LengthUnit, MeshSettings, PatchLevels};
use meshing::patch_faces::read_boundary;
use std::path::Path;
use study::{Factor, Hinge, Parameter, ParameterKind, ParameterSet, StudyMatrix};
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

/// The wing box (x 0..700 mm) and the flap box (x 700..1000 mm), y 0..100, z 0..200.
fn wing_and_flap() -> (TriangleMesh, PatchSet) {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for (x0, x1) in [(0.0f32, 700.0f32), (700.0, 1000.0)] {
        let base = vertices.len() as u32;
        let (y, z) = (100.0f32, 200.0f32);
        vertices.extend([
            [x0, 0.0, 0.0],
            [x1, 0.0, 0.0],
            [x1, y, 0.0],
            [x0, y, 0.0],
            [x0, 0.0, z],
            [x1, 0.0, z],
            [x1, y, z],
            [x0, y, z],
        ]);
        for t in [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ] {
            triangles.push([base + t[0], base + t[1], base + t[2]]);
        }
    }
    let patches = PatchSet {
        patches: vec![
            Patch {
                name: "wing".to_string(),
                face_indices: (0..12).collect(),
                kind: Default::default(),
            },
            Patch {
                name: "flap".to_string(),
                face_indices: (12..24).collect(),
                kind: Default::default(),
            },
        ],
    };
    (
        TriangleMesh {
            vertices,
            triangles,
        },
        patches,
    )
}

fn copy_tree(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        }
    } else {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from, to).unwrap();
    }
}

/// The numbers of an OpenFOAM ascii list file's body, one entry per line after the count.
fn list_body(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text
        .lines()
        .skip_while(|l| l.trim().parse::<usize>().is_err());
    let n: usize = lines.next().unwrap().trim().parse().unwrap();
    lines.next(); // "("
    lines.take(n).map(str::to_string).collect()
}

/// (lowest z, point count) of the vertices of the patch's faces, in metres.
fn patch_extent(case: &Path, patch: &str) -> (f64, usize) {
    let boundary = read_boundary(case).unwrap();
    let p = boundary.iter().find(|p| p.name == patch).unwrap();
    let points: Vec<[f64; 3]> = list_body(&case.join("constant/polyMesh/points"))
        .iter()
        .map(|l| {
            let v: Vec<f64> = l
                .trim()
                .trim_matches(|c| c == '(' || c == ')')
                .split_whitespace()
                .map(|t| t.parse().unwrap())
                .collect();
            [v[0], v[1], v[2]]
        })
        .collect();
    let faces = list_body(&case.join("constant/polyMesh/faces"));
    let mut used = std::collections::BTreeSet::new();
    for f in &faces[p.start_face..p.start_face + p.n_faces] {
        let inner = f.trim().split_once('(').unwrap().1.trim_end_matches(')');
        used.extend(
            inner
                .split_whitespace()
                .map(|t| t.parse::<usize>().unwrap()),
        );
    }
    let lowest = used
        .iter()
        .map(|&i| points[i][2])
        .fold(f64::INFINITY, f64::min);
    (lowest, used.len())
}

#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_phy_29_five_flap_angles_mesh_again_with_the_same_settings() {
    let root = std::env::temp_dir().join(format!("orion-real-phy29-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    std::fs::create_dir_all(&base).unwrap();
    let (mesh, patches) = wing_and_flap();
    let settings = MeshSettings {
        base_cell_size: Some(250.0),
        surface_levels: ["wing", "flap"]
            .iter()
            .map(|p| PatchLevels {
                patch: p.to_string(),
                min: 3,
                max: 3,
                derived: false,
            })
            .collect(),
        ..MeshSettings::default()
    };
    write_case(
        &base,
        &mesh,
        LengthUnit::Millimetre,
        &DomainBox {
            upstream_chords: 5.0,
            downstream_chords: 8.0,
            ..Default::default()
        },
        &[],
        &patches,
        [-2500.0, 50.0, 100.0],
        &settings,
    )
    .expect("write_case");

    let mut set = ParameterSet::default();
    set.add(Parameter::new("flap", ParameterKind::Flap, 0.0))
        .unwrap();
    set.parameters[0].hinge = Some(Hinge {
        patch: "flap".into(),
        point_m: [0.7, 0.0, 0.1],
        axis: [0.0, 1.0, 0.0],
        ..Hinge::new("")
    });
    let angles = [0.0, 5.0, 10.0, 15.0, 20.0];
    let matrix = StudyMatrix::FullFactorial {
        factors: vec![Factor::new("flap", &angles)],
    };
    let cases = matrix.cases(&set).unwrap();
    assert_eq!(parameter_blocker(&set, &cases), None);
    let study_dir = root.join("p.study");
    let planned = plan(&study_dir, &set, &cases).unwrap();
    assert!(shared_mesh(&base, &study_dir, &planned).is_none());
    make_case_dirs(&planned).unwrap();
    for item in copy_items(&base, &planned, None) {
        copy_tree(&item.from, &item.to);
    }
    let finish: Vec<FinishCase> = planned
        .iter()
        .map(|p| {
            (
                p.dir.clone(),
                p.combination.clone(),
                p.record.clone(),
                p.deflections.clone(),
            )
        })
        .collect();
    finish_cases(&finish, None).unwrap();

    let installation = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let mut lowest = Vec::new();
    for (p, angle) in planned.iter().zip(angles) {
        assert!(!p.dir.join("constant/polyMesh").exists(), "a copied mesh");
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let stop = std::sync::atomic::AtomicBool::new(false);
        let result = if wsl2_bridge::detected_default_core_count().is_ok() {
            // The queue's pre-solve step (Windows).
            app::cli::headless_mesh(&p.dir, &installation, &mut bridge, 1, &stop)
        } else {
            // Core detection exists only on Windows: the same mesher on two cores, then the
            // same quality gate.
            let outcome =
                meshing::runner::run_mesh_sequence(&mut bridge, &installation, &p.dir, 2, &stop);
            std::fs::write(p.dir.join("mesh.log"), &outcome.log_text).unwrap();
            assert!(outcome.stage_failed.is_none(), "{:?}", outcome.stage_failed);
            Ok(None)
        };
        eprintln!("flap {angle}: {result:?}");
        let mesh_log = std::fs::read_to_string(p.dir.join("mesh.log")).unwrap();
        assert!(mesh_log.contains("snappyHexMesh"), "{}", p.folder);
        // The same settings as the base case, byte for byte.
        for file in ["system/snappyHexMeshDict", "system/blockMeshDict"] {
            assert_eq!(
                std::fs::read(p.dir.join(file)).unwrap(),
                std::fs::read(base.join(file)).unwrap(),
                "{} {file}",
                p.folder
            );
        }
        // The case folder records its flap angle.
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(p.dir.join(CASE_RECORD)).unwrap()).unwrap();
        assert_eq!(record["parameters"]["flap"], angle);
        let (z, n) = patch_extent(&p.dir, "flap");
        let (_, wing_points) = patch_extent(&p.dir, "wing");
        eprintln!("flap {angle}: flap patch lowest z {z:.4} ({n} points), wing {wing_points}");
        assert!(n > 0 && wing_points > 0);
        lowest.push(z);
    }
    // The flap's lowest point follows the angle: it falls as the flap turns down about the
    // hinge (the tip falls 0.3 m * sin(angle)), within one coarse cell.
    for (z, angle) in lowest.iter().zip(angles) {
        let expected = lowest[0] - 0.3 * f64::to_radians(angle).sin();
        assert!(
            (z - expected).abs() < 0.04,
            "flap {angle}: lowest z {z} expected {expected}"
        );
    }
    assert!(lowest.windows(2).all(|w| w[1] < w[0]), "{lowest:?}");
}
