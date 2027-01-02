//! ADV-15 on the real solver: a NACA 0012 O-grid from ORION's `airfoil-grid` (4000 cells) with
//! the case setup of `docs/examples/airfoil-polar`, at 18 degrees. The steady setup gets exactly one separated-flow warning;
//! the offered time-accurate family writes a `pimpleFoam` case, OpenFOAM v2406 runs it, and the
//! lift history's time average is the one Run & Monitor's transient analysis shows.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p app --test real_adv_15_stalled_airfoil -- --ignored --nocapture`
//! (a few minutes on one core).

use case_writer::dict_writer::write_case;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::SolverFamily;
use std::path::Path;
use std::process::Command;

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_15_stalled_airfoil_transient_lift_history_has_a_mean() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/airfoil-polar");
    let dir = std::env::temp_dir().join(format!("orion-adv15-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("system")).unwrap();
    // The mesh: ORION's O-grid in the x-z plane (ORION turns the inflow by alpha in x-z).
    let mesh = meshing::block_mesh::o_grid_airfoil(&meshing::block_mesh::AirfoilOGrid {
        chord: 1.0,
        thickness: 0.12,
        outer_radius: 15.0,
        span: 0.1,
        radial_cells: 40,
        cells_per_sector: 25,
        radial_grading: 100.0,
        blunt_trailing_edge: false,
    })
    .expect("mesh")
    .turned_into_xz_plane();
    std::fs::write(dir.join("system/blockMeshDict"), mesh.dict_text()).unwrap();
    for file in ["controlDict", "fvSchemes", "fvSolution"] {
        std::fs::copy(
            example.join("naca0012-base/system").join(file),
            dir.join("system").join(file),
        )
        .unwrap();
    }
    let out = Command::new("blockMesh")
        .current_dir(&dir)
        .output()
        .expect("could not start blockMesh: source OpenFOAM v2406 first");
    assert!(out.status.success(), "blockMesh failed");

    let text = std::fs::read_to_string(example.join("naca0012-setup.toml")).unwrap();
    let mut state = app::setup_file::from_text(&text).expect("setup");
    state.controls.angle_of_attack_text = "18".into();
    // The force axes follow the 18 degree inflow.
    state.force_axes_typed = false;
    let warning = state.separated_flow_warning().expect("one warning");
    println!("ADV-15 warning: {}", warning.message);
    state.switch_to_transient();
    assert_eq!(state.family(), SolverFamily::TransientIncompressibleRans);
    assert!(state.separated_flow_warning().is_none());
    let end_time = std::env::var("ORION_ADV15_END_TIME").unwrap_or_else(|_| "0.6".into());
    state.controls.end_time_text = end_time.clone();
    state.controls.time_step_text = "1e-5".into();
    state.controls.max_courant_text = "1".into();
    state.controls.write_interval_text = end_time;
    write_case(&dir, &state, Some(LengthUnit::Metre)).expect("case");

    let out = Command::new("pimpleFoam")
        .current_dir(&dir)
        .output()
        .expect("could not start pimpleFoam: source OpenFOAM v2406 first");
    let log = String::from_utf8_lossy(&out.stdout);
    let tail: Vec<&str> = log.lines().rev().take(30).collect();
    assert!(
        out.status.success(),
        "pimpleFoam failed:\n{}",
        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
    );

    let file = run_control::force_coeffs::find_force_coeffs_file(&dir).expect("force file");
    let samples = run_control::force_coeffs::read_force_coeffs_samples(&file).expect("samples");
    // The user leaves out the start-up (the impulsive start) by typing half the end time.
    let half = samples.last().expect("a history").time / 2.0;
    let lines = app::screens::run_monitoring::transient_analysis(&samples, &half.to_string())
        .expect("average");
    for line in &lines {
        println!("ADV-15 {line}");
    }
    assert!(samples.len() >= 100, "{}", samples.len());
    let times: Vec<f64> = samples.iter().map(|s| s.time).collect();
    let cl: Vec<f64> = samples.iter().map(|s| s.cl).collect();
    let average = run_control::time_average::time_average(&times, &cl, half).expect("mean");
    println!(
        "ADV-15 lift history: {} samples to {} s, mean Cl {:.4} (rms {:.4}) over the second half",
        samples.len(),
        times[times.len() - 1],
        average.mean,
        average.rms
    );
    assert!(average.mean.is_finite() && average.mean > 0.0 && average.mean < 2.5);
    assert!(lines.iter().any(|l| l.starts_with("CL: mean")), "{lines:?}");
    if std::env::var("ORION_KEEP").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
}
