//! FAA-08 against the real solver (OpenFOAM v2406): the real pitzDaily tutorial is meshed with
//! `blockMesh` and solved with `simpleFoam` (a `forceCoeffs` function object on `lowerWall`) to
//! convergence, a project is made around the run, and ORION's own `CredibilityPanel` exports the
//! evidence package through `evidence_package::export_package`. Then the package is read WITHOUT
//! ORION code, as a reviewer with a text editor and ParaView would:
//!
//! - the force coefficients: the `#`-headed text table under `results/force-coefficients/`,
//!   read with plain `std`, equal to the solver's own file;
//! - the mesh: `case/constant/polyMesh/{points,faces,owner,boundary}` read with plain `std`
//!   (cell count from the `owner` header and from the labels), cross-checked with OpenFOAM's own
//!   `checkMesh` and `foamToVTK -ascii` (a legacy VTK file ParaView opens) on a copy; the package
//!   holds `case/case.foam`, the file ParaView opens the case through;
//! - the solver settings: `case/system/{controlDict,fvSchemes,fvSolution}` as text;
//!
//! and `scan_open_formats` finds 0 closed-format files and every file described in `README.txt`.
//! The numbers found are printed (`--nocapture`).
//!
//! Opt-in (`#[ignore]`): set `ORION_OPENFOAM_BASHRC` to OpenFOAM v2406's `etc/bashrc`, then
//! `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo test -p app --test
//! real_faa08_evidence_package -- --ignored --nocapture`. ParaView is not run: the VTK check
//! parses the legacy ASCII file with `std`.

mod real_common;
use real_common::*;

use app::evidence_package::{scan_open_formats, verify_package};
use app::screens::credibility_record::CredibilityPanel;
use numerical_trust::study::StudyStore;
use project_store::marking::HandlingMarking;
use std::path::Path;

/// The first integer in `text` after `key` (`nCells:12225`).
fn number_after(text: &str, key: &str) -> usize {
    let rest = &text[text.find(key).unwrap_or_else(|| panic!("no {key}")) + key.len()..];
    rest.trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap()
}

/// The entry count of an OpenFOAM list file (the integer on the line before its `(`).
fn list_count(text: &str) -> usize {
    let body = text
        .split("FoamFile")
        .nth(1)
        .unwrap()
        .split_once('}')
        .unwrap()
        .1;
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("//") && l.chars().all(|c| c.is_ascii_digit()))
        .unwrap()
        .parse()
        .unwrap()
}

/// The value of a top-level `key value;` entry of a dictionary, from its text.
fn entry(text: &str, key: &str) -> String {
    text.lines()
        .map(str::trim)
        .find_map(|l| {
            l.strip_prefix(key)
                .filter(|r| r.starts_with(char::is_whitespace))
        })
        .unwrap_or_else(|| panic!("no entry {key}"))
        .trim()
        .trim_end_matches(';')
        .to_string()
}

