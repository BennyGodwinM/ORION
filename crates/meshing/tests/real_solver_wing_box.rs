//! Real-solver validation for Epic wrFr73e (issue #55). The wing box reference case
//! (`docs/requirements/fixtures/wing-box.md`) is meshed on real OpenFOAM v2406 and OpenFOAM 11
//! in WSL2 `Ubuntu`, with the case written by ORION's own `case_writer::write_case` and
//! run by its own `runner::run_mesh_sequence`. Nothing here is mocked.
//!
//! These tests need WSL2 with both OpenFOAM installs, so they are `#[ignore]`d in the normal
//! suite. Run them with:
//!
//! ```text
//! cargo test -p meshing --test real_solver_wing_box -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! Scratch cases go under `target/real-solver/<version>/<test>/`. Cell sizes at a surface are
//! measured on the castellated mesh (`snap false; addLayers false;`, run serially with
//! `snappyHexMesh -overwrite` with `writeFlags (scalarLevels)`) from the `cellLevel` field, before snapping moves any
//! vertex.

use geometry::domain::{DomainBox, RefinementBox};
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};
use meshing::case_writer::{
    background_cells, domain_bounds, write_case, LengthUnit, MeshSettings, PatchLevels,
};
use meshing::patch_faces::{named_patches_check, read_boundary};
use meshing::poly_topology::PolyTopology;
use meshing::refinement_zone::{RefinementZone, ZoneShape};
use meshing::runner::{run_mesh_sequence, POLL_INTERVAL};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const DISTRIBUTION: &str = "Ubuntu";

