//! MSH-03, opt-in: the OpenFOAM v2406 `incompressible/simpleFoam/motorBike` tutorial geometry
//! meshed through ORION's own pipeline (`case_writer::write_case` + `runner::run_mesh_sequence`:
//! blockMesh, snappyHexMesh in its three stages, checkMesh) gives the tutorial's cell count
//! within 10 percent (MSH-03.1) and passes checkMesh (MSH-03.2).
//!
//! The reference count is what the tutorial itself makes under v2406 with 4 MPI ranks
//! (`snappyHexMesh -overwrite`): 353 734 cells, checkMesh OK (measured 19 Dec 2026).
//!
//! The settings are the tutorial's `snappyHexMeshDict` expressed as ORION's settings: base
//! cell 1.0 m, surface level (5 6), feature edges at 30 degrees (level 6), the `refinementBox`
//! (-1 -0.7 0) to (8 0.7 2.5) at level 4, one relative layer (expansion 1.0, final 0.3, minimum
//! 0.1), the tutorial's snap controls and material point (3.0001 3.0001 0.43). ORION's other
//! defaults stay as they are (graded near-surface shell, implicit feature snapping, every
//! non-manifold edge a feature edge); the run with them is within 6 % of the tutorial's count.
//!
//! Differences from the tutorial, for review: ORION's domain is a chord-multiple box around the
//! body, so it has no ground plane. The tutorial's is x -5..15, y -4..4, z 0..8 (20 x 8 x 8 base
//! cells) with a ground that gets a layer; here x is 20 and y 10 base cells wide and z runs from
//! -4.7 to 6.0 m (11 cells of 0.97 m). Those multiples are chosen so the sides are whole base
//! cells: blockMesh rounds the cell count up, and a 20.02 x 10.08 x 10.75 m domain (2.3 chords)
//! made 21 x 11 x 11 cells of 0.92 to 0.98 m, every refinement level smaller with them, and +11.8
//! % cells. The ground layer is about 160 faces.
//!
//! Skewness: the tutorial's own mesh does not pass plain `checkMesh` under v2406 (14 boundary
//! faces with skewness up to 8.8, "Failed 1 mesh checks"), because `checkMesh` flags every face
//! above 4 while snappyHexMesh accepts boundary faces up to 20. ORION's quality gate holds a
//! boundary face to 20 and an internal face to 4 (`runner::accept_boundary_skewness`); this mesh
//! has boundary faces up to about 12 and no internal skew face.
//!
//! Gate: `ORION_REAL_MSH03=1` (OpenFOAM at `ORION_REAL_MSH03_OPENFOAM`, default
//! `/usr/lib/openfoam/openfoam2406`). The STL is made from the tutorial's `motorBike.obj.gz` with
//! `surfaceConvert` unless `ORION_REAL_MSH03_STL` names one. `ORION_REAL_MSH03_CORES` (default 4).
//!
//! `ORION_REAL_MSH03=1 cargo test --release -p meshing --test real_msh03_motorbike -- --nocapture`

use geometry::domain::DomainBox;
use geometry::patch::{Patch, PatchSet};
use meshing::case_writer::{write_case, LayerSettings, LengthUnit, MeshSettings, PatchLevels};
use meshing::poly_topology::PolyTopology;
use meshing::refinement_zone::{RefinementZone, ZoneShape};
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

mod common;
use common::{case_root, install_wsl_shim};

/// The tutorial's own cell count under v2406 with 4 ranks.
const REFERENCE_CELLS: f64 = 353_734.0;
const TOLERANCE: f64 = 0.10;

fn motorbike_stl(openfoam: &str, work: &std::path::Path) -> std::path::PathBuf {
    if let Ok(p) = std::env::var("ORION_REAL_MSH03_STL") {
        return p.into();
    }
    let stl = work.join("motorBike.stl");
    if stl.exists() {
        return stl;
    }
    let obj_gz = format!("{openfoam}/tutorials/resources/geometry/motorBike.obj.gz");
    let script = "source \"$1/etc/bashrc\" >/dev/null 2>&1; \
                  gunzip -c \"$2\" > \"$3/motorBike.obj\" && \
                  surfaceConvert \"$3/motorBike.obj\" \"$3/motorBike.stl\" >/dev/null";
    let status = std::process::Command::new("bash")
        .arg("-c")
        .arg(script)
        .arg("_")
        .arg(openfoam)
        .arg(&obj_gz)
        .arg(work)
        .status()
        .expect("bash runs");
    assert!(
        status.success(),
        "surfaceConvert of the tutorial geometry failed"
    );
    stl
}

