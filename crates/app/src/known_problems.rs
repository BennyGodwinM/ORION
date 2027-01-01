//! FAA-06: the list of result-affecting problems. A result-affecting problem is a defect that
//! can change a computed result without an error message. Each entry names the versions it
//! affects (`introduced` up to, not including, `fixed`), the affected functions and a
//! workaround. When a project is opened whose runs were made by an affected version, the
//! application warns the user and names each problem.
//!
//! The published list is `resources/result-affecting-problems.json` (also in
//! `docs/result-affecting-problems.md`). The list ships with the application so the check works
//! with the network off.

use run_control::history::RunRecord;
use serde::Deserialize;

/// The list that ships with this build.
pub const BUNDLED: &str = include_str!("../resources/result-affecting-problems.json");

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Problem {
    pub id: String,
    pub title: String,
    /// The first affected ORION version.
    pub introduced: String,
    /// The first version that no longer has the problem; absent when it is not fixed yet.
    #[serde(default)]
    pub fixed: Option<String>,
    pub functions: Vec<String>,
    pub workaround: String,
}

/// `major.minor.patch` of a version text (`0.1.0`, `v0.2.1-rc1`); `None` when it has no three
/// numbers.
fn parse(version: &str) -> Option<(u32, u32, u32)> {
    let core = version.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let triple = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(triple)
}

impl Problem {
    /// Whether a result made by ORION `version` is affected. A version that cannot be read is
    /// not judged affected.
    pub fn affects(&self, version: &str) -> bool {
        let (Some(v), Some(from)) = (parse(version), parse(&self.introduced)) else {
            return false;
        };
        let before_fix = self
            .fixed
            .as_deref()
            .and_then(parse)
            .is_none_or(|fixed| v < fixed);
        v >= from && before_fix
    }

    fn warning(&self, version: &str, run_ids: &[&str]) -> String {
        let fixed = match &self.fixed {
            Some(f) => ui_text::tr!("known_problems.fixed_in", f = f),
            None => ui_text::tr!("known_problems.not_fixed_yet").to_string(),
        };
        ui_text::tr!(
            "known_problems.run_of_this_project_was_made",
            run_ids = run_ids.join(", "),
            version = version,
            title = self.title,
            id = self.id,
            fixed = fixed,
            functions = self.functions.join(", "),
            workaround = self.workaround
        )
    }
}

/// The bundled list. A list that cannot be read is an error naming the problem: a broken list
/// must not look like "no problems".
pub fn bundled() -> Result<Vec<Problem>, String> {
    serde_json::from_str(BUNDLED).map_err(|e| {
        ui_text::tr!(
            "known_problems.the_list_of_result_affecting_problems",
            e = e
        )
    })
}

/// One warning per problem that affects a run in `runs`, naming the problem, its functions and
/// its workaround. Runs with no recorded version are not judged.
pub fn warnings(problems: &[Problem], runs: &[RunRecord]) -> Vec<String> {
    let mut out = Vec::new();
    for problem in problems {
        let mut by_version: Vec<(&str, Vec<&str>)> = Vec::new();
        for run in runs {
            let Some(version) = run.summary.orion_version.as_deref() else {
                continue;
            };
            if !problem.affects(version) {
                continue;
            }
            match by_version.iter_mut().find(|(v, _)| *v == version) {
                Some((_, ids)) => ids.push(run.id.as_str()),
                None => by_version.push((version, vec![run.id.as_str()])),
            }
        }
        for (version, ids) in by_version {
            out.push(problem.warning(version, &ids));
        }
    }
    out
}

/// The warnings for the project `name` in `dir`, from its run history; empty when it has none.
pub fn project_warnings(dir: &std::path::Path, name: &str, problems: &[Problem]) -> Vec<String> {
    run_control::history::RunHistory::load(&dir.join(format!("{name}.runs.json")))
        .map(|h| warnings(problems, &h.records))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use run_control::history::{RunSource, RunStatusRecord, RunSummary};

    fn run(id: &str, version: Option<&str>) -> RunRecord {
        RunRecord {
            id: id.into(),
            started_at: "2026-12-17T10:00:00Z".into(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: None,
            locked: false,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: RunSummary {
                orion_version: version.map(str::to_string),
                ..Default::default()
            },
            inputs: None,
        }
    }

    fn test_entry() -> Problem {
        Problem {
            id: "RAP-0001".into(),
            title: "Test entry: moment reference point ignored".into(),
            introduced: "0.1.0".into(),
            fixed: Some("0.2.0".into()),
            functions: vec!["force and moment integration".into()],
            workaround: "Set the reference point in forceCoeffs by hand.".into(),
        }
    }

    /// FAA-06: a test entry that names version 0.1.0 makes a warning appear for a project with
    /// results from 0.1.0 (naming the problem, the functions and the workaround); a project
    /// from an unaffected version, and one with no recorded version, show none.
    #[test]
    fn test_faa_06_entry_for_0_1_0_warns_only_for_projects_from_0_1_0() {
        let entry = [test_entry()];
        let w = warnings(
            &entry,
            &[run("run-1", Some("0.1.0")), run("run-2", Some("0.1.0"))],
        );
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("run-1, run-2"), "{}", w[0]);
        assert!(w[0].contains("moment reference point ignored"));
        assert!(w[0].contains("force and moment integration"));
        assert!(w[0].contains("Workaround: Set the reference point"));
        assert!(w[0].contains("fixed in 0.2.0"));
        assert!(warnings(&entry, &[run("run-3", Some("0.2.0"))]).is_empty());
        assert!(warnings(&entry, &[run("run-4", Some("0.0.9"))]).is_empty());
        assert!(warnings(&entry, &[run("run-5", None)]).is_empty());
        // Not fixed yet: every later version is affected.
        let open = Problem {
            fixed: None,
            ..test_entry()
        };
        assert!(open.affects("v0.9.3-rc1"));
        assert!(!open.affects("not a version"));
    }

    /// FAA-06: opening a project reads its run history: a project from 0.1.0 is warned, one from
    /// 0.2.0 is not.
    #[test]
    fn test_faa_06_project_warnings_come_from_the_run_history() {
        let tmp = crate::study_results::TestDir::new();
        let write = |name: &str, version: &str| {
            run_control::history::RunHistory {
                records: vec![run("run-1", Some(version))],
            }
            .save(&tmp.path().join(format!("{name}.runs.json")))
            .unwrap();
        };
        write("old", "0.1.0");
        write("new", "0.2.0");
        let entry = [test_entry()];
        assert_eq!(project_warnings(tmp.path(), "old", &entry).len(), 1);
        assert!(project_warnings(tmp.path(), "new", &entry).is_empty());
        assert!(project_warnings(tmp.path(), "none", &entry).is_empty());
    }

    /// FAA-06: the list that ships with this build reads, and has no entry without a workaround
    /// or an affected function.
    #[test]
    fn test_faa_06_bundled_list_reads_and_entries_are_complete() {
        let list = bundled().unwrap();
        for p in &list {
            assert!(
                !p.functions.is_empty() && !p.workaround.trim().is_empty(),
                "{}",
                p.id
            );
        }
        assert!(bundled().is_ok());
    }
}
