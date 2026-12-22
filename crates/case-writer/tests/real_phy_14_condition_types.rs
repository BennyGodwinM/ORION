//! PHY-14 on the real solver: every boundary-condition type Case Setup offers for a field, in
//! every solver family, is accepted by OpenFOAM v2406. For each family, field (velocity,
//! pressure) and offered type, the type is chosen for the outlet patch, the case is written by
//! Case Setup's writer, and the solver runs a few iterations (or time steps) unedited: it must
//! start, read every dictionary and finish without a fatal error. (A condition that is not
//! physically sensible on an outlet may still give a poor solution; the requirement is that the
//! solver accepts the type, which the output shows.)
//!
//! Opt-in, same variables and base case as `real_phy_10_families` (`ORION_PHY10_BASE`,
//! `ORION_PHY10_OUT`, `ORION_OPENFOAM_BASHRC`): `cargo test -p case-writer --test
//! real_phy_14_condition_types -- --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::preflight::mesh_patches;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{BoundaryField, MeshPatch, PatchRole, SolverFamily, WizardState};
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
fn real_phy_14_the_solver_accepts_every_offered_condition_type() {
    let base = PathBuf::from(std::env::var("ORION_PHY10_BASE").expect("ORION_PHY10_BASE"));
    let out = PathBuf::from(std::env::var("ORION_PHY10_OUT").expect("ORION_PHY10_OUT"));
    let bashrc = std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC");
    let mut accepted = 0;
    // The density-based family's own state (hypersonic freestream, Mach-number controls) is not
    // this test's pitzDaily-at-10-m/s setup: its solution blows up for every type, its defaults
    // included, so it is checked by its own forward-step run (PHY-08), not here.
    for family in SolverFamily::ALL
        .into_iter()
        .filter(|f| !f.is_density_based())
    {
        for field in BoundaryField::ALL {
            for &condition in field.valid_conditions(family) {
                let case = out.join(format!(
                    "{}-{}-{condition:?}",
                    family.v2406_application(),
                    field.file()
                ));
                let _ = std::fs::remove_dir_all(&case);
                copy_dir(&base, &case);
                let mut state = state_for(&base, family);
                state.controls.iterations_text = "5".into();
                state.controls.end_time_text = "5e-5".into();
                state.controls.write_interval_text = "5e-5".into();
                let outlet = state
                    .patch_roles
                    .iter_mut()
                    .find(|p| p.patch_name == "outlet")
                    .expect("an outlet patch");
                *outlet.chosen_condition_mut(field) = Some(condition);
                write_case(&case, &state, Some(LengthUnit::Metre))
                    .unwrap_or_else(|e| panic!("{family:?} {field:?} {condition:?}: {e:?}"));
                let log = run(&bashrc, &case, family.v2406_application());
                assert!(
                    !log.contains("FOAM FATAL") && log.trim_end().ends_with("End"),
                    "{family:?} {field:?} {condition:?}:\n{}",
                    tail(&log)
                );
                accepted += 1;
                println!(
                    "{}: {} {condition:?}: accepted",
                    family.label(),
                    field.file()
                );
            }
        }
    }
    println!("{accepted} (family, field, type) combinations accepted by the solver");
}
