//! NUM-05, opt-in (`ORION_REAL_NUM05=1`, Linux with OpenFOAM v2406 at
//! `/usr/lib/openfoam/openfoam2406`, ~20 s): runs icoFoam on the lid-driven cavity tutorial
//! twice — at its own time step 0.005 s and at an oversize 0.025 s — and checks the time-step
//! report against the log.
//!
//! - NUM-05.1: the reported maximum and mean Courant numbers equal the values in the log, found
//!   here by plain text search, not by the report's parser.
//! - NUM-05.2: the oversize step gets a warning (Courant number above 1, and fewer than 20 steps
//!   per physical time scale, lid length 0.1 m / lid speed 1 m/s); the tutorial step gets none.
//!
//! Run with `ORION_REAL_NUM05=1 cargo test -p run-control --test real_num05_time_step --
//! --nocapture`.

use run_control::time_step_report::{PhysicalTimeScale, TimeStepReport};
use std::path::{Path, PathBuf};
use std::process::Command;

const OPENFOAM: &str = "/usr/lib/openfoam/openfoam2406";

fn enabled() -> bool {
    std::env::var("ORION_REAL_NUM05").as_deref() == Ok("1")
}

/// Copies the cavity tutorial to a scratch folder, sets the time step and end time, meshes and
/// runs icoFoam; returns the solver log.
fn run_cavity(label: &str, delta_t: &str, end_time: &str) -> String {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("orion-num05-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let tutorial = Path::new(OPENFOAM).join("tutorials/incompressible/icoFoam/cavity/cavity");
    let status = Command::new("cp")
        .arg("-r")
        .arg(&tutorial)
        .arg(&dir)
        .status()
        .unwrap();
    assert!(status.success());
    let control = dir.join("system/controlDict");
    let text = std::fs::read_to_string(&control).unwrap();
    let text = text
        .lines()
        .map(|l| {
            let key = l.split_whitespace().next().unwrap_or("");
            match key {
                "deltaT" => format!("deltaT          {delta_t};"),
                "endTime" => format!("endTime         {end_time};"),
                "writeInterval" => "writeInterval   1000;".to_string(),
                _ => l.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&control, text).unwrap();
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(
            ". {OPENFOAM}/etc/bashrc && blockMesh -case \"$1\" > /dev/null && icoFoam -case \"$1\""
        ))
        .arg("bash")
        .arg(&dir)
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    log
}

/// The log's per-step (mean, max) Courant numbers, found by splitting the text on its labels.
fn courant_by_search(log: &str) -> Vec<(f64, f64)> {
    log.lines()
        .filter(|l| l.starts_with("Courant Number mean:"))
        .map(|l| {
            let after_mean = l.split("mean:").nth(1).unwrap();
            let (mean, max) = after_mean.split_once("max:").unwrap();
            (mean.trim().parse().unwrap(), max.trim().parse().unwrap())
        })
        .collect()
}

fn lid_time_scale() -> Option<PhysicalTimeScale> {
    PhysicalTimeScale::convective(0.1, 1.0)
}

#[test]
fn real_num05_reported_courant_equals_log_and_oversize_step_warns() {
    if !enabled() {
        eprintln!("skipped: set ORION_REAL_NUM05=1");
        return;
    }
    // NUM-05.1 on the tutorial step.
    let log = run_cavity("tutorial", "0.005", "0.5");
    let found = courant_by_search(&log);
    assert!(found.len() > 50, "icoFoam ran too few steps:\n{log}");
    let report = TimeStepReport::from_log(&log, 1.0, lid_time_scale()).expect("transient log");
    let max = found.iter().map(|c| c.1).fold(f64::MIN, f64::max);
    let mean = found.iter().map(|c| c.0).sum::<f64>() / found.len() as f64;
    println!("{}", report.lines().join("\n"));
    println!("by search: {} steps, max {max}, mean {mean}", found.len());
    assert_eq!(report.steps, found.len());
    assert_eq!(report.max_courant, max, "NUM-05.1 maximum");
    assert_eq!(report.mean_courant, mean, "NUM-05.1 mean");
    assert!(report.warnings().is_empty(), "{:?}", report.warnings());

    // NUM-05.2 on an oversize step.
    let log = run_cavity("oversize", "0.025", "0.25");
    let found = courant_by_search(&log);
    assert!(!found.is_empty(), "icoFoam printed no Courant line:\n{log}");
    let report = TimeStepReport::from_log(&log, 1.0, lid_time_scale()).expect("transient log");
    println!("{}", report.lines().join("\n"));
    let max = found.iter().map(|c| c.1).fold(f64::MIN, f64::max);
    assert_eq!(report.max_courant, max, "NUM-05.1 maximum, oversize step");
    let warnings = report.warnings();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("maximum Courant number")),
        "NUM-05.2: no Courant warning: {warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("smallest physical time scale")),
        "NUM-05.2: no time-scale warning: {warnings:?}"
    );
}
