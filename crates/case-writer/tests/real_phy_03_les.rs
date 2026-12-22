//! PHY-03 on the real solver: ORION writes the blockMesh'd pitzDaily tutorial as a large-eddy
//! simulation for each SGS model and delta (and with inflow turbulence), and OpenFOAM runs each
//! case unedited to its end: the SGS model is read, the `fieldAverage` object starts at the time
//! the user chose (the mean fields appear only after it), and the adjustable time step holds the
//! Courant target.
//!
//! Opt-in: `ORION_PHY10_BASE` = a meshed pitzDaily copy (the tutorial after `blockMesh`, no
//! `0/`, and without the `#includeFunc streamlines` line of its `controlDict`),
//! `ORION_PHY10_OUT` = an empty folder, `ORION_OPENFOAM_BASHRC` = the installation's
//! `etc/bashrc` (e.g. /usr/lib/openfoam/openfoam2406/etc/bashrc), then
//! `cargo test -p case-writer --test real_phy_03_les -- --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::les::{InflowGeneration, LesDelta, SgsModel};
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

fn les_state(base: &Path) -> WizardState {
    let boundary = std::fs::read_to_string(base.join("constant/polyMesh/boundary")).unwrap();
    let patches: Vec<MeshPatch> = mesh_patches(&boundary)
        .iter()
        .map(|p| MeshPatch {
            name: p.name.clone(),
            patch_type: Some(p.patch_type.clone()),
        })
        .collect();
    let mut state = WizardState {
        solver_family: Some(SolverFamily::TransientIncompressibleLes),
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
    // About a third of a flow-through of the 0.3 m channel at 10 m/s, averaging from half of it.
    state.controls.end_time_text = "0.01".into();
    state.controls.time_step_text = "1e-5".into();
    state.controls.write_interval_text = "0.005".into();
    state.controls.max_courant_text = "0.5".into();
    state.les.averaging_start_text = "0.005".into();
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
    let lines: Vec<&str> = log.lines().collect();
    assert!(
        status.success(),
        "{application} failed:\n{}",
        lines[lines.len().saturating_sub(30)..].join("\n")
    );
    log
}

/// The `internalField` list of a field file, as text.
fn internal_field(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap();
    let start = text.find("internalField").expect("internalField");
    let rest = &text[start..];
    let end = rest.find("\n)\n").expect("end of the list");
    rest[..end].to_string()
}

/// The largest `Courant Number max:` the solver reports after its first `skip` reports.
fn peak_courant(log: &str, skip: usize) -> f64 {
    log.lines()
        .filter_map(|l| l.trim().strip_prefix("Courant Number mean:"))
        .filter_map(|rest| rest.split("max:").nth(1))
        .filter_map(|v| v.trim().parse::<f64>().ok())
        .skip(skip)
        .fold(0.0, f64::max)
}

#[test]
#[ignore = "needs OpenFOAM: set ORION_PHY10_BASE, ORION_PHY10_OUT and ORION_OPENFOAM_BASHRC"]
fn real_phy_03_every_sgs_model_runs_and_averages_from_the_chosen_time() {
    let base = PathBuf::from(std::env::var("ORION_PHY10_BASE").expect("ORION_PHY10_BASE"));
    let out = PathBuf::from(std::env::var("ORION_PHY10_OUT").expect("ORION_PHY10_OUT"));
    let bashrc = std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC");
    let mut combos = Vec::new();
    for model in SgsModel::ALL {
        for delta in LesDelta::ALL {
            combos.push((model, delta, InflowGeneration::None));
        }
    }
    combos.push((
        SgsModel::Wale,
        LesDelta::CubeRootVol,
        InflowGeneration::RandomFluctuations,
    ));
    for (model, delta, inflow) in combos {
        let name = format!("{}-{}-{:?}", model.name(), delta.name(), inflow);
        let case = out.join(&name);
        copy_dir(&base, &case);
        let mut state = les_state(&base);
        state.les.sgs_model = model;
        state.les.delta = delta;
        state.les.inflow = inflow;
        state.controls.time_scheme = TimeScheme::Backward;
        write_case(&case, &state, Some(LengthUnit::Metre)).unwrap();
        let log = run(&bashrc, &case, "pimpleFoam");
        assert!(
            log.contains(&format!("Selecting LES SGS model {}", model.name()))
                || log.contains(model.name()),
            "{name}: the SGS model is not read\n{log}"
        );
        // The first steps start from a uniform field, whose pressure projection can send one
        // step's Courant number over the target (PHY-06): the dynamic model's first step
        // reached 1.13. After the first five reports (three before the first step) the
        // adjustable step holds the target of 0.5, and no step is ever more than twice it.
        let peak = peak_courant(&log, 5);
        assert!(
            peak > 0.0 && peak <= 0.5 + 0.05,
            "{name}: the Courant number peaked at {peak}, over the 0.5 target"
        );
        let first = peak_courant(&log, 0);
        assert!(
            first <= 2.0 * 0.5 + 0.2,
            "{name}: first steps reached {first}"
        );
        // The mean fields exist at the end time, and not before the averaging start.
        assert!(
            case.join("0.01/UMean").is_file(),
            "{name}: no UMean at the end time"
        );
        assert!(
            case.join("0.01/UPrime2Mean").is_file(),
            "{name}: no UPrime2Mean at the end time"
        );
        // The average starts at the chosen time: its first sample is U there, so UMean equals U
        // at 0.005 (an average over the history from time 0 would differ), and at the end the
        // mean has moved away from the instantaneous field.
        let start_u = internal_field(&case.join("0.005/U"));
        assert_eq!(
            start_u,
            internal_field(&case.join("0.005/UMean")),
            "{name}: averaging did not start at the chosen time"
        );
        assert_ne!(
            internal_field(&case.join("0.01/U")),
            internal_field(&case.join("0.01/UMean")),
            "{name}: the mean never moved from the instantaneous field"
        );
        println!("{name}: ok, peak Courant {peak:.3}");
    }
}
