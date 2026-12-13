//! PHY-29 / PHY-31: "Run study" turns the study matrix into case folders and queued runs.
//!
//! Each study case is a copy of the project's written case in `<project name>.study/case-NNN/`,
//! with the case's flow settings applied by run-control's sweep rewriting (`apply_combination`)
//! and a `study_case.json` recording the case's label and every parameter's value. The cases
//! are then added to the run queue, which runs them with its own concurrency limit and keeps
//! going after a failed case.

use crate::save_as::CopyItem;
use std::path::{Path, PathBuf};
use study::{ParameterKind, ParameterSet, StudyCase};

pub const RUN_LABEL: &str = "Run study";
/// The file each case folder keeps its values in.
pub const CASE_RECORD: &str = "study_case.json";

/// Why Run study cannot start because Case Setup has not written a case, or `None`.
pub fn case_blocker(case_dir: &Path) -> Option<String> {
    (!case_dir.join("system/controlDict").is_file() || !case_dir.join("0/U").is_file()).then(|| {
        "There is no case written from Case Setup yet. Finish Case Setup and write the case, \
         then run the study."
            .to_string()
    })
}

/// Whether a parameter of `kind` changes a case setting (the flow direction, force axes or
/// speed): alpha, beta and velocity always; a Mach number unless a velocity parameter takes
/// precedence; an altitude only through a Mach number.
fn is_bound(set: &ParameterSet, kind: ParameterKind) -> bool {
    let has = |k: ParameterKind| set.parameters.iter().any(|p| p.kind == k);
    match kind {
        ParameterKind::Alpha | ParameterKind::Beta | ParameterKind::Velocity => true,
        ParameterKind::Mach => !has(ParameterKind::Velocity),
        ParameterKind::Altitude => !has(ParameterKind::Velocity) && has(ParameterKind::Mach),
        _ => false,
    }
}

/// Why `cases` cannot be run (naming the fix), or `None`: no parameter is bound to a case
/// setting, or a parameter the study varies cannot change the case yet.
pub fn parameter_blocker(set: &ParameterSet, cases: &[StudyCase]) -> Option<String> {
    if !set.parameters.iter().any(|p| is_bound(set, p.kind)) {
        return Some(
            "No parameter is bound to a case setting yet. Add an alpha, beta, velocity or Mach \
             parameter to change the case."
                .to_string(),
        );
    }
    for p in &set.parameters {
        let varies = cases
            .iter()
            .any(|c| c.values.get(&p.name) != cases[0].values.get(&p.name));
        if varies && !is_bound(set, p.kind) {
            return Some(format!(
                "Parameter '{}' is not bound to a case setting yet, so it cannot change the \
                 case. Remove it from the study matrix to run the study.",
                p.name
            ));
        }
    }
    None
}

/// The flow settings of one case as a sweep combination (`alpha_deg`, `beta_deg`,
/// `inlet_speed`), only for the settings a parameter is bound to. The error names the case.
pub fn combination(set: &ParameterSet, case: &StudyCase) -> Result<toml::Table, String> {
    let bound = study::bindings::bound_settings(set, &case.values)
        .map_err(|e| format!("Case {} ({}): {e}", case.number, case.label()))?;
    let has = |k: ParameterKind| set.parameters.iter().any(|p| p.kind == k);
    let mut table = toml::Table::new();
    let max = case_writer::wizard_state::MAX_FLOW_ANGLE_DEG;
    for (name, value, present) in [
        ("alpha_deg", bound.alpha_deg, has(ParameterKind::Alpha)),
        ("beta_deg", bound.beta_deg, has(ParameterKind::Beta)),
    ] {
        if !present {
            continue;
        }
        if !(value.is_finite() && value.abs() < max) {
            return Err(format!(
                "Case {} ({}): {name} is {value}, outside -90 to 90 degrees. Change the study \
                 values.",
                case.number,
                case.label()
            ));
        }
        table.insert(name.to_string(), toml::Value::Float(value));
    }
    if let Some(speed) = bound.speed_mps {
        if !(speed.is_finite() && speed > 0.0) {
            return Err(format!(
                "Case {} ({}): the inflow speed is {speed} m/s. Change the study values to give \
                 a speed above 0.",
                case.number,
                case.label()
            ));
        }
        table.insert("inlet_speed".to_string(), toml::Value::Float(speed));
    }
    Ok(table)
}

/// `<project dir>/<project name>.study`.
pub fn study_dir(project_dir: &Path, project_name: &str) -> PathBuf {
    project_dir.join(format!("{project_name}.study"))
}

/// One case folder to make.
pub struct PlannedCase {
    pub dir: PathBuf,
    pub folder: String,
    pub label: String,
    pub combination: toml::Table,
    pub record: serde_json::Value,
}

/// Every case's folder, flow settings and record. The error is why a case cannot be made.
pub fn plan(
    study_dir: &Path,
    set: &ParameterSet,
    cases: &[StudyCase],
) -> Result<Vec<PlannedCase>, String> {
    cases
        .iter()
        .map(|c| {
            let folder = c.folder_name();
            Ok(PlannedCase {
                dir: study_dir.join(&folder),
                combination: combination(set, c)?,
                record: serde_json::json!({
                    "case": c.number,
                    "folder": folder,
                    "label": c.label(),
                    "parameters": c.values,
                }),
                folder,
                label: c.label(),
            })
        })
        .collect()
}

/// The copy items for `planned`, from the written case.
pub fn copy_items(base_case: &Path, planned: &[PlannedCase]) -> Vec<CopyItem> {
    planned
        .iter()
        .map(|p| CopyItem {
            from: base_case.to_path_buf(),
            to: p.dir.clone(),
        })
        .collect()
}

/// After the copies: applies each case's settings with the sweep's rewriting and writes its
/// record. The error names the problem and no path.
pub fn finish_cases(planned: &[(PathBuf, toml::Table, serde_json::Value)]) -> Result<(), String> {
    for (dir, combination, record) in planned {
        run_control::sweep::apply_combination(dir, combination).map_err(|e| e.0)?;
        let text = serde_json::to_vec_pretty(record)
            .map_err(|e| format!("a case record could not be written ({e})"))?;
        std::fs::write(dir.join(CASE_RECORD), text)
            .map_err(|e| format!("{CASE_RECORD} could not be written ({e})"))?;
    }
    Ok(())
}

/// A study whose cases are being copied.
pub struct StudyRun {
    pub job: crate::save_as::CopyJob,
    pub dir: PathBuf,
    /// Each case's folder and queue label, in order.
    pub cases: Vec<(PathBuf, String)>,
}
