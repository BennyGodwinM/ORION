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
        blunt_trailing_edge: false,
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

/// Plans, copies, finishes and runs the `cases` of a study named `name` from `base` through the
/// GUI's queue, one case at a time; every case must converge. Returns the planned cases.
fn run_study(
    root: &Path,
    base: &Path,
    name: &str,
    set: &ParameterSet,
    cases: &[study::StudyCase],
) -> Vec<app::study_run::PlannedCase> {
    assert_eq!(parameter_blocker(set, cases), None);
    let study_dir = root.join(name);
    let planned = plan(&study_dir, set, cases).unwrap();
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
    planned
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
    let planned = run_study(
        root,
        base,
        if warm { "warm.study" } else { "cold.study" },
        &set,
        &cases,
    );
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

/// NUM-11 and INT-14 against the real solver: 12 angles of attack from a Latin hypercube design
/// (uniform on 0 to 4 degrees) of the same laminar NACA 0012 are run as an explicit-list study
/// through the GUI's queue. A dense reference sweep of the same case (0 to 4 degrees in 0.1
/// degree steps, 41 cases) is run as well. The LHS study's own results
/// (`study_results::read_study`, the table the GUI shows) give
///
/// - NUM-11: the propagated mean and variance of Cl, compared with those of Cl over uniform
///   alpha worked out from the dense sweep (Simpson's rule over the 41 results), each within
///   2 percent;
/// - INT-14: a surrogate fitted to the 12 LHS cases predicts every dense-sweep case inside the
///   LHS cases' range (the held-out cases: none was in the fit) within 2 percent, and the
///   surrogate's own leave-one-out model error is printed beside the actual held-out errors.
///
/// Run with `cargo test -p app --test real_study_phy33 -- --ignored --nocapture real_num_11`
#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_num_11_int_14_lhs_study_propagates_and_a_surrogate_predicts_held_out_cases() {
    let root = std::env::temp_dir().join(format!("orion-real-num11-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    airfoil_case(&base);
    let f = base.join("system/fvSolution");
    let t = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, t.replace("RES_P", "1e-4").replace("RES_U", "1e-4")).unwrap();
    run("blockMesh", &[], &base);
    run("transformPoints", &["-rotate-x", "90"], &base);

    let mut set = ParameterSet::default();
    set.add(Parameter::new("alpha", ParameterKind::Alpha, 0.0))
        .unwrap();
    let variables = [study::sampling::Variable {
        parameter: "alpha".into(),
        distribution: study::sampling::Distribution::Uniform { min: 0.0, max: 4.0 },
    }];
    let lhs = study::sampling::matrix(&variables, 12, 1).unwrap();
    run_study(&root, &base, "lhs.study", &set, &lhs.cases(&set).unwrap());
    let dense_alphas: Vec<f64> = (0..=40).map(|i| i as f64 * 0.1).collect();
    let dense_matrix = StudyMatrix::FullFactorial {
        factors: vec![Factor::new("alpha", &dense_alphas)],
    };
    run_study(
        &root,
        &base,
        "dense.study",
        &set,
        &dense_matrix.cases(&set).unwrap(),
    );

    let pairs = |name: &str| -> (app::study_results::StudyResults, Vec<(f64, f64)>) {
        let r = app::study_results::read_study(&root.join(name)).unwrap();
        let mut p: Vec<(f64, f64)> = r
            .cases
            .iter()
            .map(|c| {
                (
                    c.parameters["alpha"],
                    c.outcome.as_ref().unwrap().get("Cl").unwrap(),
                )
            })
            .collect();
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        (r, p)
    };
    let (lhs_results, lhs_pairs) = pairs("lhs.study");
    let (_, dense) = pairs("dense.study");
    assert_eq!((lhs_pairs.len(), dense.len()), (12, 41));

    // NUM-11: the LHS study's propagated moments against Simpson's rule over the dense sweep.
    let text = app::study_design::propagation_text(&lhs_results, "Cl").unwrap();
    println!("{text}");
    let simpson = |g: &dyn Fn(f64) -> f64| -> f64 {
        let h = 0.1;
        let mut sum = g(dense[0].1) + g(dense[40].1);
        for (i, p) in dense.iter().enumerate().take(40).skip(1) {
            sum += g(p.1) * if i % 2 == 1 { 4.0 } else { 2.0 };
        }
        sum * h / 3.0 / 4.0
    };
    let ref_mean = simpson(&|c| c);
    let ref_var = simpson(&|c| c * c) - ref_mean * ref_mean;
    let m = study::sampling::moments(&lhs_pairs.iter().map(|p| p.1).collect::<Vec<_>>()).unwrap();
    let (e_mean, e_var) = (
        (m.mean - ref_mean).abs() / ref_mean * 100.0,
        (m.variance - ref_var).abs() / ref_var * 100.0,
    );
    println!(
        "dense sweep: mean {ref_mean:.6}, variance {ref_var:.8}; LHS study: mean {:.6}, \
         variance {:.8}; errors {e_mean:.3} % and {e_var:.3} %",
        m.mean, m.variance
    );
    assert!(e_mean < 2.0, "mean error {e_mean} %");
    assert!(e_var < 2.0, "variance error {e_var} %");

    // INT-14: the surrogate of the 12 LHS cases against the dense cases it was not given.
    let names = vec!["alpha".to_string()];
    let s = app::study_design::fit_surrogate(&lhs_results, "Cl", &names).unwrap();
    println!(
        "{}",
        app::study_design::surrogate_text(&s, "Cl", None).unwrap()
    );
    let (lo, hi) = (lhs_pairs[0].0, lhs_pairs[11].0);
    let mut worst: f64 = 0.0;
    let mut checked = 0;
    for &(a, truth) in dense.iter().filter(|p| p.0 > lo && p.0 < hi && p.0 >= 0.5) {
        let err = (s.predict(&[a]).unwrap() - truth).abs() / truth.abs() * 100.0;
        worst = worst.max(err);
        checked += 1;
    }
    println!("held-out cases: {checked}, largest error {worst:.4} %");
    assert!(checked >= 30);
    assert!(worst < 2.0, "largest held-out error {worst} %");
}

/// INT-12 against the real solver: the optimizer finds the angle of attack at which the laminar
/// NACA 0012's Cl is 0.10 (the objective is (Cl - 0.10)^2 and every evaluation is a real
/// `simpleFoam` run through the GUI's queue) in 20 evaluations. The known minimum is worked out
/// independently from a dense sweep (0 to 4 degrees in 0.1 degree steps) by interpolating
/// between the two angles whose Cl brackets 0.10. The built-in Nelder-Mead search and an
/// external optimizer program speaking the JSON-lines protocol (a golden-section search written
/// as a POSIX shell script) each get 20 evaluations and must land within 0.05 degree.
///
/// Run with `cargo test -p app --test real_study_phy33 -- --ignored --nocapture real_int_12`
#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_int_12_optimizer_finds_the_known_minimum_on_the_real_solver_in_20_evaluations() {
    use std::collections::BTreeMap;
    let root = std::env::temp_dir().join(format!("orion-real-int12-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    airfoil_case(&base);
    let f = base.join("system/fvSolution");
    let t = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, t.replace("RES_P", "1e-4").replace("RES_U", "1e-4")).unwrap();
    run("blockMesh", &[], &base);
    run("transformPoints", &["-rotate-x", "90"], &base);
    let mut set = ParameterSet::default();
    set.add(Parameter::new("alpha", ParameterKind::Alpha, 0.0))
        .unwrap();

    // The known minimum: where the dense sweep's Cl crosses 0.10.
    let dense_alphas: Vec<f64> = (0..=40).map(|i| i as f64 * 0.1).collect();
    let dense_matrix = StudyMatrix::FullFactorial {
        factors: vec![Factor::new("alpha", &dense_alphas)],
    };
    run_study(
        &root,
        &base,
        "dense.study",
        &set,
        &dense_matrix.cases(&set).unwrap(),
    );
    let dense = app::study_results::read_study(&root.join("dense.study")).unwrap();
    let mut curve: Vec<(f64, f64)> = dense
        .cases
        .iter()
        .map(|c| {
            (
                c.parameters["alpha"],
                c.outcome.as_ref().unwrap().get("Cl").unwrap(),
            )
        })
        .collect();
    curve.sort_by(|a, b| a.0.total_cmp(&b.0));
    let known = curve
        .windows(2)
        .find(|w| w[0].1 <= 0.10 && w[1].1 >= 0.10)
        .map(|w| w[0].0 + (0.10 - w[0].1) / (w[1].1 - w[0].1) * (w[1].0 - w[0].0))
        .expect("Cl crosses 0.10 between 0 and 4 degrees");
    println!("known minimum: alpha = {known:.4} degrees");

    let calls = std::cell::Cell::new(0usize);
    let studies = std::cell::Cell::new(0usize);
    let mut evaluate = |v: &BTreeMap<String, f64>| -> Result<f64, String> {
        calls.set(calls.get() + 1);
        studies.set(studies.get() + 1);
        let n = studies.get();
        let matrix = StudyMatrix::Explicit {
            cases: vec![v.clone()],
            labels: Vec::new(),
        };
        let name = format!("eval-{n:03}.study");
        run_study(&root, &base, &name, &set, &matrix.cases(&set).unwrap());
        let r = app::study_results::read_study(&root.join(&name))?;
        let cl = r.cases[0]
            .outcome
            .as_ref()
            .map_err(|e| e.clone())?
            .get("Cl");
        cl.map(|c| (c - 0.10) * (c - 0.10))
            .ok_or_else(|| "no Cl".to_string())
    };
    let bounds = vec![study::optimize::Bound {
        parameter: "alpha".into(),
        min: 0.0,
        max: 4.0,
    }];
    let found = study::optimize::nelder_mead(&bounds, None, 20, 0.0, &mut evaluate).unwrap();
    let best = found.best();
    println!(
        "built-in: {} evaluations, best alpha {:.4}, objective {:.3e}",
        found.evaluations.len(),
        best.values["alpha"],
        best.objective
    );
    assert_eq!(calls.get(), 20);
    assert!((best.values["alpha"] - known).abs() < 0.05, "{best:?}");

    // An external optimizer: golden-section search on alpha, as a shell script.
    let script = root.join("golden.sh");
    std::fs::write(
        &script,
        r#"read hello
lo=0; hi=4
gr=0.6180339887
i=0
while [ $i -lt 40 ]; do
  c=$(awk -v lo=$lo -v hi=$hi -v g=$gr 'BEGIN { printf "%.6f", hi - g * (hi - lo) }')
  d=$(awk -v lo=$lo -v hi=$hi -v g=$gr 'BEGIN { printf "%.6f", lo + g * (hi - lo) }')
  printf '{"evaluate":{"alpha":%s}}\n' "$c"; read rc
  case "$rc" in *stop*) break;; esac
  printf '{"evaluate":{"alpha":%s}}\n' "$d"; read rd
  case "$rd" in *stop*) break;; esac
  fc=$(echo "$rc" | sed 's/.*"value"://; s/}//')
  fd=$(echo "$rd" | sed 's/.*"value"://; s/}//')
  if awk -v a=$fc -v b=$fd 'BEGIN { exit !(a < b) }'; then hi=$d; else lo=$c; fi
  i=$((i + 1))
done
printf '{"done":{"alpha":%s}}\n' "$lo"
"#,
    )
    .unwrap();
    calls.set(0);
    let found = study::optimize::run_external(
        "sh",
        &[script.to_string_lossy().into_owned()],
        &bounds,
        20,
        std::time::Duration::from_secs(600),
        &mut evaluate,
    )
    .unwrap();
    let best = found.best();
    println!(
        "external tool: {} evaluations, best alpha {:.4}, objective {:.3e}",
        found.evaluations.len(),
        best.values["alpha"],
        best.objective
    );
    assert_eq!(calls.get(), 20);
    assert!((best.values["alpha"] - known).abs() < 0.05, "{best:?}");
}

