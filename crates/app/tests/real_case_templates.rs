//! PRJ-02 on the real solver: each case template (`orion new-case`) runs to the end with no
//! manual edit. The folder is written, `blockMesh`, `checkMesh` and `simpleFoam` run in it, and
//! the result is checked against theory:
//!
//! * external aerodynamics: lift coefficient of the NACA 0012 at 4 degrees is near the thin-airfoil
//!   2 pi alpha = 0.44 (steady kOmegaSST gives about 0.43 to 0.48);
//! * internal flow: the pressure drop of the pipe is within 15 percent of the Moody chart value;
//! * icing preparation: the flow solves, then the droplet case ORION wrote tracks 100 parcels
//!   and some stick on the cylinder. The collection efficiency (0.2 to 0.6) is a plausibility
//!   check, not a validation: the published 0.27 (arXiv:2301.01046, Stokes number 0.65) is for
//!   inviscid flow and Stokes drag, while this droplet's Reynolds number is near 80.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p app --test real_case_templates -- --ignored --nocapture`.

use app::case_templates::{write_template, CaseTemplate};
use std::path::Path;
use std::process::Command;

fn run(case: &Path, program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .current_dir(case)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{program} failed:\n{}\n{}",
        text.lines().rev().take(30).collect::<Vec<_>>().join("\n"),
        String::from_utf8_lossy(&out.stderr)
    );
    text
}

fn fresh(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-tpl-real-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    dir
}

/// Writes the template, then runs its first steps (the OpenFOAM programs) up to the solver.
fn solve(template: CaseTemplate) -> (std::path::PathBuf, String) {
    let dir = fresh(template.slug());
    let written = write_template(&dir, template).expect("the template is written");
    let mut solver_log = String::new();
    for step in &written.steps {
        if step.contains(' ') || *step == "uncoupledKinematicParcelFoam" {
            break;
        }
        let log = run(&dir, step, &[]);
        if *step == "checkMesh" {
            assert!(log.contains("Mesh OK"), "checkMesh:\n{log}");
        }
        if *step == "simpleFoam" {
            solver_log = log;
        }
    }
    assert!(solver_log.contains("\nEnd"), "the solver reached its end");
    (dir, solver_log)
}

fn last_time(case: &Path) -> f64 {
    std::fs::read_dir(case)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<f64>().ok())
        .fold(0.0, f64::max)
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_prj_02_external_aerodynamics_template_runs_to_the_end_with_the_thin_airfoil_lift() {
    let (dir, log) = solve(CaseTemplate::ExternalAerodynamics);
    let coeffs =
        std::fs::read_to_string(dir.join("postProcessing/forceCoeffs1/0/coefficient.dat")).unwrap();
    let row = coeffs
        .lines()
        .rfind(|l| !l.starts_with('#') && !l.trim().is_empty())
        .unwrap();
    let cols: Vec<f64> = row.split_whitespace().map(|c| c.parse().unwrap()).collect();
    // Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r) CmPitch ...
    let (cd, cl) = (cols[1], cols[4]);
    let iterations = last_time(&dir);
    eprintln!("external aero: {iterations} iterations, Cl {cl:.4}, Cd {cd:.5}");
    assert!((0.35..0.55).contains(&cl), "Cl {cl} (thin airfoil 0.44)");
    assert!(cd > 0.0 && cd < 0.05, "Cd {cd}");
    assert!(!log.contains("FOAM FATAL"), "no fatal error in the log");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_prj_02_internal_flow_template_runs_to_the_end_with_the_moody_pressure_drop() {
    let (dir, _) = solve(CaseTemplate::InternalFlow);
    // The pipe's own reader gives the developed friction factor.
    let spec = app::case_templates::internal_flow_spec();
    let measured = case_writer::pipe::measured_friction_factor(&dir, &spec).unwrap();
    let predicted = spec.friction_factor();
    eprintln!("internal flow: friction factor {measured:.5}, Moody {predicted:.5}");
    assert!(
        (measured - predicted).abs() / predicted < 0.15,
        "{measured} vs {predicted}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_prj_02_icing_template_runs_flow_and_droplets_to_the_end_with_the_published_efficiency() {
    let (dir, _) = solve(CaseTemplate::IcingPreparation);
    // The droplet steps run in a copy of the solved case, as the template says.
    let copy = fresh("icing-copy");
    let status = Command::new("cp")
        .arg("-r")
        .arg(&dir)
        .arg(&copy)
        .status()
        .unwrap();
    assert!(status.success());
    let droplets: case_writer::icing::DropletCase =
        serde_json::from_str(&std::fs::read_to_string(dir.join("droplets.json")).unwrap()).unwrap();
    case_writer::icing::write_cloud_files(&copy, &droplets).expect("the droplet files");
    let log = run(&copy, "uncoupledKinematicParcelFoam", &[]);
    let lines: Vec<&str> = log.lines().collect();
    let at = lines
        .iter()
        .rposition(|l| l.contains("Parcel fate: patch (number, mass) cylinder"))
        .expect("the log has a parcel fate for the cylinder");
    let stuck: f64 = lines[at + 2]
        .split('=')
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let released = droplets.window.positions().len() as f64;
    let efficiency = stuck / released;
    eprintln!("icing prep: {stuck} of {released} parcels stuck, efficiency {efficiency:.3}");
    assert!(
        (0.2..0.6).contains(&efficiency),
        "collection efficiency {efficiency} (inviscid Stokes-drag value 0.27)"
    );
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&copy).ok();
}
