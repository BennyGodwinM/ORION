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
    state
}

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

#[test]
#[ignore = "needs ORION_PHY10_BASE, ORION_PHY10_OUT and ORION_OPENFOAM_BASHRC"]
fn real_phy_10_every_family_runs_unedited() {
    let base = PathBuf::from(std::env::var("ORION_PHY10_BASE").expect("ORION_PHY10_BASE"));
    let out = PathBuf::from(std::env::var("ORION_PHY10_OUT").expect("ORION_PHY10_OUT"));
    let bashrc = std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC");
    let mut drops = Vec::new();
    for family in SolverFamily::ALL {
        let case = out.join(family.v2406_application());
        let _ = std::fs::remove_dir_all(&case);
        copy_dir(&base, &case);
        // The tutorial's `streamlines` function object samples `k`, which a laminar case has
        // not; ORION's own controlDict (from the meshing step) carries no such object.
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let control: String = control
            .lines()
            .filter(|l| !l.contains("#includeFunc streamlines"))
            .map(|l| format!("{l}\n"))
            .collect();
        std::fs::write(case.join("system/controlDict"), control).unwrap();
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
            assert!((t - 0.01).abs() < 1e-9, "{t}");
            let max_co = log
                .lines()
                .filter_map(|l| l.split("max:").nth(1))
                .filter_map(|v| v.trim().parse::<f64>().ok())
                .fold(0.0_f64, f64::max);
            println!("  largest Courant number {max_co}");
            // PHY-06.1: no step above the user's limit (the wizard default of 1).
            assert!(
                max_co > 0.0 && max_co < 1.0,
                "Courant number {max_co} over the limit 1"
            );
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
    for family in SolverFamily::ALL.into_iter().filter(|f| f.is_transient()) {
        let case = out.join(format!("{}-co05", family.v2406_application()));
        let _ = std::fs::remove_dir_all(&case);
        copy_dir(&base, &case);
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
    for family in SolverFamily::ALL.into_iter().filter(|f| f.is_transient()) {
        for scheme in [TimeScheme::Backward, TimeScheme::CrankNicolson] {
            let case = out.join(format!("{}-{:?}", family.v2406_application(), scheme));
            let _ = std::fs::remove_dir_all(&case);
            copy_dir(&base, &case);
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
    let (incompressible, compressible) = (drops[0], drops[1]);
    let diff = (compressible / incompressible - 1.0).abs();
    println!(
        "steady compressible vs incompressible pressure drop differ by {:.2} %",
        diff * 100.0
    );
    assert!(diff < 0.05, "{incompressible} vs {compressible}");
}
