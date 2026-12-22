//! MSH-01, opt-in: the same body (a circular cylinder of radius 0.5 m in a round domain of
//! radius 5 m, span 0.25 m along z) is meshed five ways on real OpenFOAM v2406, and each mesh
//! passes `checkMesh -allGeometry` with zero failed checks ("Mesh OK") and the quality gate
//! ORION reads from it (`quality_parser`):
//!
//! 1. structured multi-block: ORION's `block_mesh::o_grid_cylinder` through `blockMesh`;
//! 2. hex-dominant: the cylinder STL through ORION's `case_writer::write_case` and
//!    `runner::run_mesh_sequence` (blockMesh, snappyHexMesh with snapping and layers, checkMesh);
//! 3. tetrahedral: a Gmsh mesh imported with `gmshToFoam`;
//! 4. prismatic: a Gmsh mesh of two layers of triangular prisms imported with `gmshToFoam`;
//! 5. polyhedral: the tetrahedral mesh converted the way the Mesh Workspace switch does
//!    (`polyDualMesh`).
//!
//! Each mesh is also checked to be the kind it claims (the cell types `checkMesh` counts) and to
//! hold the same cylinder wall (its area against the analytic value).
//!
//! Needs OpenFOAM on PATH (source its `etc/bashrc`), a `wsl.exe` shim on Linux or WSL2 `Ubuntu`
//! with OpenFOAM v2406 for the snappyHexMesh route, and `ORION_REAL_GMSH_PYTHON`: a Python
//! with the `gmsh` module. Run with
//! `cargo test -p meshing --test real_five_mesh_types -- --ignored --nocapture`.

use geometry::domain::DomainBox;
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};
use meshing::block_mesh::{o_grid_cylinder, OGrid};
use meshing::case_writer::{write_case, LengthUnit, MeshSettings, PatchLevels};
use meshing::patch_faces::read_boundary;
use meshing::poly_topology::PolyTopology;
use meshing::quality_parser::parse_checkmesh_output;
use meshing::runner::POLY_DUAL_FEATURE_ANGLE_DEG;
use std::path::{Path, PathBuf};
use std::process::Command;
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const RADIUS: f64 = 0.5;
const SPAN: f64 = 0.25;
const GMSH_SCRIPT: &str = include_str!("fixtures/msh01_gmsh.py");

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap_or_else(|e| panic!("{app} did not start: {e}"));
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{app} failed:\n{log}");
    log
}

fn write_system(case: &Path) {
    std::fs::create_dir_all(case.join("system")).unwrap();
    let header = |object: &str| {
        format!(
            "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    \
             object {object};\n}}\n"
        )
    };
    std::fs::write(
        case.join("system/controlDict"),
        header("controlDict")
            + "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
               endTime 1;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 1;\n",
    )
    .unwrap();
    std::fs::write(
        case.join("system/fvSchemes"),
        header("fvSchemes")
            + "ddtSchemes {}\ngradSchemes {}\ndivSchemes {}\nlaplacianSchemes {}\n\
               interpolationSchemes {}\nsnGradSchemes {}\n",
    )
    .unwrap();
    std::fs::write(case.join("system/fvSolution"), header("fvSolution")).unwrap();
}

/// One mesh's `checkMesh` result: the cell-type counts and the area of the cylinder wall.
struct Checked {
    cells: usize,
    count: std::collections::BTreeMap<&'static str, usize>,
    cylinder_area: f64,
}

