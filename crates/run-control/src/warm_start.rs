//! PHY-33: the warm-start option of a study. A case whose record (`study_case.json`) asks for it
//! starts from the nearest case of its study that has completed, instead of from the uniform
//! inflow: before the case runs, its `system/fvSolution` is given the PHY-17 marker that makes
//! the run map that case's latest solution onto it (`mapFields -consistent`).
//!
//! "Nearest" is the smallest distance in parameter space, each parameter scaled by its range
//! over the study so that degrees and metres per second weigh alike (a parameter with one value
//! over the study does not count); a tie goes to the lower case folder. "Completed" is a case
//! that ran to convergence or to its end time: `sweep::run_one_case` leaves
//! [`COMPLETE_MARKER`] in it, and removes the marker when the case runs again. Mapping with
//! `-consistent` needs the same mesh, so only a case that, like the nearest one, uses the
//! study's shared mesh (PHY-30) is warm-started; any other case starts cold, and its record
//! says why.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A case folder's record of its parameter values and options.
pub const STUDY_CASE_RECORD: &str = "study_case.json";
/// Left in a case folder when its run ended without failing.
pub const COMPLETE_MARKER: &str = ".orion-run-complete";
/// The record key the study sets to ask for a warm start.
pub const WARM_START_KEY: &str = "warm_start";
/// The record key `prepare` writes: the folder the case started from, or why it started cold.
pub const WARM_START_RESULT_KEY: &str = "warm_start_result";

pub fn mark_complete(dir: &Path) -> std::io::Result<()> {
    std::fs::write(dir.join(COMPLETE_MARKER), "complete\n")
}

pub fn clear_complete(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(COMPLETE_MARKER));
}

pub fn is_complete(dir: &Path) -> bool {
    dir.join(COMPLETE_MARKER).is_file()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub folder: String,
    pub parameters: BTreeMap<String, f64>,
}

/// The distance between two parameter sets, each parameter scaled by `ranges` (parameters whose
/// range is 0 or that one side lacks are left out).
fn distance(
    a: &BTreeMap<String, f64>,
    b: &BTreeMap<String, f64>,
    ranges: &BTreeMap<String, f64>,
) -> f64 {
    a.iter()
        .filter_map(|(name, x)| {
            let range = *ranges.get(name).filter(|r| **r > 0.0)?;
            Some(((x - b.get(name)?) / range).powi(2))
        })
        .sum::<f64>()
        .sqrt()
}

/// The candidate nearest `target` (ties: the lower folder name).
pub fn nearest<'a>(
    target: &BTreeMap<String, f64>,
    candidates: &'a [Candidate],
    ranges: &BTreeMap<String, f64>,
) -> Option<&'a Candidate> {
    candidates.iter().min_by(|x, y| {
        distance(target, &x.parameters, ranges)
            .total_cmp(&distance(target, &y.parameters, ranges))
            .then_with(|| x.folder.cmp(&y.folder))
    })
}

fn read_record(dir: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(dir.join(STUDY_CASE_RECORD)).ok()?).ok()
}

fn parameters_of(record: &serde_json::Value) -> Option<BTreeMap<String, f64>> {
    serde_json::from_value(record.get("parameters")?.clone()).ok()
}

fn shares_mesh(record: &serde_json::Value) -> bool {
    record.pointer("/mesh/shared").is_some()
}

fn is_case_folder(name: &str) -> bool {
    name.strip_prefix("case-")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Rewrites `fvSolution`'s initial-conditions marker to map from `source`.
fn set_map_marker(case_dir: &Path, source: &Path) -> Result<(), String> {
    use case_writer::initial_conditions::{marker, InitialCondition, MAP_MARKER_PREFIX};
    let path = case_dir.join("system/fvSolution");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "system/fvSolution could not be read for the warm start ({}). Check the case \
             folder, then run the case again.",
            e.kind()
        )
    })?;
    let mut kept: Vec<&str> = text
        .lines()
        .filter(|l| {
            let l = l.trim();
            !(l.starts_with(MAP_MARKER_PREFIX)
                || l == case_writer::initial_conditions::POTENTIAL_FLOW_MARKER)
        })
        .collect();
    while kept.last().is_some_and(|l| l.trim().is_empty()) {
        kept.pop();
    }
    let new = format!(
        "{}\n{}",
        kept.join("\n"),
        marker(InitialCondition::MapFromPrevious, Some(source))
    );
    std::fs::write(&path, new).map_err(|e| {
        format!(
            "system/fvSolution could not be written for the warm start ({}). Check the case \
             folder is writable, then run the case again.",
            e.kind()
        )
    })
}