#[test]
fn real_msh_03_motorbike_cell_count_and_check_mesh() {
    if std::env::var("ORION_REAL_MSH03").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_MSH03=1 (needs OpenFOAM v2406)");
        return;
    }
    let openfoam = std::env::var("ORION_REAL_MSH03_OPENFOAM")
        .unwrap_or_else(|_| "/usr/lib/openfoam/openfoam2406".to_string());
    let cores: u32 = std::env::var("ORION_REAL_MSH03_CORES")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(4);
    let root = case_root("msh03");
    std::fs::create_dir_all(&root).unwrap();
    install_wsl_shim();
    let installation =
        OpenFoamInstallation::new("Ubuntu", openfoam.clone(), OpenFoamVersion::V2406);

    let stl = motorbike_stl(&openfoam, &root);
    let surface = geometry::stl::parse(&stl).expect("the tutorial STL parses");
    let bbox = surface.bounding_box();
    println!(
        "motorBike: {} triangles, bounds {:?} to {:?}",
        surface.triangles.len(),
        bbox.min,
        bbox.max
    );
    let n = surface.triangles.len() as u32;
    let patches = PatchSet {
        patches: vec![Patch {
            name: "motorBike".to_string(),
            face_indices: (0..n).collect(),
            kind: Default::default(),
        }],
    };

    let settings = MeshSettings {
        base_cell_size: Some(1.0),
        surface_levels: vec![PatchLevels {
            patch: "motorBike".to_string(),
            min: 5,
            max: 6,
            derived: false,
        }],
        zones: vec![RefinementZone {
            shape: ZoneShape::Box {
                min: [-1.0, -0.7, 0.0],
                max: [8.0, 0.7, 2.5],
            },
            level: 4,
        }],
        layers: LayerSettings {
            n_surface_layers: 1,
            expansion_ratio: 1.0,
            final_layer_thickness: 0.3,
            min_thickness: 0.1,
            first_layer_thickness_m: None,
        },
        feature_angle_deg: Some(30.0),
        ..MeshSettings::default()
    };
    // blockMesh rounds the cell count up, so a domain whose sides are not whole base cells has
    // cells smaller than the base size and every refinement level below it smaller too. These
    // multiples of the 2.04 m chord make x 19.99 m and y 9.99 m (20 and 10 base cells of 1 m,
    // as the tutorial's x -5..15 and y -4..4 are 20 and 8); z is 10.66 m, 11 cells of 0.97 m.
    let domain = DomainBox {
        upstream_chords: 2.2781,
        downstream_chords: 6.5076,
<<<<<<< HEAD
        ..DomainBox::default()
=======
        ..Default::default()
>>>>>>> origin/develop
    };
    let case = root.join("motorbike");
    let _ = std::fs::remove_dir_all(&case);
    write_case(
        &case,
        &surface,
        LengthUnit::Metre,
        &domain,
        &[],
        &patches,
        [3.0001, 3.0001, 0.43],
        &settings,
    )
    .expect("write_case");

    let mut bridge = Wsl2Bridge::for_installation(&installation);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let started = std::time::Instant::now();
    let outcome =
        meshing::runner::run_mesh_sequence(&mut bridge, &installation, &case, cores, &stop);
    let elapsed = started.elapsed();
    std::fs::write(case.join("orion-mesh.log"), &outcome.log_text).unwrap();
    assert!(
        outcome.stage_failed.is_none(),
        "stage failed: {:?} {:?}\n{}",
        outcome.stage_failed,
        outcome.failure_cause,
        outcome.log_text
    );
    let cells = PolyTopology::load(&case).expect("the mesh loads").n_cells();
    let failed: Vec<String> = outcome
        .checks
        .iter()
        .filter(|c| !c.passed)
        .map(|c| c.name.clone())
        .collect();
    let deviation = (cells as f64 - REFERENCE_CELLS) / REFERENCE_CELLS;
    println!(
        "MSH-03 motorBike: {cells} cells vs tutorial {REFERENCE_CELLS} ({:+.1} %), {} checks, failed {failed:?}, {elapsed:.0?} on {cores} cores",
        100.0 * deviation,
        outcome.checks.len(),
    );
    if let Some(cov) = meshing::layer_coverage::parse_wall_face_coverage(&outcome.log_text) {
        println!(
            "layer coverage: {} of {} wall faces",
            cov.extruded_faces, cov.total_faces
        );
    }
    assert!(failed.is_empty(), "checkMesh checks failed: {failed:?}");
    assert!(
        deviation.abs() < TOLERANCE,
        "{cells} cells is {:+.1} % from the tutorial's {REFERENCE_CELLS}; MSH-03.1 allows 10 %",
        100.0 * deviation
    );
}
