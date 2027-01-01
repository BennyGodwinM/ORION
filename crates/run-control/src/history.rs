//! TOR-04-5XAwmFI: one Run History shared by interactive and headless runs. Persisted as a
//! single JSON array (not an append-only log) via `project_store::atomic_write`, since a run's
//! status is updated in place as it progresses (Running → Converged/Finished/Failed/Stopped).

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunStatusRecord {
    Running,
    Converged,
    Finished,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunSource {
    Interactive,
    /// Names the sweep script that started it (e.g. `"sweep.toml"`).
    Headless(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: String,
    /// RFC3339.
    pub started_at: String,
    pub status: RunStatusRecord,
    pub source: RunSource,
    /// Where this run's full solver log was written — `None` until the run finishes.
    pub log_path: Option<PathBuf>,
    /// TOR-08-HqCeiax: a locked run refuses Re-run and Delete. Persisted with the history;
    /// histories written before locking existed read as unlocked.
    #[serde(default)]
    pub locked: bool,
    /// TOR-04-5XAwmFI: the case directory this run solved — an interactive run's case, or a
    /// headless sweep's own case variant. Its log is opened only from inside this directory.
    /// Histories written before this field existed read as `None`.
    #[serde(default)]
    pub case_dir: Option<PathBuf>,
    /// The solver iteration the run ended at (for a converged run, the iteration convergence
    /// was reached) — S-05's "Run N · Converged at iteration N" line. Histories written
    /// before this field existed, and runs that never iterated, read as `None`.
    #[serde(default)]
    pub final_iteration: Option<u32>,
    /// REL-11: while the run is Running, the solver process it waits on (kept running when the
    /// app stops) — what the next start of the app reconnects to. Cleared once the run ends.
    /// Histories written before this field existed read as `None`.
    #[serde(default)]
    pub solver_process: Option<SolverProcessRecord>,
    /// PRJ-05: the solver, mesh size, duration and final residuals, filled in when the run
    /// ends. Histories written before this field existed read as an empty summary.
    #[serde(default)]
    pub summary: RunSummary,
    /// PHY-39: the exact inputs the run started from (stored in the project's snapshot store)
    /// and the change-history entry the project was at. Histories written before this field
    /// existed, and runs whose inputs could not be stored, read as `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<crate::run_inputs::RunInputs>,
}

/// PRJ-05: what a finished run is remembered by besides its status.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    /// The solver command, e.g. `simpleFoam` or `foamRun -solver incompressibleFluid`.
    #[serde(default)]
    pub solver: Option<String>,
    /// The mesh's cell count when the run started.
    #[serde(default)]
    pub mesh_cells: Option<u64>,
    /// Wall-clock seconds from the start to the end of the run.
    #[serde(default)]
    pub duration_s: Option<u64>,
    /// Each field's last residual in the solver log.
    #[serde(default)]
    pub final_residuals: std::collections::BTreeMap<String, f64>,
    /// FAA-06: the ORION version that ended the run, so a later release's list of
    /// result-affecting problems can be checked against the project's results. Runs made before
    /// this field existed read as `None` (their version is not known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orion_version: Option<String>,
}

impl RunSummary {
    /// `1 h 02 min`, `3 min 05 s`, `42 s`; empty when unknown.
    pub fn duration_text(&self) -> String {
        let Some(s) = self.duration_s else {
            return String::new();
        };
        if s >= 3600 {
            ui_text::tr!(
                "run_control.history.h_min",
                s = s / 3600,
                s2 = format!("{:02}", (s % 3600) / 60)
            )
        } else if s >= 60 {
            ui_text::tr!(
                "run_control.history.min_s",
                s = s / 60,
                s2 = format!("{:02}", s % 60)
            )
        } else {
            format!("{s} s")
        }
    }

    /// Every final residual, `Ux 1.20e-6, p 3.40e-5`.
    pub fn residuals_text(&self) -> String {
        self.final_residuals
            .iter()
            .map(|(field, value)| format!("{field} {value:.2e}"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The largest final residual, for a narrow table column.
    pub fn largest_residual_text(&self) -> String {
        self.final_residuals
            .iter()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(field, value)| format!("{field} {value:.2e}"))
            .unwrap_or_default()
    }

    /// The last residual of each field in `samples` (a field missing from the last sample keeps
    /// its last reported value).
    pub fn final_residuals_of(
        samples: &[crate::residual::ResidualSample],
    ) -> std::collections::BTreeMap<String, f64> {
        let mut out = std::collections::BTreeMap::new();
        for sample in samples {
            for (field, value) in &sample.fields {
                out.insert(field.clone(), *value);
            }
        }
        out
    }
}

impl RunSummary {
    /// PRJ-05: the summary of a run from its solver log (the solver from OpenFOAM's
    /// `Exec   : <solver> <args>` banner line, minus `-case`/`-parallel` and their values, and
    /// the last residual of each field), the case's mesh and the run's start and end times.
    pub fn from_log(log_text: &str, case_dir: &Path, started_at: &str, ended_at: &str) -> Self {
        let lines: Vec<String> = log_text.lines().map(str::to_string).collect();
        let mut accumulator = crate::residual::ResidualAccumulator::default();
        let mut samples = accumulator.feed(&lines);
        samples.extend(accumulator.finish());
        Self {
            solver: solver_from_log(log_text),
            mesh_cells: read_mesh_cell_count(case_dir),
            duration_s: seconds_between(started_at, ended_at),
            final_residuals: Self::final_residuals_of(&samples),
            orion_version: Some(crate::export_provenance::ORION_VERSION.to_string()),
        }
    }
}

/// Utilities a run's log can hold before or after the solver (a parallel run's log starts
/// with `decomposePar`'s banner and ends with `reconstructPar`'s): never the run's solver.
const NOT_A_SOLVER: &[&str] = &[
    "decomposePar",
    "reconstructPar",
    "reconstructParMesh",
    "redistributePar",
    "foamDictionary",
    "checkMesh",
    "renumberMesh",
    "setFields",
    "mapFields",
    "postProcess",
    "foamToVTK",
];

/// The solver command from a log's `Exec   :` line, without the case path or `-parallel`.
/// The first `Exec` line that is not a utility such as `decomposePar` wins; a log with only
/// utility lines gives the first of them.
pub fn solver_from_log(log_text: &str) -> Option<String> {
    let commands: Vec<&str> = log_text
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("Exec"))
        .filter_map(|l| l.trim_start().strip_prefix(':'))
        .map(str::trim)
        .collect();
    let command = commands
        .iter()
        .find(|c| {
            c.split_whitespace()
                .next()
                .is_some_and(|w| !NOT_A_SOLVER.contains(&w))
        })
        .or(commands.first())?;
    let mut words = command.split_whitespace();
    let mut kept = Vec::new();
    while let Some(word) = words.next() {
        match word {
            // The case path may hold spaces (a project named "Q4 check" showed as
            // "simpleFoam check.case"): skip every word up to the next option.
            "-case" => {
                let mut rest = words.clone().peekable();
                while rest.peek().is_some_and(|w| !w.starts_with('-')) {
                    rest.next();
                    words.next();
                }
            }
            "-parallel" => {}
            w => kept.push(w),
        }
    }
    (!kept.is_empty()).then(|| kept.join(" "))
}

/// PRJ-05: the cell count from the `note "nPoints:… nCells:N …"` header OpenFOAM writes in
/// `constant/polyMesh/owner` (only the first few kilobytes are read).
pub fn read_mesh_cell_count(case_dir: &Path) -> Option<u64> {
    use std::io::Read;
    let file = std::fs::File::open(case_dir.join("constant/polyMesh/owner")).ok()?;
    let mut head = Vec::new();
    file.take(8192).read_to_end(&mut head).ok()?;
    let text = String::from_utf8_lossy(&head);
    let rest = text.split("nCells:").nth(1)?;
    let digits: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// PRJ-05: whole seconds from `start` to `end`, both RFC 3339 UTC timestamps as
/// `change_history::now_rfc3339` writes them (`2026-12-11T09:50:32Z`). `None` if either does
/// not parse or `end` is earlier.
pub fn seconds_between(start: &str, end: &str) -> Option<u64> {
    let a = rfc3339_utc_seconds(start)?;
    let b = rfc3339_utc_seconds(end)?;
    (b >= a).then(|| (b - a) as u64)
}

fn rfc3339_utc_seconds(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time = time.trim_end_matches('Z');
    let time = time.split(['+', '.']).next()?;
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from 1970-01-01 (Howard Hinnant's days_from_civil).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// REL-11: a detached solver process as the Run History keeps it (see
/// `wsl2_bridge::DetachedProcess`), with the run's core count (a parallel run reconstructs
/// once the reconnected solver ends).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolverProcessRecord {
    pub pid: u32,
    pub program: String,
    /// The solver's log file, as its path inside the WSL2 distribution.
    pub log: String,
    /// The file the solver's exit code is written to, as its path inside the distribution.
    pub exit_file: String,
    pub num_cores: u32,
}

impl SolverProcessRecord {
    pub fn new(process: &wsl2_bridge::DetachedProcess, num_cores: u32) -> Self {
        Self {
            pid: process.pid,
            program: process.program.clone(),
            log: process.files.log.clone(),
            exit_file: process.files.exit_file.clone(),
            num_cores,
        }
    }

    pub fn process(&self) -> wsl2_bridge::DetachedProcess {
        wsl2_bridge::DetachedProcess {
            pid: self.pid,
            program: self.program.clone(),
            files: wsl2_bridge::RunFiles {
                log: self.log.clone(),
                exit_file: self.exit_file.clone(),
            },
        }
    }
}

impl RunStatusRecord {
    /// The human text the Run History table shows for this status.
    pub fn label(&self) -> &'static str {
        match self {
            RunStatusRecord::Running => ui_text::tr!("run_control.history.running"),
            RunStatusRecord::Converged => ui_text::tr!("run_control.history.converged"),
            RunStatusRecord::Finished => ui_text::tr!("run_control.history.finished_not_converged"),
            RunStatusRecord::Failed => ui_text::tr!("run_control.history.failed"),
            RunStatusRecord::Stopped => ui_text::tr!("run_control.history.stopped"),
        }
    }
}

/// TOR-04-5XAwmFI: the one Run History file of project `name` in `project_dir` —
/// `<project_dir>/<name>.runs.json`. The GUI and a headless sweep naming the same project both
/// read and write exactly this file, so interactive and headless runs share one table.
pub fn history_file_for_project(project_dir: &Path, name: &str) -> PathBuf {
    project_dir.join(history_file_name(name))
}

/// `<name>.runs.json` — the Run History file name for project `name`.
pub fn history_file_name(name: &str) -> String {
    format!("{name}.runs.json")
}

impl RunRecord {
    /// This record's lock semantics, as `project_store::run_lock::Run`.
    pub fn lock_state(&self) -> project_store::run_lock::Run {
        project_store::run_lock::Run {
            id: self.id.clone(),
            locked: self.locked,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RunHistory {
    pub records: Vec<RunRecord>,
}

impl RunHistory {
    pub fn push(&mut self, record: RunRecord) {
        self.records.push(record);
    }

    pub fn update_status(&mut self, id: &str, status: RunStatusRecord, log_path: Option<PathBuf>) {
        if let Some(record) = self.records.iter_mut().find(|r| r.id == id) {
            record.status = status;
            if log_path.is_some() {
                record.log_path = log_path;
            }
        }
    }

    /// REL-11: records (or, with `None`, clears) the solver process run `id` waits on.
    pub fn set_solver_process(&mut self, id: &str, process: Option<SolverProcessRecord>) {
        if let Some(record) = self.records.iter_mut().find(|r| r.id == id) {
            record.solver_process = process;
        }
    }

    /// REL-11: the newest Running run of `case_dir` with a recorded solver process — the one a
    /// start of the app reconnects to.
    pub fn reattachable(&self, case_dir: &Path) -> Option<&RunRecord> {
        self.records.iter().rev().find(|r| {
            r.status == RunStatusRecord::Running
                && r.solver_process.is_some()
                && r.case_dir.as_deref() == Some(case_dir)
        })
    }

    /// Records the iteration run `id` ended at (see `RunRecord::final_iteration`).
    pub fn set_final_iteration(&mut self, id: &str, iteration: Option<u32>) {
        if let Some(record) = self.records.iter_mut().find(|r| r.id == id) {
            record.final_iteration = iteration;
        }
    }

    /// PRJ-05: records run `id`'s summary.
    pub fn set_summary(&mut self, id: &str, summary: RunSummary) {
        if let Some(record) = self.records.iter_mut().find(|r| r.id == id) {
            record.summary = summary;
        }
    }

    /// TOR-08-HqCeiax: sets run `id`'s lock flag. Returns `false` if no such run exists.
    /// (PRJ-12: the user locks or unlocks the results of a completed run.)
    pub fn set_locked(&mut self, id: &str, locked: bool) -> bool {
        match self.records.iter_mut().find(|r| r.id == id) {
            Some(record) => {
                record.locked = locked;
                true
            }
            None => false,
        }
    }

    /// TOR-08-HqCeiax: removes run `id` from the history — refused (nothing removed) when the
    /// run is locked. Removing an id that does not exist is a no-op.
    /// (PRJ-12: a locked run is kept.)
    pub fn delete(&mut self, id: &str) -> Result<(), project_store::run_lock::RunLockedError> {
        if let Some(record) = self.records.iter().find(|r| r.id == id) {
            record.lock_state().attempt_delete()?;
        }
        self.records.retain(|r| r.id != id);
        Ok(())
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        project_store::atomic_write::save_json(path, self)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        project_store::atomic_write::load_json(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_path(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-run-history-test-{label}-{}-{n}.json",
            std::process::id()
        ))
    }

    #[test]
    fn test_prj_05_duration_from_timestamps() {
        assert_eq!(
            seconds_between("2026-12-11T09:50:32Z", "2026-12-11T10:52:35Z"),
            Some(3723)
        );
        assert_eq!(
            seconds_between("2026-12-31T23:59:59Z", "2027-01-01T00:00:01Z"),
            Some(2)
        );
        assert_eq!(
            seconds_between("2024-02-28T00:00:00Z", "2024-03-01T00:00:00Z"),
            Some(2 * 86_400),
            "leap day counted"
        );
        assert_eq!(
            seconds_between("2026-12-11T10:00:00Z", "2026-12-11T09:00:00Z"),
            None
        );
        assert_eq!(seconds_between("yesterday", "2026-12-11T09:00:00Z"), None);
        let summary = RunSummary {
            duration_s: Some(3723),
            ..RunSummary::default()
        };
        assert_eq!(summary.duration_text(), "1 h 02 min");
    }

    #[test]
    fn test_prj_05_final_residuals_and_cell_count() {
        use crate::residual::ResidualSample;
        let samples = vec![
            ResidualSample {
                iteration: 1,
                fields: [("Ux".to_string(), 1.0), ("p".to_string(), 0.5)]
                    .into_iter()
                    .collect(),
                ..Default::default()
            },
            ResidualSample {
                iteration: 2,
                fields: [("Ux".to_string(), 2.5e-6)].into_iter().collect(),
                ..Default::default()
            },
        ];
        let summary = RunSummary {
            final_residuals: RunSummary::final_residuals_of(&samples),
            ..RunSummary::default()
        };
        assert_eq!(summary.residuals_text(), "Ux 2.50e-6, p 5.00e-1");
        assert_eq!(summary.largest_residual_text(), "p 5.00e-1");

        let dir = unique_path("cells");
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::write(
            dir.join("constant/polyMesh/owner"),
            "FoamFile\n{\n    note \"nPoints:1000  nCells:12225  nFaces:3000\";\n}\n",
        )
        .unwrap();
        assert_eq!(read_mesh_cell_count(&dir), Some(12225));
        assert_eq!(read_mesh_cell_count(&dir.join("missing")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solver_from_a_parallel_log_skips_decompose_par() {
        // A real parallel run's log (OpenFOAM v2406): decomposePar's banner comes first.
        let log = "Exec   : decomposePar -force -case /tmp/q.case\n\
                   Exec   : simpleFoam -parallel -case /tmp/q.case\n\
                   Exec   : reconstructPar -latestTime -case /tmp/q.case\n";
        assert_eq!(solver_from_log(log).as_deref(), Some("simpleFoam"));
        let only_utility = "Exec   : decomposePar -force\n";
        assert_eq!(
            solver_from_log(only_utility).as_deref(),
            Some("decomposePar -force")
        );
    }

    #[test]
    fn test_prj_05_summary_from_a_solver_log() {
        let log = "Exec   : foamRun -solver incompressibleFluid -case /mnt/c/x -parallel\n\
                   Time = 1\n\n\
                   smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.01, No Iterations 2\n\
                   GAMG:  Solving for p, Initial residual = 0.25, Final residual = 0.002, No Iterations 4\n\
                   Time = 2\n\n\
                   smoothSolver:  Solving for Ux, Initial residual = 0.125, Final residual = 0.001, No Iterations 2\n\
                   GAMG:  Solving for p, Initial residual = 0.0625, Final residual = 0.0002, No Iterations 4\n\
                   End\n";
        let dir = unique_path("summary-log");
        let summary =
            RunSummary::from_log(log, &dir, "2026-12-11T09:00:00Z", "2026-12-11T09:01:05Z");
        assert_eq!(
            summary.solver.as_deref(),
            Some("foamRun -solver incompressibleFluid")
        );
        assert_eq!(summary.duration_s, Some(65));
        assert_eq!(summary.mesh_cells, None);
        assert_eq!(summary.final_residuals.len(), 2, "{summary:?}");
        // The app plots each field's Initial residual (what `residualControl` checks); the last
        // iteration's values are kept.
        assert_eq!(summary.final_residuals["Ux"], 0.125);
        assert_eq!(summary.final_residuals["p"], 0.0625);
    }

    /// TOR-04-5XAwmFI: 2 headless runs and 1 interactive run all appear, each with its source.
    #[test]
    fn test_history_lists_interactive_and_headless_runs_with_source_and_log_path() {
        let mut history = RunHistory::default();
        history.push(RunRecord {
            inputs: None,
            id: "run-1".to_string(),
            started_at: "2026-11-17T09:14:00Z".to_string(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: Some(PathBuf::from("case/run-1.log")),
            locked: false,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        });
        history.push(RunRecord {
            inputs: None,
            id: "run-2".to_string(),
            started_at: "2026-11-16T23:01:00Z".to_string(),
            status: RunStatusRecord::Converged,
            source: RunSource::Headless("sweep.toml".to_string()),
            log_path: Some(PathBuf::from("case/run-2.log")),
            locked: false,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        });
        history.push(RunRecord {
            inputs: None,
            id: "run-3".to_string(),
            started_at: "2026-11-16T23:02:00Z".to_string(),
            status: RunStatusRecord::Converged,
            source: RunSource::Headless("sweep.toml".to_string()),
            log_path: Some(PathBuf::from("case/run-3.log")),
            locked: false,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        });

        assert_eq!(history.records.len(), 3);
        assert_eq!(history.records[0].source, RunSource::Interactive);
        assert_eq!(
            history.records[1].source,
            RunSource::Headless("sweep.toml".to_string())
        );
        assert!(history.records.iter().all(|r| r.log_path.is_some()));
    }

    /// Round-trips through `save`/`load` exactly, including an in-place status update.
    #[test]
    fn test_save_then_load_round_trips_records() {
        let path = unique_path("roundtrip");
        let mut history = RunHistory::default();
        history.push(RunRecord {
            inputs: None,
            id: "run-1".to_string(),
            started_at: "2026-11-17T09:14:00Z".to_string(),
            status: RunStatusRecord::Running,
            source: RunSource::Interactive,
            log_path: None,
            locked: true,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        });
        history.update_status(
            "run-1",
            RunStatusRecord::Converged,
            Some(PathBuf::from("case/run-1.log")),
        );
        history.save(&path).unwrap();

        let loaded = RunHistory::load(&path).unwrap();
        assert_eq!(loaded, history);
        assert_eq!(loaded.records[0].status, RunStatusRecord::Converged);
        assert!(loaded.records[0].locked, "the lock flag must persist");

        let _ = std::fs::remove_file(&path);
    }

    /// TOR-08-HqCeiax: a locked run is not deleted; an unlocked one is.
    /// PRJ-12: a locked run is not deleted.
    #[test]
    fn test_delete_refuses_locked_run() {
        let mut history = RunHistory::default();
        history.push(RunRecord {
            inputs: None,
            id: "run-1".to_string(),
            started_at: "2026-11-17T09:14:00Z".to_string(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: None,
            locked: false,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        });
        assert!(history.set_locked("run-1", true));
        assert_eq!(
            history.delete("run-1").unwrap_err().to_string(),
            "this run is locked"
        );
        assert_eq!(history.records.len(), 1);
        history.set_locked("run-1", false);
        assert_eq!(history.delete("run-1"), Ok(()));
        assert!(history.records.is_empty());
    }

    /// A history written before the lock flag existed still loads, as unlocked.
    #[test]
    fn test_history_without_lock_field_loads_unlocked() {
        let json = r#"{"records":[{"id":"run-1","started_at":"x","status":"Converged","source":"Interactive","log_path":null}]}"#;
        let history: RunHistory = serde_json::from_str(json).unwrap();
        assert!(!history.records[0].locked);
    }

    #[test]
    fn a_case_path_with_a_space_is_not_part_of_the_solver_name() {
        let log = "Exec   : simpleFoam -parallel -case /tmp/Docs/Q4 check.case\n";
        assert_eq!(solver_from_log(log).as_deref(), Some("simpleFoam"));
        let log = "Exec   : foamRun -case /tmp/My case -solver incompressibleFluid\n";
        assert_eq!(
            solver_from_log(log).as_deref(),
            Some("foamRun -solver incompressibleFluid")
        );
    }
}
