//! PHY-29 / PHY-31: "Run study" turns the study matrix into case folders and queued runs.
//!
//! Each study case is a copy of the project's written case in `<project name>.study/case-NNN/`,
//! with the case's flow settings applied by run-control's sweep rewriting (`apply_combination`)
//! and a `study_case.json` recording the case's label and every parameter's value. The cases
//! are then added to the run queue, which runs them with its own concurrency limit and keeps
//! going after a failed case.
//!
//! PRJ-04: a parameter study makes one case for each value.

use crate::save_as::CopyItem;
use std::path::{Path, PathBuf};
use study::{ParameterKind, ParameterSet, StudyCase};

pub const RUN_LABEL: &str = "Run study";
/// In a study folder while its cases are being made; removed once every case is ready. A study
/// folder that still has it was cut off (ORION stopped during the copy).
pub const INCOMPLETE_MARKER: &str = ".orion-study-incomplete";

/// Whether the study folder `dir` was never finished.
pub fn is_incomplete(dir: &Path) -> bool {
    dir.join(INCOMPLETE_MARKER).is_file()
}

/// The file each case folder keeps its values in.
pub const CASE_RECORD: &str = run_control::warm_start::STUDY_CASE_RECORD;

/// PHY-34: the key of a case record that holds the Case Setup digest the case was made from.
pub const CASE_SETUP_KEY: &str = "case_setup_sha256";

/// PHY-34: a digest of the written case's inputs (what Case Setup and meshing wrote): every
/// file under `0/`, `constant/` and `system/` by relative path, length and content, except the
/// mesh (`constant/polyMesh`), which adds only each file's path, length and modified time, so
/// a large mesh is not read. Results, logs and processor folders are not inputs, nor are what
/// running the case itself writes (`startFrom` in controlDict, `decomposeParDict`). Cases made
/// from an earlier digest are out of date. `None` when the case has none of those folders.
pub fn case_setup_digest(base_case: &Path) -> Option<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let child = format!("{rel}/{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                walk(&entry.path(), &child, out);
            } else {
                out.push((child, entry.path()));
            }
        }
    }
    let mut files = Vec::new();
    for folder in ["0", "constant", "system"] {
        walk(&base_case.join(folder), folder, &mut files);
    }
    if files.is_empty() {
        return None;
    }
    files.sort();
    let mut bytes = Vec::new();
    // A parallel run writes decomposeParDict for its core count: not a change to the setup.
    files.retain(|(rel, _)| rel != "system/decomposeParDict");
    for (rel, path) in &files {
        bytes.extend_from_slice(rel.as_bytes());
        bytes.push(0);
        if rel.starts_with("constant/polyMesh/") {
            let meta = std::fs::metadata(path).ok();
            let len = meta.as_ref().map_or(0, |m| m.len());
            let modified = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            bytes.extend_from_slice(&len.to_le_bytes());
            bytes.extend_from_slice(&modified.to_le_bytes());
        } else {
            let mut content = std::fs::read(path).unwrap_or_default();
            if rel == "system/controlDict" {
                // A resumed run sets startFrom; that is not a change to the setup.
                let text = String::from_utf8_lossy(&content);
                content = text
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("startFrom"))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into_bytes();
            }
            bytes.extend_from_slice(&(content.len() as u64).to_le_bytes());
            bytes.extend_from_slice(&content);
        }
    }
    Some(project_store::snapshots::sha256_hex(&bytes))
}

/// PHY-34: the record's Case Setup digest.
pub fn record_digest(record: &serde_json::Value) -> Option<String> {
    record
        .get(CASE_SETUP_KEY)
        .and_then(|d| d.as_str())
        .map(str::to_string)
}

/// Why Run study cannot start because Case Setup has not written a case, or `None`.
pub fn case_blocker(case_dir: &Path) -> Option<String> {
    (!case_dir.join("system/controlDict").is_file() || !case_dir.join("0/U").is_file()).then(|| {
        "There is no case written from Case Setup yet. Finish Case Setup and write the case, \
         then run the study."
            .to_string()
    })
}

