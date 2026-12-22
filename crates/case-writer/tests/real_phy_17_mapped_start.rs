//! PHY-17 on the real solver: mapping the fields of a coarse solution onto a finer mesh starts
//! the solver with lower initial residuals than the uniform start.
//!
//! Reference case: pitzDaily (12,225 cells) solved by simpleFoam from ORION's own case; the fine
//! mesh is the same domain refined once in x and y (`refineMesh`, 48,900 cells). The fine case is
//! written twice by Case Setup's writer, once uniform and once with `InitialCondition::
//! MapFromPrevious`, whose pre-solve command (`InitialCondition::pre_solve_command`, the one the
//! run uses) is run before simpleFoam; the first iterations' initial residuals of Ux and p are
//! compared.
//!
//! Opt-in, same variables and base case as `real_phy_10_families` (`ORION_PHY10_BASE`,
//! `ORION_PHY10_OUT`, `ORION_OPENFOAM_BASHRC`): `cargo test -p case-writer --test
//! real_phy_17_mapped_start -- --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::initial_conditions::InitialCondition;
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

/// Runs `cmd` (a shell command line made only of this test's own fixed text and paths) with the
/// installation's environment.
fn shell(bashrc: &str, dir: &Path, cmd: &str) -> String {
    let out = std::process::Command::new("bash")
        .arg("-c")
        .arg("source \"$0\" >/dev/null 2>&1; cd \"$1\" && eval \"$2\" 2>&1")
        .arg(bashrc)
        .arg(dir)
        .arg(cmd)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{cmd} failed:\n{}", tail(&text));
    text
}

/// The initial residual of the first `Solving for <field>` line of each of the first `n`
/// iterations, summed over the fields in `fields`, per iteration.
fn first_residuals(log: &str, fields: &[&str], n: usize) -> Vec<f64> {
    let mut per_iteration: Vec<f64> = Vec::new();
    for line in log.lines() {
        if line.starts_with("Time = ") {
            per_iteration.push(0.0);
        }
        if let Some(rest) = line.split("Solving for ").nth(1) {
            let field = rest.split(',').next().unwrap_or("");
            if fields.contains(&field) {
                let value: f64 = rest
                    .split("Initial residual = ")
                    .nth(1)
                    .and_then(|v| v.split(',').next())
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0.0);
                if let Some(last) = per_iteration.last_mut() {
                    *last += value;
                }
            }
        }
    }
    per_iteration.truncate(n);
    per_iteration
}

#[test]
#[ignore = "needs ORION_PHY10_BASE, ORION_PHY10_OUT and ORION_OPENFOAM_BASHRC"]
fn real_phy_17_mapped_start_has_lower_initial_residuals_than_uniform() {
    let base = PathBuf::from(std::env::var("ORION_PHY10_BASE").expect("ORION_PHY10_BASE"));
    let out = PathBuf::from(std::env::var("ORION_PHY10_OUT").expect("ORION_PHY10_OUT"));
    let bashrc = std::env::var("ORION_OPENFOAM_BASHRC").expect("ORION_OPENFOAM_BASHRC");
    let family = SolverFamily::SteadyIncompressibleRans;

    // The coarse reference solution.
    let coarse = out.join("coarse");
    let _ = std::fs::remove_dir_all(&coarse);
    copy_dir(&base, &coarse);
    let state = state_for(&base, family);
    write_case(&coarse, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
    run(&bashrc, &coarse, family.v2406_application());

    // The fine mesh: the same domain, every cell split in x and y.
    let fine_mesh = out.join("fine-mesh");
    let _ = std::fs::remove_dir_all(&fine_mesh);
    copy_dir(&base, &fine_mesh);
    std::fs::write(
        fine_mesh.join("system/topoSetDict"),
        "FoamFile { version 2.0; format ascii; class dictionary; object topoSetDict; }\n\
         actions ( { name c0; type cellSet; action new; source boxToCell; box (-1 -1 -1) (1 1 1); } );\n",
    )
    .unwrap();
    std::fs::write(
        fine_mesh.join("system/refineMeshDict"),
        "FoamFile { version 2.0; format ascii; class dictionary; object refineMeshDict; }\n\
         set c0;\ncoordinateSystem global;\nglobalCoeffs { tan1 (1 0 0); tan2 (0 1 0); }\n\
         directions (tan1 tan2);\nuseHexTopology yes;\ngeometricCut no;\nwriteMesh no;\n",
    )
    .unwrap();
    shell(&bashrc, &fine_mesh, "topoSet && refineMesh -overwrite");

    let mut firsts = Vec::new();
    for initial in [InitialCondition::Uniform, InitialCondition::MapFromPrevious] {
        let case = out.join(format!(
            "fine-{}",
            initial.history_value().replace(' ', "_")
        ));
        let _ = std::fs::remove_dir_all(&case);
        copy_dir(&fine_mesh, &case);
        let mut state = state_for(&base, family);
        state.controls.iterations_text = "20".into();
        state.initial_condition = initial;
        if initial == InitialCondition::MapFromPrevious {
            state.map_source = Some(coarse.clone());
        }
        write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
        if let Some((program, args)) =
            initial.pre_solve_command(case.to_str().unwrap(), coarse.to_str())
        {
            let line = std::iter::once(program.to_string())
                .chain(args.iter().map(|a| format!("'{a}'")))
                .collect::<Vec<_>>()
                .join(" ");
            let log = shell(&bashrc, &case, &line);
            assert!(!log.contains("FOAM FATAL"), "{}", tail(&log));
        }
        let log = run(&bashrc, &case, family.v2406_application());
        let r = first_residuals(&log, &["Ux", "Uy", "p"], 5);
        println!(
            "{}: summed Ux+Uy+p initial residuals, iterations 1-5: {r:?}",
            initial.history_value()
        );
        firsts.push(r);
    }
    let (uniform, mapped) = (&firsts[0], &firsts[1]);
    assert!(
        mapped[0] < uniform[0],
        "mapped {} vs uniform {} at iteration 1",
        mapped[0],
        uniform[0]
    );
    assert!(
        mapped.iter().sum::<f64>() < uniform.iter().sum::<f64>(),
        "{mapped:?} vs {uniform:?}"
    );
}