/// What to do before the case in `case_dir` runs: if its record asks for a warm start, picks the
/// nearest completed case of the study and sets the case to map from it. The record gets
/// [`WARM_START_RESULT_KEY`] (the folder it started from, or why it started cold). `Ok(None)`
/// when the case does not ask; `Ok(Some(text))` is the same result as text.
pub fn prepare(case_dir: &Path) -> Result<Option<String>, String> {
    let Some(mut record) = read_record(case_dir) else {
        return Ok(None);
    };
    if record.get(WARM_START_KEY) != Some(&serde_json::Value::Bool(true)) {
        return Ok(None);
    }
    let own = case_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cold = |record: &mut serde_json::Value, why: String| -> Result<Option<String>, String> {
        record[WARM_START_RESULT_KEY] = serde_json::Value::String(why.clone());
        let _ = std::fs::write(case_dir.join(STUDY_CASE_RECORD), record.to_string());
        Ok(Some(why))
    };
    let Some(study) = case_dir.parent() else {
        return cold(
            &mut record,
            "Cold start: the case is not in a study.".into(),
        );
    };
    let Some(target) = parameters_of(&record) else {
        return cold(
            &mut record,
            "Cold start: the case's parameter values are unknown.".into(),
        );
    };
    if !shares_mesh(&record) {
        return cold(
            &mut record,
            "Cold start: the study's cases do not share one mesh (a control surface changes \
             the geometry), so a solution cannot be mapped between them."
                .into(),
        );
    }
    let mut all = vec![target.clone()];
    let mut candidates = Vec::new();
    for entry in std::fs::read_dir(study).map_err(|e| {
        format!(
            "The study folder could not be read for the warm start ({}). Run the case again.",
            e.kind()
        )
    })? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_case_folder(&name) || !entry.path().is_dir() || name == own {
            continue;
        }
        let Some(other) = read_record(&entry.path()) else {
            continue;
        };
        let Some(values) = parameters_of(&other) else {
            continue;
        };
        all.push(values.clone());
        if is_complete(&entry.path()) && shares_mesh(&other) {
            candidates.push(Candidate {
                folder: name,
                parameters: values,
            });
        }
    }
    let mut ranges: BTreeMap<String, f64> = BTreeMap::new();
    for name in target.keys() {
        let values: Vec<f64> = all.iter().filter_map(|p| p.get(name).copied()).collect();
        let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
        let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        ranges.insert(name.clone(), max - min);
    }
    let Some(best) = nearest(&target, &candidates, &ranges) else {
        return cold(
            &mut record,
            "Cold start: no case of the study has completed yet.".into(),
        );
    };
    set_map_marker(case_dir, &study.join(&best.folder))?;
    let text = format!("Warm start from {}.", best.folder);
    record[WARM_START_RESULT_KEY] = serde_json::Value::String(text.clone());
    let _ = std::fs::write(case_dir.join(STUDY_CASE_RECORD), record.to_string());
    Ok(Some(text))
}

