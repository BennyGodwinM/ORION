//! PHY-30 and PHY-32 against the real solver (OpenFOAM v2406 through the WSL2 bridge): a 24-case
//! full-factorial study (4 Mach numbers x 2 altitudes x 3 sideslip angles) of a two-dimensional
//! laminar NACA 0012 (an O-grid in the x-y plane, so ORION's sideslip turns the inflow in the
//! plane; its lift axis is the empty z direction, so the in-plane force is the side force `Cs`).
//! The cases are planned, copied and finished by the same `study_run` functions the GUI's Run
//! study uses, meshed once and shared (PHY-30), and run by the same `RunQueue` the GUI's queue
//! uses (two at once, the pre-solve step the GUI gives it). Then:
//!
//! - PHY-30: the base case was meshed once; all 24 cases hold that one mesh (the same bytes,
//!   hard linked where the file system allows) and none was meshed again.
//! - PHY-32: the table the study reads, its CSV export and the plotted series hold exactly the
//!   text of each case's own `coefficient.dat` last row, read here independently by column name.
//!
//! Run with
//! `cargo test -p app --test real_study_phy32 -- --ignored --nocapture`
//! (OpenFOAM v2406 sourced; on Linux a `wsl.exe` shim on PATH that execs its arguments).

use app::save_as::CopyItem;
use app::study_results::{read_study, results_csv, series};
use app::study_run::{
    copy_items, finish_cases, make_case_dirs, parameter_blocker, plan, shared_mesh, FinishCase,
};
use meshing::block_mesh::{o_grid_airfoil, AirfoilOGrid};
use run_control::queue::{QueueState, RunQueue};
use run_control::sweep::{PreSolve, SweepControl};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use study::{Factor, Parameter, ParameterKind, ParameterSet, StudyMatrix};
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
         patches (airfoil);\n        rho rhoInf;\n        rhoInf 1;\n        liftDir (0 0 1);\n        \
         dragDir (1 0 0);\n        CofR (0.25 0 0);\n        pitchAxis (0 1 0);\n        \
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
    let u = "(1 0 0)";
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

/// One CSV line's fields (a field may be quoted, with `""` for a quote).
fn csv_fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                chars.next();
                fields.last_mut().unwrap().push('"');
            }
            ('"', _) => quoted = !quoted,
            (',', false) => fields.push(String::new()),
            (c, _) => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}

fn copy_tree(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        }
    } else {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from, to).unwrap();
    }
}

/// The last data row of the case's `coefficient.dat` as `(column name, text)` pairs (every
/// column but Time), read by the header here and not by ORION's reader.
fn last_row_texts(case: &Path) -> Vec<(String, String)> {
    let dir = case.join("postProcessing/forceCoeffs1");
    let mut best: Option<PathBuf> = None;
    for sub in std::fs::read_dir(&dir).unwrap().flatten() {
        let file = sub.path().join("coefficient.dat");
        if file.is_file() {
            best = Some(file);
        }
    }
    let text = std::fs::read_to_string(best.expect("a coefficient.dat")).unwrap();
    let header: Vec<String> = text
        .lines()
        .rfind(|l| l.starts_with('#') && l.contains("Time"))
        .unwrap()
        .trim_start_matches('#')
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let row: Vec<String> = text
        .lines()
        .rfind(|l| !l.starts_with('#') && !l.trim().is_empty())
        .unwrap()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    assert_eq!(header.len(), row.len());
    header.into_iter().zip(row).skip(1).collect()
}