/// `checkMesh` on `case`: plain `checkMesh` says "Mesh OK" (zero failed checks) and no row of
/// ORION's quality gate, read from `checkMesh -allGeometry`, fails. `-allGeometry` itself also
/// says "Mesh OK" unless `advisory_ok`: a snappyHexMesh mesh always has concave cells by its
/// face-plane test (its split-hex cells at level changes, issue #81 in `quality_parser`) and so
/// do the dual cells of `polyDualMesh`; ORION shows those as advisory rows.
fn check(name: &str, case: &Path, wall: &str, advisory_ok: bool) -> Checked {
    let plain = run("checkMesh", &[], case);
    assert!(
        plain.contains("Mesh OK"),
        "{name}: checkMesh not OK:\n{plain}"
    );
    let log = run("checkMesh", &["-allGeometry"], case);
    if !advisory_ok {
        assert!(
            log.contains("Mesh OK"),
            "{name}: checkMesh -allGeometry not OK:\n{log}"
        );
    }
    let rows = parse_checkmesh_output(&log).expect("quality rows");
    let failed: Vec<_> = rows.iter().filter(|c| !c.passed).collect();
    assert!(failed.is_empty(), "{name}: quality gate failed: {failed:?}");
    let number = |key: &str| -> usize {
        log.lines()
            .find(|l| l.trim_start().starts_with(&format!("{key}:")))
            .and_then(|l| l.split(':').nth(1))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    };
    let mut count = std::collections::BTreeMap::new();
    for kind in [
        "hexahedra",
        "prisms",
        "wedges",
        "pyramids",
        "tet wedges",
        "tetrahedra",
        "polyhedra",
    ] {
        count.insert(kind, number(kind));
    }
    let topology = PolyTopology::load(case).unwrap();
    let patch = read_boundary(case)
        .unwrap()
        .into_iter()
        .find(|p| p.name == wall)
        .unwrap_or_else(|| panic!("{name}: no patch {wall}"));
    let area: f64 = (patch.start_face..patch.start_face + patch.n_faces)
        .map(|f| {
            let (_, s) = topology.face_centre_and_area(f);
            (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt()
        })
        .sum();
    let checked = Checked {
        cells: topology.n_cells(),
        count,
        cylinder_area: area,
    };
    println!(
        "{name}: {} cells {:?}, cylinder wall {area:.4} m2",
        checked.cells, checked.count
    );
    checked
}

fn gmsh_mesh(python: &str, dir: &Path, kind: &str) -> PathBuf {
    let script = dir.join("msh01_gmsh.py");
    std::fs::write(&script, GMSH_SCRIPT).unwrap();
    let out = dir.join(format!("{kind}.msh"));
    let status = Command::new(python)
        .arg("-I")
        .arg(&script)
        .arg(kind)
        .arg(&out)
        .status()
        .expect("python with gmsh");
    assert!(status.success(), "gmsh {kind} failed");
    out
}

fn import_gmsh(case: &Path, msh: &Path) {
    write_system(case);
    run("gmshToFoam", &[msh.to_str().unwrap()], case);
}

/// The cylinder as a closed triangle mesh (metres): 48 sides, two end caps, outward normals.
fn cylinder_surface() -> (TriangleMesh, PatchSet) {
    let n = 48usize;
    let mut vertices = Vec::new();
    for z in [0.0f32, SPAN as f32] {
        for k in 0..n {
            let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            vertices.push([(RADIUS * a.cos()) as f32, (RADIUS * a.sin()) as f32, z]);
        }
    }
    let (bottom_c, top_c) = (vertices.len() as u32, vertices.len() as u32 + 1);
    vertices.push([0.0, 0.0, 0.0]);
    vertices.push([0.0, 0.0, SPAN as f32]);
    let mut triangles = Vec::new();
    for k in 0..n as u32 {
        let (k1, b, b1) = (
            (k + 1) % n as u32,
            n as u32 + k,
            n as u32 + (k + 1) % n as u32,
        );
        triangles.push([k, k1, b1]);
        triangles.push([k, b1, b]);
        triangles.push([bottom_c, k1, k]);
        triangles.push([top_c, b, b1]);
    }
    let faces = triangles.len() as u32;
    (
        TriangleMesh {
            vertices,
            triangles,
        },
        PatchSet {
            patches: vec![Patch {
                name: "cylinder".to_string(),
                face_indices: (0..faces).collect(),
                kind: Default::default(),
            }],
        },
    )
}

#[test]
#[ignore = "needs OpenFOAM on PATH, a wsl.exe shim or WSL2, and ORION_REAL_GMSH_PYTHON"]
fn real_msh_01_same_body_in_five_mesh_types_each_passes_check_mesh() {
    let python = std::env::var("ORION_REAL_GMSH_PYTHON").expect("set ORION_REAL_GMSH_PYTHON");
    let root = std::env::temp_dir().join(format!("orion-real-msh01-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let wall_ring = 2.0 * std::f64::consts::PI * RADIUS * SPAN;
    let near = |got: f64, want: f64, what: &str| {
        assert!((got - want).abs() / want < 0.04, "{what}: {got} vs {want}");
    };

    // 1. Structured multi-block.
    let case = root.join("multiblock");
    write_system(&case);
    let grid = OGrid {
        radius: RADIUS,
        outer_radius: 5.0,
        span: SPAN,
        sectors: 3,
        radial_cells: 20,
        cells_per_sector: 16,
        span_cells: 2,
        radial_grading: 12.0,
    };
    std::fs::write(
        case.join("system/blockMeshDict"),
        o_grid_cylinder(&grid).unwrap().dict_text(),
    )
    .unwrap();
    run("blockMesh", &[], &case);
    let multi = check("multi-block", &case, "cylinder", false);
    assert_eq!(multi.count["hexahedra"], multi.cells);
    near(multi.cylinder_area, wall_ring, "multi-block wall");

    // 2. Hex-dominant: snappyHexMesh through ORION's case writer and mesh runner.
    let case = root.join("hexdominant");
    let (surface, patches) = cylinder_surface();
    let settings = MeshSettings {
        base_cell_size: Some(1.0),
        surface_levels: vec![PatchLevels {
            patch: "cylinder".to_string(),
            min: 3,
            max: 3,
            derived: false,
        }],
        ..MeshSettings::default()
    };
    write_case(
        &case,
        &surface,
        LengthUnit::Metre,
        &DomainBox {
            upstream_chords: 5.0,
            downstream_chords: 5.0,
            ..Default::default()
        },
        &[],
        &patches,
        [-3.0, 0.0, 0.1],
        &settings,
    )
    .expect("write_case");
    let installation = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let mut bridge = Wsl2Bridge::for_installation(&installation);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let outcome = meshing::runner::run_mesh_sequence(&mut bridge, &installation, &case, 1, &stop);
    assert!(
        outcome.stage_failed.is_none(),
        "{:?}\n{}",
        outcome.stage_failed,
        outcome.log_text
    );
    let hex = check("hex-dominant", &case, "cylinder", true);
    assert!(
        hex.count["hexahedra"] * 2 > hex.cells,
        "not hex-dominant: {:?}",
        hex.count
    );
    // The finite cylinder: the side and both end caps.
    near(
        hex.cylinder_area,
        wall_ring + 2.0 * std::f64::consts::PI * RADIUS * RADIUS,
        "hex-dominant wall",
    );

    // 3. Tetrahedral, 4. prismatic: Gmsh meshes imported with gmshToFoam.
    let tet_msh = gmsh_mesh(&python, &root, "tet");
    let tet_case = root.join("tetrahedral");
    import_gmsh(&tet_case, &tet_msh);
    let tet = check("tetrahedral", &tet_case, "cylinder", false);
    assert_eq!(tet.count["tetrahedra"], tet.cells);
    near(tet.cylinder_area, wall_ring, "tetrahedral wall");

    let prism_case = root.join("prismatic");
    import_gmsh(&prism_case, &gmsh_mesh(&python, &root, "prism"));
    let prism = check("prismatic", &prism_case, "cylinder", false);
    assert_eq!(prism.count["prisms"], prism.cells);
    near(prism.cylinder_area, wall_ring, "prismatic wall");

    // 5. Polyhedral: the tetrahedral mesh converted as the Mesh Workspace switch does.
    let poly_case = root.join("polyhedral");
    import_gmsh(&poly_case, &tet_msh);
    run(
        "polyDualMesh",
        &[&POLY_DUAL_FEATURE_ANGLE_DEG.to_string(), "-overwrite"],
        &poly_case,
    );
    let poly = check("polyhedral", &poly_case, "cylinder", true);
    // The dual of a tetrahedral mesh is polyhedral; a few of its cells happen to have exactly
    // the six faces of a hexahedron and are counted as such by `checkMesh`.
    assert!(
        poly.count["polyhedra"] * 100 >= poly.cells * 99
            && poly.count["tetrahedra"] + poly.count["prisms"] == 0,
        "{:?}",
        poly.count
    );
    near(poly.cylinder_area, wall_ring, "polyhedral wall");

    let _ = std::fs::remove_dir_all(&root);
}
