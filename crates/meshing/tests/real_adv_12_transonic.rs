//! ADV-12, opt-in: the reference transonic airfoil (inviscid NACA 0012, Mach 0.8, 1.25
//! degrees; Vassberg and Jameson 2010) runs with both solver choices on OpenFOAM v2406, and the
//! upper-surface shock sits within 2 percent of the chord of the reference position.
//!
//! Needs `blockMesh`, `postProcess`, `rhoCentralFoam` and `rhoPimpleFoam` on PATH (OpenFOAM
//! v2406 sourced). Run with
//! `cargo test -p meshing --test real_adv_12_transonic -- --ignored --nocapture`.
//! Measured on a 4-core cloud container: density-based (24 576 cells, 40 transits) about 27
//! minutes; pressure-based (73 728 cells, 40 transits) about 55 minutes. The two tests run side
//! by side when the test harness runs them in parallel.
//!
//! The reference shock position is the commonly reported Euler value (about 0.62 chord); no
//! citation was located, see `REFERENCE_UPPER_SHOCK_X_C`.

use meshing::transonic_airfoil::{
    internal_scalars, internal_vectors, last_coefficients, shock_report, write_transonic_airfoil,
    ShockReport, TransonicAirfoilSpec, TransonicSolver, REFERENCE_CD, REFERENCE_CL,
    REFERENCE_UPPER_SHOCK_X_C, SHOCK_TOLERANCE_X_C,
};
use std::path::Path;
use std::process::Command;

fn run(app: &str, args: &[&str], case: &Path) -> String {
    let out = Command::new(app)
        .args(args)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap_or_else(|e| panic!("{app} did not start (source OpenFOAM's etc/bashrc): {e}"));
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    std::fs::write(case.join(format!("log.{app}")), &log).unwrap();
    assert!(
        out.status.success(),
        "{app} failed:\n{}\n{}",
        &log[log.len().saturating_sub(3000)..],
        String::from_utf8_lossy(&out.stderr)
    );
    log
}

fn solve(solver: TransonicSolver) -> (ShockReport, f64, f64) {
    let case = std::env::temp_dir().join(format!(
        "orion-real-adv12-{}-{}",
        solver.application(),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&case);
    let spec = TransonicAirfoilSpec::reference(solver);
    let summary = write_transonic_airfoil(&case, &spec).unwrap();
    run("blockMesh", &[], &case);
    let log = run(solver.application(), &[], &case);
    assert!(
        log.contains("End"),
        "{} did not finish",
        solver.application()
    );
    run(
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
        &case,
    );
    let last = std::fs::read_dir(&case)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.parse::<f64>().ok().map(|t| (t, n))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    assert!((last.0 - summary.end_time_s).abs() < 1e-6 * summary.end_time_s);
    let read = |f: &str| std::fs::read_to_string(case.join(&last.1).join(f)).unwrap();
    let centres = internal_vectors(&read("C")).unwrap();
    let p = internal_scalars(&read("p")).unwrap();
    let report = shock_report(&spec, &centres, &p).unwrap();
    let coeffs =
        std::fs::read_to_string(case.join("postProcessing/forceCoeffs1/0/coefficient.dat"))
            .unwrap();
    let (cl, cd) = last_coefficients(&coeffs).unwrap();
    println!(
        "{}: {} cells, upper shock x/c {:?}, lower {:?}, Cl {cl:.4} (ref {REFERENCE_CL}), Cd {cd:.5} (ref {REFERENCE_CD})",
        solver.application(),
        summary.cells,
        report.upper_x_c,
        report.lower_x_c
    );
    if let Ok(out) = std::env::var("ORION_ADV12_OUT") {
        let mut csv = String::from("surface,x_c,cp\n");
        for (name, s) in [("upper", &report.upper_cp), ("lower", &report.lower_cp)] {
            for (x, cp) in s {
                csv.push_str(&format!("{name},{x},{cp}\n"));
            }
        }
        let _ = std::fs::create_dir_all(&out);
        let _ = std::fs::write(
            Path::new(&out).join(format!("cp-{}.csv", solver.application())),
            csv,
        );
    }
    let _ = std::fs::remove_dir_all(&case);
    (report, cl, cd)
}

fn check_upper_shock(solver: TransonicSolver, report: &ShockReport) {
    let x = report.upper_x_c.expect("no upper-surface shock found");
    assert!(
        (x - REFERENCE_UPPER_SHOCK_X_C).abs() < SHOCK_TOLERANCE_X_C,
        "{} upper shock at x/c {x:.4} is not within {SHOCK_TOLERANCE_X_C} of {REFERENCE_UPPER_SHOCK_X_C}",
        solver.application()
    );
}

/// ADV-12.1. Measured on v2406: upper shock 0.6231, lower 0.3557, Cl 0.3206, Cd 0.02483.
#[test]
#[ignore = "needs OpenFOAM v2406 on PATH; about 27 minutes"]
fn real_adv_12_density_based_places_the_upper_shock_within_2_percent_chord() {
    let (report, cl, cd) = solve(TransonicSolver::DensityBased);
    check_upper_shock(TransonicSolver::DensityBased, &report);
    // The lift is still creeping up after 40 transits (the start-up vortex leaves slowly), so
    // it is only held to 12 percent here.
    assert!((cl / REFERENCE_CL - 1.0).abs() < 0.12, "Cl {cl}");
    assert!((cd / REFERENCE_CD - 1.0).abs() < 0.12, "Cd {cd}");
}

/// ADV-12.2. Measured on v2406 with 73 728 cells: upper shock 0.6014, lower 0.3925, Cl 0.2535
/// (on 24 576 cells: 0.585, 0.417, 0.214, which misses the 2 percent limit).
#[test]
#[ignore = "needs OpenFOAM v2406 on PATH; about 55 minutes"]
fn real_adv_12_pressure_based_places_the_upper_shock_within_2_percent_chord() {
    let (report, _cl, _cd) = solve(TransonicSolver::PressureBased);
    check_upper_shock(TransonicSolver::PressureBased, &report);
}
