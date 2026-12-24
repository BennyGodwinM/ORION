//! ADV-05 on the real solver: ORION writes a compressible case whose wall is in radiative
//! equilibrium and OpenFOAM v2406 `rhoSimpleFoam` runs it to a steady state. The wall
//! temperature must agree with a hand calculation within 2 percent.
//!
//! The case is a still gas slab 1 mm thick between a plate at 1000 K (an inlet patch moving at
//! 1 mm/s along itself, so it holds its temperature) and the wall, periodic along the flow.
//! The heat crosses the gas by conduction only and the wall radiates it away to surroundings
//! at 300 K: `k (Th - Tw) / L = emissivity sigma (Tw^4 - Ts^4)`, with
//! `k = mu Cp / Pr = (nu p / (R Th)) Cp / Pr`.
//!
//! Opt-in: OpenFOAM v2406 sourced in the shell, then
//! `cargo test -p case-writer --test real_adv_05_radiative_wall -- --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::units::LengthUnit;
use case_writer::wall_thermal::WallThermalKind;
use case_writer::wizard_state::{FieldCondition, MeshPatch, PatchRole, SolverFamily, WizardState};
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, program: &str) {
    let out = Command::new(program)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("could not start {program}: {e}. Source OpenFOAM v2406 first."));
    let text = String::from_utf8_lossy(&out.stdout);
    let tail: Vec<&str> = text.lines().rev().take(40).collect();
    assert!(
        out.status.success(),
        "{program} failed:\n{}\n{}",
        tail.into_iter().rev().collect::<Vec<_>>().join("\n"),
        String::from_utf8_lossy(&out.stderr)
    );
}

const TH: f64 = 1000.0;
const TS: f64 = 300.0;
const L: f64 = 0.001;
const EMISSIVITY: f64 = 0.8;
const NU: f64 = 1.5e-4;
const P: f64 = 101_325.0;

#[test]
#[ignore = "needs OpenFOAM v2406"]
fn real_adv_05_radiative_wall_matches_the_hand_calculation() {
    let dir = std::env::temp_dir().join(format!("orion-adv05-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("system")).unwrap();
    let cells = 40;
    let w = L / 10.0;
    std::fs::write(
        dir.join("system/blockMeshDict"),
        format!(
            "FoamFile {{ version 2.0; format ascii; class dictionary; object blockMeshDict; }}\n\
             scale 1;\nvertices\n(\n (0 0 0) ({w} 0 0) ({w} {L} 0) (0 {L} 0)\n \
             (0 0 {w}) ({w} 0 {w}) ({w} {L} {w}) (0 {L} {w})\n);\n\
             blocks ( hex (0 1 2 3 4 5 6 7) (1 {cells} 1) simpleGrading (1 1 1) );\n\
             boundary\n(\n wall {{ type wall; faces ((0 1 5 4)); }}\n \
             hot {{ type patch; faces ((3 7 6 2)); }}\n \
             left {{ type cyclic; neighbourPatch right; faces ((0 4 7 3)); }}\n \
             right {{ type cyclic; neighbourPatch left; faces ((1 2 6 5)); }}\n \
             sides {{ type empty; faces ((0 3 2 1) (4 5 6 7)); }}\n);\n"
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("system/controlDict"),
        "FoamFile { version 2.0; format ascii; class dictionary; object controlDict; }\nstartFrom latestTime;\nstopAt endTime;\nendTime 4000;\n",
    )
    .unwrap();

    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyCompressibleRans),
        inlet_velocity_text: "0.001".into(),
        turbulence_intensity_text: "0.001".into(),
        turbulence_length_scale_text: "1e-4".into(),
        kinematic_viscosity_text: NU.to_string(),
        freestream_temperature_text: TH.to_string(),
        freestream_pressure_text: P.to_string(),
        wall_thermal: WallThermalKind::RadiativeEquilibrium,
        wall_emissivity_text: EMISSIVITY.to_string(),
        surroundings_temperature_text: TS.to_string(),
        force_monitoring: false,
        ..WizardState::default()
    };
    state.controls.iterations_text = "4000".into();
    state.controls.residual_p_text = "1e-9".into();
    state.controls.residual_u_text = "1e-9".into();
    state.controls.residual_turbulence_text = "1e-9".into();
    let patches: Vec<MeshPatch> = [
        ("wall", "wall"),
        ("hot", "patch"),
        ("left", "cyclic"),
        ("right", "cyclic"),
        ("sides", "empty"),
    ]
    .into_iter()
    .map(|(name, kind)| MeshPatch {
        name: name.into(),
        patch_type: Some(kind.into()),
    })
    .collect();
    state.seed_patch_roles(&patches);
    state.patch_roles[0].role = Some(PatchRole::Wall);
    state.patch_roles[1].role = Some(PatchRole::Inlet);
    // Pressure is held at the hot plate, so the closed slab has a pressure level.
    state.patch_roles[1].pressure_condition = Some(FieldCondition::FixedValue);
    write_case(&dir, &state, Some(LengthUnit::Metre)).expect("case");
    let t0 = std::fs::read_to_string(dir.join("0/T")).unwrap();
    assert!(t0.contains("externalWallHeatFluxTemperature"), "{t0}");

    run(&dir, "blockMesh");
    run(&dir, "rhoSimpleFoam");
    let latest = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_string_lossy().parse::<f64>().ok())
        .fold(0.0_f64, f64::max);
    let t = std::fs::read_to_string(dir.join(format!("{latest}/T"))).unwrap();
    // The wall patch's value: `uniform x` or a list with one face.
    let entry = &t[t.find("boundaryField").unwrap()..];
    let entry = &entry[entry.find("    wall\n").expect("wall entry")..];
    let entry = &entry[..entry.find('}').unwrap()];
    let value = entry
        .lines()
        .find(|l| l.trim_start().starts_with("value "))
        .expect("wall value");
    let tw: f64 = value
        .trim()
        .trim_end_matches(';')
        .rsplit([' ', '('])
        .map(|s| s.trim_end_matches(')'))
        .find_map(|s| s.parse().ok())
        .expect("a number");

    // The hand calculation, solved by bisection.
    let rho = P / (8314.47 / 28.965_86 * TH);
    let k = NU * rho * 1005.0 / 0.71;
    let balance = |t: f64| k * (TH - t) / L - EMISSIVITY * 5.670_374e-8 * (t.powi(4) - TS.powi(4));
    let (mut lo, mut hi) = (TS, TH);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if balance(mid) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let error = (tw - lo) / lo * 100.0;
    println!(
        "ADV-05 radiative wall {tw:.3} K at iteration {latest}; hand calculation {lo:.3} K \
         (k = {k:.5} W/m/K); error {error:+.3} percent"
    );
    assert!(error.abs() < 2.0, "ADV-05.2");
    if std::env::var("ORION_KEEP").is_err() {
        std::fs::remove_dir_all(&dir).ok();
    }
}