#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_phy_30_32_24_case_study_table_and_plots_equal_the_case_outputs() {
    let root = std::env::temp_dir().join(format!("orion-real-phy32-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    airfoil_case(&base);
    run("blockMesh", &base);

    // The study: 4 Mach x 2 altitude x 3 sideslip = 24 cases.
    let mut set = ParameterSet::default();
    set.add(Parameter::new("M", ParameterKind::Mach, 0.003))
        .unwrap();
    set.add(Parameter::new("h", ParameterKind::Altitude, 0.0))
        .unwrap();
    set.add(Parameter::new("beta", ParameterKind::Beta, 0.0))
        .unwrap();
    let matrix = StudyMatrix::FullFactorial {
        factors: vec![
            Factor::new("M", &[0.002, 0.003, 0.004, 0.005]),
            Factor::new("h", &[0.0, 2000.0]),
            Factor::new("beta", &[0.0, 2.0, 4.0]),
        ],
    };
    let cases = matrix.cases(&set).unwrap();
    assert_eq!(cases.len(), 24);
    assert_eq!(parameter_blocker(&set, &cases), None);

    let study_dir = root.join("p.study");
    let planned = plan(&study_dir, &set, &cases).unwrap();
    let shared = shared_mesh(&base, &study_dir, &planned);
    assert!(
        shared.is_some(),
        "no case turns a surface: the mesh is shared"
    );
    make_case_dirs(&planned).unwrap();
    let items: Vec<CopyItem> = copy_items(&base, &planned, shared.as_deref());
    for item in &items {
        copy_tree(&item.from, &item.to);
    }
    let finish: Vec<FinishCase> = planned
        .iter()
        .map(|p| {
            (
                p.dir.clone(),
                p.combination.clone(),
                p.record.clone(),
                p.deflections.clone(),
            )
        })
        .collect();
    finish_cases(&finish, shared.as_deref()).unwrap();

    // PHY-30: every case holds the one mesh the base case was meshed to.
    let base_points = std::fs::read(base.join("constant/polyMesh/points")).unwrap();
    for p in &planned {
        assert_eq!(
            std::fs::read(p.dir.join("constant/polyMesh/points")).unwrap(),
            base_points,
            "{}",
            p.folder
        );
    }

    // Run all 24 through the GUI's queue, two at once.
    let installation = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let queue = RunQueue::new();
    for p in &planned {
        queue.add_with_name(p.dir.clone(), p.folder.clone());
    }
    let backend_installation = installation.clone();
    let pre_solve: PreSolve = Arc::new(|case_dir, installation, backend, stop| {
        app::cli::headless_mesh(case_dir, installation, backend, 1, stop)
    });
    assert!(queue.start_parallel(
        installation,
        Arc::new(move || {
            Box::new(Wsl2Bridge::for_installation(&backend_installation)) as Box<dyn Backend + Send>
        }),
        pre_solve,
        Arc::new(|| {}),
        SweepControl::default(),
        2,
    ));
    assert!(
        queue.wait_idle(std::time::Duration::from_secs(60 * 50)),
        "the queue did not finish"
    );
    for e in queue.entries() {
        assert!(
            matches!(e.state, QueueState::Converged | QueueState::Finished),
            "{}: {:?}",
            e.name,
            e.state
        );
    }
    // The cases were not meshed again: no mesh log, the same points file.
    for p in &planned {
        assert!(
            !p.dir.join("mesh.log").exists(),
            "{} was meshed again",
            p.folder
        );
        assert_eq!(
            std::fs::read(p.dir.join("constant/polyMesh/points")).unwrap(),
            base_points
        );
    }

    // PHY-32: the table, the CSV and the plotted series equal the output files.
    let results = read_study(&study_dir).unwrap();
    assert_eq!(results.cases.len(), 24);
    assert_eq!(results.with_results(), 24);
    let csv = results_csv(&results);
    let csv_header = csv_fields(csv.lines().next().unwrap());
    let csv_rows: Vec<Vec<String>> = csv.lines().skip(1).map(csv_fields).collect();
    assert_eq!(csv_rows.len(), 24);
    for (case, row) in results.cases.iter().zip(&csv_rows) {
        assert_eq!(row[0], case.folder);
        assert_eq!(row.len(), csv_header.len());
        let truth = last_row_texts(&study_dir.join(&case.folder));
        let c = case.outcome.as_ref().unwrap();
        for (name, text) in &truth {
            assert_eq!(c.text(name), Some(text.as_str()), "{} {name}", case.folder);
            let column = csv_header.iter().position(|h| h == name).unwrap();
            assert_eq!(&row[column], text, "csv {} {name}", case.folder);
        }
    }
    let mut plotted = 0;
    for coefficient in ["Cd", "Cs"] {
        for x in ["M", "h", "beta"] {
            for line in series(&results, x, coefficient) {
                for [xv, yv] in &line.points {
                    // The case with this x, this y and this series' other values.
                    let found = results.cases.iter().any(|case| {
                        let c = case.outcome.as_ref().unwrap();
                        let truth = last_row_texts(&study_dir.join(&case.folder));
                        case.parameters.get(x) == Some(xv)
                            && truth
                                .iter()
                                .any(|(n, t)| n == coefficient && t.parse::<f64>().unwrap() == *yv)
                            && c.get(coefficient) == Some(*yv)
                    });
                    assert!(found, "{coefficient} against {x}: ({xv}, {yv})");
                    plotted += 1;
                }
            }
        }
    }
    println!("{plotted} plotted points matched the output files");
    // The laminar drag really depends on the speed: Cd differs across the Mach numbers.
    let cd: Vec<f64> = results
        .cases
        .iter()
        .map(|c| c.outcome.as_ref().unwrap().get("Cd").unwrap())
        .collect();
    assert!(cd.iter().any(|v| (v - cd[0]).abs() > 1e-6), "Cd {cd:?}");
}
