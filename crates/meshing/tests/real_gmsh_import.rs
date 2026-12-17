//! MSH-05, opt-in: a Gmsh mesh imported the way `runner::run_import_sequence` does it (copied
//! to `constant/imported.msh`, then `gmshToFoam <case>/constant/imported.msh`) passes ORION's
//! quality gate (`checkMesh -allGeometry` read by `quality_parser`) and `simpleFoam` runs on
//! it to the end.
//!
//! Needs OpenFOAM on PATH and `ORION_REAL_TET_MSH`: a Gmsh 2.2 `.msh` mesh of a duct along x
//! with physical surfaces `inlet`, `outlet`, `walls` and `sphere` (see real_poly_dual.rs). Run
//! with `cargo test -p meshing --test real_gmsh_import -- --ignored --nocapture`.

use meshing::quality_parser::parse_checkmesh_output;
use meshing::runner::{MeshImportFormat, IMPORTED_MESH_FILE};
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

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{app} failed:\n{log}");
    log
}

#[test]
#[ignore = "needs OpenFOAM on PATH and ORION_REAL_TET_MSH"]
fn real_msh_05_gmsh_mesh_imports_and_solves_to_the_end() {
    let msh = std::env::var("ORION_REAL_TET_MSH").expect("set ORION_REAL_TET_MSH");
    let case = std::env::temp_dir().join(format!("orion-real-gmsh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    write(
        &case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 200;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 200;\n",
    );
    write(
        &case,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U);\n\
         div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear limited 0.5; }\n\
         interpolationSchemes { default linear; }\nsnGradSchemes { default limited 0.5; }\n",
    );
    write(
        &case,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.1; }\n\
         \x20   U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; }\n\
         }\nSIMPLE { nNonOrthogonalCorrectors 1; consistent yes; }\n\
         relaxationFactors { equations { U 0.9; } }\n",
    );
    write(
        &case,
        "constant/transportProperties",
        "dictionary",
        "transportModel Newtonian;\nnu 0.01;\n",
    );
    write(
        &case,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    );
    let patches = |inlet: &str, outlet: &str, wall: &str| {
        format!(
            "boundaryField\n{{\n    inlet {{ {inlet} }}\n    outlet {{ {outlet} }}\n    \
             \"(walls|sphere)\" {{ {wall} }}\n}}\n"
        )
    };
    write(
        &case,
        "0/U",
        "volVectorField",
        &("dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (1 0 0);\n".to_string()
            + &patches(
                "type fixedValue; value uniform (1 0 0);",
                "type zeroGradient;",
                "type noSlip;",
            )),
    );
    write(
        &case,
        "0/p",
        "volScalarField",
        &("dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\n".to_string()
            + &patches(
                "type zeroGradient;",
                "type fixedValue; value uniform 0;",
                "type zeroGradient;",
            )),
    );
    let bytes = std::fs::read(&msh).unwrap();
    assert_eq!(MeshImportFormat::detect(&bytes), Ok(MeshImportFormat::Gmsh));
    let imported = case.join("constant").join(IMPORTED_MESH_FILE);
    std::fs::write(&imported, &bytes).unwrap();
    run("gmshToFoam", &[imported.to_str().unwrap()], &case);
    let log = run("checkMesh", &["-allGeometry"], &case);
    let checks = parse_checkmesh_output(&log).unwrap();
    let failed: Vec<_> = checks.iter().filter(|c| !c.passed).collect();
    assert!(failed.is_empty(), "quality gate failed: {failed:?}");
    let solve = run("simpleFoam", &[], &case);
    assert!(solve.contains("Time = 200"), "{solve}");
    assert!(solve.trim_end().ends_with("End"), "{solve}");
    let _ = std::fs::remove_dir_all(&case);
}
