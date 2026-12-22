//! PHY-33 against the real solver (OpenFOAM v2406 through the WSL2 bridge): the same sweep of
//! five angles of attack (0 to 4 degrees in 1 degree steps) of a two-dimensional laminar NACA 0012 (the
//! O-grid turned into the x-z plane, so ORION's alpha turns the inflow in the plane) is run
//! twice from one mesh: once with cold starts and once with the study's warm-start option on.
//! Both studies are planned, copied and finished by the `study_run` functions the GUI's Run
//! study uses and run by the `RunQueue` the GUI's queue uses, one case at a time, with the
//! GUI's pre-solve step (`warm_start::prepare`, then the shared headless mesher). The cases
//! converge on `residualControl`; the iterations each case needed are read from the solver log
//! (`SIMPLE solution converged in N iterations`, cross-checked with the number of `Time = n`
//! lines). The pass criterion: warm total <= 0.7 x cold total.
//!
//! Run with
//! `cargo test -p app --test real_study_phy33 -- --ignored --nocapture`
//! (OpenFOAM v2406 sourced; on Linux a `wsl.exe` shim on PATH that execs its arguments).

use app::save_as::CopyItem;
use app::study_run::{
    copy_items, finish_cases, make_case_dirs, parameter_blocker, plan, shared_mesh, FinishCase,
};
use meshing::block_mesh::{o_grid_airfoil, AirfoilOGrid};
use run_control::queue::{QueueState, RunQueue};
use run_control::sweep::{PreSolve, SweepControl};
use std::path::Path;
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

/// The airfoil case: laminar `simpleFoam`, a `forceCoeffs` function object on the airfoil, and
/// the O-grid `blockMeshDict`.
fn airfoil_case(case: &Path) {
    write(
        case,
        "system/controlDict",
        "dictionary",
        "application simpleFoam;\nstartFrom startTime;\nstartTime 0;\nstopAt endTime;\n\
         endTime 3000;\ndeltaT 1;\nwriteControl timeStep;\nwriteInterval 3000;\n\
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
         }\nSIMPLE { nNonOrthogonalCorrectors 0; consistent yes; residualControl { p RES_P; U RES_U; } }\n\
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
    })
    .unwrap();
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).unwrap();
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

/// Iterations the solver ran, read from its log: the `converged in N iterations` line (the
/// case must have converged), checked against the number of `Time = n` lines after the time
/// loop starts.
fn iterations(case: &Path) -> usize {
    let log = std::fs::read_to_string(case.join("run.log")).expect("run.log");
    let looped = log
        .split_once("Starting time loop")
        .expect("the solver's time loop")
        .1;
    let counted = looped
        .lines()
        .filter(|l| {
            l.strip_prefix("Time = ")
                .is_some_and(|n| n.trim().parse::<f64>().is_ok())
        })
        .count();
    let said: usize = log
        .lines()
        .find_map(|l| {
            l.split_once("solution converged in ")?
                .1
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .unwrap_or_else(|| panic!("{} did not converge:\n{log}", case.display()));
    // The solver stops after the iteration that met the targets: it logs that iteration's time
    // line and then the convergence message, so the two counts agree (to one).
    assert!(
        counted.abs_diff(said) <= 1,
        "{}: {counted} Time lines, but converged in {said}",
        case.display()
    );
    said
}

/// One sweep of the airfoil's alpha values from `base`, run through the GUI's queue one case at
/// a time; returns each case's iterations and the folders' warm-start notes.
fn sweep(root: &Path, base: &Path, warm: bool, alphas: &[f64]) -> (Vec<usize>, Vec<String>) {
    let mut set = ParameterSet::default();
    set.add(Parameter::new("alpha", ParameterKind::Alpha, 0.0))
        .unwrap();
    set.warm_start = warm;
    let matrix = StudyMatrix::FullFactorial {
        factors: vec![Factor::new("alpha", alphas)],
    };
    let cases = matrix.cases(&set).unwrap();
    assert_eq!(parameter_blocker(&set, &cases), None);
    let study_dir = root.join(if warm { "warm.study" } else { "cold.study" });
    let planned = plan(&study_dir, &set, &cases).unwrap();
    let shared = shared_mesh(base, &study_dir, &planned);
    assert!(shared.is_some(), "the mesh is shared");
    make_case_dirs(&planned).unwrap();
    let items: Vec<CopyItem> = copy_items(base, &planned, shared.as_deref());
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
    // The GUI's queue pre-solve: the warm start first, then the shared headless mesher.
    let pre_solve: PreSolve = Arc::new(|case_dir, installation, backend, stop| {
        if let Some(note) = run_control::warm_start::prepare(case_dir)? {
            println!(
                "{}: {note}",
                case_dir.file_name().unwrap().to_string_lossy()
            );
        }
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
        1,
    ));
    assert!(
        queue.wait_idle(std::time::Duration::from_secs(60 * 30)),
        "the queue did not finish"
    );
    for e in queue.entries() {
        assert!(
            matches!(e.state, QueueState::Converged),
            "{}: {:?}",
            e.name,
            e.state
        );
    }
    let mut counts = Vec::new();
    let mut notes = Vec::new();
    for p in &planned {
        counts.push(iterations(&p.dir));
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(p.dir.join("study_case.json")).unwrap()).unwrap();
        notes.push(
            record["warm_start_result"]
                .as_str()
                .unwrap_or("(cold: no warm start asked)")
                .to_string(),
        );
    }
    (counts, notes)
}

#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_phy_33_warm_started_sweep_needs_30_percent_fewer_iterations() {
    let root = std::env::temp_dir().join(format!("orion-real-phy33-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    airfoil_case(&base);
    let tol = std::env::var("PHY33_TOL").unwrap_or("1e-4".into());
    let (tp, tu) = tol.split_once(',').unwrap_or((&tol, &tol));
    let f = base.join("system/fvSolution");
    let t = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, t.replace("RES_P", tp).replace("RES_U", tu)).unwrap();
    run("blockMesh", &[], &base);
    // The O-grid is made in the x-y plane; turn it into the x-z plane so alpha is in-plane.
    run("transformPoints", &["-rotate-x", "90"], &base);

    // The reference sweep: 1 degree steps (0..4 degrees, a polar's usual resolution) converged
    // to 1e-4 on p and U. `PHY33_STEP` (degrees) and `PHY33_TOL` (`p,U` or one value) change
    // them to see how the saving depends on them.
    let step: f64 = std::env::var("PHY33_STEP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    let alphas: Vec<f64> = (0..5).map(|i| i as f64 * step).collect();
    let (cold, _) = sweep(&root, &base, false, &alphas);
    let (warm, notes) = sweep(&root, &base, true, &alphas);
    let (cold_total, warm_total): (usize, usize) = (cold.iter().sum(), warm.iter().sum());
    println!("alpha        {alphas:?}");
    println!("cold iters   {cold:?}  total {cold_total}");
    println!("warm iters   {warm:?}  total {warm_total}");
    println!("warm notes   {notes:#?}");
    println!(
        "reduction    {:.1} %",
        100.0 * (1.0 - warm_total as f64 / cold_total as f64)
    );
    assert!(
        notes[0].starts_with("Cold start"),
        "the first case has nothing to start from"
    );
    assert!(
        notes[1..].iter().all(|n| n.starts_with("Warm start from")),
        "{notes:?}"
    );
    assert!(
        warm_total as f64 <= 0.7 * cold_total as f64,
        "warm {warm_total} > 0.7 x cold {cold_total}"
    );
}
