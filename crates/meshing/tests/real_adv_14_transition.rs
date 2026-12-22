//! ADV-14 on the real solver: ORION writes the ERCOFTAC T3A flat plate (3.3 percent freestream
//! turbulence, `kOmegaSSTLM`), OpenFOAM v2406 runs `blockMesh` and `simpleFoam`, and the
//! transition point (skin-friction minimum) must be within 15 percent of the Mayle (1991)
//! correlation evaluated with the solution's own `Re_theta` and local turbulence level.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p meshing --test real_adv_14_transition -- --ignored --nocapture`.

use meshing::case_io::latest_time;
use meshing::flat_plate_transition::{case_report, write_plate, PlateSpec};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout);
    let tail: String = text
        .chars()
        .rev()
        .take(3000)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert!(
        out.status.success(),
        "{program} failed:\n{tail}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "needs OpenFOAM v2406; a few minutes"]
fn real_adv_14_t3a_transition_point_matches_the_correlation() {
    let spec = PlateSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv14-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_plate(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "simpleFoam", &[]);
    run(
        &dir,
        "postProcess",
        &["-func", "writeCellCentres", "-latestTime"],
    );
    let time = latest_time(&dir).expect("a solved time folder");
    let r = case_report(&dir, &time, &spec).expect("transition");
    println!(
        "ADV-14 transition x {:.3} m (Re_theta {:.0}, Tu {:.2} %); Mayle {:?}, AGS {:?}, LM {:?}; experiment {} m ({:+.1} %)",
        r.x_transition_m,
        r.re_theta_at_transition,
        r.tu_at_transition_percent,
        r.x_mayle_m,
        r.x_abu_ghannam_shaw_m,
        r.x_langtry_menter_m,
        meshing::flat_plate_transition::T3A_EXPERIMENT_X_M,
        r.experiment_error_percent(),
    );
    for s in r.stations.iter().step_by(20) {
        let re_x = spec.u_inf_m_s * s.x_m / spec.nu_m2_s;
        println!(
            "x {:.3} cf {:.5} (Blasius {:.5}) re_theta {:.1} (Blasius {:.1}) tu {:.2}",
            s.x_m,
            s.cf,
            0.664 / re_x.sqrt(),
            s.re_theta,
            0.664 * re_x.sqrt(),
            s.tu_percent
        );
    }
    let err = r.error_percent().expect("Mayle crossing");
    assert!(err.abs() < 15.0, "error {err} percent");
    if std::env::var("ORION_KEEP_CASE").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    } else {
        println!("case kept in {}", dir.display());
    }
}

/// The transition point must not move with the grid: halving the streamwise cell and using 1.25
/// times the cells across the height moves it by less than 5 percent.
#[test]
#[ignore = "needs OpenFOAM v2406; about 5 minutes"]
fn real_adv_14_transition_point_is_grid_independent() {
    let coarse = PlateSpec::default();
    let fine = PlateSpec {
        cell_x_m: coarse.cell_x_m / 2.0,
        ny: coarse.ny * 5 / 4,
        first_cell_m: coarse.first_cell_m * 0.8,
        ..PlateSpec::default()
    };
    let mut xs = Vec::new();
    for (name, spec) in [("coarse", &coarse), ("fine", &fine)] {
        let dir = std::env::temp_dir().join(format!("orion-adv14-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        write_plate(&dir, spec).expect("case");
        run(&dir, "blockMesh", &[]);
        run(&dir, "simpleFoam", &[]);
        run(
            &dir,
            "postProcess",
            &["-func", "writeCellCentres", "-latestTime"],
        );
        let time = latest_time(&dir).expect("a solved time folder");
        let r = case_report(&dir, &time, spec).expect("transition");
        println!("ADV-14 {name} grid: transition x {:.4} m", r.x_transition_m);
        xs.push(r.x_transition_m);
        std::fs::remove_dir_all(&dir).ok();
    }
    let change = 100.0 * (xs[1] - xs[0]) / xs[0];
    println!("ADV-14 grid change {change:+.2} percent");
    assert!(change.abs() < 5.0, "grid change {change} percent");
}
