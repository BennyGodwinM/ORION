//! The downloadable examples (docs/examples/), built and run for real: OpenFOAM v2406, the
//! `orion` binary, no stub. Each test writes the example's files into `ORION_EXAMPLES_OUT`
//! (default: a temp folder), runs it, and checks the results against the numbers the
//! walkthrough quotes. Run with
//! `ORION_EXAMPLES_OUT=/tmp/examples cargo test --release -p app --test real_examples -- --ignored --nocapture`
//! (OpenFOAM v2406 sourced; on Linux a `wsl.exe` shim on PATH that execs its arguments).

use case_writer::dict_writer::write_case;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{
    MeshPatch, PatchRole, SchemePreset, SolverFamily, TurbulenceModel, WizardState,
};
use meshing::block_mesh::{o_grid_airfoil, AirfoilOGrid};
use std::path::{Path, PathBuf};
use std::process::Command;

fn out_dir(example: &str) -> PathBuf {
    let root = std::env::var_os("ORION_EXAMPLES_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("orion-examples"));
    let dir = root.join(example);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn foam(app: &str, case: &Path) {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    std::fs::write(case.join(format!("log.{app}")), &out.stdout).unwrap();
    assert!(
        out.status.success(),
        "{app} failed:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

fn orion(args: &[&str], cwd: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_orion"))
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("orion runs")
}

/// Example 1: a 2D NACA 0012, Re 2e6, alpha 0 to 10 degrees, polar exported for AVIDES.
#[test]
#[ignore = "needs OpenFOAM v2406 (see the module comment)"]
fn example_airfoil_polar() {
    let dir = out_dir("airfoil-polar");
    let project = app::project::create(&dir, "NACA 0012 polar", app::project::Units::Meters)
        .expect("the project file is written");
    assert!(project.is_file());
    let case = dir.join("naca0012-base");
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    \
         object controlDict;\n}\napplication     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\n\
         stopAt          endTime;\nendTime         1500;\ndeltaT          1;\n\
         writeControl    timeStep;\nwriteInterval   1500;\n",
    )
    .unwrap();
    let mesh = o_grid_airfoil(&AirfoilOGrid {
        chord: 1.0,
        thickness: 0.12,
        outer_radius: 20.0,
        span: 0.1,
        radial_cells: 70,
        cells_per_sector: 50,
        radial_grading: 3400.0,
    })
    .unwrap();
    // In the x-z plane (empty direction y): ORION turns the inflow by alpha in that plane.
    std::fs::write(
        case.join("system/blockMeshDict"),
        mesh.turned_into_xz_plane().dict_text(),
    )
    .unwrap();
    foam("blockMesh", &case);

    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: "30".to_string(),
        turbulence_intensity_text: "0.5".to_string(),
        turbulence_length_scale_text: "0.01".to_string(),
        kinematic_viscosity_text: "1.5e-5".to_string(),
        reference_length_text: "1".to_string(),
        reference_area_text: "0.1".to_string(),
        force_monitoring: true,
        moment_centre_text: ["0.25".into(), "0".into(), "0".into()],
        freestream_density_text: "1.225".to_string(),
        drag_direction_text: "(1, 0, 0)".to_string(),
        lift_direction_text: "(0, 0, 1)".to_string(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    state.schemes.turbulence_model = TurbulenceModel::KOmegaSst;
    state.schemes.apply_preset(
        SchemePreset::Balanced,
        SolverFamily::SteadyIncompressibleRans,
    );
    let patches = [
        ("airfoil", "wall", Some(PatchRole::Wall)),
        ("farfield", "patch", Some(PatchRole::Freestream)),
        ("front", "empty", None),
        ("back", "empty", None),
    ];
    let mesh_patches: Vec<MeshPatch> = patches
        .iter()
        .map(|(n, t, _)| MeshPatch {
            name: n.to_string(),
            patch_type: Some(t.to_string()),
        })
        .collect();
    state.seed_patch_roles(&mesh_patches);
    for (a, (_, _, role)) in state.patch_roles.iter_mut().zip(patches) {
        a.role = role;
    }
    write_case(&case, &state, Some(LengthUnit::Metre)).expect("the base case writes");
    foam("checkMesh", &case);
    std::fs::write(
        dir.join("naca0012-setup.toml"),
        app::setup_file::to_text(&state).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.join("sweep.toml"),
        "project = \"NACA 0012 polar.orion.json\"\nbase_case = \"naca0012-base\"\nconcurrency = 2\n\n\
         [[combinations]]\nalpha_deg = 0.0\n\n[[combinations]]\nalpha_deg = 2.0\n\n\
         [[combinations]]\nalpha_deg = 4.0\n\n[[combinations]]\nalpha_deg = 6.0\n\n\
         [[combinations]]\nalpha_deg = 8.0\n",
    )
    .unwrap();

    let run = orion(
        &["--headless", "sweep.toml", "--openfoam", "Ubuntu:v2406"],
        &dir,
    );
    eprintln!(
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(run.status.success(), "the sweep ran");
    let polar_dir = dir.join("polar");
    let pol = orion(
        &[
            "export-polar",
            "--out",
            polar_dir.to_str().unwrap(),
            "sweep-variants",
        ],
        &dir,
    );
    eprintln!(
        "{}\n{}",
        String::from_utf8_lossy(&pol.stdout),
        String::from_utf8_lossy(&pol.stderr)
    );
    assert!(pol.status.success(), "the polar is exported");
    // The numbers the walkthrough quotes: lift slope near the thin-airfoil 0.11 per degree
    // (this mesh gives about 0.1), zero lift at zero angle, and a fitted drag polar.
    let csv = std::fs::read_to_string(polar_dir.join("polar.csv")).unwrap();
    let rows: Vec<Vec<f64>> = csv
        .lines()
        .filter(|l| l.starts_with("case-"))
        .map(|l| {
            l.split(',')
                .skip(1)
                .take(5)
                .map(|v| v.parse::<f64>().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(rows.len(), 5, "five angles of attack");
    assert!(rows[0][3].abs() < 0.005, "CL at alpha 0 is {}", rows[0][3]);
    let slope = (rows[4][3] - rows[0][3]) / (rows[4][0] - rows[0][0]);
    assert!(
        (0.09..0.115).contains(&slope),
        "lift slope {slope} per degree"
    );
    assert!(
        polar_dir.join("aero_cfd.toml").is_file(),
        "AVIDES table written"
    );
}