/// Whether parameter `p` changes the case: alpha, beta and velocity always (the flow direction,
/// force axes or speed); a Mach number unless a velocity parameter takes precedence; an altitude
/// only through a Mach number; a control surface deflection when it has a hinge (PHY-25).
fn is_bound(set: &ParameterSet, p: &study::Parameter) -> bool {
    let has = |k: ParameterKind| set.parameters.iter().any(|p| p.kind == k);
    if p.kind.group() == study::parameters::ParameterGroup::ControlSurface {
        // PHY-25: a deflection turns its surface about its hinge.
        return p.hinge.is_some();
    }
    match p.kind {
        ParameterKind::Alpha | ParameterKind::Beta | ParameterKind::Velocity => true,
        ParameterKind::Mach => !has(ParameterKind::Velocity),
        ParameterKind::Altitude => !has(ParameterKind::Velocity) && has(ParameterKind::Mach),
        _ => false,
    }
}

/// Why `cases` cannot be run (naming the fix), or `None`: no parameter is bound to a case
/// setting, or a parameter the study varies cannot change the case yet.
pub fn parameter_blocker(set: &ParameterSet, cases: &[StudyCase]) -> Option<String> {
    for p in &set.parameters {
        // ADV-22: the blades of a blade pitch are placed about the rotor axis.
        if let (ParameterKind::BladePitch, Some(h)) = (p.kind, &p.hinge) {
            if h.blades >= 2 && h.rotor_axis.iter().all(|c| *c == 0.0) {
                return Some(format!(
                    "Parameter '{}' has a rotor axis with no direction. Enter a rotor axis such \
                     as 0 0 1 on its row in Parameters.",
                    p.name
                ));
            }
        }
        let varies = cases
            .iter()
            .any(|c| c.values.get(&p.name) != cases[0].values.get(&p.name));
        if varies && !is_bound(set, p) {
            if p.kind.group() == study::parameters::ParameterGroup::ControlSurface {
                return Some(format!(
                    "Parameter '{}' has no hinge yet, so it cannot turn a surface. Press Set \
                     hinge on its row in Parameters and choose its surface and hinge line.",
                    p.name
                ));
            }
            return Some(format!(
                "Parameter '{}' is not bound to a case setting yet, so it cannot change the \
                 case. Remove it from the study matrix to run the study.",
                p.name
            ));
        }
    }
    if !set.parameters.iter().any(|p| is_bound(set, p)) {
        return Some(
            "No parameter is bound to a case setting yet. Add an alpha, beta, velocity or Mach \
             parameter, or give a control surface deflection its hinge, to change the case."
                .to_string(),
        );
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
    /// PHY-25 / PHY-29: the control surfaces this case turns and by how many degrees.
    pub deflections: Vec<(meshing::control_surface::Hinge, f64)>,
}

/// PHY-25: the hinged control surfaces of `set` and their angles in `case`.
pub fn deflections(
    set: &ParameterSet,
    case: &StudyCase,
) -> Vec<(meshing::control_surface::Hinge, f64)> {
    set.parameters
        .iter()
        .flat_map(|p| {
            let (Some(h), Some(degrees)) = (p.hinge.as_ref(), case.values.get(&p.name)) else {
                return Vec::new();
            };
            let single = meshing::control_surface::Hinge {
                patch: h.patch.clone(),
                point_m: h.point_m,
                direction: h.axis,
            };
            // ADV-22: a blade pitch turns every blade about its own axis.
            let hinges = if p.kind == ParameterKind::BladePitch {
                meshing::control_surface::blade_hinges(
                    &single,
                    h.blades,
                    h.rotor_point_m,
                    h.rotor_axis,
                )
                .unwrap_or_else(|_| vec![single])
            } else {
                vec![single]
            };
            hinges.into_iter().map(|h| (h, *degrees)).collect()
        })
        .collect()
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
            let mut record = serde_json::json!({
                "case": c.number,
                "folder": folder,
                "label": c.label(),
                "parameters": c.values,
            });
            // PHY-33: the case asks to start from the nearest completed case.
            if set.warm_start {
                record[run_control::warm_start::WARM_START_KEY] = serde_json::Value::Bool(true);
            }
            Ok(PlannedCase {
                dir: study_dir.join(&folder),
                combination: combination(set, c)?,
                deflections: deflections(set, c),
                record,
                folder,
                label: c.label(),
            })
        })
        .collect()
}

