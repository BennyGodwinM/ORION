//! ADV-18 on the real solver: ORION writes the Caradonna-Tung model rotor in hover (NASA TM
//! 81232: two untwisted NACA 0012 blades, 8 degrees collective, 1250 rpm), OpenFOAM v2406
//! meshes it (`snappyHexMesh`, a rotating zone) and runs the steady MRF `simpleFoam` on four
//! processes, and the thrust coefficient `CT` that `orion rotor-performance` reads must be
//! within the tolerance of the published 0.00459 (`HoverSpec`'s `REFERENCE_TOLERANCE`).
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, `mpirun` available (the run is about 550 000
//! cells and takes about 40 minutes on four cores):
//! `cargo test -p meshing --test real_adv_18_hover_rotor -- --ignored --nocapture`.

use meshing::hover_rotor::{compare_ct, write_case, HoverSpec, REFERENCE_TOLERANCE};
use post_processing::rotor_performance::{case_performance, RotorSetup};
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
#[ignore = "needs OpenFOAM v2406 and mpirun; about 40 minutes"]
fn real_adv_18_hover_rotor_thrust_is_within_the_published_tolerance() {
    let spec = HoverSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv18h-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_case(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "surfaceFeatureExtract", &[]);
    run(&dir, "snappyHexMesh", &["-overwrite"]);
    run(&dir, "topoSet", &[]);
    run(&dir, "decomposePar", &["-force"]);
    run(
        &dir,
        "mpirun",
        &[
            "--allow-run-as-root",
            "--oversubscribe",
            "-np",
            "4",
            "simpleFoam",
            "-parallel",
        ],
    );
    let rotor = RotorSetup {
        radius_m: spec.radius_m,
        omega_rad_s: spec.omega_rad_s(),
        axis: [0.0, 0.0, 1.0],
        axial_speed_m_s: 0.0,
        density_kg_m3: spec.air_density_kg_m3,
    };
    let patches = vec!["blade1".to_string(), "blade2".to_string()];
    let p = case_performance(&dir, &patches, [0.0; 3], &rotor).expect("performance");
    let c = compare_ct(p.thrust_coefficient);
    println!(
        "ADV-18 thrust {:.1} N, torque {:.2} N m, power {:.1} kW, CT {:.5}, CP {:.6}, FM {:.3}; against {:.5}: {:+.2} %, error over tolerance {:.2}",
        p.thrust_n,
        p.torque_nm,
        p.power_w / 1e3,
        p.thrust_coefficient,
        p.power_coefficient,
        p.figure_of_merit,
        c.reference_ct,
        c.error_percent,
        c.error_over_tolerance
    );
    assert!(
        c.error_over_tolerance <= 1.0,
        "CT {} is {:+.2} percent from the published value; the tolerance is {} percent",
        c.measured_ct,
        c.error_percent,
        100.0 * REFERENCE_TOLERANCE
    );
    if std::env::var("ORION_KEEP_CASE").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    } else {
        println!("case kept in {}", dir.display());
    }
}
