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
        blunt_trailing_edge: false,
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

/// Example 2: a finite NACA 0012 half wing (span 2 m, chord 1 m, Re 1e6) at two angles of
/// attack, with the sectional loads exported for a structural tool. The mesh is a Gmsh mesh
/// (`ORION_WING_MSH`, made by docs/examples/finite-wing/make-mesh.py) imported the way the GUI's
/// Import mesh does it. Needs `gmshToFoam` and the other OpenFOAM programs on PATH.
#[test]
#[ignore = "needs OpenFOAM v2406 and ORION_WING_MSH (see the module comment)"]
fn example_finite_wing() {
    let msh = std::env::var("ORION_WING_MSH").expect("set ORION_WING_MSH to the Gmsh wing.msh");
    let dir = out_dir("finite-wing");
    app::project::create(&dir, "Finite wing loads", app::project::Units::Meters)
        .expect("the project file is written");
    let case = dir.join("wing-base");
    std::fs::create_dir_all(case.join("constant")).unwrap();
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::copy(&msh, dir.join("wing.msh")).unwrap();
    std::fs::copy(&msh, case.join("constant/imported.msh")).unwrap();
    meshing::case_writer::write_mesh_system_files_if_missing(&case).unwrap();
    let out = Command::new("gmshToFoam")
        .arg(case.join("constant/imported.msh"))
        .arg("-case")
        .arg(&case)
        .current_dir(&case)
        .env("PWD", &case)
        .output()
        .unwrap();
    std::fs::write(case.join("log.gmshToFoam"), &out.stdout).unwrap();
    assert!(out.status.success(), "gmshToFoam failed");
    let changed = meshing::runner::apply_constraint_patch_names(&case).unwrap();
    eprintln!("patch types set from names: {changed:?}");
    std::fs::remove_file(case.join("constant/imported.msh")).unwrap();
    foam("checkMesh", &case);

    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: "10".to_string(),
        turbulence_intensity_text: "1".to_string(),
        turbulence_length_scale_text: "0.05".to_string(),
        kinematic_viscosity_text: "1e-5".to_string(),
        reference_length_text: "1".to_string(),
        reference_area_text: "2".to_string(),
        force_monitoring: true,
        moment_centre_text: ["0.25".into(), "0".into(), "0".into()],
        freestream_density_text: "1.2".to_string(),
        drag_direction_text: "(1, 0, 0)".to_string(),
        lift_direction_text: "(0, 0, 1)".to_string(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    state.schemes.turbulence_model = TurbulenceModel::KEpsilon;
    state
        .schemes
        .apply_preset(SchemePreset::Robust, SolverFamily::SteadyIncompressibleRans);
    state.controls.iterations_text = "400".to_string();
    state.controls.relaxation_p_text = "0.2".to_string();
    state.controls.relaxation_u_text = "0.5".to_string();
    state.controls.relaxation_turbulence_text = "0.5".to_string();
    let mesh_patches =
        app::screens::case_setup_wizard::mesh_patches(&case, &geometry::patch::PatchSet::default())
            .unwrap();
    state.seed_patch_roles(&mesh_patches);
    for a in state.patch_roles.iter_mut() {
        a.role = match a.patch_name.as_str() {
            "wing_wall" => Some(PatchRole::Wall),
            "inlet" | "outlet" | "farfield" => Some(PatchRole::Freestream),
            _ => None,
        };
    }
    write_case(&case, &state, Some(LengthUnit::Metre)).expect("the base case writes");
    foam("checkMesh", &case);
    std::fs::write(
        dir.join("wing-setup.toml"),
        app::setup_file::to_text(&state).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.join("sweep.toml"),
        "project = \"Finite wing loads.orion.json\"\nbase_case = \"wing-base\"\nconcurrency = 3\n\n\
         [[combinations]]\nalpha_deg = 0.0\n\n[[combinations]]\nalpha_deg = 4.0\n\n\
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
    let pol = orion(
        &[
            "export-polar",
            "--out",
            dir.join("polar").to_str().unwrap(),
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
    std::fs::create_dir_all(dir.join("loads")).unwrap();
    for (n, alpha) in [(1, 0), (2, 4), (3, 8)] {
        let case_dir = format!("sweep-variants/case-{n:04}");
        let out = dir.join(format!("loads/wing-alpha{alpha}-loads.csv"));
        let label = format!("alpha {alpha} deg");
        let exp = orion(
            &[
                "export-loads",
                &case_dir,
                "--out",
                out.to_str().unwrap(),
                "--patches",
                "wing_wall",
                "--axis",
                "y",
                "--sections",
                "20",
                "--label",
                &label,
            ],
            &dir,
        );
        eprintln!(
            "{}\n{}",
            String::from_utf8_lossy(&exp.stdout),
            String::from_utf8_lossy(&exp.stderr)
        );
        assert!(exp.status.success(), "loads exported for case {n}");
        let sections = std::fs::read_to_string(
            dir.join(format!("loads/wing-alpha{alpha}-loads-sections.csv")),
        )
        .unwrap();
        let rows = sections.lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(rows, 21, "a header and 20 strips for case {n}");
    }
    // The numbers the walkthrough quotes: no lift at zero angle, a lift slope near 0.06 per
    // degree (lifting-line theory for aspect ratio 4 gives 0.068; this coarse tetrahedral mesh
    // is a little low).
    let csv = std::fs::read_to_string(dir.join("polar/polar.csv")).unwrap();
    let cl: Vec<(f64, f64)> = csv
        .lines()
        .filter(|l| l.starts_with("case-"))
        .map(|l| {
            let v: Vec<f64> = l
                .split(',')
                .skip(1)
                .take(5)
                .map(|x| x.parse().unwrap())
                .collect();
            (v[0], v[3])
        })
        .collect();
    assert_eq!(cl.len(), 3, "three angles of attack");
    assert!(cl[0].1.abs() < 0.005, "CL at alpha 0 is {}", cl[0].1);
    let slope = (cl[2].1 - cl[0].1) / (cl[2].0 - cl[0].0);
    assert!(
        (0.05..0.075).contains(&slope),
        "lift slope {slope} per degree"
    );
}