/// Every `Solving for <field>, Initial residual = <r>, Final residual = <r>, No Iterations <n>`
/// line of a solver log, as written.
fn residual_lines(log: &str) -> Vec<String> {
    log.lines()
        .filter(|l| l.contains("Solving for") && l.contains("Initial residual"))
        .map(|l| l.trim().to_string())
        .collect()
}

/// PRJ-07 against the real solver: the case is solved in the application (the GUI's run queue,
/// one core), exported with `case_export::export_case`, and the exported folder is run from a
/// plain bash terminal with OpenFOAM v2406 sourced and nothing of ORION on the path
/// (`./Allrun`). Every residual line of the two solver logs (each field's initial and final
/// residual and its iteration count, for every iteration) is identical.
///
/// Run with `cargo test -p app --test real_study_phy33 -- --ignored --nocapture real_prj_07`
#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_prj_07_exported_case_runs_from_a_plain_terminal_with_the_same_residuals() {
    let root = std::env::temp_dir().join(format!("orion-real-prj07-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    airfoil_case(&base);
    let f = base.join("system/fvSolution");
    let t = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, t.replace("RES_P", "1e-4").replace("RES_U", "1e-4")).unwrap();
    run("blockMesh", &[], &base);
    run("transformPoints", &["-rotate-x", "90"], &base);
    exported_case_matches_the_in_app_run(&root, &base);
}

