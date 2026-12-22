//! PHY-18 / PHY-19 on the real solver: every scheme preset (Robust, Balanced, Accurate) and every
//! linear-solver preset (Standard, Krylov, Tight) of Case Setup is written for each of the four
//! solver families and OpenFOAM runs the case unedited to its end (no fatal error, no non-finite
//! value in the log). The presets' dictionaries are what the wizard writes, so a preset the
//! solver rejects fails here.
//!
//! Opt-in, same variables and base case as `real_phy_10_families` (`ORION_PHY10_BASE`,
//! `ORION_PHY10_OUT`, `ORION_OPENFOAM_BASHRC`): `cargo test -p case-writer --test real_phy_18_19_presets --
//! --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::linear_solvers::LinearSolverPreset;
use case_writer::preflight::mesh_patches;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SchemePreset, SolverFamily, WizardState};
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

#[test]
#[ignore = "needs ORION_PHY10_BASE, ORION_PHY10_OUT and ORION_OPENFOAM_BASHRC"]
fn real_phy_18_19_every_preset_runs_on_every_family() {
    let base = PathBuf::from(std::env::var("ORION_PHY10_BASE").expect("ORION_PHY10_BASE"));
    let out = PathBuf::from(std::env::var("ORION_PHY10_OUT").expect("ORION_PHY10_OUT"));
    let bashrc = std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC");
    let mut combos: Vec<(SchemePreset, LinearSolverPreset)> = SchemePreset::ALL
        .into_iter()
        .map(|s| (s, LinearSolverPreset::Standard))
        .collect();
    combos.extend(
        [LinearSolverPreset::Krylov, LinearSolverPreset::Tight]
            .into_iter()
            .map(|l| (SchemePreset::Robust, l)),
    );
    for family in SolverFamily::ALL {
        for &(scheme, linear) in &combos {
            let case = out.join(format!(
                "{}-{}-{}",
                family.v2406_application(),
                scheme.label(),
                linear.history_value().replace(' ', "_")
            ));
            let _ = std::fs::remove_dir_all(&case);
            copy_dir(&base, &case);
            let mut state = state_for(&base, family);
            state.schemes.apply_preset(scheme, family);
            state.linear_solvers = linear;
            write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
            let log = run(&bashrc, &case, family.v2406_application());
            assert!(!log.contains("FOAM FATAL"), "{}", tail(&log));
            assert!(log.trim_end().ends_with("End"), "{}", tail(&log));
            assert!(
                !log.to_lowercase().contains("nan"),
                "non-finite value in the {} {} {} log:\n{}",
                family.label(),
                scheme.label(),
                linear.label(),
                tail(&log)
            );
            println!(
                "{} / {} schemes / {} solvers: ran to the end",
                family.label(),
                scheme.label(),
                linear.label()
            );
        }
    }
}
