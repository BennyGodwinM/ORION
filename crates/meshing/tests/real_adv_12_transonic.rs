//! ADV-12, opt-in: the reference transonic airfoil (inviscid NACA 0012, Mach 0.8, 1.25
//! degrees; Vassberg and Jameson 2010) runs with both solver choices on OpenFOAM v2406, and the
//! upper-surface shock positions agree within 2 percent of the chord.
//!
//! Needs `blockMesh`, `postProcess`, `rhoCentralFoam` and `rhoPimpleFoam` on PATH (OpenFOAM
//! v2406 sourced). Run with
//! `cargo test -p meshing --test real_adv_12_transonic -- --ignored --nocapture` (the two
//! cases run side by side; about 25 minutes).

use meshing::transonic_airfoil::{
    internal_scalars, internal_vectors, last_coefficients, shock_report, write_transonic_airfoil,
    ShockReport, TransonicAirfoilSpec, TransonicSolver, REFERENCE_CD, REFERENCE_CL,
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
        "{}: upper shock x/c {:?}, lower {:?}, Cl {cl:.4} (ref {REFERENCE_CL}), Cd {cd:.5} (ref {REFERENCE_CD})",
        solver.application(),
        report.upper_x_c,
        report.lower_x_c
    );
    // Lift over the last quarter of the run, to show it has settled.
    let rows: Vec<f64> = coeffs
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().nth(4).and_then(|s| s.parse().ok()))
        .collect();
    let tail = &rows[rows.len() * 3 / 4..];
    let (lo, hi) = tail
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    println!("  Cl over the last quarter: {lo:.4} to {hi:.4}");
    let mut csv = String::from("surface,x_c,cp\n");
    for (name, s) in [("upper", &report.upper_cp), ("lower", &report.lower_cp)] {
        for (x, cp) in s {
            csv.push_str(&format!("{name},{x},{cp}\n"));
        }
    }
    if let Ok(out) = std::env::var("ORION_ADV12_OUT") {
        let _ = std::fs::create_dir_all(&out);
        let _ = std::fs::write(
            Path::new(&out).join(format!("cp-{}.csv", solver.application())),
            csv,
        );
    }
    assert!(hi - lo < 0.02, "lift has not settled: {lo} to {hi}");
    let _ = std::fs::remove_dir_all(&case);
    (report, cl, cd)
}

#[test]
#[ignore = "needs OpenFOAM v2406 on PATH; about 10 minutes"]
fn real_adv_12_both_solver_choices_place_the_shock_within_2_percent_chord() {
    // The two cases run side by side.
    let ((density, cl_d, _), (pressure, cl_p, _)) = std::thread::scope(|s| {
        let d = s.spawn(|| solve(TransonicSolver::DensityBased));
        let p = s.spawn(|| solve(TransonicSolver::PressureBased));
        (d.join().unwrap(), p.join().unwrap())
    });
    let (xd, xp) = (density.upper_x_c.unwrap(), pressure.upper_x_c.unwrap());
    println!(
        "upper shock: density-based {xd:.4}, pressure-based {xp:.4}, difference {:.4} chord",
        (xd - xp).abs()
    );
    assert!(
        (xd - xp).abs() < 0.02,
        "shocks {xd} and {xp} differ by 2 percent chord or more"
    );
    for (name, cl) in [("density", cl_d), ("pressure", cl_p)] {
        assert!(
            (cl / REFERENCE_CL - 1.0).abs() < 0.1,
            "{name}-based lift {cl} is not within 10 percent of {REFERENCE_CL}"
        );
    }
}
