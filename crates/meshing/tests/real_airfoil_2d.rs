//! MSH-06, opt-in: the 2D O-grid around a NACA 0012 written by `block_mesh::o_grid_airfoil`
//! meshes with the real `blockMesh`, has exactly one layer of cells across its thickness with
//! both faces `empty`, passes `checkMesh` as a 2D mesh, and `simpleFoam` runs on it with no
//! warning.
//!
//! Needs `blockMesh`, `checkMesh` and `simpleFoam` on PATH (an OpenFOAM environment
//! sourced). Run with `cargo test -p meshing --test real_airfoil_2d -- --ignored --nocapture`.

use meshing::block_mesh::{o_grid_airfoil, AirfoilOGrid};
use std::path::Path;
use std::process::Command;

fn write(case: &Path, name: &str, class: &str, body: &str) {
    let path = case.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let object = path.file_name().unwrap().to_string_lossy().to_string();
    std::fs::write(
        path,
        format!(
            "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object \
             {object};\n}}\n{body}"
        ),
    )
    .unwrap();
}

fn run(app: &str, case: &Path) -> String {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        // OpenFOAM warns when PWD is not the working folder; keep them the same.
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{app} failed:\n{log}");
    assert!(!log.contains("Warning"), "{app} warned:\n{log}");
    log
}

#[test]
#[ignore = "needs blockMesh, checkMesh and simpleFoam on PATH"]
fn real_msh_06_two_d_airfoil_has_one_empty_layer_and_solves() {
    let case = std::env::temp_dir().join(format!("orion-real-airfoil-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    write(
        &case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 300;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 300;\n",
    );
    write(
        &case,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U);\n\
         div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\n\
         interpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n",
    );
    write(
        &case,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.1; }\n\
         \x20   U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; }\n\
         }\nSIMPLE { nNonOrthogonalCorrectors 0; consistent yes; }\n\
         relaxationFactors { equations { U 0.9; } }\n",
    );
    write(
        &case,
        "constant/transportProperties",
        "dictionary",
        "transportModel Newtonian;\nnu 0.001;\n",
    );
    write(
        &case,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    );
    // Re 1000 at 2 degrees.
    let u = "(1 0.0349 0)";
    let patches = |farfield: &str, airfoil: &str| {
        format!(
            "boundaryField\n{{\n    farfield {{ {farfield} }}\n    airfoil {{ {airfoil} }}\n    \
             front {{ type empty; }}\n    back {{ type empty; }}\n}}\n"
        )
    };
    write(
        &case,
        "0/U",
        "volVectorField",
        &(format!("dimensions [0 1 -1 0 0 0 0];\ninternalField uniform {u};\n")
            + &patches(
                &format!(
                    "type freestreamVelocity; freestreamValue uniform {u}; value uniform {u};"
                ),
                "type noSlip;",
            )),
    );
    write(
        &case,
        "0/p",
        "volScalarField",
        &("dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\n".to_string()
            + &patches(
                "type freestreamPressure; freestreamValue uniform 0; value uniform 0;",
                "type zeroGradient;",
            )),
    );
    let mesh = o_grid_airfoil(&AirfoilOGrid {
        chord: 1.0,
        thickness: 0.12,
        outer_radius: 20.0,
        span: 0.1,
        radial_cells: 60,
        cells_per_sector: 40,
        radial_grading: 200.0,
        blunt_trailing_edge: false,
    })
    .unwrap();
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).unwrap();

    run("blockMesh", &case);
    let check = run("checkMesh", &case);
    assert!(check.contains("Mesh OK."), "{check}");
    assert!(
        check.contains("Mesh has 2 solution (non-empty) directions (1 1 0)"),
        "{check}"
    );
    assert!(check.contains(&format!("cells:            {}", 60 * 40 * 4)));
    // One layer: every point lies on z = 0 or z = span.
    let points = meshing::foam_files::read_points(&case.join("constant/polyMesh/points")).unwrap();
    assert!(points
        .iter()
        .all(|p| p[2].abs() < 1e-12 || (p[2] - 0.1).abs() < 1e-12));
    let boundary = std::fs::read_to_string(case.join("constant/polyMesh/boundary")).unwrap();
    for side in ["front", "back"] {
        let entry = &boundary[boundary.find(&format!("    {side}\n")).unwrap()..];
        let entry = &entry[..entry.find('}').unwrap()];
        assert!(entry.contains("type            empty;"), "{entry}");
        assert!(entry.contains("nFaces          9600;"), "{entry}");
    }
    let solve = run("simpleFoam", &case);
    assert!(solve.trim_end().ends_with("End"), "{solve}");
    let _ = std::fs::remove_dir_all(&case);
}
