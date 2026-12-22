//! PHY-10 on the real solver: ORION writes the blockMesh'd pitzDaily tutorial once per solver
//! family (steady and transient, incompressible and compressible RANS) and OpenFOAM runs each
//! case unedited to its end. The steady families' pressure drop from inlet to outlet then
//! agrees: at Mach 0.03 the compressible gauge pressure divided by the freestream density is
//! the incompressible kinematic pressure.
//!
//! Opt-in: `ORION_PHY10_BASE` = a meshed pitzDaily copy (the tutorial after `blockMesh`, no `0/`, and without the `#includeFunc streamlines` line of its `controlDict`, which names a field the laminar family does not solve),
//! `ORION_PHY10_OUT` = an empty folder, `ORION_OPENFOAM_BASHRC` = the installation's
//! `etc/bashrc` (e.g. /usr/lib/openfoam/openfoam2406/etc/bashrc), then
//! `cargo test -p case-writer --test real_phy_10_families -- --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::preflight::mesh_patches;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, TimeScheme, WizardState};
use std::path::{Path, PathBuf};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// The tutorial's `streamlines` function object samples `k`, which a laminar case has not;
/// ORION's own controlDict (from the meshing step) carries no such object.
fn strip_streamlines(case: &Path) {
    let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    let control: String = control
        .lines()
        .filter(|l| !l.contains("#includeFunc streamlines"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(case.join("system/controlDict"), control).unwrap();
}

fn state_for(base: &Path, family: SolverFamily) -> WizardState {
    let boundary = std::fs::read_to_string(base.join("constant/polyMesh/boundary")).unwrap();
    let patches: Vec<MeshPatch> = mesh_patches(&boundary)
        .iter()
        .map(|p| MeshPatch {
            name: p.name.clone(),
            patch_type: Some(p.patch_type.clone()),
        })
        .collect();
    let mut state = WizardState {
        solver_family: Some(family),
        inlet_velocity_text: "10".into(),
        turbulence_intensity_text: "5".into(),
        turbulence_length_scale_text: "0.001".into(),
        kinematic_viscosity_text: "1e-5".into(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    state.seed_patch_roles(&patches);
    for a in state.patch_roles.iter_mut() {
        a.role = match a.patch_name.as_str() {
            "inlet" => Some(PatchRole::Inlet),
            "outlet" => Some(PatchRole::Outlet),
            "upperWall" | "lowerWall" => Some(PatchRole::Wall),
            _ => None,
        };
    }
    state.prefill_declared_defaults(None);
    state.turbulence_length_scale_text = "0.001".into();
    state.kinematic_viscosity_text = "1e-5".into();
    state.controls.iterations_text = "400".into();
    // About a third of a flow-through of the 0.3 m channel at 10 m/s.
    state.controls.end_time_text = "0.01".into();
    state.controls.time_step_text = "1e-5".into();
    state.controls.write_interval_text = "0.005".into();
    if family.is_buoyant() {
        // Walls 20 K above the freestream air.
        state.wall_temperature_text = "308.15".into();
    }
    if family.is_reacting() {
        // Lean methane in air at 5 m/s into 1500 K gas; the chemistry is stiff, so a short run
        // (about a sixth of a flow-through of the 0.3 m channel).
        state.inlet_velocity_text = "5".into();
        state.controls.end_time_text = REACTING_END_TIME.into();
        state.controls.time_step_text = "1e-6".into();
        state.controls.write_interval_text = "0.001".into();
    }
    if !family.adjusts_time_step() {
        // icoFoam cannot adapt its step: the user's step is every step, so it is chosen for
        // the mesh (about 0.2 at 10 m/s on the 0.3 mm cells of the channel's step).
        state.controls.time_step_text = "2e-6".into();
    }
    if family.is_density_based() {
        // Supersonic (Mach about 1.8): the density-based solver needs a flow that is not at rest
        // to the sound speed; its steps are set by the acoustic Courant number.
        state.inlet_velocity_text = "600".into();
        state.controls.end_time_text = DENSITY_END_TIME.into();
        state.controls.time_step_text = "1e-8".into();
        state.controls.max_courant_text = "0.2".into();
        state.controls.write_interval_text = "0.0001".into();
    }
    state
}

/// The end time of the reacting family's run, s.
const REACTING_END_TIME: &str = "0.005";

/// The end time of the density-based family's run, s.
const DENSITY_END_TIME: &str = "0.0002";

/// Runs `application` in `case` with the installation's environment; returns its log.
fn run(bashrc: &str, case: &Path, application: &str) -> String {
    let status = std::process::Command::new("bash")
        .arg("-c")
        .arg("source \"$0\" >/dev/null 2>&1; cd \"$1\" && \"$2\" > log.solver 2>&1")
        .arg(bashrc)
        .arg(case)
        .arg(application)
        .status()
        .unwrap();
    let log = std::fs::read_to_string(case.join("log.solver")).unwrap_or_default();
    assert!(status.success(), "{application} failed:\n{}", tail(&log));
    log
}

fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().collect();
    lines[lines.len().saturating_sub(30)..].join("\n")
}

/// The patch-averaged `p` on `patch` at the latest time, from `postProcess`'s
/// `patchAverage` function.
fn patch_average(bashrc: &str, case: &Path, patch: &str) -> f64 {
    let out = std::process::Command::new("bash")
        .arg("-c")
        .arg(
            "source \"$0\" >/dev/null 2>&1; cd \"$1\" && \
             postProcess -latestTime -func \"patchAverage(name=$2,p)\" 2>&1",
        )
        .arg(bashrc)
        .arg(case)
        .arg(patch)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text
        .lines()
        .rev()
        .find(|l| l.contains("areaAverage(") && l.contains(") of p ="))
        .unwrap_or_else(|| panic!("no patch average in:\n{}", tail(&text)));
    line.rsplit('=').next().unwrap().trim().parse().unwrap()
}

/// The largest cell value of the scalar `field` at the latest time of `case` (ascii output).
fn field_max(case: &Path, field: &str) -> Option<f64> {
    let latest = std::fs::read_dir(case)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.parse::<f64>().ok().map(|t| (t, name))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    let text = std::fs::read_to_string(case.join(latest).join(field)).ok()?;
    let body = text.split("internalField").nth(1)?;
    let list = body.split_once("\n(\n")?.1.split_once("\n)\n")?.0;
    list.split_whitespace()
        .filter_map(|v| v.parse::<f64>().ok())
        .reduce(f64::max)
}

#[test]
#[ignore = "needs ORION_PHY10_BASE, ORION_PHY10_OUT and ORION_OPENFOAM_BASHRC"]
fn real_phy_10_every_family_runs_unedited() {
    let base = PathBuf::from(std::env::var("ORION_PHY10_BASE").expect("ORION_PHY10_BASE"));
    let out = PathBuf::from(std::env::var("ORION_PHY10_OUT").expect("ORION_PHY10_OUT"));
    let bashrc = std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC");
    let mut drops = Vec::new();
    // `ORION_PHY10_ONLY` = a v2406 application name runs just that family (the steady
    // pressure-drop comparison needs both steady families, so it is skipped then).
    let only = std::env::var("ORION_PHY10_ONLY").ok();
    for family in SolverFamily::ALL {
        if only
            .as_deref()
            .is_some_and(|o| o != family.v2406_application())
        {
            continue;
        }
        let case = out.join(family.v2406_application());
        let _ = std::fs::remove_dir_all(&case);
        copy_dir(&base, &case);
        strip_streamlines(&case);
        let state = state_for(&base, family);
        write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
        let log = run(&bashrc, &case, family.v2406_application());
        assert!(!log.contains("FOAM FATAL"), "{}", tail(&log));
        assert!(log.trim_end().ends_with("End"), "{}", tail(&log));
        let last_time = log
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("Time = "))
            .unwrap_or("?")
            .to_string();
        println!("{}: ran to Time = {last_time}", family.label());
        if family.is_transient() {
            let t: f64 = last_time.trim_end_matches('s').trim().parse().unwrap();
            let end = if family.is_density_based() {
                DENSITY_END_TIME.parse().unwrap()
            } else if family.is_reacting() {
                REACTING_END_TIME.parse().unwrap()
            } else {
                0.01
            };
            assert!((t - end).abs() < 1e-9, "{t}");
            let max_co = case_writer::compressible::max_courant_in_log(&log).unwrap_or(0.0);
            println!("  largest Courant number {max_co}");
            // PHY-06.1: no step above the user's limit (the wizard default of 1; 0.2 for the
            // density-based run).
            let limit = if family.is_density_based() { 0.2 } else { 1.0 };
            assert!(
                max_co > 0.0 && max_co < limit,
                "Courant number {max_co} over the limit {limit}"
            );
            if family.is_reacting() {
                // The mixture lit: the gas reaches about the adiabatic flame temperature of
                // lean methane in air, and the carbon dioxide made is what the methane fed in
                // gives (one carbon each: 0.05 x 44.01 / 16.0428 = 0.1372).
                let (t_max, co2_max) = (
                    field_max(&case, "T").expect("T"),
                    field_max(&case, "CO2").expect("CO2"),
                );
                println!("  flame: T max {t_max} K, CO2 max {co2_max}");
                assert!(t_max > 2000.0, "no flame: T max {t_max} K");
                assert!(
                    (co2_max / 0.1372 - 1.0).abs() < 0.02,
                    "CO2 max {co2_max} is not the 0.1372 the fuel burns to"
                );
            }
        } else {
            let inlet = patch_average(&bashrc, &case, "inlet");
            let outlet = patch_average(&bashrc, &case, "outlet");
            let drop = if family.is_compressible() {
                let rho =
                    101_325.0 / (8314.47 / case_writer::gas_properties::AIR_MOL_WEIGHT * 288.15);
                (inlet - outlet) / rho
            } else {
                inlet - outlet
            };
            println!("  inlet-to-outlet pressure drop / rho = {drop} m^2/s^2");
            drops.push(drop);
        }
    }
    // PHY-06.1 again at a tighter user limit: the limit is a ceiling for any value the user types.
    // (The density-based run keeps its own 0.2 limit above: it is stable to about 0.5.)
    // `ORION_PHY10_SCHEMES_ONLY=<app name>` runs only the second-order time-scheme loop below,
    // for that one family.
    let schemes_only = std::env::var("ORION_PHY10_SCHEMES_ONLY").ok();
    if only.is_some() && schemes_only.is_none() {
        return;
    }
    for family in SolverFamily::ALL
        .into_iter()
        .filter(|f| f.is_transient() && !f.is_density_based() && schemes_only.is_none())
    {
        let case = out.join(format!("{}-co05", family.v2406_application()));
        let _ = std::fs::remove_dir_all(&case);
        copy_dir(&base, &case);
        strip_streamlines(&case);
        let mut state = state_for(&base, family);
        state.controls.max_courant_text = "0.5".into();
        write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
        let log = run(&bashrc, &case, family.v2406_application());
        let max_co = case_writer::compressible::max_courant_in_log(&log).unwrap_or(f64::NAN);
        println!(
            "{} at limit 0.5: largest Courant number {max_co}",
            family.label()
        );
        assert!(
            max_co > 0.0 && max_co < 0.5,
            "Courant number {max_co} over the limit 0.5"
        );
    }
    // PHY-06: every time scheme the wizard offers runs the transient families to their end time,
    // and the Courant limit still holds.
    for family in SolverFamily::ALL.into_iter().filter(|f| {
        // The density-based and reacting families march with Euler whatever the user picks.
        f.is_transient()
            && !f.is_density_based()
            && !f.is_reacting()
            && schemes_only
                .as_deref()
                .is_none_or(|app| app == f.v2406_application())
    }) {
        for scheme in [TimeScheme::Backward, TimeScheme::CrankNicolson] {
            let case = out.join(format!("{}-{:?}", family.v2406_application(), scheme));
            let _ = std::fs::remove_dir_all(&case);
            copy_dir(&base, &case);
            strip_streamlines(&case);
            let mut state = state_for(&base, family);
            state.controls.time_scheme = scheme;
            write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
            let log = run(&bashrc, &case, family.v2406_application());
            assert!(log.trim_end().ends_with("End"), "{}", tail(&log));
            let max_co = case_writer::compressible::max_courant_in_log(&log).unwrap_or(f64::NAN);
            println!(
                "{} with {scheme:?}: largest Courant number {max_co}",
                family.label()
            );
            assert!(
                max_co > 0.0 && max_co < 1.0,
                "Courant number {max_co} over the limit 1"
            );
        }
    }
    if only.is_some() {
        return;
    }
    let (incompressible, compressible) = (drops[0], drops[1]);
    let diff = (compressible / incompressible - 1.0).abs();
    println!(
        "steady compressible vs incompressible pressure drop differ by {:.2} %",
        diff * 100.0
    );
    assert!(diff < 0.05, "{incompressible} vs {compressible}");
}
