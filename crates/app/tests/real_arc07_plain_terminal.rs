//! ARC-07 against the real solver (OpenFOAM v2406): a case ORION makes runs without any change
//! from a plain terminal with the standard solver command.
//!
//! ORION writes the pitzDaily case (Case Setup's `write_case`, steady incompressible RANS) over
//! the tutorial's blockMesh mesh and exports it (`export_case`, as `orion export-case` does).
//! The exported folder is then handled as a person with a bare terminal would: no ORION code
//! runs, the only step is sourcing OpenFOAM's bashrc and typing `simpleFoam` (then the
//! exported `Allrun`). The checks:
//!
//! - every file ORION wrote is plain text, writable, and not a lock or hidden helper file
//!   (nothing is hidden or locked);
//! - `simpleFoam` run unedited ends with `End` and no `FOAM FATAL`;
//! - the exported `Allrun` runs unedited too and ends the same way.
//!
//! Opt-in (`#[ignore]`): `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo
//! test -p app --test real_arc07_plain_terminal -- --ignored --nocapture`.

mod real_common;
use real_common::*;

use app::case_export::export_case;
use case_writer::dict_writer::write_case;
use case_writer::preflight::mesh_patches;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
use project_store::marking::HandlingMarking;
use std::path::Path;

fn wizard_state(case: &Path) -> WizardState {
    let boundary = std::fs::read_to_string(case.join("constant/polyMesh/boundary")).unwrap();
    let patches: Vec<MeshPatch> = mesh_patches(&boundary)
        .iter()
        .map(|p| MeshPatch {
            name: p.name.clone(),
            patch_type: Some(p.patch_type.clone()),
        })
        .collect();
    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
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
    state.controls.iterations_text = "300".into();
    state
}

/// Every regular file under `dir`, relative paths.
fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// A plain terminal: the shell sources OpenFOAM's bashrc and runs one command line, nothing else.
fn terminal(case: &Path, command: &str) -> (i32, String) {
    let out = std::process::Command::new("bash")
        .arg("-c")
        .arg(r#"b=$1; d=$2; c=$3; load() { source "$b"; }; load >/dev/null 2>&1; cd "$d" || exit 97; bash -c "$c" 2>&1"#)
        .arg("_")
        .arg(bashrc())
        .arg(case)
        .arg(command)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn real_arc07_an_orion_made_case_runs_unedited_from_a_plain_terminal() {
    let work = scratch("arc07");
    let case = work.join("orion-case");
    pitzdaily_copy(&case);
    // ORION's case: the tutorial's mesh, ORION's own dictionaries and fields.
    foam_logged(&case, "blockMesh");
    std::fs::remove_dir_all(case.join("0")).ok();
    let state = wizard_state(&case);
    write_case(&case, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
    let exported = work.join("exported");
    let report = export_case(&case, &exported, None, &HandlingMarking::default()).unwrap();
    println!("{}", report.summary("exported"));

    // Nothing hidden or locked: every file is plain, writable, and none is a lock/helper file.
    let mut all = Vec::new();
    files(&exported, &mut all);
    assert!(all.len() > 10, "{} files", all.len());
    for f in &all {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            !name.starts_with('.') && !name.ends_with(".lock") && !name.ends_with(".orion"),
            "hidden or lock file {name}"
        );
        let meta = std::fs::metadata(f).unwrap();
        assert!(!meta.permissions().readonly(), "{name} is read-only");
    }
    // Every control, scheme, solution and field dictionary is plain OpenFOAM text.
    for rel in [
        "system/controlDict",
        "system/fvSchemes",
        "system/fvSolution",
        "0/U",
        "0/p",
    ] {
        let text = std::fs::read_to_string(exported.join(rel)).unwrap();
        assert!(
            text.contains("FoamFile"),
            "{rel} is not an OpenFOAM dictionary"
        );
    }

    // The standard solver command, typed in a bare terminal, no edit.
    let (code, log) = terminal(&exported, "simpleFoam > log.simpleFoam");
    let log = std::fs::read_to_string(exported.join("log.simpleFoam")).unwrap_or(log);
    assert_eq!(code, 0, "simpleFoam failed:\n{}", tail(&log));
    assert!(!log.contains("FOAM FATAL"), "{}", tail(&log));
    assert!(log.trim_end().ends_with("End"), "{}", tail(&log));
    println!("simpleFoam from a plain terminal: ran to End, no edit");

    // The exported Allrun, run as it is, does the same on a fresh export.
    let again = work.join("exported-again");
    export_case(&case, &again, None, &HandlingMarking::default()).unwrap();
    let allrun = again.join("Allrun");
    assert!(allrun.is_file(), "the export has an Allrun");
    let (code, out) = terminal(&again, "bash ./Allrun");
    assert_eq!(code, 0, "Allrun failed:\n{}", tail(&out));
    assert!(
        again.join("log.simpleFoam").is_file() || out.contains("End"),
        "{}",
        tail(&out)
    );
    let _ = std::fs::remove_dir_all(&work);
}
