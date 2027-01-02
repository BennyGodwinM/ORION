//! NUM-08 and NUM-10 against the real solver (OpenFOAM v2406): a two-dimensional turbulent
//! NACA 0012 (an O-grid, 24 x 64 cells, in the x-y plane) written by Case Setup, then
//!
//! - NUM-08: the same case with first-order upwind, second-order linearUpwind and limited
//!   limitedLinear convection: 3 cases, each solved, their coefficients tabulated and plotted;
//! - NUM-10: the same case with kEpsilon, kOmegaSST and SpalartAllmaras: 3 cases (with the
//!   fields each model needs), solved, the spread of the results tabulated and plotted.
//!
//! Run with
//! `cargo test -p app --test real_compare_study -- --ignored --nocapture`
//! (OpenFOAM v2406 sourced; on Linux a `wsl.exe` shim on PATH that execs its arguments).

use app::compare_study::{self, CompareKind};
use case_writer::dict_writer::write_case;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
use meshing::block_mesh::{o_grid_airfoil, AirfoilOGrid};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(app: &str, case: &Path) {
    let out = Command::new(app)
        .arg("-case")
        .arg(case)
        .current_dir(case)
        .env("PWD", case)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{app} failed:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

fn base_case(root: &Path) -> (PathBuf, WizardState) {
    let case = root.join("airfoil");
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    \
         object controlDict;\n}\napplication     simpleFoam;\nstartFrom       startTime;\nstartTime       0;\n\
         stopAt          endTime;\nendTime         300;\ndeltaT          1;\n\
         writeControl    timeStep;\nwriteInterval   300;\n",
    )
    .unwrap();
    let mesh = o_grid_airfoil(&AirfoilOGrid {
        chord: 1.0,
        thickness: 0.12,
        outer_radius: 20.0,
        span: 0.1,
        radial_cells: 24,
        cells_per_sector: 16,
        radial_grading: 100.0,
        blunt_trailing_edge: false,
    })
    .unwrap();
    std::fs::write(case.join("system/blockMeshDict"), mesh.dict_text()).unwrap();
    run("blockMesh", &case);

    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: "10".to_string(),
        turbulence_intensity_text: "1".to_string(),
        turbulence_length_scale_text: "0.01".to_string(),
        kinematic_viscosity_text: "1.5e-5".to_string(),
        reference_length_text: "1".to_string(),
        reference_area_text: "0.1".to_string(),
        force_monitoring: true,
        moment_centre_text: ["0.25".into(), "0".into(), "0".into()],
        freestream_density_text: "1.225".to_string(),
        drag_direction_text: "(1, 0, 0)".to_string(),
        lift_direction_text: "(0, 1, 0)".to_string(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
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
    (case, state)
}

fn compare(kind: CompareKind, base: &Path, state: &WizardState) -> Vec<(String, f64, f64)> {
    let study_dir = compare_study::next_study_folder(base, kind);
    let made = compare_study::prepare(base, state, Some(LengthUnit::Metre), kind, &study_dir)
        .expect("the cases are made");
    assert_eq!(made.len(), 3, "3 options make 3 cases");
    let installation = wsl2_bridge::OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        wsl2_bridge::OpenFoamVersion::V2406,
    );
    compare_study::run(
        &made,
        &installation,
        2,
        std::time::Duration::from_secs(60 * 30),
    )
    .expect("all 3 cases ran");
    let (results, table) = compare_study::write_outputs(&study_dir, kind).expect("outputs");
    eprintln!("{}\n{table}", kind.title());
    assert_eq!(results.cases.len(), 3);
    assert!(study_dir.join(compare_study::TABLE_FILE).is_file());
    let pdf = std::fs::read(study_dir.join(compare_study::PLOT_FILE)).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    // The coefficients differ between the cases.
    let cd: Vec<f64> = results
        .cases
        .iter()
        .map(|c| c.outcome.as_ref().unwrap().get("Cd").unwrap())
        .collect();
    assert!(
        cd.iter().any(|v| (v - cd[0]).abs() > 1e-9),
        "Cd must differ between options: {cd:?}"
    );
    let spreads = compare_study::spreads(&results);
    let cd_spread = spreads.iter().find(|s| s.coefficient == "Cd").unwrap();
    assert!(cd_spread.range > 0.0);
    results
        .cases
        .iter()
        .map(|c| {
            let o = c.outcome.as_ref().unwrap();
            (c.label.clone(), o.get("Cd").unwrap(), o.get("Cl").unwrap())
        })
        .collect()
}

#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim)"]
fn real_num_08_num_10_scheme_and_turbulence_model_comparisons() {
    let root = std::env::temp_dir().join(format!("orion-real-compare-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (base, state) = base_case(&root);

    let schemes = compare(CompareKind::Schemes, &base, &state);
    // Each case's fvSchemes differs in the divergence scheme, nothing else of the setup.
    let study = root.join("compare-scheme-1.study");
    let div = |n: usize| {
        std::fs::read_to_string(study.join(format!("case-00{n}/system/fvSchemes"))).unwrap()
    };
    assert!(div(1).contains("Gauss upwind"));
    assert!(div(2).contains("linearUpwind"));
    assert!(div(3).contains("limitedLinear"));

    let models = compare(CompareKind::Turbulence, &base, &state);
    let study = root.join("compare-turbulence_model-1.study");
    assert!(study.join("case-001/0/epsilon").is_file());
    assert!(study.join("case-002/0/omega").is_file());
    assert!(study.join("case-003/0/nuTilda").is_file());
    eprintln!("SCHEMES {schemes:?}\nMODELS {models:?}");
}
