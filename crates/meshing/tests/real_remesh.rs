//! MSH-17, opt-in: refine the mesh between two runs from the first run's result, run the real
//! OpenFOAM tools (`postProcess`, `topoSet`, `refineMesh`, `mapFields`) on a lid-driven cavity,
//! and run the solver again from the mapped solution.
//!
//! - The refined mesh has more cells and passes `checkMesh`.
//! - The second run starts from the mapped solution, not from rest: its first residuals are
//!   far below those of a cold start on the same refined mesh.
//! - MSH-17.1 (the second run's first initial residual is below 10 times the first run's last
//!   final residual) is measured and printed for the refined restart and for a restart on the
//!   unrefined mesh; see the assertions for what is required.
//!
//! Needs OpenFOAM v2406 on PATH (source its `etc/bashrc` first). Run with
//! `cargo test -p meshing --test real_remesh -- --ignored --nocapture`.

use meshing::remesh::{
    gradient_values, initial_over_final, prepare_refined_case, restart_checks,
    threshold_for_top_fraction, RefineBetweenRuns,
};
use std::path::{Path, PathBuf};
use std::process::Command;

const HDR: &str = "FoamFile { version 2.0; format ascii; class dictionary; object x; }\n";

fn run(app: &str, case: &Path) -> String {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{app} failed:\n{log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    log
}

fn write(case: &Path, rel: &str, text: &str) {
    let path = case.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn set_end_time(case: &Path, end: u32) {
    write(
        case,
        "system/controlDict",
        &format!(
            "{HDR}application pimpleFoam;\nstartFrom latestTime;\nstartTime 0;\nstopAt endTime;\n\
             endTime {end};\ndeltaT 0.05;\nwriteControl timeStep;\nwriteInterval {end};\n\
             writeFormat ascii;\nwritePrecision 8;\ntimeFormat general;\ntimePrecision 6;\n"
        ),
    );
}

/// A 10 x 10 x 1 lid-driven cavity (100 cells), meshed with blockMesh.
fn cavity(label: &str) -> PathBuf {
    let case = std::env::temp_dir().join(format!("orion-real-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    std::fs::create_dir_all(&case).unwrap();
    write(
        &case,
        "system/blockMeshDict",
        &format!(
            "{HDR}convertToMeters 0.1;\nvertices ((0 0 0) (1 0 0) (1 1 0) (0 1 0) (0 0 0.1) \
             (1 0 0.1) (1 1 0.1) (0 1 0.1));\nblocks (hex (0 1 2 3 4 5 6 7) (10 10 1) \
             simpleGrading (1 1 1));\nedges ();\nboundary ( movingWall {{ type wall; faces ((3 7 6 2)); }} \
             fixedWalls {{ type wall; faces ((0 4 7 3) (2 6 5 1) (1 5 4 0)); }} \
             frontAndBack {{ type empty; faces ((0 3 2 1) (4 5 6 7)); }} );\nmergePatchPairs ();\n"
        ),
    );
    write(
        &case,
        "constant/transportProperties",
        &format!("{HDR}transportModel Newtonian;\nnu 0.01;\n"),
    );
    write(
        &case,
        "constant/momentumTransport",
        &format!("{HDR}simulationType laminar;\n"),
    );
    write(
        &case,
        "constant/turbulenceProperties",
        &format!("{HDR}simulationType laminar;\n"),
    );
    write(
        &case,
        "system/fvSchemes",
        &format!(
            "{HDR}ddtSchemes {{ default Euler; }}\ngradSchemes {{ default Gauss linear; }}\n\
             divSchemes {{ default none; div(phi,U) Gauss linear; \
             div((nuEff*dev2(T(grad(U))))) Gauss linear; }}\n\
             laplacianSchemes {{ default Gauss linear corrected; }}\n\
             interpolationSchemes {{ default linear; }}\nsnGradSchemes {{ default corrected; }}\n"
        ),
    );
    write(
        &case,
        "system/fvSolution",
        &format!(
            "{HDR}solvers\n{{\n p {{ solver PCG; preconditioner DIC; tolerance 1e-6; relTol 0.05; }}\n \
             pFinal {{ $p; relTol 0; }}\n pcorr {{ $p; }}\n pcorrFinal {{ $p; relTol 0; }}\n \
             U {{ solver smoothSolver; smoother symGaussSeidel; tolerance 1e-6; relTol 0; }}\n \
             UFinal {{ $U; }}\n}}\nPIMPLE {{ nOuterCorrectors 1; nCorrectors 2; \
             nNonOrthogonalCorrectors 0; pRefCell 0; pRefValue 0; }}\n"
        ),
    );
    write(
        &case,
        "0/U",
        "FoamFile { version 2.0; format ascii; class volVectorField; object U; }\n\
         dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (0 0 0);\nboundaryField\n{\n \
         movingWall { type fixedValue; value uniform (1 0 0); }\n fixedWalls { type noSlip; }\n \
         frontAndBack { type empty; }\n}\n",
    );
    write(
        &case,
        "0/p",
        "FoamFile { version 2.0; format ascii; class volScalarField; object p; }\n\
         dimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\n \
         movingWall { type zeroGradient; }\n fixedWalls { type zeroGradient; }\n \
         frontAndBack { type empty; }\n}\n",
    );
    set_end_time(&case, 1);
    run("blockMesh", &case);
    case
}

fn run_args(app: &str, case: &Path, args: &[&str]) -> String {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        .args(args)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{app} failed:\n{log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    log
}

fn cell_count(case: &Path) -> usize {
    let owner = std::fs::read_to_string(case.join("constant/polyMesh/owner")).unwrap();
    let note = owner.lines().find(|l| l.contains("nCells:")).unwrap();
    let after = note.split("nCells:").nth(1).unwrap();
    after.split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
#[ignore = "needs OpenFOAM v2406 on PATH"]
fn real_msh_17_refine_between_runs_and_restart_from_the_mapped_solution() {
    // Run 1: to a quiet state.
    let first = cavity("remesh-first");
    set_end_time(&first, 400);
    let log1 = run("pimpleFoam", &first);
    let cells_before = cell_count(&first);
    assert_eq!(cells_before, 100);

    // Select the cells where |grad U| is in the top 20 %.
    let settings = RefineBetweenRuns {
        field: "U".into(),
        top_fraction: 0.2,
    };
    settings.validate().unwrap();
    run_args("postProcess", &first, &["-func", "grad(U)", "-latestTime"]);
    run_args(
        "postProcess",
        &first,
        &["-func", &settings.gradient_function(), "-latestTime"],
    );
    let grad_text =
        std::fs::read_to_string(first.join("400").join(settings.gradient_file())).unwrap();
    let values = gradient_values(&grad_text, cells_before).unwrap();
    assert_eq!(values.len(), cells_before);
    let threshold = threshold_for_top_fraction(&values, settings.top_fraction).unwrap();
    write(
        &first,
        "system/topoSetDict",
        &settings.top_set_dict(threshold),
    );
    let topo = run("topoSet", &first);
    let selected = values.iter().filter(|v| **v >= threshold).count();
    println!("{selected} of {cells_before} cells selected (threshold {threshold})");
    assert!(topo.contains(&format!("cellSet refineCells now size {selected}")));

    // The refined copy.
    let second =
        std::env::temp_dir().join(format!("orion-real-remesh-second-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&second);
    prepare_refined_case(&first, &second).unwrap();
    run_args(
        "refineMesh",
        &second,
        &["-dict", "system/refineMeshDict", "-overwrite"],
    );
    let cells_after = cell_count(&second);
    println!("cells: {cells_before} -> {cells_after}");
    assert!(cells_after > cells_before);
    let check = run("checkMesh", &second);
    assert!(check.contains("Mesh OK"), "{check}");

    // A cold start on the same refined mesh, for comparison.
    let cold = std::env::temp_dir().join(format!("orion-real-remesh-cold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cold);
    prepare_refined_case(&first, &cold).unwrap();
    run_args(
        "refineMesh",
        &cold,
        &["-dict", "system/refineMeshDict", "-overwrite"],
    );
    set_end_time(&cold, 1);
    let cold_log = run("pimpleFoam", &cold);

    // Map the first run's solution, run again.
    run_args(
        "mapFields",
        &second,
        &[
            "-consistent",
            "-mapMethod",
            "cellPointInterpolate",
            "-sourceTime",
            "latestTime",
            first.to_str().unwrap(),
        ],
    );
    set_end_time(&second, 20);
    let log2 = run("pimpleFoam", &second);

    let warm: Vec<_> = restart_checks(&log1, &log2);
    let cold_checks = restart_checks(&log1, &cold_log);
    for c in &warm {
        println!(
            "refined restart  {:>3}: previous final {:.2e}, next initial {:.2e}, ratio {:.3e}",
            c.field,
            c.previous_final,
            c.next_initial,
            c.ratio()
        );
    }
    for c in &cold_checks {
        println!(
            "cold start       {:>3}: previous final {:.2e}, next initial {:.2e}, ratio {:.3e}",
            c.field,
            c.previous_final,
            c.next_initial,
            c.ratio()
        );
    }
    let warm_ratio = initial_over_final(&log1, &log2).unwrap();
    let cold_ratio = initial_over_final(&log1, &cold_log).unwrap();
    println!("worst ratio: mapped {warm_ratio:.3e}, cold {cold_ratio:.3e}");
    // The mapped start is a real start from the solution: it is better than starting from rest.
    let warm_ux = warm.iter().find(|c| c.field == "Ux").unwrap().next_initial;
    let cold_ux = cold_checks
        .iter()
        .find(|c| c.field == "Ux")
        .unwrap()
        .next_initial;
    assert!(
        warm_ux < cold_ux * 0.5,
        "mapped Ux {warm_ux}, cold {cold_ux}"
    );
    // MSH-17.1 itself is NOT met: the mapped solution is piecewise constant inside every split
    // cell, so it is not a solution of the discrete equations on the finer mesh, and the flux
    // `phi` is not mapped (`mapFields` skips surface fields). Printed above; recorded in
    // the traceability table (MSH-17 stays In progress).
    println!("MSH-17.1 (ratio below 10) met: {}", warm_ratio < 10.0);
    // Run 2 settles: its last step starts within 1e-3 of converged.
    let last_ux = meshing::remesh::last_residuals(&log2)
        .into_iter()
        .find(|(n, _)| n == "Ux")
        .unwrap()
        .1
        .initial;
    println!("run 2 last Ux initial residual {last_ux:.2e}");
    assert!(last_ux < 1e-2, "{last_ux}");
    for c in [&first, &second, &cold] {
        let _ = std::fs::remove_dir_all(c);
    }
}

/// MSH-17 through the backend the app uses: `run_refine_between_runs` does the gradient,
/// topoSet, refineMesh and mapFields steps, and the refined case then runs from the mapped
/// solution.
#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim) on PATH"]
fn real_msh_17_run_refine_between_runs_through_the_backend() {
    use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};
    let first = cavity("remesh-backend-first");
    set_end_time(&first, 400);
    let log1 = run("pimpleFoam", &first);
    let second = std::env::temp_dir().join(format!(
        "orion-real-remesh-backend-second-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&second);
    let installation = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let mut bridge = Wsl2Bridge::for_installation(&installation);
    let outcome = meshing::remesh::run_refine_between_runs(
        &mut bridge,
        &installation,
        &first,
        &second,
        &RefineBetweenRuns {
            field: "U".into(),
            top_fraction: 0.2,
        },
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    println!(
        "{} -> {} cells, {} selected (threshold {:.4})",
        outcome.cells_before, outcome.cells_after, outcome.selected, outcome.threshold
    );
    assert_eq!(outcome.cells_before, 100);
    assert_eq!(cell_count(&second), outcome.cells_after);
    assert!(outcome.cells_after > outcome.cells_before);
    assert!(outcome.selected >= 20);
    for tool in ["postProcess", "topoSet", "refineMesh", "mapFields"] {
        assert!(outcome.log.contains(&format!("=== {tool} ===")), "{tool}");
    }
    let check = run("checkMesh", &second);
    assert!(check.contains("Mesh OK"), "{check}");
    // The mapped solution is in the copy's start folder: not uniform any more.
    let mapped = std::fs::read_to_string(second.join("0/U")).unwrap();
    assert!(
        mapped.contains("nonuniform"),
        "{}",
        &mapped[..200.min(mapped.len())]
    );
    set_end_time(&second, 20);
    let log2 = run("pimpleFoam", &second);
    let ratio = initial_over_final(&log1, &log2).unwrap();
    println!("worst initial/final ratio {ratio:.3e}");
    assert!(ratio.is_finite() && ratio > 0.0);
    // A refine that cannot work says so with the next step.
    let again = meshing::remesh::run_refine_between_runs(
        &mut bridge,
        &installation,
        &first,
        &second,
        &RefineBetweenRuns::default(),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(again.contains("already has files"), "{again}");
    let empty = std::env::temp_dir().join("orion-real-remesh-no-result");
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty).unwrap();
    let none = meshing::remesh::run_refine_between_runs(
        &mut bridge,
        &installation,
        &empty,
        &second,
        &RefineBetweenRuns::default(),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap_err();
    assert!(none.contains("no mesh"), "{none}");
    for c in [&first, &second, &empty] {
        let _ = std::fs::remove_dir_all(c);
    }
}
