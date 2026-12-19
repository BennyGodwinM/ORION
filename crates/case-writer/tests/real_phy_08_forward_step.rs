//! PHY-08 / PHY-06, opt-in: the Mach 3 forward-facing step on real OpenFOAM v2406.
//!
//! `compressible::write_forward_step_case` writes the case with air entered as gas properties
//! (Sutherland's law), the Kurganov flux scheme, the van Leer limiters and an adjustable time
//! step with a Courant limit of 0.2, to two flow-through times (16,128 cells, about a minute).
//! Then `blockMesh` and `rhoCentralFoam` run, and the test checks:
//!
//! - PHY-08: the case runs with `rhoCentralFoam` and `constant/thermophysicalProperties` has
//!   the gas properties that were entered;
//! - PHY-06: every time step's Courant number (`Mean and max Courant Numbers = ..`) stays
//!   below the user's limit of 0.2;
//! - the physics: the pressure peak at the step lies between the pressure behind a normal
//!   shock at Mach 3 (10.33 p_inf) and 1.25 times the stagnation pressure behind it (12.06
//!   p_inf, gamma 1.4).
//!
//! Needs OpenFOAM v2406 on PATH (source its `etc/bashrc`). Run with
//! `cargo test -p case-writer --test real_phy_08_forward_step -- --ignored --nocapture`.

use case_writer::compressible::{
    max_courant_in_log, write_forward_step_case, ForwardStepSpec, GasModel,
};
use std::path::Path;
use std::process::Command;

