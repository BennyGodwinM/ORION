//! MSH-07, opt-in: the axisymmetric (wedge) pipe written by `block_mesh::wedge_pipe` meshes
//! with the real `blockMesh` (front and back wedge patches), passes `checkMesh`, and laminar
//! pipe flow solved on it with `simpleFoam` gives the analytic (Hagen-Poiseuille) profile
//! u = 2 U (1 - r²/R²) within 2 percent of the centre-line speed.
//!
//! Needs `blockMesh`, `checkMesh`, `simpleFoam` and `postProcess` on PATH (an OpenFOAM
//! environment sourced). Run with
//! `cargo test -p meshing --test real_wedge_pipe -- --ignored --nocapture`.

use meshing::block_mesh::{wedge_pipe, WedgePipe};
use std::path::Path;
use std::process::Command;

fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object \
         {object};\n}}\n"
    )
}

fn write(case: &Path, name: &str, class: &str, body: &str) {
    let path = case.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let object = path.file_name().unwrap().to_string_lossy().to_string();
    std::fs::write(path, header(class, &object) + body).unwrap();
}

/// The `internalField` vectors of an ASCII OpenFOAM vector field file.
fn internal_vectors(path: &Path) -> Vec<[f64; 3]> {
    let text = std::fs::read_to_string(path).unwrap();
    let rest = &text[text.find("internalField").unwrap()..];
    let mut lines = rest.lines().skip(1);
    let n: usize = lines.next().unwrap().trim().parse().unwrap();
    lines
        .skip(1)
        .take(n)
        .map(|l| {
            let v: Vec<f64> = l
                .trim()
                .trim_matches(|c| c == '(' || c == ')')
                .split_whitespace()
                .map(|x| x.parse().unwrap())
                .collect();
            [v[0], v[1], v[2]]
        })
        .collect()
}

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        // OpenFOAM warns when PWD is not the working folder; keep them the same.
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{app} failed:\n{log}");
    log
}

#[test]
#[ignore = "needs blockMesh, checkMesh, simpleFoam and postProcess on PATH"]
fn real_msh_07_wedge_pipe_flow_matches_the_analytic_profile() {
    let case = std::env::temp_dir().join(format!("orion-real-wedge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    let (radius, speed) = (0.5, 1.0);
    // Re = U D / nu = 10: the profile is fully developed within a diameter of the inlet.
    write(
        &case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 2000;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 2000;\n\
         writeFormat ascii;\nwritePrecision 12;\n",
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
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-10; relTol 0.1; }\n\
         \x20   U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-10; relTol 0.1; }\n\
         }\nSIMPLE { nNonOrthogonalCorrectors 0; consistent yes; }\n\
         relaxationFactors { equations { U 0.9; } }\n",
    );
    write(
        &case,
        "constant/transportProperties",
        "dictionary",
        "transportModel Newtonian;\nnu 0.1;\n",
    );
    write(
        &case,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    );
    let patches = |inlet: &str, outlet: &str, wall: &str| {
        format!(
            "boundaryField\n{{\n    inlet {{ {inlet} }}\n    outlet {{ {outlet} }}\n    wall \
             {{ {wall} }}\n    front {{ type wedge; }}\n    back {{ type wedge; }}\n    axis \
             {{ type empty; }}\n}}\n"
        )
    };
    write(
        &case,
        "0/U",
        "volVectorField",
        &(format!("dimensions [0 1 -1 0 0 0 0];\ninternalField uniform ({speed} 0 0);\n")
            + &patches(
                &format!("type fixedValue; value uniform ({speed} 0 0);"),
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
    let mesh = wedge_pipe(&WedgePipe {
        radius,
        length: 10.0,
        angle_deg: 2.0,
        radial_cells: 20,
        axial_cells: 100,
        radial_grading: 1.0,
    })
    .unwrap();
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).unwrap();

    let block_log = run("blockMesh", &[], &case);
    assert!(!block_log.contains("Warning"), "{block_log}");
    let check_log = run("checkMesh", &[], &case);
    assert!(check_log.contains("Mesh OK."), "{check_log}");
    for side in ["front", "back"] {
        let prefix = format!("Wedge {side} with angle ");
        let angle: f64 = check_log
            .lines()
            .find_map(|l| l.trim().strip_prefix(prefix.as_str()))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|a| a.parse().ok())
            .unwrap_or_else(|| panic!("no wedge angle for {side}:\n{check_log}"));
        assert!((angle - 1.0).abs() < 1e-6, "{side} half angle {angle}");
    }
    let boundary = std::fs::read_to_string(case.join("constant/polyMesh/boundary")).unwrap();
    assert_eq!(
        boundary.matches("type            wedge;").count(),
        2,
        "{boundary}"
    );

    let solve_log = run("simpleFoam", &[], &case);
    assert!(!solve_log.contains("Warning"), "{solve_log}");
    run(
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
        &case,
    );
    let centres = internal_vectors(&case.join("2000/C"));
    let velocity = internal_vectors(&case.join("2000/U"));
    let u_max = 2.0 * speed;
    let mut worst: f64 = 0.0;
    let mut sampled = 0;
    for (c, u) in centres.iter().zip(&velocity) {
        if c[0] > 5.0 {
            let r = c[1].hypot(c[2]);
            let analytic = u_max * (1.0 - (r / radius).powi(2));
            worst = worst.max((u[0] - analytic).abs() / u_max);
            sampled += 1;
        }
    }
    eprintln!("worst |u - analytic| / u_max over {sampled} cells: {worst:.3e}");
    assert!(sampled > 0);
    assert!(worst < 0.02, "worst deviation {worst}");
    let _ = std::fs::remove_dir_all(&case);
}
