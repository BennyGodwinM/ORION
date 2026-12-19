//! MSH-20, opt-in: the coarse-shock-zone warning on a real Mach 6 blunt body (OpenFOAM v2406).
//!
//! The case: the front half of a 2D cylinder (radius 0.1 m) in Mach 6 air at 1000 Pa and 220 K,
//! inviscid, `rhoCentralFoam` (the gas, schemes and controls from
//! `case_writer::compressible`), on a coarse O-grid to 0.3 m (2 x 25 x 16 cells, 0.0125 m
//! across the shock layer). Billig's standoff distance is 0.044 m, so the recommended size
//! across the shock is 0.0044 m.
//!
//! - MSH-20.1: on the coarse mesh `shock_zone::check_case` gives exactly one warning.
//! - MSH-20.2: the mesh is refined (2 x 125 x 64 cells: 0.0031 m across the shock layer) and
//!   the case is run again; then the warning is gone (spacing across the shock at or below the
//!   recommended size). (`refineMesh` on the shock cells of this O-grid made cells of 70
//!   degrees non-orthogonality on which the Mach 6 start failed, so the refinement is global.)
//!
//! Needs OpenFOAM v2406 on PATH (source its `etc/bashrc`). Run with
//! `cargo test -p meshing --test real_shock_zone -- --ignored --nocapture`.

use case_writer::compressible::{write_forward_step_case, ForwardStepSpec, TransportLaw};
use meshing::poly_topology::PolyTopology;
use meshing::shock_zone::{check_case, recommended_cell_size, BluntBody};
use std::path::Path;
use std::process::Command;

const HDR: &str = "FoamFile { version 2.0; format ascii; class dictionary; object x; }\n";
const RADIUS: f64 = 0.1;
const MACH: f64 = 6.0;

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

/// The two-block O-grid around the front half of the cylinder.
fn block_mesh_dict(around: usize, radial: usize) -> String {
    let (r, ro, dz) = (RADIUS, 3.0 * RADIUS, 0.005);
    let (a, b) = (r / 2f64.sqrt(), ro / 2f64.sqrt());
    format!(
        "{HDR}scale 1;\nvertices ( (0 -{r} -{dz}) (-{r} 0 -{dz}) (0 {r} -{dz}) (0 -{ro} -{dz}) \
         (-{ro} 0 -{dz}) (0 {ro} -{dz}) (0 -{r} {dz}) (-{r} 0 {dz}) (0 {r} {dz}) (0 -{ro} {dz}) \
         (-{ro} 0 {dz}) (0 {ro} {dz}) );\nblocks ( hex (0 1 4 3 6 7 10 9) ({around} {radial} 1) simpleGrading \
         (1 1 1) hex (1 2 5 4 7 8 11 10) ({around} {radial} 1) simpleGrading (1 1 1) );\nedges ( \
         arc 0 1 (-{a} -{a} -{dz}) arc 1 2 (-{a} {a} -{dz}) arc 3 4 (-{b} -{b} -{dz}) \
         arc 4 5 (-{b} {b} -{dz}) arc 6 7 (-{a} -{a} {dz}) arc 7 8 (-{a} {a} {dz}) \
         arc 9 10 (-{b} -{b} {dz}) arc 10 11 (-{b} {b} {dz}) );\nboundary (\n  body {{ type \
         patch; faces ( (0 1 7 6) (1 2 8 7) ); }}\n  inlet {{ type patch; faces ( (3 9 10 4) \
         (4 10 11 5) ); }}\n  outlet {{ type patch; faces ( (0 6 9 3) (2 5 11 8) ); }}\n  \
         frontAndBack {{ type empty; faces ( (0 3 4 1) (1 4 5 2) (6 7 10 9) (7 8 11 10) ); }}\n);\n"
    )
}