fn run(app: &str, case: &Path) -> String {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap_or_else(|e| panic!("{app} did not start (source OpenFOAM's etc/bashrc): {e}"));
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{app} failed:\n{log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    log
}

fn internal_scalars(text: &str) -> Vec<f64> {
    let at = text.find("internalField").expect("internalField");
    let open = at + text[at..].find('(').expect("non-uniform field");
    let close = open + text[open..].find(')').unwrap();
    text[open + 1..close]
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect()
}

#[test]
#[ignore = "needs OpenFOAM v2406 (rhoCentralFoam) on PATH"]
fn real_phy_08_mach_3_forward_step_runs_with_rho_central_foam() {
    let case = std::env::temp_dir().join(format!("orion-real-fwdstep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    let spec = ForwardStepSpec::default();
    assert_eq!(spec.mach, 3.0);
    assert_eq!(spec.time.max_courant, 0.2);
    assert_eq!(spec.gas, GasModel::air_sutherland());
    let summary = write_forward_step_case(&case, &spec).unwrap();

    let thermo = std::fs::read_to_string(case.join("constant/thermophysicalProperties")).unwrap();
    for needle in [
        "transport       sutherland;",
        "molWeight   28.96586;",
        "Cp          1005;",
        "As          1.458e-6;",
        "Ts          110.4;",
    ] {
        assert!(thermo.contains(needle), "{needle} missing:\n{thermo}");
    }

    run("blockMesh", &case);
    let log = run("rhoCentralFoam", &case);
    std::fs::write(case.join("log.rhoCentralFoam"), &log).unwrap();
    assert!(log.contains("End"), "the run did not finish");

    let steps = log
        .lines()
        .filter(|l| l.starts_with("Mean and max Courant Numbers = "))
        .count();
    let max_co = max_courant_in_log(&log).expect("rhoCentralFoam printed no Courant number");
    println!("{steps} time steps, largest Courant number {max_co} (limit 0.2)");
    assert!(steps > 100);
    assert!(
        max_co < 0.2,
        "a step ran at Courant number {max_co}, over the limit 0.2"
    );

    let end = format!("{}", summary.end_time_s);
    let last = std::fs::read_dir(&case)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.parse::<f64>().ok().map(|t| (t, name))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    assert!(
        (last.0 - summary.end_time_s).abs() < 1e-6 * summary.end_time_s,
        "last written time {} is not the end time {end}",
        last.1
    );
    let p = internal_scalars(&std::fs::read_to_string(case.join(&last.1).join("p")).unwrap());
    assert_eq!(p.len(), spec.cell_count());
    let peak = p.iter().cloned().fold(f64::MIN, f64::max) / spec.pressure_pa;
    println!("peak pressure {peak:.3} p_inf (normal shock 10.33, stagnation 12.06)");
    assert!(
        (10.33..=1.25 * 12.06).contains(&peak),
        "peak pressure ratio {peak} is not that of a Mach 3 shock at the step"
    );
    let _ = std::fs::remove_dir_all(&case);
}

/// ADV-09 in PHY-08: a subsonic (Mach 0.5) forward step with the non-reflecting outlet runs to
/// its end time with a total-pressure inlet. The step face reaches the inlet's total pressure
/// (1.186 p_inf for Mach 0.5) within 3 percent, and no waves are trapped: the inlet and outlet
/// columns stay within 10 percent of p_inf (a fixed p, U and T inlet reached 45 p_inf, a fixed
/// U and T inlet 3.3 p_inf, OpenFOAM v2406). The outlet sits below p_inf because the flow
/// speeds up into the outlet, 4/5 of the inlet's height (Bernoulli: about 0.9 p_inf).
#[test]
#[ignore]
fn real_adv_09_subsonic_forward_step_with_non_reflecting_outlet() {
    let case = std::env::temp_dir().join(format!("orion-real-fwdstep-sub-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    let mut spec = ForwardStepSpec {
        mach: 0.5,
        ..ForwardStepSpec::default()
    };
    spec.time.end_time_s = spec.default_end_time_s();
    spec.time.write_interval_s = spec.time.end_time_s / 2.0;
    assert!(
        !spec.problems().is_empty(),
        "a supersonic outlet at Mach 0.5 must be refused"
    );
    spec.outlet = spec.non_reflecting_outlet();
    let summary = write_forward_step_case(&case, &spec).unwrap();
    run("blockMesh", &case);
    let log = run("rhoCentralFoam", &case);
    std::fs::write(case.join("log.rhoCentralFoam"), &log).unwrap();
    assert!(log.contains("End"), "the run did not finish");
    let max_co = max_courant_in_log(&log).unwrap();
    assert!(max_co < 0.2, "Courant number {max_co} over the limit");

    let end = std::fs::read_dir(&case)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.parse::<f64>().ok().map(|t| (t, name))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    assert!((end.0 - summary.end_time_s).abs() < 1e-6 * summary.end_time_s);
    let p = internal_scalars(&std::fs::read_to_string(case.join(&end.1).join("p")).unwrap());
    let n = spec.cells_per_step_height;
    // The downstream block (12n x 4n cells, x fastest) starts after the other two.
    let offset = 3 * n * n + 12 * n * n;
    let outlet: Vec<f64> = (0..4 * n)
        .map(|j| p[offset + j * 12 * n + 12 * n - 1])
        .collect();
    let outlet_mean = outlet.iter().sum::<f64>() / outlet.len() as f64 / spec.pressure_pa;
    // The first block (3n x n) and the block above it (3n x 4n) both start at the inlet.
    let inlet: Vec<f64> = (0..n)
        .map(|j| p[j * 3 * n])
        .chain((0..4 * n).map(|j| p[3 * n * n + j * 3 * n]))
        .collect();
    let inlet_mean = inlet.iter().sum::<f64>() / inlet.len() as f64 / spec.pressure_pa;
    let peak = p.iter().cloned().fold(f64::MIN, f64::max) / spec.pressure_pa;
    let gamma = spec.gas.gamma(spec.temperature_k);
    let stagnation = (1.0 + 0.5 * (gamma - 1.0) * 0.25_f64).powf(gamma / (gamma - 1.0));
    println!(
        "inlet {inlet_mean:.4}, outlet column mean {outlet_mean:.4} p_inf; peak {peak:.4} p_inf \
         (stagnation {stagnation:.4})"
    );
    assert!(
        (outlet_mean - 1.0).abs() < 0.1,
        "outlet drifted to {outlet_mean} p_inf"
    );
    assert!(
        (inlet_mean - 1.0).abs() < 0.1,
        "inlet drifted to {inlet_mean} p_inf"
    );
    assert!(
        (peak / stagnation - 1.0).abs() < 0.03,
        "peak {peak} is not the stagnation pressure {stagnation}"
    );
    let _ = std::fs::remove_dir_all(&case);
}
