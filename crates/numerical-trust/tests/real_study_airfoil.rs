//! MSH-37 and MSH-38 against the real solver (OpenFOAM v2406 through the WSL2 bridge): a
//! convergence study of a two-dimensional laminar NACA 0012 (an O-grid written by
//! `meshing::block_mesh::o_grid_airfoil`, Re 1000, 2 degrees) is prepared with the refinement
//! ratio √2, meshed with the real `blockMesh`, solved with the real `simpleFoam` on all three
//! meshes by `run_study`, and then checked:
//!
//! - MSH-37: the cell counts, read from the meshes the tools made, grow by the set ratio within
//!   5 % per refined direction (and the refinement ratio itself is at least 1.3).
//! - MSH-38: the force coefficients the study collected for each mesh equal the last row of
//!   the case's own `coefficient.dat`, read here independently by column name; all three cases
//!   used the same settings.
//!
//! Run with
//! `cargo test -p numerical-trust --test real_study_airfoil -- --ignored --nocapture`
//! (OpenFOAM v2406 sourced; on Linux a `wsl.exe` shim on PATH that execs its arguments).

use meshing::block_mesh::{o_grid_airfoil, AirfoilOGrid};
use numerical_trust::study::{
    achieved_ratios, prepare_study, run_study, ConvergenceStudy, OutputQuantity, RefinementRatio,
    CELL_RATIO_TOLERANCE,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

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
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{app} failed:\n{log}");
    log
}

/// The airfoil case: laminar `simpleFoam`, a `forceCoeffs` function object on the airfoil, and
/// the O-grid `blockMeshDict`.
fn airfoil_case(case: &Path) {
    write(
        case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 150;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 150;\n\
         functions\n{\n    forceCoeffs1\n    {\n        type forceCoeffs;\n        libs (forces);\n        \
         patches (airfoil);\n        rho rhoInf;\n        rhoInf 1;\n        liftDir (-0.0349 0.9994 0);\n        \
         dragDir (0.9994 0.0349 0);\n        CofR (0.25 0 0);\n        pitchAxis (0 0 1);\n        \
         magUInf 1;\n        lRef 1;\n        Aref 0.1;\n        writeControl timeStep;\n        \
         writeInterval 1;\n    }\n}\n",
    );
    write(
        case,
        "system/fvSchemes",
        "dictionary",
        "ddtSchemes { default steadyState; }\ngradSchemes { default Gauss linear; }\n\
         divSchemes { default none; div(phi,U) bounded Gauss linearUpwind grad(U);\n\
         div((nuEff*dev2(T(grad(U))))) Gauss linear; }\n\
         laplacianSchemes { default Gauss linear corrected; }\n\
         interpolationSchemes { default linear; }\nsnGradSchemes { default corrected; }\n",
    );
    write(
        case,
        "system/fvSolution",
        "dictionary",
        "solvers\n{\n    p { solver GAMG; smoother GaussSeidel; tolerance 1e-8; relTol 0.1; }\n\
         \x20   U { solver smoothSolver; smoother symGaussSeidel; tolerance 1e-8; relTol 0.1; }\n\
         }\nSIMPLE { nNonOrthogonalCorrectors 0; consistent yes; }\n\
         relaxationFactors { equations { U 0.9; } }\n",
    );
    write(
        case,
        "constant/transportProperties",
        "dictionary",
        "transportModel Newtonian;\nnu 0.001;\n",
    );
    write(
        case,
        "constant/momentumTransport",
        "dictionary",
        "simulationType laminar;\n",
    );
    write(
        case,
        "constant/turbulenceProperties",
        "dictionary",
        "simulationType laminar;\n",
    );
    let u = "(1 0.0349 0)";
    let patches = |farfield: &str, airfoil: &str| {
        format!(
            "boundaryField\n{{\n    farfield {{ {farfield} }}\n    airfoil {{ {airfoil} }}\n    \
             front {{ type empty; }}\n    back {{ type empty; }}\n}}\n"
        )
    };
    write(
        case,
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
        case,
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
        radial_cells: 24,
        cells_per_sector: 16,
        radial_grading: 100.0,
        blunt_trailing_edge: false,
    })
    .unwrap();
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).unwrap();
}