/// PHY-30: the study's one mesh, `<study>/shared-polyMesh`, when only the flow changes.
pub const SHARED_MESH: &str = "shared-polyMesh";

/// PHY-30: where the study's shared mesh goes, when it has one: no case turns a control
/// surface (only the flow changes) and the written case has a mesh.
pub fn shared_mesh(base_case: &Path, study_dir: &Path, planned: &[PlannedCase]) -> Option<PathBuf> {
    (planned.iter().all(|p| p.deflections.is_empty())
        && base_case.join("constant/polyMesh").is_dir())
    .then(|| study_dir.join(SHARED_MESH))
}

/// Makes each case's folder and its `constant` folder (the copy fills them).
pub fn make_case_dirs(planned: &[PlannedCase]) -> std::io::Result<()> {
    for p in planned {
        std::fs::create_dir_all(p.dir.join("constant"))?;
    }
    Ok(())
}

/// PHY-34: an ORION study already in `study_dir`: each finished case's folder and parameter
/// values, the highest case number in use, and the unfinished case folders (no record). `None`
/// when the folder holds no finished case (it is not a study ORION made).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExistingStudy {
    pub cases: Vec<(String, std::collections::BTreeMap<String, f64>)>,
    pub highest: usize,
    pub unfinished: Vec<String>,
    /// PHY-34: each finished case's Case Setup digest, by folder (cases made before digests
    /// were recorded have none).
    pub digests: std::collections::BTreeMap<String, String>,
}

impl ExistingStudy {
    /// PHY-34: the finished cases not made from the Case Setup whose digest is `current`.
    pub fn out_of_date(&self, current: &str) -> Vec<String> {
        self.cases
            .iter()
            .filter(|(f, _)| self.digests.get(f).map(String::as_str) != Some(current))
            .map(|(f, _)| f.clone())
            .collect()
    }
}

fn case_number(folder: &str) -> Option<usize> {
    folder.strip_prefix("case-")?.parse().ok()
}

pub fn existing_study(study_dir: &Path) -> Option<ExistingStudy> {
    let mut found = ExistingStudy::default();
    for entry in std::fs::read_dir(study_dir).ok()?.flatten() {
        let folder = entry.file_name().to_string_lossy().into_owned();
        let Some(n) = case_number(&folder).filter(|_| entry.path().is_dir()) else {
            continue;
        };
        found.highest = found.highest.max(n);
        let record = std::fs::read(entry.path().join(CASE_RECORD))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        let values = record
            .as_ref()
            .and_then(|r| serde_json::from_value(r.get("parameters")?.clone()).ok());
        match values {
            Some(v) => {
                if let Some(d) = record.as_ref().and_then(record_digest) {
                    found.digests.insert(folder.clone(), d);
                }
                found.cases.push((folder, v))
            }
            None => found.unfinished.push(folder),
        }
    }
    found.cases.sort_by(|a, b| a.0.cmp(&b.0));
    found.unfinished.sort();
    (!found.cases.is_empty()).then_some(found)
}

/// PHY-34: what updating a study makes: the matrix's cases that no existing case has (all
/// parameter values equal), numbered on from the highest case in use; the existing cases in
/// `remake` (out of date) that the matrix still has, made again in their own folders; how many
/// existing cases match the matrix (left untouched); and how many existing cases the matrix no
/// longer has (kept as they are, even when asked to be remade).
pub struct StudyUpdate {
    /// Every case to make: the remade ones (in their own folders) and the added ones.
    pub new: Vec<PlannedCase>,
    /// The folders of `new` that already exist and are made again (delete them first).
    pub remade: Vec<String>,
    pub unchanged: usize,
    pub not_in_matrix: usize,
}