fn read_text(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn real_faa08_package_is_read_without_orion() {
    let work = scratch("faa08");
    let case = work.join("pitzDaily");
    pitzdaily_copy(&case);
    foam_logged(&case, "blockMesh");
    foam_logged(&case, "simpleFoam");
    let solver_log = std::fs::read_to_string(case.join("log.simpleFoam")).unwrap();
    let iterations: u32 = solver_log
        .lines()
        .find_map(|l| l.strip_prefix("SIMPLE solution converged in "))
        .and_then(|r| r.split_whitespace().next())
        .expect("simpleFoam converged")
        .parse()
        .unwrap();

    // ORION exports the package.
    let project = work.join("project");
    project_with_run(&project, &case, iterations);
    let mut panel = CredibilityPanel::default();
    panel.open(&project, "proj", &StudyStore::default(), &case);
    let pkg = work.join("evidence-package");
    panel.export_evidence_to(
        &pkg,
        &case,
        &HandlingMarking::default(),
        "2026-12-19T10:00:00Z",
    );
    assert!(matches!(panel.vv_note, Some(Ok(_))), "{:?}", panel.vv_note);
    assert!(verify_package(&pkg).is_ok());

    // 0 closed formats; README describes every file.
    let scan = scan_open_formats(&pkg).unwrap();
    println!("files in the package: {}", scan.open.len());
    println!(
        "closed-format files: {} {:?}",
        scan.closed.len(),
        scan.closed
    );
    println!("files README.txt does not describe: {:?}", scan.undescribed);
    assert!(scan.is_clean(), "{scan:?}");
    assert!(scan.closed.is_empty());

    // ---- From here on only std, the package's files and OpenFOAM's own tools. ----
    // Force coefficients.
    let coeffs_dir = pkg.join("results/force-coefficients");
    let files: Vec<_> = std::fs::read_dir(&coeffs_dir).unwrap().flatten().collect();
    assert_eq!(files.len(), 1, "one force coefficient file");
    let table = std::fs::read_to_string(files[0].path()).unwrap();
    let original = std::fs::read_to_string(
        case.join("postProcessing/forceCoeffs1/0")
            .join(files[0].file_name()),
    )
    .unwrap();
    assert_eq!(table, original, "the package holds the solver's own table");
    let row = last_row(&table);
    let (time, cd, cl, cm) = (
        column(&row, "Time"),
        column(&row, "Cd"),
        column(&row, "Cl"),
        column(&row, "CmPitch"),
    );
    println!(
        "force coefficients (lowerWall) at iteration {time}: Cd {cd:e}  Cl {cl:e}  CmPitch {cm:e}"
    );
    assert_eq!(time as u32, iterations);
    assert!(cd.is_finite() && cl.is_finite() && cm.is_finite() && cd > 0.0);

    // Mesh, read as plain text.
    let mesh = "case/constant/polyMesh";
    let owner = read_text(&pkg, &format!("{mesh}/owner"));
    assert!(!owner.contains("format      binary"), "ascii mesh");
    let n_cells = number_after(&owner, "nCells:");
    let n_points = list_count(&read_text(&pkg, &format!("{mesh}/points")));
    let n_faces = list_count(&read_text(&pkg, &format!("{mesh}/faces")));
    let boundary = read_text(&pkg, &format!("{mesh}/boundary"));
    let patches: Vec<&str> = boundary
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && *l != "FoamFile"
                && !l.contains(|c: char| "{}();/".contains(c))
                && !l.contains(' ')
                && l.chars().all(|c| c.is_alphanumeric() || c == '_')
                && !l.chars().all(|c| c.is_ascii_digit())
        })
        .collect();
    println!("mesh (polyMesh text): {n_cells} cells, {n_points} points, {n_faces} faces, patches {patches:?}");
    assert_eq!(n_cells, 12225);
    assert!(patches.contains(&"lowerWall") && patches.contains(&"inlet"));

    // The same mesh through OpenFOAM's own tools, on a copy (the package stays untouched).
    let copy = work.join("package-case-copy");
    copy_dir(&pkg.join("case"), &copy);
    let (code, check) = foam(&copy, "checkMesh", &[]);
    assert_eq!(code, 0, "{}", tail(&check));
    let check_cells = number_after(&check, "cells:");
    assert_eq!(check_cells, n_cells);
    assert!(check.contains("Mesh OK."));
    let (code, vtk_log) = foam(&copy, "foamToVTK", &["-legacy", "-ascii", "-time", "0"]);
    assert_eq!(code, 0, "{}", tail(&vtk_log));
    let vtk_file = std::fs::read_dir(copy.join("VTK"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_file() && p.extension().is_some_and(|e| e == "vtk"))
        .expect("foamToVTK wrote a .vtk file");
    let vtk = std::fs::read_to_string(&vtk_file).unwrap();
    assert!(vtk.starts_with("# vtk DataFile") && vtk.lines().nth(2) == Some("ASCII"));
    let vtk_points = number_after(&vtk, "POINTS");
    let vtk_cells = number_after(&vtk, "CELL_TYPES");
    println!("mesh (foamToVTK legacy ASCII VTK): {vtk_cells} cells, {vtk_points} points; checkMesh: {check_cells} cells");
    assert_eq!(vtk_cells, n_cells);
    assert!(
        pkg.join("case/case.foam").is_file(),
        "ParaView's entry file"
    );

    // Solver settings, as text.
    let control = read_text(&pkg, "case/system/controlDict");
    let schemes = read_text(&pkg, "case/system/fvSchemes");
    let solution = read_text(&pkg, "case/system/fvSolution");
    let application = entry(&control, "application");
    let end_time = entry(&control, "endTime");
    let div_u = entry(&schemes, "div(phi,U)");
    assert_eq!(application, "simpleFoam");
    assert_eq!(end_time, "2000");
    assert!(control.contains("forceCoeffs1") && control.contains("lowerWall"));
    assert!(solution.contains("residualControl") && solution.contains("GAMG"));
    println!("solver settings: application {application}; endTime {end_time}; div(phi,U) {div_u}; fvSolution has GAMG and residualControl");
    assert!(read_text(&pkg, "README.txt").contains("case/system/*"));

    if std::env::var("ORION_KEEP").is_err() {
        let _ = std::fs::remove_dir_all(&work);
    } else {
        println!("kept: {}", work.display());
    }
}