/// The two reference installations (Epic 5VCJdAl's `OpenFoamInstallation`), each with the
/// short name its scratch folders use.
fn installations() -> [(&'static str, OpenFoamInstallation); 2] {
    [
        (
            "v2406",
            OpenFoamInstallation::new(
                DISTRIBUTION,
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
        ),
        (
            "of11",
            OpenFoamInstallation::new(DISTRIBUTION, "/opt/openfoam11", OpenFoamVersion::V11),
        ),
    ]
}
const MATERIAL_POINT: [f32; 3] = [-5000.0, 50.0, 100.0];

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

fn wing_settings(base: f64, min: u32, max: u32) -> MeshSettings {
    MeshSettings {
        base_cell_size: Some(base),
        surface_levels: vec![PatchLevels {
            patch: "wing".to_string(),
            min,
            max,
            derived: false,
        }],
        ..MeshSettings::default()
    }
}

fn scratch(version: &str, test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/real-solver")
        .join(version)
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn write(dir: &Path, settings: &MeshSettings, boxes: &[RefinementBox]) {
    let (mesh, patches, domain) = wing_box();
    write_case(
        dir,
        &mesh,
        LengthUnit::Millimetre,
        &domain,
        boxes,
        &patches,
        MATERIAL_POINT,
        settings,
    )
    .expect("write_case");
}

/// Runs one program to completion; returns its exit code and output.
fn run(bridge: &mut Wsl2Bridge, program: &str, args: &[&str]) -> (i32, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    bridge
        .start(DISTRIBUTION, program, &args)
        .unwrap_or_else(|e| panic!("{program} could not start: {e:?}"));
    let mut log = String::new();
    loop {
        for line in bridge.poll_output() {
            log.push_str(&line);
            log.push('\n');
        }
        if let Some(code) = bridge.try_wait() {
            for line in bridge.poll_output() {
                log.push_str(&line);
                log.push('\n');
            }
            return (code.unwrap_or(-1), log);
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn wsl_path(dir: &Path) -> String {
    wsl2_bridge::windows_to_wsl_path(dir).expect("case dir is on a Windows drive")
}

/// The castellated mesh of the case in `dir`: snapping and layers switched off, run serially
/// with `writeFlags (scalarLevels)`. Returns the snappyHexMesh log.
fn castellate(bridge: &mut Wsl2Bridge, dir: &Path) -> String {
    let dict_path = dir.join("system/snappyHexMeshDict");
    let dict = std::fs::read_to_string(&dict_path).unwrap();
    let dict = dict
        .replace("snap            true;", "snap            false;")
        .replace("addLayers       true;", "addLayers       false;")
        // Writes cellLevel/pointLevel. Neither v2406 nor OpenFOAM 11 has a -writeLevel option;
        // both take this snappyHexMeshDict entry.
        .replace(
            "mergeTolerance 1e-6;",
            "mergeTolerance 1e-6;
writeFlags (scalarLevels);",
        );
    std::fs::write(&dict_path, dict).unwrap();
    let case = wsl_path(dir);
    let (code, log) = run(bridge, "blockMesh", &["-case", &case]);
    assert_eq!(code, 0, "blockMesh failed:\n{log}");
    let (code, log) = run(bridge, "snappyHexMesh", &["-overwrite", "-case", &case]);
    assert_eq!(code, 0, "snappyHexMesh failed:\n{log}");
    log
}

/// Each cell's axis-aligned bounds, in millimetres (the mesh is written in metres).
fn cell_bounds(topology: &PolyTopology, n_cells: usize) -> Vec<([f64; 3], [f64; 3])> {
    let mut bounds = vec![([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]); n_cells];
    for (f, face) in topology.faces.iter().enumerate() {
        let mut cells = vec![topology.owner[f]];
        if let Some(&n) = topology.neighbour.get(f) {
            cells.push(n);
        }
        for c in cells {
            for &p in face {
                for a in 0..3 {
                    let v = topology.points[p][a] * 1000.0;
                    bounds[c].0[a] = bounds[c].0[a].min(v);
                    bounds[c].1[a] = bounds[c].1[a].max(v);
                }
            }
        }
    }
    bounds
}

/// The `cellLevel` field `writeFlags (scalarLevels)` wrote (with `-overwrite`, in the start time).
fn cell_levels(dir: &Path, n_cells: usize) -> Vec<u32> {
    for time in ["0", "constant"] {
        if let Ok(levels) = meshing::cell_level::read_cell_level(dir, time, n_cells) {
            return levels;
        }
    }
    panic!("no cellLevel field under {}", dir.display());
}

/// The cells owning `wing`'s boundary faces.
fn wing_cells(dir: &Path, topology: &PolyTopology) -> Vec<usize> {
    let boundary = read_boundary(dir).unwrap();
    let wing = boundary
        .iter()
        .find(|p| p.name == "wing")
        .expect("wing patch in boundary");
    let mut cells: Vec<usize> = (wing.start_face..wing.start_face + wing.n_faces)
        .map(|f| topology.owner[f])
        .collect();
    cells.sort_unstable();
    cells.dedup();
    cells
}

fn achieved(base: f64) -> [f64; 3] {
    let (mesh, _, domain) = wing_box();
    let (min, max) = domain_bounds(&mesh, &domain);
    background_cells(min, max, base).unwrap().1
}

fn assert_size(bounds: &([f64; 3], [f64; 3]), want: [f64; 3], what: &str) {
    for (a, &want_a) in want.iter().enumerate() {
        let got = bounds.1[a] - bounds.0[a];
        let err = (got - want_a).abs() / want_a;
        assert!(
            err < 0.01,
            "{what}: axis {a} edge {got:.4} mm vs {:.4} mm ({:.3}% off)",
            want_a,
            err * 100.0
        );
    }
}

/// TOR-02-lPT1Yub / TOR-02-92ZLqEt: base 250 mm and `wing` at Min/Max level 5. Every cell that
/// owns a `wing` face in the castellated mesh is at level 5 in `cellLevel`, with edges within
/// 1% of 7.8125 / 7.7546 / 7.7932 mm.
/// MSH-09: the measured surface cell size is the base size divided by 2^level.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_tor_02_lpt1yub_wing_level_5_castellated_cell_size() {
    let base = 250.0;
    let target = achieved(base).map(|s| s / 32.0);
    for (version, installation) in installations() {
        let dir = scratch(version, "lpt1yub");
        write(&dir, &wing_settings(base, 5, 5), &[]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        castellate(&mut bridge, &dir);
        let topology = PolyTopology::load(&dir).unwrap();
        let n_cells = topology.n_cells();
        let block = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(block.contains("(124 81 81)"));
        let levels = cell_levels(&dir, n_cells);
        let bounds = cell_bounds(&topology, n_cells);
        let cells = wing_cells(&dir, &topology);
        assert!(!cells.is_empty(), "{version}: wing has faces");
        for &c in &cells {
            assert_eq!(levels[c], 5, "{version}: cell {c} level");
            assert_size(&bounds[c], target, &format!("{version} wing cell {c}"));
        }
        println!(
            "{version}: castellated mesh {n_cells} cells; {} cells own wing faces, all level 5, \
             edges within 1% of {:.4}/{:.4}/{:.4} mm",
            cells.len(),
            target[0],
            target[1],
            target[2]
        );
    }
}

/// TOR-02-uCWaKpo: the geometry-derived defaults (base 500 mm, `wing` 6/6) resolve the wing:
/// every castellated cell owning a `wing` face is at most 10 mm on every axis.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_tor_02_ucwakpo_defaults_resolve_wing_at_most_10mm() {
    let (mesh, patches, _) = wing_box();
    let settings = meshing::resolution_defaults::default_settings(&mesh, &patches);
    assert_eq!(settings.base_cell_size, Some(500.0));
    let level = settings.surface_levels[0].max;
    for (version, installation) in installations() {
        let dir = scratch(version, "ucwakpo");
        write(&dir, &settings, &[]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        castellate(&mut bridge, &dir);
        let topology = PolyTopology::load(&dir).unwrap();
        let n_cells = topology.n_cells();
        let levels = cell_levels(&dir, n_cells);
        let bounds = cell_bounds(&topology, n_cells);
        let cells = wing_cells(&dir, &topology);
        assert!(!cells.is_empty(), "{version}: wing has faces");
        let mut largest = 0.0f64;
        for &c in &cells {
            assert!(
                levels[c] >= level,
                "{version}: cell {c} level {}",
                levels[c]
            );
            for a in 0..3 {
                let edge = bounds[c].1[a] - bounds[c].0[a];
                largest = largest.max(edge);
                assert!(
                    edge <= 10.0,
                    "{version}: cell {c} edge {edge:.3} mm > 10 mm"
                );
            }
        }
        println!(
            "{version}: defaults base 500 mm, wing {level}/{level}: {} wing cells, largest edge \
             {largest:.4} mm (≤ 10 mm)",
            cells.len()
        );
    }
}

/// The full app pipeline (blockMesh, decomposePar, snappyHexMesh -parallel with layers,
/// reconstructParMesh, checkMesh) at base 250 mm / `wing` 5/5: `wing` has faces, the Named
/// patches check passes (TOR-02-EioUsOx), and the layer report is populated for `wing`.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_full_pipeline_wing_has_faces_and_layer_report() {
    for (version, installation) in installations() {
        let dir = scratch(version, "pipeline");
        write(&dir, &wing_settings(250.0, 5, 5), &[]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let outcome =
            run_mesh_sequence(&mut bridge, &installation, &dir, 4, &AtomicBool::new(false));
        std::fs::write(dir.join("orion-mesh.log"), &outcome.log_text).unwrap();
        assert_eq!(
            outcome.stage_failed, None,
            "{version}: {:?}\n{}",
            outcome.failure_cause, outcome.log_text
        );
        let boundary = read_boundary(&dir).unwrap();
        let wing = boundary.iter().find(|p| p.name == "wing").expect("wing");
        assert!(wing.n_faces > 0, "{version}: wing faces");
        let check = named_patches_check(&dir, &["wing".to_string()]).unwrap();
        assert!(check.passed, "{version}: {:?}", check.problem);
        let layers = outcome
            .layer_coverage
            .iter()
            .find(|l| l.patch == "wing")
            .unwrap_or_else(|| {
                panic!("{version}: no wing layer row: {:?}", outcome.layer_coverage)
            });
        println!(
            "{version}: boundary {:?}; layer report wing: {} faces, {} average layers, {}% of \
             requested thickness; checks: {}",
            boundary
                .iter()
                .map(|p| format!("{}={}", p.name, p.n_faces))
                .collect::<Vec<_>>(),
            layers.faces,
            layers.average_layers,
            layers.percent,
            outcome
                .checks
                .iter()
                .map(|c| format!("{}:{}", c.name, if c.passed { "pass" } else { "FAIL" }))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
}

/// The number after the last `<prefix>cells:` in `log` (snappyHexMesh's `… mesh : cells:N` and
/// checkMesh's `cells:            N` both print a global total, serial or parallel).
fn last_cells_after(log: &str, prefix: &str) -> usize {
    log.lines()
        .rev()
        .find_map(|line| {
            let at = line.find(prefix)? + prefix.len();
            line[at..].split_whitespace().next()?.parse().ok()
        })
        .unwrap_or_else(|| panic!("no `{prefix}` line in:\n{log}"))
}

/// Issue #95: a parallel mesh (2 cores) made by ORION's own runner ends with the snappy
/// mesh at the case root on real v2406 and OpenFOAM 11, not the blockMesh background. On
/// OpenFOAM 11 `reconstructParMesh` is a stub that reconstructs nothing, so the runner must use
/// `reconstructPar -constant` there (`runner::reconstruct_program`). checkMesh, which reads the
/// case root, reports exactly the cell count snappyHexMesh's final mesh had across its
/// processors, which differs from the background's, and `wing` has faces at the root.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_issue_95_parallel_mesh_reaches_the_case_root_on_both_versions() {
    use meshing::runner::{stage_log, MeshStage};
    for (version, installation) in installations() {
        let dir = scratch(version, "parallel-root");
        write(&dir, &wing_settings(250.0, 2, 2), &[]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let outcome =
            run_mesh_sequence(&mut bridge, &installation, &dir, 2, &AtomicBool::new(false));
        std::fs::write(dir.join("orion-mesh.log"), &outcome.log_text).unwrap();
        assert_eq!(
            outcome.stage_failed, None,
            "{version}: {:?}\n{}",
            outcome.failure_cause, outcome.log_text
        );
        assert_eq!(
            outcome.snappy_processes,
            Some(2),
            "{version}: snappy nProcs"
        );
        let snappy = stage_log(&outcome.log_text, MeshStage::SnappyHexMesh);
        let background = last_cells_after(snappy, "Initial mesh : cells:");
        let snappy_cells = last_cells_after(snappy, "mesh : cells:");
        let root_cells = last_cells_after(
            stage_log(&outcome.log_text, MeshStage::CheckMesh),
            "    cells:",
        );
        assert_ne!(
            snappy_cells, background,
            "{version}: snappyHexMesh changed the background mesh"
        );
        assert_eq!(
            root_cells, snappy_cells,
            "{version}: checkMesh at the case root has {root_cells} cells; snappyHexMesh's final \
             mesh has {snappy_cells} (background {background})"
        );
        let boundary = read_boundary(&dir).unwrap();
        let wing = boundary.iter().find(|p| p.name == "wing").expect("wing");
        assert!(wing.n_faces > 0, "{version}: wing faces at the root");
        println!(
            "{version}: 2-core mesh, case root {root_cells} cells = snappy {snappy_cells} \
             (background {background}), wing {} faces",
            wing.n_faces
        );
    }
}

/// TOR-02-MJCfHfs / TOR-02-5mrbAla: base 250 mm, `wing` at level 0, the four fixture zones, and
/// one S-01 box around the wing at level 3. Castellated cells whose centres lie inside each zone
/// measure the achieved size ÷ 2^level within 1%; cells more than 1000 mm from every zone and
/// from the wing measure the achieved base size.
/// MSH-10: each zone's cells have the requested size; cells outside keep the base size.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_tor_02_mjcfhfs_zones_refine_to_their_levels() {
    let base = 250.0;
    let sizes = achieved(base);
    // An S-01 refinement box around the wing with room for fluid cells (issue #83 made the box
    // "Add Refinement Box" creates hold fluid too; see real_issue_83_…).
    let s01_box = RefinementBox {
        center: [500.0, 50.0, 100.0],
        half_extents: [1500.0, 1000.0, 1000.0],
    };
    for (version, installation) in installations() {
        let dir = scratch(version, "zones");
        // The closed-surface zone: a closed 2000 mm cube centred on (14000, 0, 0) mm.
        let cube_stl = dir.join("cube-zone.stl");
        let mut cube = wing_box().0;
        for v in &mut cube.vertices {
            *v = [
                13000.0 + v[0] * 2.0,
                -1000.0 + v[1] * 20.0,
                -1000.0 + v[2] * 10.0,
            ];
        }
        geometry::stl::write(&cube, &cube_stl).unwrap();
        let zones = vec![
            RefinementZone {
                shape: ZoneShape::Box {
                    min: [3000.0, -1000.0, -1000.0],
                    max: [5000.0, 1000.0, 1000.0],
                },
                level: 2,
            },
            RefinementZone {
                shape: ZoneShape::Sphere {
                    centre: [-3000.0, 0.0, 0.0],
                    radius: 1000.0,
                },
                level: 3,
            },
            RefinementZone {
                shape: ZoneShape::Cylinder {
                    point1: [8000.0, 0.0, 0.0],
                    point2: [10000.0, 0.0, 0.0],
                    radius: 800.0,
                },
                level: 2,
            },
            RefinementZone {
                shape: ZoneShape::ClosedSurface {
                    source: cube_stl.clone(),
                },
                level: 1,
            },
        ];
        let mut settings = wing_settings(base, 0, 0);
        settings.zones = zones.clone();
        settings.geometry_box_levels = vec![Some(3)];
        write(&dir, &settings, &[s01_box]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        castellate(&mut bridge, &dir);
        let topology = PolyTopology::load(&dir).unwrap();
        let n_cells = topology.n_cells();
        let levels = cell_levels(&dir, n_cells);
        let bounds = cell_bounds(&topology, n_cells);
        let surface = geometry::stl::parse(&cube_stl).unwrap();
        let centre = |c: usize| [0, 1, 2].map(|a| (bounds[c].0[a] + bounds[c].1[a]) / 2.0);
        let mut summary = Vec::new();
        for (i, zone) in zones.iter().enumerate() {
            let s = (i == 3).then_some(&surface);
            let inside: Vec<usize> = (0..n_cells)
                .filter(|&c| zone.contains(centre(c), s))
                .collect();
            assert!(!inside.is_empty(), "{version}: zone {i} has cells");
            let want = sizes.map(|v| v / f64::from(1u32 << zone.level));
            for &c in &inside {
                assert_eq!(levels[c], zone.level, "{version}: zone {i} cell {c}");
                assert_size(&bounds[c], want, &format!("{version} zone {i} cell {c}"));
            }
            summary.push(format!("zone{i} L{}: {} cells", zone.level, inside.len()));
        }
        // The S-01 box around the wing at level 3 (TOR-02-5mrbAla), away from the wing surface.
        let (bmin, bmax) = (s01_box_bounds(&s01_box).0, s01_box_bounds(&s01_box).1);
        let in_box: Vec<usize> = (0..n_cells)
            .filter(|&c| {
                let p = centre(c);
                (0..3).all(|a| p[a] >= bmin[a] && p[a] <= bmax[a])
            })
            .collect();
        assert!(!in_box.is_empty(), "{version}: S-01 box has cells");
        let want = sizes.map(|v| v / 8.0);
        for &c in &in_box {
            assert_eq!(levels[c], 3, "{version}: S-01 box cell {c}");
            assert_size(&bounds[c], want, &format!("{version} S-01 box cell {c}"));
        }
        summary.push(format!("S-01 box L3: {} cells", in_box.len()));
        // Far from every zone and the wing: the base size.
        let mut regions: Vec<([f64; 3], [f64; 3])> = zones
            .iter()
            .enumerate()
            .map(|(i, z)| z.bounds((i == 3).then_some(&surface)).unwrap())
            .collect();
        regions.push(s01_box_bounds(&s01_box));
        let far: Vec<usize> = (0..n_cells)
            .filter(|&c| {
                let p = centre(c);
                regions.iter().all(|(lo, hi)| {
                    let d2: f64 = (0..3)
                        .map(|a| (lo[a] - p[a]).max(0.0).max(p[a] - hi[a]).powi(2))
                        .sum();
                    d2.sqrt() > 1000.0
                })
            })
            .collect();
        assert!(!far.is_empty());
        for &c in &far {
            assert_eq!(levels[c], 0, "{version}: far cell {c}");
            assert_size(&bounds[c], sizes, &format!("{version} far cell {c}"));
        }
        summary.push(format!("{} far cells at base size", far.len()));
        println!(
            "{version}: {n_cells} castellated cells; {}",
            summary.join("; ")
        );
    }
}

fn s01_box_bounds(b: &RefinementBox) -> ([f64; 3], [f64; 3]) {
    let (c, h) = (b.center.map(f64::from), b.half_extents.map(f64::from));
    (
        [c[0] - h[0], c[1] - h[1], c[2] - h[2]],
        [c[0] + h[0], c[1] + h[1], c[2] + h[2]],
    )
}

/// TOR-02-EioUsOx: base 20000 mm and `wing` at level 0, so no cell resolves the wing. The full
/// pipeline's mesh has no `wing` faces, and the Named patches check fails with the TOR's text.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_tor_02_eiousox_unresolved_wing_fails_named_patches() {
    for (version, installation) in installations() {
        let dir = scratch(version, "eiousox");
        write(&dir, &wing_settings(20000.0, 0, 0), &[]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let outcome =
            // 4 cores: a 1-core run is a separate known problem (`mpirun -np 1 … -parallel`
            // aborts on v2406).
            run_mesh_sequence(&mut bridge, &installation, &dir, 4, &AtomicBool::new(false));
        std::fs::write(dir.join("orion-mesh.log"), &outcome.log_text).unwrap();
        let boundary = read_boundary(&dir);
        let check = named_patches_check(&dir, &["wing".to_string()]).unwrap();
        println!(
            "{version}: stage_failed {:?}; boundary {:?}; Named patches passed={} problem={:?}",
            outcome.stage_failed,
            boundary.as_ref().map(|b| b
                .iter()
                .map(|p| format!("{}={}", p.name, p.n_faces))
                .collect::<Vec<_>>()),
            check.passed,
            check.problem
        );
        assert!(!check.passed, "{version}: the gate must fail");
        assert_eq!(
            check.problem.as_deref(),
            Some(
                "Patch 'wing' has 0 faces: the mesh does not resolve this surface. Reduce the \
                 base cell size or raise the refinement level for 'wing' on the Mesh Workspace, then mesh again."
            )
        );
    }
}

/// The cell count of the mesh at the case root, from the `nCells:` entry of the
/// `constant/polyMesh/owner` header note both OpenFOAM versions write.
fn root_cell_count(dir: &Path) -> usize {
    let owner =
        std::fs::read(dir.join("constant/polyMesh/owner")).expect("constant/polyMesh/owner");
    let head = String::from_utf8_lossy(&owner[..owner.len().min(2000)]).into_owned();
    let at = head.find("nCells:").expect("nCells: in the owner header") + "nCells:".len();
    head[at..]
        .trim_start()
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|n| n.parse().ok())
        .expect("a number after nCells:")
}

/// The blockMesh background's cell count for the wing box at `base`.
fn background_cell_count(base: f64) -> usize {
    let (mesh, _, domain) = wing_box();
    let (min, max) = domain_bounds(&mesh, &domain);
    let counts = background_cells(min, max, base).unwrap().0;
    counts.iter().map(|&n| n as usize).product()
}

/// Issue #80: with a core count of 1, ORION's own runner meshes the wing box serially on
/// real v2406 and OpenFOAM 11 — no decomposePar, no mpirun, no `-parallel`, no reconstruct —
/// and the snappy mesh (with `wing` faces, more cells than the background) is at the case
/// root, checked by checkMesh. Before the fix v2406 aborted `mpirun -np 1 snappyHexMesh
/// -parallel`.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_issue_80_one_core_meshes_serially_on_both_versions() {
    for (version, installation) in installations() {
        let dir = scratch(version, "one-core");
        write(&dir, &wing_settings(250.0, 2, 2), &[]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let outcome =
            run_mesh_sequence(&mut bridge, &installation, &dir, 1, &AtomicBool::new(false));
        std::fs::write(dir.join("orion-mesh.log"), &outcome.log_text).unwrap();
        assert_eq!(
            outcome.stage_failed, None,
            "{version}: {:?}\n{}",
            outcome.failure_cause, outcome.log_text
        );
        assert!(!outcome.checks.is_empty(), "{version}: checkMesh report");
        for absent in [
            "=== decomposePar ===",
            "=== reconstructParMesh ===",
            "mpirun",
        ] {
            assert!(
                !outcome.log_text.contains(absent),
                "{version}: {absent} in a 1-core run"
            );
        }
        let processor_dirs = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("processor"))
            .count();
        assert_eq!(processor_dirs, 0, "{version}: never decomposed");
        let boundary = read_boundary(&dir).unwrap();
        let wing = boundary.iter().find(|p| p.name == "wing").expect("wing");
        assert!(wing.n_faces > 0, "{version}: wing faces");
        let cells = root_cell_count(&dir);
        let background = background_cell_count(250.0);
        assert!(
            cells > background,
            "{version}: {cells} cells at the root vs {background} background cells"
        );
        println!(
            "{version}: 1-core serial mesh, {cells} cells (background {background}), wing {} faces",
            wing.n_faces
        );
    }
}

/// `processor<N>` directories in `dir`.
fn processor_dir_count(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_prefix("processor")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
        .count()
}

/// Issue #80 review: a 1-core re-mesh of a case last meshed on 4 cores, on real v2406 and
/// OpenFOAM 11. The 4-core run leaves `processor0..3` (and a 4-way decomposeParDict); the
/// serial re-mesh clears the processor folders, runs no decomposition, and ends with its own
/// snappy mesh at the case root — checkMesh's count equals the serial snappyHexMesh's final
/// count, not the background's — with `wing` faces.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_issue_80_one_core_remesh_after_a_4_core_mesh_on_both_versions() {
    use meshing::runner::{stage_log, MeshStage};
    for (version, installation) in installations() {
        let dir = scratch(version, "remesh-4-then-1");
        write(&dir, &wing_settings(250.0, 2, 2), &[]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let first = run_mesh_sequence(&mut bridge, &installation, &dir, 4, &AtomicBool::new(false));
        std::fs::write(dir.join("orion-mesh-4.log"), &first.log_text).unwrap();
        assert_eq!(
            first.stage_failed, None,
            "{version} 4-core: {:?}\n{}",
            first.failure_cause, first.log_text
        );
        assert_eq!(first.snappy_processes, Some(4), "{version}: 4-core nProcs");
        let left_over = processor_dir_count(&dir);
        assert!(
            left_over >= 4,
            "{version}: 4-core run left {left_over} processor dirs"
        );

        let mut bridge = Wsl2Bridge::for_installation(&installation);
        let second =
            run_mesh_sequence(&mut bridge, &installation, &dir, 1, &AtomicBool::new(false));
        std::fs::write(dir.join("orion-mesh-1.log"), &second.log_text).unwrap();
        assert_eq!(
            second.stage_failed, None,
            "{version} 1-core re-mesh: {:?}\n{}",
            second.failure_cause, second.log_text
        );
        assert!(
            !second.log_text.contains("mpirun")
                && !second.log_text.contains("=== decomposePar ==="),
            "{version}: the re-mesh ran serially"
        );
        assert_eq!(
            processor_dir_count(&dir),
            0,
            "{version}: processor dirs cleared"
        );
        let snappy = stage_log(&second.log_text, MeshStage::SnappyHexMesh);
        let background = last_cells_after(snappy, "Initial mesh : cells:");
        let snappy_cells = last_cells_after(snappy, "mesh : cells:");
        let root_cells = last_cells_after(
            stage_log(&second.log_text, MeshStage::CheckMesh),
            "    cells:",
        );
        assert_ne!(
            snappy_cells, background,
            "{version}: snappy changed the background"
        );
        assert_eq!(
            root_cells, snappy_cells,
            "{version}: checkMesh vs serial snappy"
        );
        assert_eq!(
            root_cell_count(&dir),
            snappy_cells,
            "{version}: owner header nCells"
        );
        let boundary = read_boundary(&dir).unwrap();
        let wing = boundary.iter().find(|p| p.name == "wing").expect("wing");
        assert!(wing.n_faces > 0, "{version}: wing faces");
        println!(
            "{version}: 4-core mesh then 1-core re-mesh, {left_over} processor dirs cleared, case \
             root {root_cells} cells = serial snappy {snappy_cells} (background {background}), \
             wing {} faces",
            wing.n_faces
        );
    }
}

/// Issue #83 (TOR-01-uyJdbzz / TOR-02-5mrbAla): the box "Add Refinement Box" now creates
/// (`RefinementBox::around_body`: the wing box's bounds plus 0.5 chord upstream and on each
/// side and 1.5 chords downstream, inside the fixture's 10/20-chord domain) holds fluid
/// cells. On real v2406 and OpenFOAM 11, every castellated cell whose centre lies in the box
/// and outside the body is at the default box level 2, with edges within 1% of the achieved
/// base size ÷ 4. The old box, exactly the body's bounds, held no fluid cells to refine.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_issue_83_added_refinement_box_refines_fluid_cells_on_both_versions() {
    let base = 250.0;
    let sizes = achieved(base);
    let (mesh, _, domain) = wing_box();
    let s01_box =
        RefinementBox::around_body(&mesh, &domain).expect("the fixture domain holds the box");
    let (bmin, bmax) = s01_box_bounds(&s01_box);
    let (body_min, body_max) = ([0.0, 0.0, 0.0], [1000.0, 100.0, 200.0]);
    for (version, installation) in installations() {
        let dir = scratch(version, "added-box");
        // `wing` at level 0, so only the box refines; the box keeps its default level.
        write(&dir, &wing_settings(base, 0, 0), &[s01_box]);
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        castellate(&mut bridge, &dir);
        let topology = PolyTopology::load(&dir).unwrap();
        let n_cells = topology.n_cells();
        let levels = cell_levels(&dir, n_cells);
        let bounds = cell_bounds(&topology, n_cells);
        let centre = |c: usize| [0, 1, 2].map(|a| (bounds[c].0[a] + bounds[c].1[a]) / 2.0);
        let in_box: Vec<usize> = (0..n_cells)
            .filter(|&c| {
                let p = centre(c);
                let inside_box = (0..3).all(|a| p[a] >= bmin[a] && p[a] <= bmax[a]);
                let inside_body = (0..3).all(|a| p[a] > body_min[a] && p[a] < body_max[a]);
                inside_box && !inside_body
            })
            .collect();
        // Issue #83 review: the exact level-2 fluid-cell count (the same on both versions) and
        // the claimed edge lengths, not just "more than 100".
        assert_eq!(
            in_box.len(),
            15232,
            "{version}: fluid cells in the added box"
        );
        let want = sizes.map(|v| v / 4.0);
        for (a, claimed) in [62.5, 62.0370, 62.3457].into_iter().enumerate() {
            assert!(
                (want[a] - claimed).abs() < 1e-3,
                "{version}: axis {a} base/4 is {} mm, claimed {claimed} mm",
                want[a]
            );
        }
        for &c in &in_box {
            assert_eq!(levels[c], 2, "{version}: box cell {c}");
            assert_size(&bounds[c], want, &format!("{version} box cell {c}"));
        }
        println!(
            "{version}: added box {bmin:?}..{bmax:?} mm holds {} fluid cells, all level 2 \
             ({:.4} x {:.4} x {:.4} mm)",
            in_box.len(),
            want[0],
            want[1],
            want[2]
        );
    }
}

/// Whether any Linux process still has `case_arg` on its command line (`pgrep -f`; the `pgrep`
/// itself is never listed). Empty when none is left.
fn processes_left(bridge: &mut Wsl2Bridge, case_arg: &str) -> String {
    let (code, out) = run(bridge, "pgrep", &["-a", "-f", case_arg]);
    if code == 1 {
        String::new()
    } else {
        format!("pgrep exit {code}: {out}")
    }
}

/// Every file under `dir` with its size, sorted — to see whether anything is written later.
fn tree_listing(dir: &Path) -> Vec<(String, u64)> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, u64)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                let rel = path.strip_prefix(base).unwrap().display().to_string();
                out.push((rel, entry.metadata().unwrap().len()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// Issue #101 on OpenFOAM v2406 and OpenFOAM 11: Stop during `snappyHexMesh -parallel` (2 cores,
/// `mpirun`) makes `run_mesh_sequence` return as cancelled only once the mesher and its ranks
/// have ended — no process of the case is left — and nothing is written to the case in the
/// 15 s after.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_issue_101_stop_mid_snappy_hex_mesh_waits_for_the_mesher_to_end() {
    for (version, installation) in installations() {
        let dir = scratch(version, "stop-mid-snappy");
        write(&dir, &wing_settings(250.0, 2, 3), &[]);
        let case_arg = wsl_path(&dir);
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let run_flag = std::sync::Arc::clone(&cancelled);
        let run_dir = dir.clone();
        let run_installation = installation.clone();
        let handle = std::thread::spawn(move || {
            let mut bridge = Wsl2Bridge::for_installation(&run_installation);
            run_mesh_sequence(&mut bridge, &run_installation, &run_dir, 2, &run_flag)
        });
        // Wait until snappyHexMesh itself is running (an `mpirun … snappyHexMesh` line).
        let mut probe = Wsl2Bridge::for_installation(&installation);
        let started = std::time::Instant::now();
        let mut last_probe: String;
        loop {
            let (code, out) = run(&mut probe, "pgrep", &["-a", "-f", &case_arg]);
            last_probe = format!("exit {code}: {out}");
            if code == 0 && out.contains("snappyHexMesh") && out.contains("-parallel") {
                break;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(300) && !handle.is_finished(),
                "{version}: snappyHexMesh never seen running; last probe: {last_probe}"
            );
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        let asked = std::time::Instant::now();
        cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        let outcome = handle.join().expect("mesh thread");
        let waited = asked.elapsed().as_secs_f64();
        assert!(outcome.cancelled, "{version}: finished before the stop");
        let left = processes_left(&mut probe, &case_arg);
        assert!(
            left.is_empty(),
            "{version}: still running after the run returned: {left}"
        );
        let at_stop = tree_listing(&dir);
        std::thread::sleep(std::time::Duration::from_secs(15));
        assert_eq!(
            tree_listing(&dir),
            at_stop,
            "{version}: written after the run returned"
        );
        println!(
            "{version}: Stop mid-snappyHexMesh returned after {waited:.1} s with no process \
             left; nothing written in the 15 s after ({} files)",
            at_stop.len()
        );
    }
}

/// Issue #101 review (BAS-08) on OpenFOAM v2406 and OpenFOAM 11: "Kill now" during
/// `snappyHexMesh -parallel` (2 cores, `mpirun`) right after Cancel. `run_mesh_sequence_with_kill`
/// returns only once the whole Linux session is confirmed gone — no process of the case is left —
/// and nothing is written to the case in the 15 s after. A SIGTERM that wins the race is retried
/// (up to 3 runs per version) until the log says Kill now took effect.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_issue_101_kill_now_mid_snappy_hex_mesh_waits_for_the_process_tree_to_be_gone() {
    for (version, installation) in installations() {
        let mut landed = false;
        for attempt in 1..=3 {
            let dir = scratch(version, &format!("kill-now-snappy-{attempt}"));
            write(&dir, &wing_settings(250.0, 2, 3), &[]);
            let case_arg = wsl_path(&dir);
            let cancelled = std::sync::Arc::new(AtomicBool::new(false));
            let kill_now = std::sync::Arc::new(AtomicBool::new(false));
            let (run_flag, run_kill) = (
                std::sync::Arc::clone(&cancelled),
                std::sync::Arc::clone(&kill_now),
            );
            let run_dir = dir.clone();
            let run_installation = installation.clone();
            let handle = std::thread::spawn(move || {
                let mut bridge = Wsl2Bridge::for_installation(&run_installation);
                meshing::runner::run_mesh_sequence_with_kill(
                    &mut bridge,
                    &run_installation,
                    &run_dir,
                    2,
                    &run_flag,
                    &run_kill,
                    &|_| {},
                )
            });
            let mut probe = Wsl2Bridge::for_installation(&installation);
            let started = std::time::Instant::now();
            let mut last_probe: String;
            loop {
                let (code, out) = run(&mut probe, "pgrep", &["-a", "-f", &case_arg]);
                last_probe = format!("exit {code}: {out}");
                if code == 0 && out.contains("snappyHexMesh") && out.contains("-parallel") {
                    break;
                }
                assert!(
                    started.elapsed() < std::time::Duration::from_secs(300)
                        && !handle.is_finished(),
                    "{version}: snappyHexMesh never seen running; last probe: {last_probe}"
                );
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
            let asked = std::time::Instant::now();
            cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
            kill_now.store(true, std::sync::atomic::Ordering::Relaxed);
            let outcome = handle.join().expect("mesh thread");
            let waited = asked.elapsed().as_secs_f64();
            assert!(outcome.cancelled, "{version}: finished before the stop");
            let left = processes_left(&mut probe, &case_arg);
            assert!(
                left.is_empty(),
                "{version}: still running after the run returned: {left}"
            );
            let at_stop = tree_listing(&dir);
            std::thread::sleep(std::time::Duration::from_secs(15));
            assert_eq!(
                tree_listing(&dir),
                at_stop,
                "{version}: written after the run returned"
            );
            if outcome
                .log_text
                .contains("Kill now; the mesher was ended at once")
            {
                landed = true;
                println!(
                    "{version}: Kill now mid-snappyHexMesh returned after {waited:.1} s with no \
                     process left; nothing written in the 15 s after ({} files)",
                    at_stop.len()
                );
                break;
            }
        }
        assert!(
            landed,
            "{version}: Kill now never took effect before the SIGTERM stop"
        );
    }
}

/// Distance from `p` (mm) to the wing box (0,0,0)-(1000,100,200) mm.
fn distance_to_wing_box(p: [f64; 3]) -> f64 {
    let hi = [1000.0, 100.0, 200.0];
    (0..3)
        .map(|a| (0.0 - p[a]).max(p[a] - hi[a]).max(0.0).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// TOR-02-xKYbvAw / TOR-02-UBV5rQX (epic hjPfSiw, MSH-12.1): base 250 mm, `wing` at Min and Max
/// level 5, shells of 100 mm / ratio 5 / 3 shells. In the castellated mesh, before snapping,
/// from the `cellLevel` field, every cell whose centre lies 90–110 mm (0.1 chord), 450–550 mm
/// (0.5 chord) and 900–1100 mm (1.0 chord) from the wing is within one level of 4, 3 and 2, on
/// v2406 and OpenFOAM 11. The written dict holds one merged distance entry.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_tor_02_xkybvaw_shells_set_the_cell_levels_at_0_1_0_5_and_1_0_chord() {
    let mut settings = wing_settings(250.0, 5, 5);
    settings.shells = Some(meshing::refinement_shells::ShellSettings {
        inner_distance: 100.0,
        growth_ratio: 5.0,
        count: 3,
    });
    for (version, installation) in installations() {
        let dir = scratch(version, "xkybvaw");
        write(&dir, &settings, &[]);
        let snappy = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        let regions = snappy.split("refinementRegions").nth(1).unwrap();
        assert_eq!(regions.matches("mode distance;").count(), 1, "{regions}");
        assert!(
            regions.contains("(0.1 4) (0.5 3) (2.5 2)"),
            "{version}: {regions}"
        );
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        castellate(&mut bridge, &dir);
        let topology = PolyTopology::load(&dir).unwrap();
        let n_cells = topology.n_cells();
        let levels = cell_levels(&dir, n_cells);
        let bounds = cell_bounds(&topology, n_cells);
        for (lo, hi, want, chord) in [
            (90.0, 110.0, 4u32, "0.1"),
            (450.0, 550.0, 3, "0.5"),
            (900.0, 1100.0, 2, "1.0"),
        ] {
            let mut seen = Vec::new();
            for c in 0..n_cells {
                let centre = [0, 1, 2].map(|a| (bounds[c].0[a] + bounds[c].1[a]) / 2.0);
                let d = distance_to_wing_box(centre);
                if (lo..=hi).contains(&d) {
                    seen.push(levels[c]);
                    assert!(
                        levels[c].abs_diff(want) <= 1,
                        "{version}: cell {c} at {d:.1} mm ({chord} chord) has level {}, \
                         want {want} ± 1",
                        levels[c]
                    );
                }
            }
            assert!(!seen.is_empty(), "{version}: no cells at {chord} chord");
            let mut histogram = std::collections::BTreeMap::new();
            for l in &seen {
                *histogram.entry(*l).or_insert(0usize) += 1;
            }
            println!(
                "{version}: {chord} chord ({lo}-{hi} mm): {} cells, levels {histogram:?}, want {want} ± 1",
                seen.len()
            );
        }
        println!("{version}: castellated mesh {n_cells} cells");
    }
}

/// Epic hjPfSiw review: a shell count equal to the Max level makes the outermost shell level 0,
/// so the dict carries a `(d 0)` entry. Both versions must accept it: Max level 3, shells of
/// 100 mm / ratio 5 / 3 shells give `(0.1 2) (0.5 1) (2.5 0)` merged with the automatic block, and
/// snappyHexMesh castellates (no error) with cells at the set levels ± 1.
#[test]
#[ignore = "needs WSL2 with OpenFOAM v2406 and OpenFOAM 11"]
fn real_tor_02_ubv5rqx_a_level_0_outer_shell_is_accepted_by_both_versions() {
    let mut settings = wing_settings(250.0, 3, 3);
    settings.shells = Some(meshing::refinement_shells::ShellSettings {
        inner_distance: 100.0,
        growth_ratio: 5.0,
        count: 3,
    });
    for (version, installation) in installations() {
        let dir = scratch(version, "level0-shell");
        write(&dir, &settings, &[]);
        let snappy = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        let regions = snappy.split("refinementRegions").nth(1).unwrap();
        assert!(regions.contains("(2.5 0)"), "{version}: {regions}");
        println!(
            "{version}: levels entry: {}",
            regions
                .lines()
                .find(|l| l.contains("levels"))
                .unwrap()
                .trim()
        );
        let mut bridge = Wsl2Bridge::for_installation(&installation);
        castellate(&mut bridge, &dir);
        let topology = PolyTopology::load(&dir).unwrap();
        let n_cells = topology.n_cells();
        let levels = cell_levels(&dir, n_cells);
        let bounds = cell_bounds(&topology, n_cells);
        for (lo, hi, want, chord) in [
            (90.0, 110.0, 2u32, "0.1"),
            (450.0, 550.0, 1, "0.5"),
            (900.0, 1100.0, 0, "1.0"),
        ] {
            let mut histogram = std::collections::BTreeMap::new();
            for c in 0..n_cells {
                let centre = [0, 1, 2].map(|a| (bounds[c].0[a] + bounds[c].1[a]) / 2.0);
                let d = distance_to_wing_box(centre);
                if (lo..=hi).contains(&d) {
                    *histogram.entry(levels[c]).or_insert(0usize) += 1;
                    assert!(
                        levels[c].abs_diff(want) <= 1,
                        "{version}: cell {c} at {d:.1} mm ({chord} chord) has level {}, want {want} ± 1",
                        levels[c]
                    );
                }
            }
            assert!(
                !histogram.is_empty(),
                "{version}: no cells at {chord} chord"
            );
            println!("{version}: {chord} chord: levels {histogram:?}, want {want} ± 1");
        }
        println!("{version}: castellated mesh {n_cells} cells, level 0 shell accepted");
    }
}
