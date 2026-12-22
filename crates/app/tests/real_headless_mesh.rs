//! PR #86 review: headless meshing (`cli::headless_mesh`, the shared mesher plus the Mesh
//! Workspace's quality gate) on the wing box reference case
//! (`docs/requirements/fixtures/wing-box.md`), on real OpenFOAM v2406 and OpenFOAM 11 in WSL2
//! `Ubuntu`. The case is written by `case_writer::write_case`; nothing is mocked. Run with:
//!
//! ```text
//! cargo test -p app --test real_headless_mesh -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! Scratch cases go under `target/real-solver/<version>/headless-*/`.

use geometry::domain::DomainBox;
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};
use meshing::case_writer::{write_case, LengthUnit, MeshSettings, PatchLevels, SI_LENGTHS_MARKER};
use meshing::patch_faces::{read_boundary, zero_faces_problem};
use std::path::{Path, PathBuf};
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

/// The concurrent-case count (issue #93) that leaves one headless mesh at most 4 cores — these
/// tests share the machine with other work.
fn at_most_4_cores() -> usize {
    let default = wsl2_bridge::detected_default_core_count().expect("cores");
    let concurrent = (default as usize).div_ceil(4).max(1);
    assert!(app::cli::mesh_cores_per_case(default, concurrent) <= 4);
    concurrent
}

fn installations() -> [(&'static str, OpenFoamInstallation); 2] {
    [
        (
            "v2406",
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
        ),
        (
            "of11",
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
        ),
    ]
}

fn wing_box() -> (TriangleMesh, PatchSet, DomainBox) {
    let (x, y, z) = (1000.0f32, 100.0f32, 200.0f32);
    let mesh = TriangleMesh {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [x, 0.0, 0.0],
            [x, y, 0.0],
            [0.0, y, 0.0],
            [0.0, 0.0, z],
            [x, 0.0, z],
            [x, y, z],
            [0.0, y, z],
        ],
        triangles: vec![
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
        ],
    };
    let patches = PatchSet {
        patches: vec![Patch {
            name: "wing".to_string(),
            face_indices: (0..12).collect(),
            kind: Default::default(),
        }],
    };
    let domain = DomainBox {
        upstream_chords: 10.0,
        downstream_chords: 20.0,
        ..Default::default()
    };
    (mesh, patches, domain)
}

fn write_wing_case(version: &str, test: &str, base: f64, level: u32) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/real-solver")
        .join(version)
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let (mesh, patches, domain) = wing_box();
    let settings = MeshSettings {
        base_cell_size: Some(base),
        surface_levels: vec![PatchLevels {
            patch: "wing".to_string(),
            min: level,
            max: level,
            derived: false,
        }],
        ..MeshSettings::default()
    };
    write_case(
        &dir,
        &mesh,
        LengthUnit::Millimetre,
        &domain,
        &[],
        &patches,
        [-5000.0, 50.0, 100.0],
        &settings,
    )
    .expect("write_case");
    dir
}