/// The folder a warm-started case maps from, as the case's `fvSolution` names it.
pub fn mapped_from(case_dir: &Path) -> Option<PathBuf> {
    match case_writer::initial_conditions::from_case(case_dir) {
        (case_writer::initial_conditions::InitialCondition::MapFromPrevious, source) => source,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, f64)]) -> BTreeMap<String, f64> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orion-warm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A study with five alpha cases (0, 2, 4, 6, 8 degrees) on one shared mesh, each with a
    /// record and an fvSolution; `done` lists the folders that have completed.
    fn study(name: &str, warm: bool, done: &[&str]) -> PathBuf {
        let dir = temp(name);
        for (i, alpha) in [0.0, 2.0, 4.0, 6.0, 8.0].iter().enumerate() {
            let folder = format!("case-{:03}", i + 1);
            let case = dir.join(&folder);
            std::fs::create_dir_all(case.join("system")).unwrap();
            std::fs::write(
                case.join("system/fvSolution"),
                "FoamFile {}\nsolvers {}\n// ORION: initial conditions: potential flow\n",
            )
            .unwrap();
            std::fs::write(
                case.join(STUDY_CASE_RECORD),
                serde_json::json!({
                    "folder": folder,
                    "parameters": {"alpha": alpha, "speed": 10.0},
                    "warm_start": warm,
                    "mesh": {"shared": "../shared-polyMesh"},
                })
                .to_string(),
            )
            .unwrap();
            if done.contains(&folder.as_str()) {
                mark_complete(&case).unwrap();
            }
        }
        dir
    }

    #[test]
    fn test_phy_33_nearest_scales_each_parameter_by_its_range() {
        let ranges = map(&[("alpha", 10.0), ("speed", 100.0), ("flat", 0.0)]);
        let c = |f: &str, a: f64, s: f64| Candidate {
            folder: f.into(),
            parameters: map(&[("alpha", a), ("speed", s), ("flat", 1.0)]),
        };
        let candidates = [c("case-001", 0.0, 50.0), c("case-002", 9.0, 50.0)];
        // 4 degrees is 0.4 of the range from case 1 and 0.5 from case 2.
        let near = nearest(
            &map(&[("alpha", 4.0), ("speed", 50.0)]),
            &candidates,
            &ranges,
        );
        assert_eq!(near.unwrap().folder, "case-001");
        // A tie goes to the lower folder.
        let tie = nearest(
            &map(&[("alpha", 4.5), ("speed", 50.0)]),
            &candidates,
            &ranges,
        );
        assert_eq!(tie.unwrap().folder, "case-001");
        assert!(nearest(&map(&[]), &[], &ranges).is_none());
    }

    #[test]
    fn test_phy_33_a_case_maps_from_the_nearest_completed_case() {
        let dir = study("nearest", true, &["case-001", "case-005"]);
        // Case 4 (6 degrees) is nearer case 5 (8) than case 1 (0), and case 3 (4), nearer
        // still, has not completed.
        let note = prepare(&dir.join("case-004")).unwrap().unwrap();
        assert_eq!(note, "Warm start from case-005.");
        let fv = std::fs::read_to_string(dir.join("case-004/system/fvSolution")).unwrap();
        assert_eq!(fv.matches("ORION: initial conditions").count(), 1, "{fv}");
        assert_eq!(
            mapped_from(&dir.join("case-004")),
            Some(dir.join("case-005")),
            "{fv}"
        );
        let record = read_record(&dir.join("case-004")).unwrap();
        assert_eq!(record[WARM_START_RESULT_KEY], "Warm start from case-005.");
        // The case's own earlier marker is replaced, not stacked.
        assert!(!fv.contains("potential flow"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_phy_33_without_a_completed_case_or_a_shared_mesh_it_starts_cold() {
        let dir = study("cold", true, &[]);
        let note = prepare(&dir.join("case-001")).unwrap().unwrap();
        assert!(
            note.contains("no case of the study has completed"),
            "{note}"
        );
        assert!(mapped_from(&dir.join("case-001")).is_none());
        let _ = std::fs::remove_dir_all(&dir);

        let dir = study("nomesh", true, &["case-002"]);
        let mut record = read_record(&dir.join("case-001")).unwrap();
        record.as_object_mut().unwrap().remove("mesh");
        std::fs::write(
            dir.join("case-001").join(STUDY_CASE_RECORD),
            record.to_string(),
        )
        .unwrap();
        let note = prepare(&dir.join("case-001")).unwrap().unwrap();
        assert!(note.contains("do not share one mesh"), "{note}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_phy_33_a_case_that_does_not_ask_is_left_alone() {
        let dir = study("off", false, &["case-001"]);
        let before = std::fs::read_to_string(dir.join("case-002/system/fvSolution")).unwrap();
        assert_eq!(prepare(&dir.join("case-002")).unwrap(), None);
        assert_eq!(
            std::fs::read_to_string(dir.join("case-002/system/fvSolution")).unwrap(),
            before
        );
        // A folder with no record at all is not a study case.
        assert_eq!(prepare(&dir).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_phy_33_the_complete_marker_comes_and_goes() {
        let dir = temp("marker");
        assert!(!is_complete(&dir));
        mark_complete(&dir).unwrap();
        assert!(is_complete(&dir));
        clear_complete(&dir);
        assert!(!is_complete(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