/// Rewrites the forward-step boundary conditions of 0/U, 0/p, 0/T for the cylinder's patches.
fn cylinder_fields(case: &Path) {
    for name in ["U", "p", "T"] {
        let path = case.join("0").join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let at = text.find("boundaryField").unwrap();
        let line = |patch: &str| {
            text[at..]
                .lines()
                .find(|l| l.trim_start().starts_with(&format!("{patch} {{")))
                .unwrap()
                .to_string()
        };
        let body = line("obstacle").replace("obstacle", "body");
        let new = format!(
            "{}boundaryField\n{{\n{}\n{body}\n    outlet {{ type zeroGradient; }}\n    \
             frontAndBack {{ type empty; }}\n}}\n",
            &text[..at],
            line("inlet")
        );
        std::fs::write(path, new).unwrap();
    }
}

fn clear_results(case: &Path) {
    for entry in std::fs::read_dir(case).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name != "0" && name.parse::<f64>().is_ok() {
            std::fs::remove_dir_all(entry.path()).unwrap();
        }
    }
}

#[test]
#[ignore = "needs OpenFOAM v2406 (blockMesh, rhoCentralFoam, refineMesh) on PATH"]
fn real_msh_20_mach_6_blunt_body_shock_zone_warning() {
    let case = std::env::temp_dir().join(format!("orion-real-shockzone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    let mut spec = ForwardStepSpec {
        mach: MACH,
        pressure_pa: 1000.0,
        temperature_k: 220.0,
        gas: case_writer::compressible::GasModel {
            transport: TransportLaw::Constant {
                mu_pa_s: 0.0,
                prandtl: 0.72,
            },
            ..case_writer::compressible::GasModel::air_sutherland()
        },
        ..ForwardStepSpec::default()
    };
    spec.time.max_courant = 0.4;
    // Only sets the first time step: small enough for the twice-refined cells (0.0031 m).
    spec.cells_per_step_height = 64;
    spec.time.end_time_s = 1.5e-3; // about 9 passes of the 0.3 m domain at 1784 m/s
    spec.time.write_interval_s = 5e-4;
    write_forward_step_case(&case, &spec).unwrap();
    std::fs::write(case.join("system/blockMeshDict"), block_mesh_dict(25, 16)).unwrap();
    cylinder_fields(&case);
    run("blockMesh", &[], &case);
    run("rhoCentralFoam", &[], &case);

    let recommended = recommended_cell_size(BluntBody::Cylinder, MACH, RADIUS);
    let coarse = check_case(&case, BluntBody::Cylinder, MACH, RADIUS).unwrap();
    println!(
        "coarse: {} shock faces, {} cells, spacing {:.5} m (recommended {recommended:.5} m)",
        coarse.faces,
        coarse.cells.len(),
        coarse.largest_spacing
    );
    let warnings: Vec<String> = coarse.warning().into_iter().collect();
    assert_eq!(
        warnings.len(),
        1,
        "MSH-20.1: one warning on the coarse mesh"
    );
    println!("{}", warnings[0]);

    // Refine: 5 times the cells around the body and 4 times across (0.0031 m across the
    // shock layer, at most 0.0038 m around it), from the same uniform start.
    std::fs::write(case.join("system/blockMeshDict"), block_mesh_dict(125, 64)).unwrap();
    clear_results(&case);
    run("blockMesh", &[], &case);
    run("rhoCentralFoam", &[], &case);
    let zone = check_case(&case, BluntBody::Cylinder, MACH, RADIUS).unwrap();
    println!(
        "refined: {} cells, {} shock faces, spacing {:.5} m",
        PolyTopology::load(&case).unwrap().n_cells(),
        zone.faces,
        zone.largest_spacing
    );
    assert!(zone.faces > 0, "the shock is still found");
    assert_eq!(
        zone.warning(),
        None,
        "MSH-20.2: no warning after refinement (spacing {} vs {recommended})",
        zone.largest_spacing
    );
    let _ = std::fs::remove_dir_all(&case);
}
