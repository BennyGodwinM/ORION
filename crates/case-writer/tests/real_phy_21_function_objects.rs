//! PHY-21 on the real solver: Case Setup writes every function object its list offers (forces,
//! force coefficients, probes, residuals, field averaging, surface sampling, and the field
//! minimum/maximum and surface averages) into `controlDict` for the steady and the transient
//! incompressible family, OpenFOAM v2406 runs the case unedited, and each object leaves output
//! in the case (a non-empty file under `postProcessing` or, for field averaging, a `U_mean`
//! field in a time folder).
//!
//! Opt-in, same variables and base case as `real_phy_10_families` (`ORION_PHY10_BASE`,
//! `ORION_PHY10_OUT`, `ORION_OPENFOAM_BASHRC`): `cargo test -p case-writer --test
//! real_phy_21_function_objects -- --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::preflight::mesh_patches;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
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

/// Every non-empty regular file under `dir`, as a path relative to it.
fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if std::fs::metadata(&path)
                .map(|m| m.len() > 0)
                .unwrap_or(false)
            {
                out.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .to_string(),
                );
            }
        }
    }
    walk(dir, dir, &mut out);
    out
}

#[test]
#[ignore = "needs ORION_PHY10_BASE, ORION_PHY10_OUT and ORION_OPENFOAM_BASHRC"]
fn real_phy_21_every_function_object_gives_output() {
    let base = PathBuf::from(std::env::var("ORION_PHY10_BASE").expect("ORION_PHY10_BASE"));
    let out = PathBuf::from(std::env::var("ORION_PHY10_OUT").expect("ORION_PHY10_OUT"));
    let bashrc = std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC");
    for family in [
        SolverFamily::SteadyIncompressibleRans,
        SolverFamily::TransientIncompressibleRans,
    ] {
        let case = out.join(format!("{}-fo", family.v2406_application()));
        let _ = std::fs::remove_dir_all(&case);
        copy_dir(&base, &case);
        let mut state = state_for(&base, family);
        state.force_monitoring = true;
        state.reference_length_text = "0.05".into();
        state.reference_area_text = "0.0005".into();
        state.moment_centre_text = ["0".into(), "0".into(), "0".into()];
        state.freestream_density_text = "1.2".into();
        state.function_objects.probes = true;
        state.function_objects.probe_locations_text = "(0.1, 0, 0)".into();
        state.function_objects.residuals = true;
        state.function_objects.field_average = true;
        state.function_objects.surface_sampling = true;
        state.function_objects.field_min_max = true;
        state.function_objects.surface_averages = true;
        write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
        let log = run(&bashrc, &case, family.v2406_application());
        assert!(!log.contains("FOAM FATAL"), "{}", tail(&log));
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let post = files_under(&case.join("postProcessing"));
        println!("{}: postProcessing files:", family.label());
        for f in &post {
            println!("  {f}");
        }
        for (what, entry_ok, output_prefix) in [
            (
                "forces",
                control.contains("type            forces;"),
                "_forces/",
            ),
            (
                "force coefficients",
                control.contains("forceCoeffs;"),
                "forceCoeffs1/",
            ),
            ("probes", control.contains("probes;"), "probes/"),
            ("residuals", control.contains("solverInfo;"), "residuals/"),
            (
                "surface sampling",
                control.contains("surfaces;"),
                "surfaces/",
            ),
            (
                "field min/max",
                control.contains("fieldMinMax;"),
                "fieldMinMax1/",
            ),
            (
                "surface averages",
                control.contains("surfaceFieldValue;"),
                "surfaceAverage_",
            ),
        ] {
            assert!(entry_ok, "{what}: not in controlDict:\n{control}");
            assert!(
                post.iter().any(|f| f.contains(output_prefix)),
                "{what}: no output under postProcessing/ ({output_prefix}); files: {post:?}"
            );
        }
        assert!(
            control.contains("fieldAverage;"),
            "field averaging not in controlDict"
        );
        let last_time = std::fs::read_dir(&case)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.parse::<f64>().ok().map(|t| (t, n))
            })
            .fold(None, |a: Option<(f64, String)>, b| match a {
                Some(a) if a.0 >= b.0 => Some(a),
                _ => Some(b),
            })
            .expect("a time folder")
            .1;
        assert!(
            case.join(&last_time).join("UMean").is_file()
                || case.join(&last_time).join("U_mean").is_file(),
            "field averaging: no UMean in time {last_time}"
        );
    }
}