pub fn plan_update(
    study_dir: &Path,
    set: &ParameterSet,
    cases: &[StudyCase],
    existing: &ExistingStudy,
    remake: &[String],
) -> Result<StudyUpdate, String> {
    let matching = |c: &StudyCase| {
        existing
            .cases
            .iter()
            .find(|(_, v)| *v == c.values)
            .map(|(f, _)| f.clone())
    };
    let mut new = Vec::new();
    let mut remade = Vec::new();
    let mut added = 0;
    let mut unchanged = 0;
    for c in cases {
        let number = match matching(c) {
            Some(folder) if remake.contains(&folder) => {
                let Some(n) = case_number(&folder) else {
                    unchanged += 1;
                    continue;
                };
                remade.push(folder);
                n
            }
            Some(_) => {
                unchanged += 1;
                continue;
            }
            None => {
                added += 1;
                existing.highest + added
            }
        };
        let renumbered = StudyCase {
            number,
            ..c.clone()
        };
        new.extend(plan(study_dir, set, std::slice::from_ref(&renumbered))?);
    }
    let not_in_matrix = existing
        .cases
        .iter()
        .filter(|(_, v)| !cases.iter().any(|c| c.values == *v))
        .count();
    Ok(StudyUpdate {
        new,
        remade,
        unchanged,
        not_in_matrix,
    })
}

/// The copy items for `planned`, from the written case: everything but its mesh into each
/// case folder (made by `make_case_dirs`), and the mesh once into `shared` when the study
/// shares one. Without a shared mesh no case gets the mesh: each turns a surface and is meshed
/// again when it runs.
pub fn copy_items(
    base_case: &Path,
    planned: &[PlannedCase],
    shared: Option<&Path>,
) -> Vec<CopyItem> {
    let entries = |dir: &Path, skip: &str| -> Vec<std::ffi::OsString> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.file_name())
                    .filter(|n| n != skip)
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };
    let top = entries(base_case, "constant");
    let constant = entries(&base_case.join("constant"), "polyMesh");
    let mut items = Vec::new();
    if let Some(shared) = shared {
        items.push(CopyItem {
            from: base_case.join("constant/polyMesh"),
            to: shared.to_path_buf(),
        });
    }
    for p in planned {
        items.extend(top.iter().map(|n| CopyItem {
            from: base_case.join(n),
            to: p.dir.join(n),
        }));
        items.extend(constant.iter().map(|n| CopyItem {
            from: base_case.join("constant").join(n),
            to: p.dir.join("constant").join(n),
        }));
    }
    items
}

/// PHY-30: gives `to` every file of `from` (recursively) as a hard link, so the cases refer
/// to one mesh on disk; a file that cannot be linked (another drive, a file system without
/// links) is copied. Returns whether every file was linked.
pub fn link_tree(from: &Path, to: &Path) -> std::io::Result<bool> {
    std::fs::create_dir_all(to)?;
    let mut all_linked = true;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            all_linked &= link_tree(&entry.path(), &target)?;
        } else if std::fs::hard_link(entry.path(), &target).is_err() {
            std::fs::copy(entry.path(), &target)?;
            all_linked = false;
        }
    }
    Ok(all_linked)
}

/// One case's work after its copy: folder, flow settings, record, control surface deflections.
pub type FinishCase = (
    PathBuf,
    toml::Table,
    serde_json::Value,
    Vec<(meshing::control_surface::Hinge, f64)>,
);

