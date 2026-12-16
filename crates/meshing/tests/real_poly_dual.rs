//! MSH-04, opt-in: a tetrahedral mesh converted the way the Mesh Workspace's "Convert to
//! polyhedral cells" switch does it (`polyDualMesh <POLY_DUAL_FEATURE_ANGLE_DEG> -overwrite`)
//! has only polyhedral cells, each with more than 6 faces, passes ORION's mesh quality gate
//! (`checkMesh -allGeometry` read by `quality_parser`), and `simpleFoam` runs one iteration on
//! it.
//!
//! Needs OpenFOAM on PATH and `ORION_REAL_TET_MSH`: a Gmsh 2.2 `.msh` tetrahedral mesh of a
//! duct along x with physical surfaces `inlet`, `outlet`, `walls` and `sphere` (made, for
//! example, with Gmsh: a 4 x 1 x 1 box minus a sphere of radius 0.25, maximum size 0.12). Run
//! with `cargo test -p meshing --test real_poly_dual -- --ignored --nocapture`.

use meshing::quality_parser::parse_checkmesh_output;
use meshing::runner::POLY_DUAL_FEATURE_ANGLE_DEG;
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
fn real_msh_04_tet_mesh_becomes_polyhedral_and_solves() {
    let msh = std::env::var("ORION_REAL_TET_MSH").expect("set ORION_REAL_TET_MSH");
    let case = std::env::temp_dir().join(format!("orion-real-poly-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    write(
        &case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 1;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 1;\n",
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
    run("gmshToFoam", &[&msh], &case);
    let before = run("checkMesh", &[], &case);
    assert!(
        before.contains("polyhedra:     0"),
        "not a tet mesh:\n{before}"
    );

    let angle = POLY_DUAL_FEATURE_ANGLE_DEG.to_string();
    run("polyDualMesh", &[&angle, "-overwrite"], &case);
    let log = run("checkMesh", &["-allGeometry"], &case);
    for kind in [
        "hexahedra",
        "prisms",
        "wedges",
        "pyramids",
        "tet wedges",
        "tetrahedra",
    ] {
        let line = log
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("{kind}:")))
            .unwrap_or_else(|| panic!("no {kind} line:\n{log}"));
        assert!(line.trim_end().ends_with(" 0"), "{line}");
    }
    // The faces-per-cell breakdown: every row has more than 6 faces.
    let breakdown = &log[log
        .find("Breakdown of polyhedra by number of faces:")
        .unwrap()..];
    let rows: Vec<(u32, u32)> = breakdown
        .lines()
        .skip(2)
        .map_while(|l| {
            let mut w = l.split_whitespace().map(|x| x.parse::<u32>());
            match (w.next(), w.next()) {
                (Some(Ok(f)), Some(Ok(n))) => Some((f, n)),
                _ => None,
            }
        })
        .collect();
    assert!(!rows.is_empty(), "{breakdown}");
    assert!(rows.iter().all(|(faces, _)| *faces > 6), "{rows:?}");
    let checks = parse_checkmesh_output(&log).unwrap();
    let failed: Vec<_> = checks.iter().filter(|c| !c.passed).collect();
    assert!(failed.is_empty(), "quality gate failed: {failed:?}");
    let advisory: Vec<&str> = checks
        .iter()
        .filter(|c| c.advisory == Some(true))
        .map(|c| c.name.as_str())
        .collect();
    eprintln!("polyhedra by faces: {rows:?}\nadvisory rows outside their limit: {advisory:?}");

    let solve = run("simpleFoam", &[], &case);
    assert!(solve.contains("Time = 1"), "{solve}");
    assert!(solve.trim_end().ends_with("End"), "{solve}");
    let _ = std::fs::remove_dir_all(&case);
}