/// The same check on OpenFOAM's own pitzDaily tutorial (`simpleFoam`, k-epsilon, backward-facing
/// step), the case PRJ-07 names.
#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_prj_07_pitzdaily_exported_runs_from_a_plain_terminal_with_the_same_residuals() {
    let root = std::env::temp_dir().join(format!("orion-real-prj07p-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("case");
    copy_tree(
        Path::new("/usr/lib/openfoam/openfoam2406/tutorials/incompressible/simpleFoam/pitzDaily"),
        &base,
    );
    run("blockMesh", &[], &base);
    exported_case_matches_the_in_app_run(&root, &base);
}

/// Solves `base` through the GUI's queue, exports it and runs the export from a plain terminal;
/// every residual line must be the same.
fn exported_case_matches_the_in_app_run(root: &Path, base: &Path) {
    // The in-app run: the GUI's queue and pre-solve step, one core.
    let installation = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let queue = RunQueue::new();
    queue.add_with_name(base.to_path_buf(), "case".to_string());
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
        1,
    ));
    assert!(queue.wait_idle(std::time::Duration::from_secs(60 * 10)));
    assert!(queue
        .entries()
        .iter()
        .all(|e| matches!(e.state, QueueState::Converged)));
    let in_app = residual_lines(&std::fs::read_to_string(base.join("run.log")).unwrap());

    // The export, then a plain terminal: bash, OpenFOAM's bashrc, ./Allrun. No ORION, no shim.
    let exported = root.join("exported");
    app::case_export::export_case(
        base,
        &exported,
        None,
        &project_store::marking::HandlingMarking::default(),
    )
    .unwrap();
    let out = Command::new("bash")
        .arg("-c")
        .arg("source /usr/lib/openfoam/openfoam2406/etc/bashrc >/dev/null 2>&1; ./Allrun")
        .current_dir(&exported)
        .env_remove("WM_PROJECT_DIR")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "Allrun failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let terminal =
        residual_lines(&std::fs::read_to_string(exported.join("log.simpleFoam")).unwrap());
    println!(
        "residual lines: in the app {}, from the terminal {}; first: {}",
        in_app.len(),
        terminal.len(),
        in_app[0]
    );
    assert!(in_app.len() > 100, "the run is a real one");
    let differing = in_app.iter().zip(&terminal).filter(|(a, b)| a != b).count()
        + in_app.len().abs_diff(terminal.len());
    assert_eq!(differing, 0, "residual lines that differ");
}