/// A resolved wing: meshing completes, `wing` has faces, and any gate failure is not Named
/// patches. (`-allGeometry` concave cells may still fail the gate on these meshes: issue #81.)
#[test]
#[ignore = "needs WSL2 Ubuntu with OpenFOAM v2406 and 11"]
fn real_headless_mesh_resolved_wing_passes_named_patches() {
    for (version, installation) in installations() {
        let dir = write_wing_case(version, "headless-resolved", 250.0, 5);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let result = app::cli::headless_mesh(
            &dir,
            &installation,
            &mut bridge,
            at_most_4_cores(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        eprintln!("{version}: {result:?}");
        if let Err(why) = &result {
            assert!(!why.contains("Named patches"), "{version}: {why}");
            assert!(
                !why.contains("named patches could not be read"),
                "{version}: {why}"
            );
            assert!(
                why.starts_with("the mesh failed the quality check"),
                "{version}: {why}"
            );
        }
        let wing = read_boundary(&dir)
            .unwrap()
            .into_iter()
            .find(|p| p.name == "wing")
            .unwrap_or_else(|| panic!("{version}: no wing patch"));
        assert!(wing.n_faces > 0, "{version}");
        eprintln!("{version}: wing {} faces", wing.n_faces);
    }
}

/// Issue #55's failure mode headless: base 20000 mm, levels 0 — the wing is lost, and the case
/// fails with the Named patches problem.
#[test]
#[ignore = "needs WSL2 Ubuntu with OpenFOAM v2406 and 11"]
fn real_headless_mesh_unresolved_wing_fails_named_patches() {
    for (version, installation) in installations() {
        let dir = write_wing_case(version, "headless-unresolved", 20000.0, 0);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let why = app::cli::headless_mesh(
            &dir,
            &installation,
            &mut bridge,
            at_most_4_cores(),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap_err();
        eprintln!("{version}: {why}");
        assert!(
            why.starts_with("the mesh failed the quality check 'Named patches' (see mesh.log): "),
            "{version}: {why}"
        );
        assert!(
            why.contains(&zero_faces_problem("wing")),
            "{version}: {why}"
        );
    }
}

/// The review's case: a snappy case the app did not write (no SI marker) has no S-01 named
/// patches, so it is never failed with "named patches could not be read".
#[test]
#[ignore = "needs WSL2 Ubuntu with OpenFOAM v2406 and 11"]
fn real_headless_mesh_case_not_written_by_the_app_skips_named_patches() {
    for (version, installation) in installations() {
        let dir = write_wing_case(version, "headless-foreign", 20000.0, 0);
        let dict = dir.join("system/blockMeshDict");
        let text = std::fs::read_to_string(&dict).unwrap();
        assert!(text.contains(SI_LENGTHS_MARKER));
        std::fs::write(&dict, text.replace(SI_LENGTHS_MARKER, "// a prepared case")).unwrap();
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let result = app::cli::headless_mesh(
            &dir,
            &installation,
            &mut bridge,
            at_most_4_cores(),
            &std::sync::atomic::AtomicBool::new(false),
        );
        eprintln!("{version}: {result:?}");
        if let Err(why) = &result {
            assert!(!why.contains("Named patches"), "{version}: {why}");
            assert!(
                !why.contains("named patches could not be read"),
                "{version}: {why}"
            );
        }
    }
}

/// Issue #93: a headless sweep of 4 wing-box cases at concurrency 4 shares the machine's
/// default meshing cores between them. Each case's snappyHexMesh runs on
/// `mesh_cores_per_case(default, 4)` cores: serially on 1 core on this 8-core test machine
/// (default 7), so the sweep's meshes use 4 cores in total rather than 4 × 7. Each case's
/// `mesh.log` and snappyHexMesh's own `nProcs` banner show the count it really ran on.
#[cfg(debug_assertions)]
#[test]
#[ignore = "needs WSL2 Ubuntu with OpenFOAM v2406 and 11"]
fn real_headless_sweep_divides_mesh_cores_between_concurrent_cases() {
    let default = wsl2_bridge::detected_default_core_count().expect("cores");
    let each = app::cli::mesh_cores_per_case(default, 4);
    assert!(
        each * 4 <= 4,
        "this test may use at most 4 cores in total ({each} x 4)"
    );
    for (version, installation) in installations() {
        let base = write_wing_case(version, "headless-sweep-cores/wing", 2000.0, 1);
        let folder = base.parent().unwrap().to_path_buf();
        // A rerun starts clean: the sweep refuses to overwrite an earlier run's variants.
        let _ = std::fs::remove_dir_all(folder.join("sweep-variants"));
        let _ = std::fs::remove_dir_all(folder.join("project"));
        std::fs::create_dir_all(folder.join("project")).unwrap();
        let mut sweep = "project = \"project/Wing.orion.json\"\nbase_case = \"wing\"\n\
                         concurrency = 4\n"
            .to_string();
        for _ in 0..4 {
            sweep.push_str("\n[[combinations]]\nend_time = 1\n");
        }
        std::fs::write(folder.join("sweep.toml"), sweep).unwrap();
        let state = folder.join("app-state.json");
        std::fs::write(&state, "{}").unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_orion"))
            .current_dir(&folder)
            .args(["run-script", "sweep.toml", "--headless", "--openfoam"])
            .arg(installation.key())
            .arg("--app-state")
            .arg(&state)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        eprintln!("{version}: {stderr}");
        // The coarse wing (2000 mm cells, level 1) meshes through but has no wing faces, so
        // every case fails 'Named patches' and the sweep exits 1 (#92 review, TOR-04-dOtQK8Z).
        // Only the core split is checked here.
        assert_eq!(out.status.code(), Some(1), "{version}: {stderr}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).lines().count(),
            4,
            "{version}: one result line per case"
        );
        for n in 1..=4 {
            let case = folder.join(format!("sweep-variants/case-{n:04}"));
            let log = std::fs::read_to_string(case.join("mesh.log"))
                .unwrap_or_else(|e| panic!("{version} case {n}: mesh.log ({e})"));
            assert!(
                !log.contains("=== decomposePar ===") || each > 1,
                "{version}"
            );
            if each == 1 {
                assert!(
                    log.contains("Running snappyHexMesh serially on 1 core"),
                    "{version} case {n}"
                );
            } else {
                assert!(
                    log.contains(&format!(
                        "Running snappyHexMesh in parallel on {each} processes"
                    )),
                    "{version} case {n}"
                );
            }
            // snappyHexMesh's own banner: the process count it really ran on.
            let nprocs = log
                .lines()
                .find_map(|l| l.trim().strip_prefix("nProcs"))
                .and_then(|r| r.trim_start_matches([' ', ':']).trim().parse::<u32>().ok());
            assert_eq!(nprocs, Some(each), "{version} case {n}");
            assert!(
                log.contains("=== checkMesh ==="),
                "{version} case {n}: meshed through"
            );
        }
    }
}
