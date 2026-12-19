//! Shared by the real-solver tests `real_faa08_evidence_package` and `real_mil01_mesh_study`:
//! drives the OpenFOAM named by `ORION_OPENFOAM_BASHRC` (the `etc/bashrc` of the install, e.g.
//! `/usr/lib/openfoam/openfoam2406/etc/bashrc`) as plain Linux processes (the bashrc is sourced inside a function: OpenFOAM's bashrc reads
//! the caller's positional parameters and recurses on a bare `source` with arguments), with every argument a
//! separate `.arg()` (no shell string is built from a path).
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn bashrc() -> String {
    std::env::var("ORION_OPENFOAM_BASHRC")
        .expect("set ORION_OPENFOAM_BASHRC to OpenFOAM's etc/bashrc")
}

/// Runs `program args` in `case` with OpenFOAM loaded; returns its exit code and its output.
pub fn foam(case: &Path, program: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new("bash")
        .arg("-c")
        .arg(r#"b=$1; d=$2; shift 2; load() { source "$b"; }; load >/dev/null 2>&1; cd "$d" || exit 97; exec "$@""#)
        .arg("_")
        .arg(bashrc())
        .arg(case)
        .arg(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{program} could not start: {e}"));
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

/// Runs `program` in `case` and keeps its output as `case/log.<program>`; panics on failure.
pub fn foam_logged(case: &Path, program: &str) {
    let (code, text) = foam(case, program, &[]);
    std::fs::write(case.join(format!("log.{program}")), &text).unwrap();
    assert_eq!(code, 0, "{program} failed:\n{}", tail(&text));
}

pub fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(25)..].join("\n")
}

pub fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// The `forceCoeffs` function object on pitzDaily's `lowerWall` (kinematic pressure, so
/// `rhoInf` 1; U = 10 m/s; the 25.4 mm step height; a 1 mm thick slice).
const FORCE_COEFFS: &str = "functions
{
    forceCoeffs1
    {
        type            forceCoeffs;
        libs            (forces);
        writeControl    timeStep;
        writeInterval   1;
        patches         (lowerWall);
        rho             rhoInf;
        rhoInf          1;
        liftDir         (0 1 0);
        dragDir         (1 0 0);
        CofR            (0 0 0);
        pitchAxis       (0 0 1);
        magUInf         10;
        lRef            0.0254;
        Aref            2.54e-5;
    }
}

// ************************************************************************* //
";

/// A copy of the real v2406 pitzDaily tutorial at `dest` whose `controlDict` writes the force
/// coefficients of `lowerWall` (the tutorial's own `streamlines` function is replaced).
pub fn pitzdaily_copy(dest: &Path) {
    let (code, tutorials) = foam(Path::new("/"), "printenv", &["FOAM_TUTORIALS"]);
    assert_eq!(code, 0, "{tutorials}");
    let src = PathBuf::from(tutorials.trim()).join("incompressible/simpleFoam/pitzDaily");
    assert!(
        src.join("system/blockMeshDict").is_file(),
        "no pitzDaily tutorial under the OpenFOAM install"
    );
    copy_dir(&src, dest);
    let control = dest.join("system/controlDict");
    let text = std::fs::read_to_string(&control).unwrap();
    let at = text
        .find("functions")
        .expect("the tutorial controlDict has a functions block");
    std::fs::write(&control, format!("{}{FORCE_COEFFS}", &text[..at])).unwrap();
}

/// The last data row of an OpenFOAM `forceCoeffs` text table, as (column name, value) pairs
/// (`# Time Cd Cd(f) ...` names the columns), read with plain `std` only.
pub fn last_row(table: &str) -> Vec<(String, f64)> {
    let names: Vec<String> = table
        .lines()
        .rfind(|l| l.starts_with('#'))
        .expect("a '#' column header line")
        .trim_start_matches('#')
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let row = table
        .lines()
        .rfind(|l| !l.starts_with('#') && !l.trim().is_empty())
        .expect("a data row");
    names
        .into_iter()
        .zip(row.split_whitespace().map(|v| v.parse::<f64>().unwrap()))
        .collect()
}

pub fn column(row: &[(String, f64)], name: &str) -> f64 {
    row.iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no column {name}"))
        .1
}

/// A project folder `root` with one converged run `run-1` of the solved `case`.
pub fn project_with_run(root: &Path, case: &Path, iterations: u32) {
    use run_control::history::{RunHistory, RunRecord, RunSource, RunStatusRecord};
    std::fs::create_dir_all(root).unwrap();
    let runs = RunHistory {
        records: vec![RunRecord {
            id: "run-1".to_string(),
            started_at: "2026-12-19T09:00:00Z".to_string(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: Some(case.join("log.simpleFoam")),
            locked: false,
            case_dir: Some(case.to_path_buf()),
            final_iteration: Some(iterations),
            solver_process: None,
            summary: Default::default(),
            inputs: None,
        }],
    };
    runs.save(&root.join("proj.runs.json")).unwrap();
}
