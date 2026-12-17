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

/// Makes the cylinder case, writes ORION's droplet files (recording the hits on `ice_patches`)
/// and runs `blockMesh`, `potentialFoam` and `uncoupledKinematicParcelFoam`.
fn run_cylinder(
    make_case: &str,
    stokes: f64,
    ice_patches: Vec<String>,
) -> (std::path::PathBuf, DropletCase, String) {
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
        ice_patches,
    };
    write_cloud_files(&dir, &case).expect("ORION writes the droplet case");

    run(&dir, "blockMesh", &[]);
    run(&dir, "potentialFoam", &["-writePhi"]);
    let log = run(&dir, "uncoupledKinematicParcelFoam", &[]);
    (dir, case, log)
}

fn efficiency_at(make_case: &str, stokes: f64) -> (f64, f64, f64) {
    let (dir, case, log) = run_cylinder(make_case, stokes, Vec::new());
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

/// FAA-11 on the real solver: the droplets of the St 2 cylinder case that stick on the cylinder
/// grow a rime ice shape (`ice_shape::accrete`) whose water is the water the solver counts as
/// stuck, whose ice is thickest at the stagnation point and zero behind the cylinder, and whose
/// exported files all carry the analytical mark.
#[test]
#[ignore = "needs OpenFOAM v2406 and ORION_REAL_ADV32_MAKE_CASE"]
fn real_faa_11_cylinder_ice_shape_follows_the_stuck_droplets() {
    use case_writer::ice_shape::{accrete, RIME_DENSITY_KG_M3};
    use case_writer::icing::ANALYTICAL_ICE_MARK;
    let make_case = std::env::var("ORION_REAL_ADV32_MAKE_CASE")
        .expect("set ORION_REAL_ADV32_MAKE_CASE to validation/cylinder-case/make_case.py");
    let (dir, case, log) = run_cylinder(&make_case, 2.0, vec!["cylinder".into()]);
    let (stuck, stuck_mass) = stuck_on_cylinder(&log);
    let shape = accrete(&dir, "cylinder", RIME_DENSITY_KG_M3).expect("ice shape");
    println!(
        "parcels {} (log {stuck}), water {:.6e} kg (log {stuck_mass}), max thickness {:.4e} m, faces {}",
        shape.hits(),
        shape.water_mass_kg(),
        shape.max_thickness_m(),
        shape.faces.len()
    );
    // The hits are the stuck parcels and their water is the stuck water (the log prints 4 digits).
    assert_eq!(shape.hits(), stuck);
    assert!(
        (shape.water_mass_kg() - stuck_mass).abs() / stuck_mass < 5e-3,
        "{} vs {stuck_mass}",
        shape.water_mass_kg()
    );
    // The ice holds all of that water.
    let ice_mass = shape.volume_m3() * RIME_DENSITY_KG_M3;
    assert!((ice_mass - shape.water_mass_kg()).abs() / ice_mass < 1e-9);
    assert!(shape.water_mass_kg() < case.released_mass_kg());
    // Thickest at the stagnation point (x = -R, y = 0 side), none behind the cylinder, and
    // thinner at 60 degrees from the stagnation point than at it.
    let thickest = shape
        .faces
        .iter()
        .max_by(|a, b| a.thickness_m.total_cmp(&b.thickness_m))
        .unwrap();
    let angle = |c: [f64; 3]| c[1].atan2(-c[0]).to_degrees().abs();
    assert!(angle(thickest.centre) < 10.0, "{:?}", thickest.centre);
    for f in &shape.faces {
        if f.centre[0] > 0.0 {
            assert_eq!(f.hits, 0, "ice behind the cylinder at {:?}", f.centre);
        }
    }
    let near = |a: f64| {
        shape
            .faces
            .iter()
            .filter(|f| f.centre[1] >= 0.0 && (angle(f.centre) - a).abs() < 8.0)
            .map(|f| f.thickness_m)
            .fold(0.0, f64::max)
    };
    assert!(near(60.0) < 0.9 * thickest.thickness_m);
    // The iced surface is outside the cylinder where the ice grew.
    let radius = |v: &[f64; 3]| (v[0] * v[0] + v[1] * v[1]).sqrt();
    let outer = shape.vertices.iter().map(radius).fold(0.0, f64::max);
    assert!(
        (outer - (1.0 + thickest.thickness_m)).abs() < 0.2 * thickest.thickness_m + 1e-6,
        "{outer}"
    );
    let out = dir.join("ice-shape");
    shape.write_files(&out).unwrap();
    for name in ["ice-shape.csv", "ice-shape.stl", "ice-shape.json"] {
        let text = std::fs::read_to_string(out.join(name)).unwrap();
        assert!(text.contains(ANALYTICAL_ICE_MARK), "{name}");
    }
    if std::env::var("ORION_ADV32_KEEP").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
}
