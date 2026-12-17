//! ADV-32 on the real solver: ORION writes the droplet cloud files (its own
//! `icing::write_cloud_files`) into a cylinder-in-potential-flow case, OpenFOAM v2406's
//! `uncoupledKinematicParcelFoam` tracks 500 droplets that stick on the cylinder, and the
//! collection efficiency (stuck parcels over released parcels, window of one cylinder radius) is
//! compared with the published value for the Stokes number:
//!
//! * St = 0.7: 0.2793, the numerical value of arXiv:2301.01046 (Fig. 1) for inviscid flow with
//!   Stokes drag;
//! * St = 2 and 5: the Langmuir and Blodgett (1946) expression, 0.560 and 0.761.
//!
//! The mesh, fields and `system` come from `validation/cylinder-case/make_case.py` (R = 1 m,
//! U = 1 m/s). The droplets are scaled so that only the two numbers that matter are physical:
//! the Stokes number and a droplet Reynolds number of 0.05, where `sphereDrag` is Stokes drag
//! within 2 percent (the published curves assume Stokes drag). Real icing conditions use the same
//! writer with real water drops; their droplet Reynolds numbers are 10 to 100, where no
//! published reference is used here.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, `ORION_REAL_ADV32_MAKE_CASE` set to the path of
//! `make_case.py`, then
//! `cargo test -p case-writer --test real_adv_32_cylinder -- --ignored --nocapture`.

use case_writer::icing::{
    langmuir_blodgett_efficiency, write_cloud_files, DropletCase, IcingCondition, IcingEnvelope,
    ReleaseWindow,
};
use std::path::Path;
use std::process::Command;

const MU: f64 = 1.0e-3;
const D: f64 = 5.0e-5;
const N: usize = 500;

fn run(dir: &Path, program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{program} failed:\n{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    text
}

/// (stuck parcels, stuck mass) on the cylinder patch from the solver log.
fn stuck_on_cylinder(log: &str) -> (usize, f64) {
    let lines: Vec<&str> = log.lines().collect();
    let at = lines
        .iter()
        .rposition(|l| l.contains("Parcel fate: patch (number, mass) cylinder"))
        .expect("the log has a parcel fate for the cylinder");
    let stick = lines[at + 2]
        .split('=')
        .nth(1)
        .expect("stick line")
        .trim()
        .to_string();
    let mut it = stick.split(',').map(|s| s.trim().parse::<f64>().unwrap());
    (it.next().unwrap() as usize, it.next().unwrap())
}

fn efficiency_at(make_case: &str, stokes: f64) -> (f64, f64, f64) {
    let dir = std::env::temp_dir().join(format!("orion-adv32-st{stokes}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let made = Command::new("python3")
        .args([
            make_case,
            dir.to_str().unwrap(),
            &stokes.to_string(),
            &N.to_string(),
        ])
        .output()
        .expect("python3 runs make_case.py");
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );

    // Droplet density that gives this Stokes number for D = 2 R = 2 m, U = 1 m/s.
    let rho_d = stokes * 9.0 * MU * 2.0 / (D * D);
    let case = DropletCase {
        condition: IcingCondition {
            envelope: IcingEnvelope::OutsideEnvelopes,
            liquid_water_content_g_m3: 1.0,
            median_volume_diameter_um: D * 1e6,
            temperature_c: 20.0,
            exposure_s: 100.0, // parcels must outweigh the (scaled, heavy) droplets
        },
        speed_m_s: 1.0,
        flow_direction: [1.0, 0.0, 0.0],
        pressure_pa: 1.0e5,
        droplet_density_kg_m3: rho_d,
        air_viscosity_pa_s: Some(MU),
        window: ReleaseWindow {
            origin: [-10.0, 0.0, 0.0],
            u_extent: [0.0, 1.0, 0.0],
            u_count: N,
            v_extent: [0.0; 3],
            v_count: 1,
            depth_m: 0.2,
        },
        release_velocity_m_s: None,
        gravity_m_s2: [0.0; 3],
        delta_t_s: 0.01,
        end_time_s: 60.0,
    };
    write_cloud_files(&dir, &case).expect("ORION writes the droplet case");

    run(&dir, "blockMesh", &[]);
    run(&dir, "potentialFoam", &["-writePhi"]);
    let log = run(&dir, "uncoupledKinematicParcelFoam", &[]);
    let (stuck, mass) = stuck_on_cylinder(&log);
    let efficiency = stuck as f64 / N as f64;
    // The stuck mass is that fraction of the mass the window released (LWC * U * area * time).
    let mass_fraction = mass / case.released_mass_kg();
    if std::env::var("ORION_ADV32_KEEP").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
    (
        efficiency,
        mass_fraction,
        langmuir_blodgett_efficiency(stokes),
    )
}

#[test]
#[ignore = "needs OpenFOAM v2406 and ORION_REAL_ADV32_MAKE_CASE"]
fn real_adv_32_cylinder_collection_efficiency_is_within_10_percent_of_the_published_values() {
    let make_case = std::env::var("ORION_REAL_ADV32_MAKE_CASE")
        .expect("set ORION_REAL_ADV32_MAKE_CASE to validation/cylinder-case/make_case.py");
    // (Stokes number, published efficiency)
    for (st, published) in [(0.7, 0.2793), (2.0, 0.5601), (5.0, 0.7609)] {
        let (e, mass_fraction, lb) = efficiency_at(&make_case, st);
        let error = (e - published).abs() / published;
        println!(
            "St {st}: efficiency {e:.3} published {published:.4} (L-B expression {lb:.4}), error {:.1} percent, stuck mass fraction {mass_fraction:.3}",
            error * 100.0
        );
        assert!(error < 0.10, "St {st}: {e} vs {published}");
        // The mass bookkeeping agrees with the parcel count.
        assert!(
            (mass_fraction - e).abs() < 1e-6,
            "mass {mass_fraction} vs count {e}"
        );
    }
}
