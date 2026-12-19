//! ADV-29 on the real solver: ORION writes a heated plate (solid) under a layer of still air
//! (`heated_plate::write_heated_plate`), OpenFOAM v2406 runs `blockMesh`,
//! `splitMeshRegions -cellZones -overwrite` and `chtMultiRegionSimpleFoam`, and the plate's
//! surface temperature (the fluid-solid interface) must be within 3 percent of the analytic
//! 1D conduction result (ADV-29), the percentage taken of the temperature rise above the cold
//! wall (stricter than of the absolute temperature). The heated bottom face is checked the same
//! way.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_29_heated_plate -- --ignored --nocapture`.

use case_writer::heated_plate::{plate_temperatures, write_heated_plate, HeatedPlateSpec};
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
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_29_heated_plate_surface_temperature_matches_conduction() {
    let spec = HeatedPlateSpec::default();
    let dir = std::env::temp_dir().join(format!("orion-adv29-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    write_heated_plate(&dir, &spec).expect("case");
    run(&dir, "blockMesh", &[]);
    run(&dir, "splitMeshRegions", &["-cellZones", "-overwrite"]);
    run(&dir, "chtMultiRegionSimpleFoam", &[]);
    let (surface, bottom) = plate_temperatures(&dir, &spec.iterations.to_string()).expect("T");
    let tc = spec.cold_temperature_k;
    let rise = |v: f64, a: f64| (v - a) / (a - tc) * 100.0;
    let (sa, ba) = (
        spec.surface_temperature_k(),
        spec.heated_face_temperature_k(),
    );
    println!(
        "ADV-29 plate surface {surface:.4} K vs analytic {sa:.4} K ({:+.3} percent of the rise, {:+.4} percent absolute); heated face {bottom:.4} K vs {ba:.4} K ({:+.3} percent of the rise)",
        rise(surface, sa),
        (surface - sa) / sa * 100.0,
        rise(bottom, ba)
    );
    assert!(rise(surface, sa).abs() < 3.0, "ADV-29 surface");
    assert!(rise(bottom, ba).abs() < 3.0, "heated face");
    if std::env::var("ORION_KEEP").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
}