/// The cell count of a meshed case, from `checkMesh`.
fn cells_by_checkmesh(case: &Path) -> u64 {
    let log = run("checkMesh", case);
    assert!(log.contains("Mesh OK."), "{log}");
    log.lines()
        .find_map(|l| l.trim().strip_prefix("cells:"))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

/// The last data row of the case's `coefficient.dat`, as `(Cd, Cl, CmPitch)`, by column name.
fn last_row(case: &Path) -> (f64, f64, f64) {
    let dir = case.join("postProcessing/forceCoeffs1");
    let mut best: Option<PathBuf> = None;
    for sub in std::fs::read_dir(&dir).unwrap().flatten() {
        let file = sub.path().join("coefficient.dat");
        if file.is_file() {
            best = Some(file);
        }
    }
    let text = std::fs::read_to_string(best.expect("a coefficient.dat")).unwrap();
    let header: Vec<&str> = text
        .lines()
        .rfind(|l| l.starts_with('#') && l.contains("Time"))
        .unwrap()
        .trim_start_matches('#')
        .split_whitespace()
        .collect();
    let col = |name: &str| header.iter().position(|h| *h == name).unwrap();
    let row: Vec<f64> = text
        .lines()
        .rfind(|l| !l.starts_with('#') && !l.trim().is_empty())
        .unwrap()
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect();
    (row[col("Cd")], row[col("Cl")], row[col("CmPitch")])
}

#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_msh_37_38_airfoil_study_three_meshes_equal_the_case_outputs() {
    let root = std::env::temp_dir().join(format!("orion-real-msh37-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    airfoil_case(&base);
    run("blockMesh", &base);

    let ratio = RefinementRatio::Sqrt2;
    assert!(ratio.value() >= 1.3);
    let study_dir = root.join("convergence-study-1");
    let dirs = prepare_study(&base, &study_dir, ratio).unwrap();
    let installation = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let mut study = ConvergenceStudy::new(
        1,
        &base,
        dirs.clone(),
        ratio,
        OutputQuantity::ALL.to_vec(),
        5.0,
    );
    study.dimension = 2;
    let make =
        || -> Box<dyn Backend + Send> { Box::new(Wsl2Bridge::for_installation(&installation)) };
    run_study(
        &mut study,
        &installation,
        1,
        &make,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert!(study.failure.is_none(), "{:?}", study.failure);
    assert!(study.is_complete());

    // MSH-37: the meshes' own cell counts.
    let counts: Vec<u64> = dirs.iter().map(|d| cells_by_checkmesh(d)).collect();
    println!("cell counts {counts:?}");
    for (case, count) in study.cases.iter().zip(&counts) {
        assert_eq!(case.cell_count, Some(*count as usize));
    }
    for r in achieved_ratios(&counts, 2) {
        println!(
            "achieved refinement ratio {r:.4} (set {:.4})",
            ratio.value()
        );
        assert!(
            (r / ratio.value() - 1.0).abs() <= CELL_RATIO_TOLERANCE,
            "{r}"
        );
    }

    // MSH-38: the collected values equal the case outputs exactly.
    for case in &study.cases {
        let (cd, cl, cm) = last_row(&case.dir);
        let got = case.final_values.unwrap();
        println!("{}: Cd {cd} Cl {cl} Cm {cm}", case.name);
        assert_eq!(got.cd, cd);
        assert_eq!(got.cl, cl);
        assert_eq!(got.cm, cm);
    }
    for r in &study.results {
        println!(
            "{}: GCI fine {:.3}%, p {:.3}",
            r.quantity.label(),
            r.gci.gci_fine21 * 100.0,
            r.gci.p
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
