//! MSH-11, opt-in: three refinement zones with three sizes give three groups in the cell-size
//! histogram. The wing-box case is written by ORION's `case_writer::write_case` with three
//! slab zones (levels 1, 2 and 3) that together cover the whole domain, meshed on the real
//! blockMesh and snappyHexMesh (castellated only, so every cell is a whole refinement level),
//! and `quality_stats::analyse` groups the real mesh's cells by size. The groups must be
//! three, each with the cell count of its refinement level in snappyHexMesh's own `cellLevel`
//! field and the edge length of its level within 1 percent.
//!
//! Needs OpenFOAM v2406 (WSL2 `Ubuntu`, or a `wsl.exe` shim on Linux). Run with
//! `cargo test -p meshing --test real_size_groups -- --ignored --nocapture`.

use geometry::domain::DomainBox;
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};
use meshing::case_writer::{
    background_cells, domain_bounds, write_case, LengthUnit, MeshSettings, PatchLevels,
};
use meshing::poly_topology::PolyTopology;
use meshing::refinement_zone::{RefinementZone, ZoneShape};
use meshing::runner::POLL_INTERVAL;
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const DISTRIBUTION: &str = "Ubuntu";

fn wing_box() -> (TriangleMesh, PatchSet) {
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
    (mesh, patches)
}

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

#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_msh_11_three_zones_with_three_sizes_give_three_size_groups() {
    let dir = std::env::temp_dir().join(format!("orion-real-size-groups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (mesh, patches) = wing_box();
    let domain = DomainBox {
        upstream_chords: 1.0,
        downstream_chords: 2.0,
        ..Default::default()
    };
    let (lo, hi) = domain_bounds(&mesh, &domain);
    let base = 500.0;
    let sizes = background_cells(lo, hi, base).unwrap().1;
    // Three slabs across x that cover the whole domain, finer to the right.
    let third = (hi[0] - lo[0]) / 3.0;
    let slab = |i: usize, level: u32| RefinementZone {
        shape: ZoneShape::Box {
            min: [
                if i == 0 {
                    lo[0] - 1000.0
                } else {
                    lo[0] + third * i as f64
                },
                lo[1] - 1000.0,
                lo[2] - 1000.0,
            ],
            max: [
                if i == 2 {
                    hi[0] + 1000.0
                } else {
                    lo[0] + third * (i + 1) as f64
                },
                hi[1] + 1000.0,
                hi[2] + 1000.0,
            ],
        },
        level,
    };
    let settings = MeshSettings {
        base_cell_size: Some(base),
        surface_levels: vec![PatchLevels {
            patch: "wing".to_string(),
            min: 0,
            max: 0,
            derived: false,
        }],
        zones: vec![slab(0, 1), slab(1, 2), slab(2, 3)],
        ..MeshSettings::default()
    };
    write_case(
        &dir,
        &mesh,
        LengthUnit::Millimetre,
        &domain,
        &[],
        &patches,
        [-500.0, 50.0, 100.0],
        &settings,
    )
    .expect("write_case");
    // Castellated only, with cellLevel written (as the wing-box suite does).
    let dict_path = dir.join("system/snappyHexMeshDict");
    let dict = std::fs::read_to_string(&dict_path)
        .unwrap()
        .replace("snap            true;", "snap            false;")
        .replace("addLayers       true;", "addLayers       false;")
        .replace(
            "mergeTolerance 1e-6;",
            "mergeTolerance 1e-6;\nwriteFlags (scalarLevels);",
        );
    std::fs::write(&dict_path, dict).unwrap();

    let installation = OpenFoamInstallation::new(
        DISTRIBUTION,
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let mut bridge = Wsl2Bridge::for_installation(&installation);
    let case = wsl2_bridge::windows_to_wsl_path(&dir).expect("case folder path");
    let (code, log) = run(&mut bridge, "blockMesh", &["-case", &case]);
    assert_eq!(code, 0, "blockMesh failed:\n{log}");
    let (code, log) = run(
        &mut bridge,
        "snappyHexMesh",
        &["-overwrite", "-case", &case],
    );
    assert_eq!(code, 0, "snappyHexMesh failed:\n{log}");

    let topology = PolyTopology::load(&dir).unwrap();
    let stats = meshing::quality_stats::analyse(&topology);
    let levels = ["0", "constant"]
        .iter()
        .find_map(|t| meshing::cell_level::read_cell_level(&dir, t, stats.cells).ok())
        .expect("a cellLevel field");
    let mut per_level = std::collections::BTreeMap::new();
    for l in &levels {
        *per_level.entry(*l).or_insert(0usize) += 1;
    }
    println!(
        "{} cells; cellLevel counts {per_level:?}; size groups {:?}",
        stats.cells, stats.size_groups
    );
    assert_eq!(
        per_level.keys().copied().collect::<Vec<_>>(),
        [1, 2, 3],
        "the zones should leave exactly levels 1, 2 and 3"
    );
    assert_eq!(stats.size_groups.len(), 3, "{:?}", stats.size_groups);
    let mean_edge = (sizes[0] * sizes[1] * sizes[2]).cbrt() / 1000.0;
    // Groups run smallest first; the levels are listed coarsest first.
    for (group, (level, count)) in stats.size_groups.iter().rev().zip(&per_level) {
        assert_eq!(group.cells, *count, "level {level}");
        let want = mean_edge / f64::from(1u32 << level);
        assert!(
            (group.size - want).abs() / want < 0.01,
            "level {level}: group size {} m, want {want} m",
            group.size
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