/// After the copies: gives each case the study's shared mesh (PHY-30, as hard links), applies
/// each case's settings with the sweep's rewriting, turns its control surfaces (the case is
/// then meshed again when it runs, with the same meshing settings) and writes its record, which
/// names the shared mesh. The error names the problem and no path.
pub fn finish_cases(planned: &[FinishCase], shared: Option<&Path>) -> Result<(), String> {
    for (dir, combination, record, deflections) in planned {
        let mut record = record.clone();
        if let Some(shared) = shared.filter(|s| s.is_dir()) {
            let linked = link_tree(shared, &dir.join("constant/polyMesh")).map_err(|e| {
                format!("the study's shared mesh could not be given to a case ({e})")
            })?;
            record["mesh"] = serde_json::json!({
                "shared": format!("../{SHARED_MESH}"),
                "hard_linked": linked,
            });
        }
        if !combination.is_empty() {
            run_control::sweep::apply_combination(dir, combination).map_err(|e| e.0)?;
        }
        for (hinge, degrees) in deflections {
            meshing::control_surface::deflect(dir, hinge, *degrees)?;
        }
        let text = serde_json::to_vec_pretty(&record)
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
    /// PHY-34: what an update of an existing study adds and keeps (said when it ends); `None`
    /// for a new study. A cancelled or failed update removes only its new case folders.
    pub update: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use study::{Factor, Hinge, Parameter, StudyMatrix};

    fn copy_tree(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let target = to.join(e.file_name());
            if e.path().is_dir() {
                copy_tree(&e.path(), &target);
            } else {
                std::fs::copy(e.path(), target).unwrap();
            }
        }
    }

    fn facet(out: &mut String, pts: [[f64; 3]; 3]) {
        out.push_str("facet normal 0 0 0\n  outer loop\n");
        for p in pts {
            out.push_str(&format!("    vertex {} {} {}\n", p[0], p[1], p[2]));
        }
        out.push_str("  endloop\nendfacet\n");
    }

    /// PHY-33: a study with the warm-start switch on writes it into every case's record, and one
    /// without leaves it out.
    #[test]
    fn test_phy_33_warm_start_switch_is_written_into_each_case_record() {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("alpha", study::ParameterKind::Alpha, 0.0))
            .unwrap();
        let matrix = StudyMatrix::FullFactorial {
            factors: vec![Factor::new("alpha", &[0.0, 4.0])],
        };
        let cases = matrix.cases(&set).unwrap();
        let dir = std::path::Path::new("s.study");
        let off = plan(dir, &set, &cases).unwrap();
        assert!(off[0].record.get("warm_start").is_none());
        set.warm_start = true;
        let on = plan(dir, &set, &cases).unwrap();
        assert!(on.iter().all(|p| p.record["warm_start"] == true));
    }

    /// PHY-34: the Case Setup digest changes when a setup file changes or the mesh is
    /// rewritten, and not for what running the case writes (results, time folders, logs,
    /// startFrom, decomposeParDict); a study's cases with another digest (or none) are out of
    /// date.
    #[test]
    fn test_phy_34_case_setup_digest_and_out_of_date_cases() {
        let tmp = crate::study_results::TestDir::new();
        let base = tmp.path().join("case");
        for d in ["0", "constant/polyMesh", "system"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        std::fs::write(base.join("0/U"), "internalField uniform (10 0 0);\n").unwrap();
        std::fs::write(base.join("constant/polyMesh/points"), "(0 0 0)\n").unwrap();
        std::fs::write(
            base.join("system/controlDict"),
            "application simpleFoam;\nstartFrom startTime;\nendTime 500;\n",
        )
        .unwrap();
        std::fs::write(
            base.join("system/fvSchemes"),
            "ddtSchemes { default steadyState; }\n",
        )
        .unwrap();
        assert_eq!(case_setup_digest(&tmp.path().join("none")), None);
        let first = case_setup_digest(&base).unwrap();
        // Running the case: results, a time folder, a log, a resume and a parallel run.
        std::fs::create_dir_all(base.join("100")).unwrap();
        std::fs::write(base.join("100/U"), "x").unwrap();
        std::fs::create_dir_all(base.join("postProcessing/fc/0")).unwrap();
        std::fs::write(base.join("log.simpleFoam"), "x").unwrap();
        std::fs::write(
            base.join("system/decomposeParDict"),
            "numberOfSubdomains 4;\n",
        )
        .unwrap();
        std::fs::write(
            base.join("system/controlDict"),
            "application simpleFoam;\nstartFrom       latestTime;\nendTime 500;\n",
        )
        .unwrap();
        assert_eq!(case_setup_digest(&base).unwrap(), first);
        // A setup change.
        std::fs::write(
            base.join("system/fvSchemes"),
            "ddtSchemes { default Euler; }\n",
        )
        .unwrap();
        let second = case_setup_digest(&base).unwrap();
        assert_ne!(second, first);
        // A new mesh (same name, another length).
        std::fs::write(base.join("constant/polyMesh/points"), "(0 0 0)\n(1 0 0)\n").unwrap();
        assert_ne!(case_setup_digest(&base).unwrap(), second);

        let study = tmp.path().join("p.study");
        for (folder, digest) in [
            ("case-001", Some(&first)),
            ("case-002", Some(&second)),
            ("case-003", None),
        ] {
            std::fs::create_dir_all(study.join(folder)).unwrap();
            let mut record = serde_json::json!({"parameters": {"alpha": 1.0}});
            if let Some(d) = digest {
                record[CASE_SETUP_KEY] = serde_json::json!(d);
            }
            std::fs::write(study.join(folder).join(CASE_RECORD), record.to_string()).unwrap();
        }
        let existing = existing_study(&study).unwrap();
        assert_eq!(existing.out_of_date(&second), vec!["case-001", "case-003"]);
        let results = crate::study_results::read_study(&study).unwrap();
        assert_eq!(
            results.out_of_date(),
            Vec::<&str>::new(),
            "no current digest: none flagged"
        );
        let results = crate::study_results::StudyResults {
            current_case_setup: Some(second.clone()),
            ..results
        };
        assert_eq!(results.out_of_date(), vec!["case-001", "case-003"]);
    }

    /// PHY-25 / PHY-29: a study of 5 flap angles. Without a hinge the flap is refused with the
    /// fix; with one, every case's flap surface is turned by its own angle about the hinge
    /// (measured from the written surface within 0.01 degrees), its copied mesh is removed so
    /// the run meshes it again, its meshing settings are the base case's byte for byte, and its
    /// record holds its flap angle.
    #[test]
    fn test_phy_29_five_flap_angles_turn_each_case_and_remesh() {
        let root = crate::study_results::TestDir::new();
        let base = root.path().join("case");
        std::fs::create_dir_all(base.join("constant/triSurface")).unwrap();
        std::fs::create_dir_all(base.join("constant/polyMesh")).unwrap();
        std::fs::create_dir_all(base.join("system")).unwrap();
        std::fs::write(
            base.join("system/snappyHexMeshDict"),
            "castellatedMesh true;\n",
        )
        .unwrap();
        let mut stl = "solid wing\n".to_string();
        facet(
            &mut stl,
            [[0.0, 0.0, 0.0], [0.7, 0.0, 0.0], [0.7, 1.0, 0.0]],
        );
        stl.push_str("endsolid wing\nsolid flap\n");
        facet(
            &mut stl,
            [[0.7, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
        );
        stl.push_str("endsolid flap\n");
        std::fs::write(base.join(meshing::control_surface::SURFACE_FILE), stl).unwrap();

        let mut set = ParameterSet::default();
        set.add(Parameter::new("flap", ParameterKind::Flap, 0.0))
            .unwrap();
        let matrix = StudyMatrix::FullFactorial {
            factors: vec![Factor::new("flap", &[0.0, 5.0, 10.0, 15.0, 20.0])],
        };
        let cases = matrix.cases(&set).unwrap();
        let refused = parameter_blocker(&set, &cases).unwrap();
        assert!(refused.contains("Set hinge"), "{refused}");

        set.parameters[0].hinge = Some(Hinge {
            patch: "flap".into(),
            point_m: [0.7, 0.0, 0.0],
            axis: [0.0, 1.0, 0.0],
            ..Hinge::new("")
        });
        assert_eq!(parameter_blocker(&set, &cases), None);
        let dir = root.path().join("p.study");
        let planned = plan(&dir, &set, &cases).unwrap();
        assert_eq!(planned.len(), 5);
        for p in &planned {
            copy_tree(&base, &p.dir);
        }
        let finish: Vec<FinishCase> = planned
            .iter()
            .map(|p| {
                (
                    p.dir.clone(),
                    p.combination.clone(),
                    p.record.clone(),
                    p.deflections.clone(),
                )
            })
            .collect();
        finish_cases(&finish, None).unwrap();
        for (p, angle) in planned.iter().zip([0.0, 5.0, 10.0, 15.0, 20.0]) {
            let text = std::fs::read_to_string(p.dir.join(meshing::control_surface::SURFACE_FILE))
                .unwrap();
            // The flap's trailing-edge point at y = 0 is the second vertex of the flap facet.
            let flap = text.split("solid flap").nth(1).unwrap();
            let v: Vec<[f64; 3]> = flap
                .lines()
                .filter_map(|l| l.trim().strip_prefix("vertex "))
                .map(|v| {
                    let n: Vec<f64> = v.split_whitespace().map(|t| t.parse().unwrap()).collect();
                    [n[0], n[1], n[2]]
                })
                .collect();
            assert!(text.contains("solid wing\n"));
            assert!(
                text.contains("    vertex 0.7 1 0\n"),
                "the wing is unchanged"
            );
            let measured = (-v[1][2]).atan2(v[1][0] - 0.7).to_degrees();
            assert!((measured - angle).abs() < 0.01, "{angle}: {measured}");
            assert!(!p.dir.join("constant/polyMesh").exists());
            assert_eq!(
                std::fs::read(p.dir.join("system/snappyHexMeshDict")).unwrap(),
                std::fs::read(base.join("system/snappyHexMeshDict")).unwrap()
            );
            let record: serde_json::Value =
                serde_json::from_slice(&std::fs::read(p.dir.join(CASE_RECORD)).unwrap()).unwrap();
            assert_eq!(record["parameters"]["flap"], angle);
        }
    }

    /// ADV-22: a blade pitch of 2 degrees on a 3-blade rotor is three deflections of 2 degrees,
    /// one per blade patch (`blade1` to `blade3`), each about the first blade's pitch axis turned
    /// 120 degrees about the rotor axis; a rotor axis with no direction is refused with the fix.
    #[test]
    fn test_adv_22_blade_pitch_makes_one_deflection_per_blade() {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("pitch", ParameterKind::BladePitch, 2.0))
            .unwrap();
        let mut hinge = Hinge::new("blade");
        hinge.blades = 3;
        hinge.axis = [1.0, 0.0, 0.0];
        set.parameters[0].hinge = Some(hinge);
        let matrix = StudyMatrix::FullFactorial {
            factors: vec![Factor::new("pitch", &[0.0, 2.0])],
        };
        let cases = matrix.cases(&set).unwrap();
        assert_eq!(parameter_blocker(&set, &cases), None);
        let moves = deflections(&set, &cases[1]);
        assert_eq!(moves.len(), 3);
        let patches: Vec<&str> = moves.iter().map(|(h, _)| h.patch.as_str()).collect();
        assert_eq!(patches, ["blade1", "blade2", "blade3"]);
        assert!(moves.iter().all(|(_, deg)| *deg == 2.0));
        let (c, s) = (120f64.to_radians().cos(), 120f64.to_radians().sin());
        let second = moves[1].0.direction;
        assert!((second[0] - c).abs() < 1e-12 && (second[1] - s).abs() < 1e-12);
        set.parameters[0].hinge.as_mut().unwrap().rotor_axis = [0.0; 3];
        let refused = parameter_blocker(&set, &cases).unwrap();
        assert!(refused.contains("rotor axis"), "{refused}");
    }
}
