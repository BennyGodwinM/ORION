//! FAA-05 on a real case: ORION writes a blockMesh'd pitzDaily tutorial copy ten times, each into
//! a fresh copy, and every written file is byte-identical across the ten. The ten folders stay
//! in `ORION_FAA05_OUT` (`write-0` ... `write-9`) so the real solver can be run on two of them
//! and their force coefficients compared.
//!
//! Opt-in: set `ORION_FAA05_BASE` to a meshed pitzDaily case (the tutorial copy after
//! `blockMesh`) and `ORION_FAA05_OUT` to an empty folder, then
//! `cargo test -p case-writer --test real_faa05_pitzdaily -- --ignored --nocapture`.

use case_writer::dict_writer::write_case;
use case_writer::preflight::mesh_patches;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{PatchRole, SolverFamily, WizardState};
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

fn tree_bytes(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                out.push((rel, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
#[ignore = "needs ORION_FAA05_BASE (a meshed pitzDaily copy) and ORION_FAA05_OUT"]
fn test_faa_05_real_pitzdaily_written_ten_times_is_byte_identical() {
    let base = PathBuf::from(std::env::var("ORION_FAA05_BASE").expect("ORION_FAA05_BASE"));
    let out = PathBuf::from(std::env::var("ORION_FAA05_OUT").expect("ORION_FAA05_OUT"));
    let boundary = std::fs::read_to_string(base.join("constant/polyMesh/boundary")).unwrap();
    let patches = mesh_patches(&boundary);
    assert!(patches.len() >= 4, "{patches:?}");
    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: "10".to_string(),
        turbulence_intensity_text: "5".to_string(),
        turbulence_length_scale_text: "0.001".to_string(),
        kinematic_viscosity_text: "1e-5".to_string(),
        reference_length_text: "0.0254".to_string(),
        reference_area_text: "0.00025".to_string(),
        force_monitoring: true,
        moment_centre_text: ["0".into(), "0".into(), "0".into()],
        freestream_density_text: "1.225".to_string(),
        drag_direction_text: "(1, 0, 0)".to_string(),
        lift_direction_text: "(0, 1, 0)".to_string(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    let wizard_patches: Vec<case_writer::wizard_state::MeshPatch> = patches
        .iter()
        .map(|p| case_writer::wizard_state::MeshPatch {
            name: p.name.clone(),
            patch_type: Some(p.patch_type.clone()),
        })
        .collect();
    state.seed_patch_roles(&wizard_patches);
    for a in state.patch_roles.iter_mut() {
        a.role = match a.patch_name.as_str() {
            "inlet" => Some(PatchRole::Inlet),
            "outlet" => Some(PatchRole::Outlet),
            "upperWall" | "lowerWall" => Some(PatchRole::Wall),
            _ => None,
        };
    }
    let mut first: Option<Vec<(String, Vec<u8>)>> = None;
    for i in 0..10 {
        let dir = out.join(format!("write-{i}"));
        copy_dir(&base, &dir);
        write_case(&dir, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
        let files = tree_bytes(&dir);
        match &first {
            None => first = Some(files),
            Some(f) => assert_eq!(f, &files, "write {i} differs from write 0"),
        }
    }
    let count = first.as_ref().map_or(0, Vec::len);
    println!("ten writes of {count} files each are byte-identical");
}
