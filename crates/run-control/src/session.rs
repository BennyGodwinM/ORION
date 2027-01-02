//! Drives the chosen installation's solver (`simpleFoam` for v2406, `foamRun -solver
//! incompressibleFluid` for OpenFOAM 11 — Epic 5VCJdAl) over the `Backend` trait with no extra background thread — unlike
//! `meshing::runner::run_mesh_sequence`, `poll` never blocks internally (it is called once per
//! UI frame), because `Backend::poll_output`/`try_wait` are already non-blocking.
//!
//! TOR-04-RGQuJRC: when `num_cores > 1`, the run instead goes through `decomposePar` →
//! `simpleFoam -parallel` (via `mpirun`) → `reconstructPar`, each its own polled stage — so a
//! `num_cores` of 1 is the exact single-process path this module always had, with no new stage
//! machinery in its way.
//!
//! The case folder reaches every program as its WSL2 path (`/mnt/<drive>/...`, via
//! `wsl2_bridge::windows_to_wsl_path`), always as its own argument — never a raw Windows path,
//! and never inside a shell string.

use crate::convergence::{self, ConvergenceCriterion};
use crate::force_coeffs::{ForceCoeffSample, ForceCoeffsTail, TailUpdate};
use crate::residual::{is_converged_with, ResidualAccumulator, ResidualSample, ResidualTargets};
use std::path::{Path, PathBuf};
use wsl2_bridge::{
    Backend, BackendError, DetachedProcess, OpenFoamInstallation, RunFiles, SolverCommand,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Running,
    /// Exited 0 and the last sample met the convergence criteria.
    Converged,
    /// Exited 0 but never met the convergence criteria (e.g. reached `endTime` first).
    Finished,
    Failed,
    Stopped,
}

/// TOR-04-g5MAzhl: why a run stopped unexpectedly — each cause is shown under its own name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunFailure {
    /// The WSL2 distribution hosting the run could no longer be reached (`wsl.exe` itself
    /// failed, or waiting on it failed) — not the solver's own doing.
    Unreachable { distribution: String },
    /// An OpenFOAM program ran and exited with a non-zero code (a solver crash, a divergence,
    /// a bad dictionary) — its log says why. A 127 here is the program's own (or bash's) and is
    /// reported as the plain exit code: the wrapper's own failures have dedicated codes.
    ProgramExited { program: String, code: i32 },
    /// The bridge's wrapper found no OpenFOAM environment file in the distribution
    /// (`wsl2_bridge::OPENFOAM_ENV_MISSING_EXIT_CODE`): OpenFOAM is not installed there.
    OpenFoamNotInstalled {
        distribution: String,
        /// The environment file the wrapper looked for.
        bashrc: String,
    },
    /// The environment loaded but the program was not on its `PATH`
    /// (`wsl2_bridge::OPENFOAM_PROGRAM_MISSING_EXIT_CODE`): an incomplete installation.
    OpenFoamProgramMissing {
        distribution: String,
        program: String,
    },
    /// A later stage could not even be started (problem text from the backend).
    StartFailed(String),
    /// REL-11: the solver this run reconnected to had ended while ORION was closed, left
    /// no exit code, and its log does not end with OpenFOAM's `End` line.
    EndedUnobserved { program: String },
}

impl std::fmt::Display for RunFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunFailure::Unreachable { distribution } => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!(
                        "run_control.session.wsl2_distribution_became_unreachable",
                        distribution = distribution
                    )
                )
            }
            RunFailure::OpenFoamNotInstalled {
                distribution,
                bashrc,
            } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "run_control.session.the_chosen_openfoam_installation_is",
                    distribution = distribution,
                    bashrc = bashrc
                )
            ),
            RunFailure::OpenFoamProgramMissing {
                distribution,
                program,
            } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "run_control.session.was_not_found_in_the_chosen",
                    program = program,
                    distribution = distribution
                )
            ),
            RunFailure::ProgramExited { program, code } => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!(
                        "run_control.session.exited_with_code",
                        program = program,
                        code = code
                    )
                )
            }
            RunFailure::StartFailed(message) => write!(f, "{message}"),
            RunFailure::EndedUnobserved { program } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "run_control.session.ended_while_orion_was_closed_without",
                    program = program
                )
            ),
        }
    }
}

/// Turns the bridge wrapper's own exit codes into the failures they stand for; every other exit
/// (127 included — the program's or bash's own) stays the program's exit code.
pub fn classify_exit(failure: RunFailure, installation: &OpenFoamInstallation) -> RunFailure {
    match failure {
        RunFailure::ProgramExited { code, .. }
            if code == wsl2_bridge::OPENFOAM_ENV_MISSING_EXIT_CODE =>
        {
            RunFailure::OpenFoamNotInstalled {
                distribution: installation.distribution.clone(),
                bashrc: installation.bashrc(),
            }
        }
        RunFailure::ProgramExited { program, code }
            if code == wsl2_bridge::OPENFOAM_PROGRAM_MISSING_EXIT_CODE =>
        {
            RunFailure::OpenFoamProgramMissing {
                distribution: installation.distribution.clone(),
                program,
            }
        }
        other => other,
    }
}

impl RunFailure {
    fn from_start_error(error: BackendError) -> Self {
        match error {
            BackendError::Unreachable { distribution } => RunFailure::Unreachable { distribution },
            BackendError::ProcessError(message) => RunFailure::StartFailed(message),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RunEvent {
    /// New residual samples arrived; nothing else changed.
    Progress,
    Converged,
    FinishedNotConverged,
    Failed(RunFailure),
    /// Issue #101: a stopped run's process has really ended (see `RunSession::cancel`); the run
    /// is now `Stopped` and may be resumed.
    Stopped,
    NoChange,
}

/// TOR-04-RGQuJRC: which parallel stage the run is currently in. Only used when `num_cores > 1`
/// — a single-core run never leaves `Solving`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// PHY-17: the fields are being initialised (`potentialFoam`) before the solve starts.
    Initializing {
        program: &'static str,
        text: &'static str,
    },
    /// Issue #79: a previous parallel run left results in `processor<N>` that were never
    /// reconstructed (it was stopped). `reconstructPar -newTimes` brings every such time to the
    /// case root before the `processor<N>` folders are replaced, so a resume continues from the last.
    RecoveringResults,
    Decomposing,
    Solving,
    /// TOR-04-vLvHbD1: a monitored quantity converged; `stopAt writeNow;` was written into the
    /// case's `controlDict` at `requested_at`, and the solver is finishing its final write.
    FinalWrite {
        requested_at: std::time::Instant,
    },
    Reconstructing,
    /// Issue #101: the process was asked to stop at `since` and has not ended yet. Nothing else
    /// may run on the case until it has, so the run stays `Running` here; `forced_at` is set
    /// once it was killed for not stopping within `stop_timeout`.
    Stopping {
        since: std::time::Instant,
        forced_at: Option<std::time::Instant>,
        then: AfterStop,
    },
    /// Issue #101 review: the stopped process has ended; a worker thread removes the
    /// half-written reconstructed time (`cleanup`) so the UI thread never walks a large case.
    /// Still counts as stopping: nothing else may run on the case until it is done.
    Cleaning {
        then: AfterStop,
    },
}

/// Issue #101: what a run does once the process it stopped has really ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterStop {
    /// The user stopped it (`cancel`): the run is `Stopped` and resumable.
    Stopped,
    /// TOR-04-vLvHbD1: the solver did not finish its final write in time and was stopped: the
    /// converged run carries on as `after_final_write` says (a parallel run reconstructs).
    FinalWriteTimedOut,
    /// TOR-04-vLvHbD1: the final write could not be requested, so the solver was stopped: the
    /// run is `Converged` and resumable.
    ConvergedWithoutFinalWrite,
}

pub struct RunSession {
    backend: Box<dyn Backend + Send>,
    distribution: String,
    /// Epic 5VCJdAl: the installation this run uses, and its solver program (the dialect).
    installation: OpenFoamInstallation,
    solver: SolverCommand,
    case_dir: PathBuf,
    /// `case_dir` as the WSL2 path passed to every program's `-case` argument.
    case_dir_arg: String,
    num_cores: u32,
    stage: Stage,
    /// REL-11: this session reconnected to a solver an earlier run of the app started.
    reattached: bool,
    /// REL-11: the solver is started detached (`start_with`).
    detach: bool,
    /// Issue #79: the times the recovery reconstruct must have written at the case root.
    recovering_times: Vec<String>,
    /// Issue #79: set when this run archived an earlier decomposition (`archive_note`), shown on
    /// S-04.
    pub archive_note: Option<String>,
    accumulator: ResidualAccumulator,
    /// MON-22: the problems found in the log as it streams in.
    warnings: crate::run_warnings::WarningTracker,
    /// MON-07: continuity errors and bounded-field minima and maxima from the log.
    quantities: crate::log_quantities::QuantityTracker,
    samples: Vec<ResidualSample>,
    force_coeff_samples: Vec<ForceCoeffSample>,
    force_coeffs_tail: ForceCoeffsTail,
    /// MON-07: the `fieldMinMax` output's tail.
    field_min_max_tail: crate::field_min_max::FieldMinMaxTail,
    /// REL-15: a resumed run's last carried-over force-coefficient iteration; newer samples only.
    force_coeff_floor: Option<u32>,
    /// REL-15: a resumed run's last carried-over residual iteration; newer samples only.
    residual_floor: Option<u32>,
    log_text: String,
    /// RUN-17: a resumed run's log up to where the stopped run ended (its own joined log), kept
    /// because the resumed solver writes `log.<solver>` afresh. Empty for a run that was not
    /// resumed.
    earlier_log: std::sync::Arc<str>,
    pub status: RunStatus,
    /// TOR-04-g5MAzhl: why the run failed, once it has.
    pub failure: Option<RunFailure>,
    /// TOR-04-vLvHbD1: the monitored-quantity convergence criterion, if the user set one. Set
    /// directly after `start()` returns, before the first `poll()`.
    pub convergence_criterion: Option<ConvergenceCriterion>,
    /// The name of the criterion that triggered a monitored-quantity convergence, once one has.
    pub converged_criterion_name: Option<String>,
    /// RUN-13: the optional divergence guard. Set directly after `start()` returns.
    pub divergence_guard: Option<crate::divergence::DivergenceGuard>,
    /// RUN-13: the guard's watch on the log's continuity errors.
    continuity_watch: crate::divergence::ContinuityWatch,
    /// RUN-13: why the guard stopped the run, once it has.
    pub diverged: Option<String>,
    /// The time the continuity error tripped the guard at: it and later times are set aside.
    diverged_from: Option<f64>,
    /// RUN-11: the longest the solver may run (wall clock, from when it started solving);
    /// past it the run stops with a final write. Set directly after `start()` returns.
    pub wall_time_limit: Option<std::time::Duration>,
    /// RUN-11: when the solver started solving (for the wall-time limit).
    solving_since: std::time::Instant,
    /// RUN-07: when the run was paused (`pause`), until `unpause`. A paused run's time does not
    /// count against the wall-time limit.
    paused_since: Option<std::time::Instant>,
    /// RUN-11: set once the wall-time limit stopped the run — the limit's text.
    pub wall_time_reached: Option<String>,
    /// RUN-11: the memory cap in bytes for the solver and everything it started; above it the
    /// run stops with a final write. Read every couple of seconds in the background, so a
    /// sudden spike between two readings is not caught. Set directly after `start()` returns.
    pub memory_limit: Option<u64>,
    /// RUN-11: set once the memory cap stopped the run — what was used and the cap, as text.
    pub memory_limit_reached: Option<String>,
    /// The residual targets "Converged" is judged against: the case's own `fvSolution`
    /// `residualControl` (the wizard's values), read when the session is assembled.
    pub residual_targets: ResidualTargets,
    /// TOR-04-vLvHbD1: how long the solver gets to finish its final write after `stopAt
    /// writeNow;` before it is stopped instead (`FINAL_WRITE_TIMEOUT` by default).
    pub final_write_timeout: std::time::Duration,
    /// How long after the last request the final write is asked for again while the solver has
    /// not acted on it (`FINAL_WRITE_REWRITE_INTERVAL` by default).
    pub final_write_rewrite_interval: std::time::Duration,
    /// When the request was last written again (`None`: not yet).
    final_write_rewritten_at: Option<std::time::Instant>,
    /// TOR-04-vLvHbD1: set when the converged run could not stop with its own final write (the
    /// request could not be written, or the solver did not finish in time) — what happened
    /// instead and what it means for resuming.
    pub final_write_note: Option<String>,
    /// Issue #101: how long a stopped process gets to end after it was asked to stop, before it
    /// (and every process it started) is killed (`STOP_TIMEOUT` by default).
    pub stop_timeout: std::time::Duration,
    /// Issue #101: how long a killed process is awaited before the run gives up confirming it
    /// ended (`FORCE_STOP_GRACE` by default).
    pub force_stop_grace: std::time::Duration,
    /// Issue #101: set when a stop did not go cleanly (the process had to be killed, or the case
    /// could not be made resumable) — what happened and the next action.
    pub stop_note: Option<String>,
    /// Issue #101 review: the worker thread removing a stopped reconstruct's half-written time.
    cleanup: Option<std::sync::mpsc::Receiver<std::io::Result<Option<ReconstructCleanup>>>>,
    /// The worker thread behind `cleanup`. Never joined on drop (that would block the UI): while it
    /// runs the session stays Running, so a new run, a project switch and closing the project are
    /// refused with "Removing the stopped run's incomplete time…" on screen; if the app is closed
    /// regardless, the marker stays and the next start finishes the job.
    cleanup_thread: Option<std::thread::JoinHandle<()>>,
    /// Issue #101 review: the stopped process could not be confirmed gone — Resume and Run stay
    /// off until the user has ended it (`wsl --shutdown`) and says so.
    pub process_unconfirmed: bool,
    /// Issue #101 review: the case folder could not be marked (`mark_unconfirmed` failed), so
    /// the marker file cannot refuse a new run; S-04 then gates Run in memory until acknowledged.
    pub mark_failed: bool,
    /// Epic 5VCJdAl review (no silent fallback): set once the solver's `Time = …` lines turn
    /// out unreadable — no residual samples can be recorded and convergence cannot be detected.
    pub residual_notice: Option<String>,
    /// The `controlDict` `stopAt` line as it was before `stopAt writeNow;` replaced it (`None`
    /// when there was none), restored once the solver has stopped.
    original_stop_at: Option<Option<String>>,
    /// RUN-07: the `Stage::FinalWrite` in progress was asked for by the user's Stop (not by a
    /// converged monitor), so once the solver has written its time the run ends `Stopped`.
    user_final_write: bool,
}

/// TOR-04-J9U9MFT: makes `case_dir/system/controlDict` restart from the last written time
/// directory — its top-level `startFrom` entry becomes `latestTime` (added if missing). Nothing
/// else in the file changes. A case with no `controlDict` cannot be resumed and says so.
pub fn ensure_resumable(case_dir: &Path) -> Result<(), String> {
    let path = case_dir.join("system/controlDict");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        ui_text::tr!(
            "run_control.session.the_case_s_system_controldict_could",
            e = e
        )
    })?;
    let mut found = false;
    let mut out = String::with_capacity(text.len() + 32);
    for line in text.split_inclusive('\n') {
        let is_start_from = line
            .strip_prefix("startFrom")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()));
        if is_start_from {
            found = true;
            out.push_str("startFrom       latestTime;\n");
        } else {
            out.push_str(line);
        }
    }
    if !found {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("startFrom       latestTime;\n");
    }
    if out != text {
        write_control_dict(&path, &out).map_err(|e| {
            ui_text::tr!(
                "run_control.session.the_case_s_system_controldict_could_2",
                e = e
            )
        })?;
    }
    Ok(())
}

/// TOR-04-vLvHbD1: how long a converged run's solver gets to finish the final write it was asked
/// for (`stopAt writeNow;`) before it is stopped instead. The solver acts on the request at its
/// next time step, so this covers one slow iteration plus writing every field.
pub const FINAL_WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// How long after a final-write request the request is written again if the solver has not
/// acted on it. OpenFOAM does not notice a `controlDict` edit made in the first seconds after it
/// started (measured on v2406: an edit 2 to 3 s in was still ignored after 120 s), but notices
/// the next write within a second; so a Stop in a run's first seconds would otherwise wait for
/// `FINAL_WRITE_TIMEOUT`.
pub const FINAL_WRITE_REWRITE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(8);

/// Issue #101 / RUN-07: how long a process asked to stop at once (SIGTERM: `cancel`, or a final
/// write that timed out) gets to end by itself — `mpirun` ending its ranks — before it is
/// killed. RUN-07 asks an immediate stop to end every solver process in under 3 s; the clean way
/// to stop is the final write (`stop_with_final_write`), so this is short.
pub const STOP_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(2000);

/// Issue #101: how long after the kill the run waits for the process to be reported ended,
/// before it stops waiting and says the process may still be running.
pub const FORCE_STOP_GRACE: std::time::Duration =
    std::time::Duration::from_secs(wsl2_bridge::KILL_CONFIRM_LIMIT.as_secs() + 2);

/// Replaces `system/controlDict` in one step (temp file + rename). These rewrites happen while
/// the solver is running and re-reading the file each time step (`runTimeModifiable`); a plain
/// truncate-then-write lets it read an empty or half-written dictionary and stop with a FOAM
/// FATAL IO ERROR at exactly the moment the run was asked to finish cleanly.
fn write_control_dict(path: &Path, text: &str) -> std::io::Result<()> {
    project_store::atomic_write::atomic_write(path, text.as_bytes())
}

fn is_stop_at_line(line: &str) -> bool {
    line.strip_prefix("stopAt")
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()))
}

/// RUN-11: a memory size in GB with two decimals (`3.25 GB`).
pub fn gigabytes_text(bytes: u64) -> String {
    ui_text::tr!(
        "run_control.session.gb",
        bytes = format!("{:.2}", bytes as f64 / 1_000_000_000.0)
    )
}

/// TOR-04-vLvHbD1: sets `case_dir/system/controlDict`'s top-level `stopAt` to `value` (adding
/// the entry if there is none) and returns the line it replaced (`None` if it was added).
pub fn set_stop_at(case_dir: &Path, value: Option<&str>) -> Result<Option<String>, String> {
    let path = case_dir.join("system/controlDict");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        ui_text::tr!(
            "run_control.session.system_controldict_could_not_be_read",
            e = e
        )
    })?;
    let mut original = None;
    let mut out = String::with_capacity(text.len() + 32);
    for line in text.split_inclusive('\n') {
        if original.is_none() && is_stop_at_line(line) {
            original = Some(line.trim_end_matches(['\r', '\n']).to_string());
            if let Some(value) = value {
                out.push_str(&format!("stopAt          {value};\n"));
            }
        } else {
            out.push_str(line);
        }
    }
    if original.is_none() {
        if let Some(value) = value {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("stopAt          {value};\n"));
        }
    }
    write_control_dict(&path, &out).map_err(|e| {
        ui_text::tr!(
            "run_control.session.system_controldict_could_not_be_written",
            e = e
        )
    })?;
    Ok(original)
}

/// Restores the `stopAt` line `set_stop_at` replaced (or removes the one it added).
fn restore_stop_at_line(case_dir: &Path, original: Option<String>) -> Result<(), String> {
    let path = case_dir.join("system/controlDict");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        ui_text::tr!(
            "run_control.session.system_controldict_could_not_be_read",
            e = e
        )
    })?;
    let mut out = String::with_capacity(text.len());
    let mut done = false;
    for line in text.split_inclusive('\n') {
        if !done && is_stop_at_line(line) {
            done = true;
            if let Some(original) = &original {
                out.push_str(original);
                out.push('\n');
            }
        } else {
            out.push_str(line);
        }
    }
    write_control_dict(&path, &out).map_err(|e| {
        ui_text::tr!(
            "run_control.session.system_controldict_could_not_be_written",
            e = e
        )
    })
}

/// Issue #84: the file in the case folder that names the final time a running reconstruct is
/// writing at the case root, while that time is incomplete there. It exists only between the
/// start of `reconstructPar` and its successful end.
pub const RECONSTRUCT_MARKER: &str = post_processing::reconstruct_marker::MARKER;

/// Issue #134: what `discard_incomplete_reconstruct` did with the time the marker names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconstructCleanup {
    /// The root time was half-written (or absent files/footer): it was removed.
    Removed(String),
    /// The root time is a whole reconstruction of the processor copy (a by-hand
    /// `reconstructPar` after a crash, say): it was kept, and only the stale marker went.
    KeptWhole(String),
    /// The root time exists but there is no `processor0/<time>` to compare it with (the processor
    /// folders were removed or archived): it was kept — it could not be rebuilt if deleted — and
    /// only the stale marker went.
    KeptNoProcessorCopy(String),
}

/// Whether `name` is a `processor<N>` folder of a decomposed case (the uncollated layout
/// `decomposePar` writes) — `processor0`, `processor12`, never `processorX`.
fn is_processor_dir_name(name: &str) -> bool {
    name.strip_prefix("processor")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Every `processor<N>` folder directly under `case_dir`.
fn processor_dirs(case_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(case_dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| is_processor_dir_name(&e.file_name().to_string_lossy()) && e.path().is_dir())
        .map(|e| e.path())
        .collect()
}

/// The latest time directory directly under `dir` (a folder whose name is a number, e.g. `0`,
/// `0.5`, `1e-05`, `300`), with its name as written.
fn latest_time_dir(dir: &Path) -> Option<(f64, String)> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let value = name.parse::<f64>().ok().filter(|v| v.is_finite())?;
            Some((value, name))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Every time directory (a folder whose name is a finite number) directly under `dir`, with its
/// name as written.
pub(crate) fn time_dirs(dir: &Path) -> Vec<(f64, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let value = name.parse::<f64>().ok().filter(|v| v.is_finite())?;
            Some((value, name))
        })
        .collect()
}

/// Whether the case's `controlDict` starts from `latestTime` — OpenFOAM's own default when
/// `startFrom` is absent or `controlDict` has no such top-level entry. `false` only when it
/// names another start (`startTime`, `firstTime`), which a fresh re-run uses.
fn starts_from_latest_time(case_dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(case_dir.join("system/controlDict")) else {
        return true;
    };
    text.lines()
        .filter_map(|l| l.strip_prefix("startFrom"))
        .filter(|rest| rest.starts_with(|c: char| c.is_whitespace()))
        .map(|rest| rest.trim().trim_end_matches(';').trim())
        .next_back()
        .is_none_or(|value| value == "latestTime")
}

/// Issue #79: the one time a resume needs from the `processor<N>` folders — their latest result
/// time (value above 0, name as written, which issue #84's marker names), when it is newer than
/// every time at the case root and the case starts from `latestTime`. `None` when the case
/// re-runs from its start time, or the folders hold nothing newer than the root (mesh-only
/// leftovers, or a run that was reconstructed). Times below it stay in the archive
/// (`archive_processor_dirs`), they are never rebuilt here.
///
/// Issue #101 (seen on the real OpenFOAM 11): a Stop's SIGTERM can land while the solver is
/// writing a time, leaving it cut off in the processor folders, so reconstructing it fails. A
/// time that is visibly incomplete (`processor_time_is_cut_off`) is passed over for the newest
/// whole one before it; the cut-off one is archived with the rest, never deleted.
pub fn resume_time_in_processors(case_dir: &Path) -> Option<String> {
    if !starts_from_latest_time(case_dir) {
        return None;
    }
    let processors = processor_dirs(case_dir);
    let mut times: Vec<(f64, String)> = processors.iter().flat_map(|p| time_dirs(p)).collect();
    times.sort_by(|a, b| b.0.total_cmp(&a.0));
    times.dedup_by(|a, b| a.1 == b.1);
    let root = time_dirs(case_dir)
        .into_iter()
        .map(|(v, _)| v)
        .max_by(f64::total_cmp);
    for (value, name) in &times {
        if *value <= 0.0 || root.is_some_and(|root| *value <= root) {
            return None;
        }
        if !processors
            .iter()
            .any(|p| processor_time_is_cut_off(p, name))
        {
            return Some(name.clone());
        }
    }
    None
}

/// REL-14: renames each newest time at the case root that is visibly cut off (a field file
/// without its closing divider, or fewer field files than the time before it) to
/// `<time>.incomplete`, newest first, until the latest time is whole. The first time (the
/// initial conditions) is never touched. Returns (time, new folder name) for each one set
/// aside. Nothing is deleted; OpenFOAM ignores a folder whose name is not a number.
pub fn set_aside_incomplete_times(case_dir: &Path) -> std::io::Result<Vec<(String, String)>> {
    let mut aside = Vec::new();
    loop {
        let mut times = time_dirs(case_dir);
        if times.len() < 2 {
            return Ok(aside);
        }
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (_, latest) = times.last().cloned().expect("two or more times");
        if !processor_time_is_cut_off(case_dir, &latest) {
            return Ok(aside);
        }
        let mut renamed = format!("{latest}.incomplete");
        let mut n = 2;
        while case_dir.join(&renamed).exists() {
            renamed = format!("{latest}.incomplete-{n}");
            n += 1;
        }
        std::fs::rename(case_dir.join(&latest), case_dir.join(&renamed))?;
        aside.push((latest, renamed));
    }
}

/// Whether time `time` in `dir` (a case or processor folder) is visibly cut off: see
/// `processor_time_is_cut_off`.
pub(crate) fn time_is_cut_off(dir: &Path, time: &str) -> bool {
    processor_time_is_cut_off(dir, time)
}

/// OpenFOAM's last line of every field file it finishes writing (ASCII and binary alike).
const FOAM_END_DIVIDER: &str = "// ***";

/// Issue #101: whether `processor/<time>` is visibly cut off by a solver stopped mid-write — a
/// field file that has OpenFOAM's header but not its closing divider line, or fewer field files
/// than the newest earlier time of the same processor folder holds. A time this cannot judge
/// (no such folder, compressed files, nothing earlier to compare with) is not called cut off.
fn processor_time_is_cut_off(processor: &Path, time: &str) -> bool {
    let files = |dir: &Path| -> Option<std::collections::BTreeSet<String>> {
        let entries = std::fs::read_dir(dir).ok()?;
        Some(
            entries
                .flatten()
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect(),
        )
    };
    let dir = processor.join(time);
    let Some(names) = files(&dir) else {
        return false;
    };
    if names
        .iter()
        .filter(|n| !n.ends_with(".gz"))
        .any(|n| field_file_is_cut_off(&dir.join(n)))
    {
        return true;
    }
    let Ok(value) = time.parse::<f64>() else {
        return false;
    };
    let earlier = time_dirs(processor)
        .into_iter()
        .filter(|(v, _)| *v > 0.0 && *v < value)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    earlier
        .and_then(|(_, name)| files(&processor.join(name)))
        .is_some_and(|before| names.len() < before.len() && names.is_subset(&before))
}

/// Whether an OpenFOAM field file was started (its `FoamFile` header is there) but not
/// finished (its last line is not the closing `// ***…*** //` divider).
fn field_file_is_cut_off(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 1024];
    let Ok(n) = file.read(&mut head) else {
        return false;
    };
    if !String::from_utf8_lossy(&head[..n]).contains("FoamFile") {
        return false;
    }
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut tail = Vec::new();
    if file.seek(SeekFrom::Start(len.saturating_sub(256))).is_err()
        || file.read_to_end(&mut tail).is_err()
    {
        return false;
    }
    let tail = String::from_utf8_lossy(&tail);
    !tail
        .trim_end()
        .rsplit('\n')
        .next()
        .is_some_and(|last| last.trim_start().starts_with(FOAM_END_DIVIDER) && last.ends_with("//"))
}

/// Whether `name` is a collated or ranged processor layout — `processors<N>` or
/// `processors<N>_<first>-<last>` (`decomposePar -fileHandler collated`).
fn is_collated_dir_name(name: &str) -> bool {
    name.strip_prefix("processors")
        .is_some_and(|rest| rest.bytes().next().is_some_and(|b| b.is_ascii_digit()))
}

/// Every collated/ranged processor folder directly under `case_dir`, sorted.
///
/// This app writes and reads only the uncollated `processor<N>` layout. A case holding
/// `processors<N>` folders is refused before a parallel run (never deleted, never reconstructed
/// from): the recovery that protects results before `processor<N>` folders are replaced cannot
/// see times inside them, so going on could lose them silently.
fn collated_dirs(case_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(case_dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_collated_dir_name(n))
        .collect();
    names.sort();
    names
}

/// Issue #79: the case folder that keeps the `processor<N>` folders of earlier parallel runs.
/// Each decomposition is moved, whole, into `ARCHIVE_DIR/<id>/processor<N>` (a plain rename,
/// O(1) on the same filesystem) before a parallel solve's `decomposePar` — nothing is deleted
/// and nothing is rebuilt, so every intermediate time a stopped or finished run wrote stays
/// available there, as the `processor<N>` folders of that run. Archives are never removed automatically.
pub const ARCHIVE_DIR: &str = ".orion-decompositions";

/// A fresh archive id: `run-<unix seconds>`, with `-<n>` appended when that folder exists.
fn new_archive_id(archive: &Path) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let base = format!("run-{secs}");
    let mut id = base.clone();
    let mut n = 1;
    while archive.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Issue #79: moves every `processor<N>` folder of `case_dir` into a new
/// `ARCHIVE_DIR/<id>/` and returns `<id>` (`None` when there are none). A parallel
/// snappyHexMesh leaves its own `processor<N>` meshes behind: `decomposePar` without `-force`
/// refuses to run over them, and on real OpenFOAM 11 even `decomposePar -force` refuses
/// ("Processor meshes exist but have no addressing"), so they must leave the case root. Only
/// `processor<N>` folders are touched — the case root's mesh, fields and time directories stay.
/// If a rename fails, the ones already moved are moved back and the error names the folder;
/// nothing is deleted either way.
fn archive_processor_dirs(case_dir: &Path) -> Result<Option<String>, String> {
    let mut dirs = processor_dirs(case_dir);
    if dirs.is_empty() {
        return Ok(None);
    }
    dirs.sort();
    let archive = case_dir.join(ARCHIVE_DIR);
    let id = new_archive_id(&archive);
    let target = archive.join(&id);
    std::fs::create_dir_all(&target).map_err(|e| {
        ui_text::tr!(
            "run_control.session.could_not_create_to_keep_the",
            ARCHIVE_DIR = ARCHIVE_DIR,
            id = id,
            e = e
        )
    })?;
    move_into(&dirs, &target, &id)?;
    Ok(Some(id))
}

/// Renames each of `dirs` into `target` (the archive folder `id`). On a failure the ones
/// already moved are moved back (when that fails too, the error says where they are) and the
/// error names the folder that would not move; nothing is deleted.
fn move_into(dirs: &[PathBuf], target: &Path, id: &str) -> Result<(), String> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for dir in dirs {
        let to = target.join(dir.file_name().unwrap_or_default());
        if let Err(e) = std::fs::rename(dir, &to) {
            let mut restored = true;
            for (from, back) in moved.iter().rev() {
                restored &= std::fs::rename(from, back).is_ok();
            }
            if restored {
                let _ = std::fs::remove_dir(target);
            }
            return Err(ui_text::tr!(
                "run_control.session.could_not_move_into_close_any",
                dir = dir.file_name().unwrap_or_default().to_string_lossy(),
                ARCHIVE_DIR = ARCHIVE_DIR,
                id = id,
                e = e,
                tr = if restored {
                    ""
                } else {
                    ui_text::tr!("run_control.session.folders_already_moved_are_in_that")
                }
            ));
        }
        moved.push((to, dir.clone()));
    }
    Ok(())
}

/// REL-11: the file in the case folder a detached solver writes its exit code to.
pub const SOLVER_EXIT_FILE: &str = ".orion-solver-exit";

/// REL-11: where the solver's output (`log.<solver>`, OpenFOAM's own naming) and exit code go,
/// as WSL2 paths inside the case folder `case_dir_arg`.
/// (REL-13: the solver log these name is on disk from the first iteration, so the
/// residual history survives a GUI crash.)
pub fn solver_run_files(case_dir_arg: &str, solver_program: &str) -> RunFiles {
    let dir = case_dir_arg.trim_end_matches('/');
    RunFiles {
        log: format!("{dir}/log.{solver_program}"),
        exit_file: format!("{dir}/{SOLVER_EXIT_FILE}"),
    }
}

/// The one-line note shown on S-04 (and logged) when a run started after archiving.
pub fn archive_note(case_dir: &Path, id: &str) -> String {
    if archive_holds_results(&case_dir.join(ARCHIVE_DIR).join(id)) {
        ui_text::tr!(
            "run_control.session.earlier_parallel_results_kept_in",
            ARCHIVE_DIR = ARCHIVE_DIR,
            id = id
        )
    } else {
        // Full-app test item 6: a parallel mesher's leftover `processor<N>` meshes are not
        // "earlier results" — the first run of a freshly meshed case has none.
        ui_text::tr!(
            "run_control.session.parallel_mesh_folders_moved_to",
            ARCHIVE_DIR = ARCHIVE_DIR,
            id = id
        )
    }
}

/// Whether any `processor<N>` folder in the archive folder `archive` holds a time folder after
/// 0 — a solution, not only the mesh a parallel mesher leaves behind.
fn archive_holds_results(archive: &Path) -> bool {
    let Ok(procs) = std::fs::read_dir(archive) else {
        return true; // unreadable: keep the cautious wording
    };
    procs.filter_map(Result::ok).any(|proc_dir| {
        std::fs::read_dir(proc_dir.path()).is_ok_and(|times| {
            times.filter_map(Result::ok).any(|t| {
                t.path().is_dir()
                    && t.file_name()
                        .to_str()
                        .and_then(|n| n.parse::<f64>().ok())
                        .is_some_and(|time| time > 0.0)
            })
        })
    })
}

/// PHY-17: the previous case a mapped start maps from, as the solver sees it. It must be a
/// case folder with a solution (a time after 0); otherwise the run does not start, and the
/// message names the folder (never its whole path) and the fix.
fn previous_solution_arg(source: &Path) -> Result<String, BackendError> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| ui_text::tr!("run_control.session.the_previous_case").to_string());
    let has_solution = std::fs::read_dir(source).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path().is_dir()
                && e.file_name()
                    .to_string_lossy()
                    .parse::<f64>()
                    .is_ok_and(|t| t > 0.0)
        })
    });
    if !source.join("system/controlDict").is_file() || !has_solution {
        return Err(BackendError::ProcessError(ui_text::tr!(
            "run_control.session.the_case_to_map_the_initial",
            name = name
        )));
    }
    wsl2_bridge::windows_to_wsl_path(source).map_err(|e| BackendError::ProcessError(e.to_string()))
}

/// PHY-17: whether a run of `case_dir` starts from the beginning: no time after 0 at its root
/// and no `processor<N>` folder (either would be resumed from).
fn starts_from_the_beginning(case_dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(case_dir) else {
        return true;
    };
    !entries.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        e.path().is_dir()
            && (name.starts_with("processor") || name.parse::<f64>().is_ok_and(|t| t > 0.0))
    })
}

/// TOR-04-RGQuJRC: writes `decomposeParDict` for `num_cores`, archives the case's old
/// `processor<N>` folders (issue #79), and starts `decomposePar -force`. Returns the archive id
/// when folders were archived.
fn start_decompose(
    backend: &mut dyn Backend,
    distribution: &str,
    case_dir: &Path,
    case_dir_arg: &str,
    num_cores: u32,
) -> Result<Option<String>, BackendError> {
    case_writer::dict_writer::write_decompose_par_dict(case_dir, num_cores).map_err(|e| {
        BackendError::ProcessError(ui_text::tr!(
            "run_control.session.could_not_write_system_decomposepardict",
            e = e
        ))
    })?;
    // A multi-region case's decomposePar -allRegions reads each region's own
    // system/<region>/decomposeParDict.
    for (_, region) in case_writer::preflight::regions(case_dir) {
        let region_system = case_dir.join("system").join(&region);
        if region_system.is_dir() {
            std::fs::copy(
                case_dir.join("system/decomposeParDict"),
                region_system.join("decomposeParDict"),
            )
            .map_err(|e| {
                BackendError::ProcessError(ui_text::tr!(
                    "run_control.session.could_not_write_system_decomposepardict",
                    e = e
                ))
            })?;
        }
    }
    let archived = archive_processor_dirs(case_dir).map_err(BackendError::ProcessError)?;
    // `-force` as well: the folders are already gone, so it only matters if another process
    // recreated one in between.
    backend.start(
        distribution,
        "decomposePar",
        &with_regions(
            case_dir,
            vec![
                "-force".to_string(),
                "-case".to_string(),
                case_dir_arg.to_string(),
            ],
        ),
    )?;
    if let Some(id) = &archived {
        tracing::info!("earlier parallel results kept in {ARCHIVE_DIR}/{id}");
    }
    Ok(archived)
}

/// The name of the latest time directory directly under `dir`, by value.
fn latest_time_name(dir: &Path) -> Option<String> {
    latest_time_dir(dir).map(|(_, name)| name)
}

/// Issue #84: before `reconstructPar -latestTime -newTimes` starts, records the time it will
/// write at the case root (the latest time in `processor0`) in `RECONSTRUCT_MARKER` — unless
/// that time is already at the root, when `-newTimes` writes nothing. A marker left by an
/// earlier, unfinished reconstruct is acted on first (`discard_incomplete_reconstruct`).
pub fn begin_reconstruct_marker(case_dir: &Path) -> Result<(), String> {
    let times: Vec<String> = latest_time_name(&case_dir.join("processor0"))
        .filter(|time| !case_dir.join(time).exists())
        .into_iter()
        .collect();
    begin_reconstruct_marker_for(case_dir, &times)
}

/// Issue #79 / #84: like `begin_reconstruct_marker`, for a reconstruct of several times: the
/// marker names every time (one per line) the reconstruct will write at the case root, so
/// `discard_incomplete_reconstruct` removes all of them if it is stopped or fails. `times` must
/// be times absent from the root; with none, no marker is written.
pub fn begin_reconstruct_marker_for(case_dir: &Path, times: &[String]) -> Result<(), String> {
    discard_incomplete_reconstruct(case_dir).map_err(|e| {
        ui_text::tr!(
            "run_control.session.an_earlier_incomplete_reconstruct_could",
            e = e
        )
    })?;
    if times.is_empty() {
        return Ok(());
    }
    std::fs::write(case_dir.join(RECONSTRUCT_MARKER), times.join("\n")).map_err(|e| {
        ui_text::tr!(
            "run_control.session.could_not_write_in_the_case",
            RECONSTRUCT_MARKER = RECONSTRUCT_MARKER,
            e = e
        )
    })
}

/// Issues #84 / #79 / #134: removes every root time folder `RECONSTRUCT_MARKER` names that is
/// not a whole copy of the processor results (the marker stays) and returns their names joined
/// by ", "; a whole time is kept. Only plain time names (numbers) are ever acted on.
fn remove_marked_time(case_dir: &Path) -> std::io::Result<Option<ReconstructCleanup>> {
    let marker = case_dir.join(RECONSTRUCT_MARKER);
    let text = match std::fs::read_to_string(&marker) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    let mut kept_no_copy = Vec::new();
    for time in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if time.parse::<f64>().map_or(true, |v| !v.is_finite()) {
            continue;
        }
        let folder = case_dir.join(time);
        if folder.is_dir() {
            use post_processing::reconstruct_marker::{check_time_folder, TimeCheck};
            match check_time_folder(case_dir, time) {
                TimeCheck::Complete => {
                    kept.push(time.to_string());
                    continue;
                }
                // Nothing to rebuild it from, and nothing says it is wrong: never deleted.
                TimeCheck::NoProcessorCopy => {
                    kept_no_copy.push(time.to_string());
                    continue;
                }
                TimeCheck::Incomplete => std::fs::remove_dir_all(&folder)?,
            }
        }
        removed.push(time.to_string());
    }
    Ok(if !removed.is_empty() {
        Some(ReconstructCleanup::Removed(removed.join(", ")))
    } else if !kept.is_empty() {
        Some(ReconstructCleanup::KeptWhole(kept.join(", ")))
    } else if !kept_no_copy.is_empty() {
        Some(ReconstructCleanup::KeptNoProcessorCopy(
            kept_no_copy.join(", "),
        ))
    } else {
        None
    })
}

/// Issue #84: a reconstruct that was stopped or failed may have left its final time(s)
/// half-written at the case root, and `-newTimes` would then skip them on every later
/// reconstruct, leaving the results silently incomplete. If `RECONSTRUCT_MARKER` is present,
/// removes the root time folders it names — unless one is a whole reconstruction of the
/// processor copy (issue #134: the user ran `reconstructPar` by hand after a crash), which is
/// kept — then the marker. The processor folders still hold the complete times, so the next
/// reconstruct rebuilds a removed one whole.
pub fn discard_incomplete_reconstruct(
    case_dir: &Path,
) -> std::io::Result<Option<ReconstructCleanup>> {
    let removed = remove_marked_time(case_dir)?;
    match std::fs::remove_file(case_dir.join(RECONSTRUCT_MARKER)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(removed)
}

/// Issues #84 / #134: the log line for what `discard_incomplete_reconstruct` did (`origin` is
/// appended after the time, e.g. " left by an earlier run"); empty when there was no marker.
fn cleanup_log_line(result: std::io::Result<Option<ReconstructCleanup>>, origin: &str) -> String {
    match result {
        Ok(Some(ReconstructCleanup::Removed(time))) => ui_text::tr!(
            "run_control.session.orion_removed_the_incomplete",
            time = time,
            origin = origin
        ),
        Ok(Some(ReconstructCleanup::KeptWhole(time))) => ui_text::tr!(
            "run_control.session.orion_kept_the_reconstructed_time_it",
            time = time,
            origin = origin
        ),
        Ok(Some(ReconstructCleanup::KeptNoProcessorCopy(time))) => ui_text::tr!(
            "run_control.session.orion_kept_the_reconstructed_time_there",
            time = time,
            origin = origin
        ),
        Ok(None) => String::new(),
        Err(e) => ui_text::tr!(
            "run_control.session.orion_the_incomplete_reconstructed_time",
            e = e
        ),
    }
}

/// TOR-04-RGQuJRC / issue #84: the arguments of a parallel run's `reconstructPar` —
/// `-latestTime -newTimes -case <case>`. `-latestTime` reconstructs the final time directory
/// only: the app's cases write every iteration, and reconstructing them all took 10+ minutes on
/// the real solvers. `-newTimes` skips a time already at the case root, so reconstructing an
/// unchanged case again does no work. Both versions (v2406 and OpenFOAM 11) take both options,
/// and exit 0 when there is nothing new (measured on the real solvers).
pub fn reconstruct_args(case_dir_arg: String) -> Vec<String> {
    vec![
        "-latestTime".to_string(),
        "-newTimes".to_string(),
        "-case".to_string(),
        case_dir_arg,
    ]
}

/// A multi-region case (`constant/regionProperties`, e.g. conjugate heat transfer) is
/// decomposed and reconstructed region by region: `-allRegions` is added to the arguments.
/// Without it decomposePar splits only the (unused) root mesh and the solver finds no region
/// meshes in `processor<N>`.
pub fn with_regions(case_dir: &Path, mut args: Vec<String>) -> Vec<String> {
    if case_dir.join("constant/regionProperties").is_file() {
        args.insert(0, "-allRegions".to_string());
    }
    args
}

/// F27 (full-app test): the arguments of a parallel transient run's `reconstructPar` —
/// `-newTimes -case <case>`, every written time not yet at the case root. A transient run's
/// written times are its history (the time slider and the animation step through them), and
/// it writes at its write interval rather than every step, so all of them are rebuilt; with
/// `-latestTime` the time slider showed 1 of 1 after a parallel transient run.
pub fn transient_reconstruct_args(case_dir_arg: String) -> Vec<String> {
    vec!["-newTimes".to_string(), "-case".to_string(), case_dir_arg]
}

/// Issue #79: the arguments of the recovery `reconstructPar` — `-time <t> -case <case>`: only
/// the time the resume continues from is rebuilt at the case root before the `processor<N>`
/// folders are archived.
pub fn recovery_reconstruct_args(case_dir_arg: String, time: &str) -> Vec<String> {
    vec![
        "-time".to_string(),
        time.to_string(),
        "-case".to_string(),
        case_dir_arg,
    ]
}

impl RunSession {
    /// TOR-04-g5MAzhl: a backend whose `start` fails (e.g. `BackendError::Unreachable`) never
    /// produces a `RunSession` — the caller surfaces the error directly, the same shape REIorbV
    /// established for an unreachable distribution at the start of a mesh stage.
    ///
    /// TOR-04-RGQuJRC: `num_cores` of 1 starts `simpleFoam` directly, exactly as before; a
    /// greater core count decomposes the case first and starts `simpleFoam -parallel` instead,
    /// moving through `Stage::Decomposing` on later `poll()` calls.
    pub fn start(
        installation: &OpenFoamInstallation,
        case_dir: &Path,
        backend: Box<dyn Backend + Send>,
        num_cores: u32,
    ) -> Result<Self, BackendError> {
        Self::start_with(installation, case_dir, backend, num_cores, false)
    }

    /// REL-11: `start`, with the solver itself started detached (`Backend::start_detached`)
    /// when `detach` is set: it keeps running if the app stops, and `solver_process` gives
    /// what the Run History records to reconnect to it (`reattach`). The GUI detaches; a
    /// headless sweep, which nothing would reconnect, does not.
    /// PHY-17: a case Case Setup wrote for a potential-flow or mapped start (its fvSolution
    /// marker, `case_writer::initial_conditions::from_case`) first runs `potentialFoam -writep`
    /// or `mapFields <previous case> -consistent -sourceTime latestTime` when the run starts from
    /// the beginning (no time after 0 at its root, no processor folders); a resumed run keeps the
    /// fields it reached. A failed initialisation fails the run naming the program; the solver
    /// never starts.
    pub fn start_with(
        installation: &OpenFoamInstallation,
        case_dir: &Path,
        mut backend: Box<dyn Backend + Send>,
        num_cores: u32,
        detach: bool,
    ) -> Result<Self, BackendError> {
        // Issue #101 review: a stopped process of this case that could not be confirmed ended
        // may still be writing to it.
        if let Some(reason) = wsl2_bridge::unconfirmed_refusal(case_dir) {
            return Err(BackendError::ProcessError(reason));
        }
        // PRJ-03: a solver only reads the mesh, so a mesh shared with another case by hard
        // links stays shared — except when the case moves its mesh (a dynamicMeshDict), which
        // rewrites constant/polyMesh in place: the links are broken first.
        if ["constant", "system"]
            .iter()
            .any(|d| case_dir.join(d).join("dynamicMeshDict").is_file())
        {
            project_store::case_copy::break_mesh_links(case_dir).map_err(|e| {
                BackendError::ProcessError(ui_text::tr!(
                    "run_control.session.the_case_s_mesh_could_not",
                    e = e
                ))
            })?;
        }
        // Before anything runs: the coefficient files an earlier run left behind.
        let force_coeffs_tail = ForceCoeffsTail::ignoring_existing(case_dir);
        let field_min_max_tail = crate::field_min_max::FieldMinMaxTail::ignoring_existing(case_dir);
        let num_cores = num_cores.max(1);
        let distribution = installation.distribution.as_str();
        let solver = solver_command_for_case(installation, case_dir);
        // Defense in depth (shared with `meshing::runner` via `wsl2_bridge`): a case path
        // carrying shell metacharacters is refused before anything starts.
        let raw = case_dir.to_string_lossy(); // path-ok: a character check; the message names no path
        if wsl2_bridge::contains_shell_metacharacters(&raw) {
            // Issue #151: name the one folder to rename, never the whole path.
            let folder = case_dir
                .components()
                .filter_map(|c| match c {
                    std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .find(|part| wsl2_bridge::contains_shell_metacharacters(part))
                .unwrap_or_else(|| ui_text::tr!("run_control.session.the_case_folder").to_string());
            return Err(BackendError::ProcessError(ui_text::tr!(
                "run_control.session.the_folder_in_the_case_s",
                folder = folder
            )));
        }
        // The solver runs inside WSL2, which sees the case at its `/mnt/<drive>/...` path.
        let case_dir_arg = wsl2_bridge::windows_to_wsl_path(case_dir)
            .map_err(|e| BackendError::ProcessError(e.to_string()))?;

        // PHY-21: the residuals function object has a different type name in each version
        // (v2406 `solverInfo`, OpenFOAM 11 `residuals`); set it for the installation that runs.
        let dialect = match installation.version {
            wsl2_bridge::OpenFoamVersion::V2406 => {
                case_writer::function_objects::ResidualsDialect::SolverInfo
            }
            wsl2_bridge::OpenFoamVersion::V11 => {
                case_writer::function_objects::ResidualsDialect::Residuals
            }
        };
        case_writer::function_objects::set_residuals_type(case_dir, dialect).map_err(|e| {
            BackendError::ProcessError(ui_text::tr!(
                "run_control.session.the_case_s_system_controldict_could_3",
                display_name = installation.version.display_name(),
                e = e
            ))
        })?;

        // Issue #84: a reconstruct that was stopped or failed may have left its final time
        // half-written at the case root; nothing runs (or resumes) from it.
        let mut log_text = String::new();
        match discard_incomplete_reconstruct(case_dir) {
            Ok(found) => log_text.push_str(&cleanup_log_line(
                Ok(found),
                ui_text::tr!("run_control.session.left_by_an_earlier_run"),
            )),
            Err(e) => {
                return Err(BackendError::ProcessError(ui_text::tr!(
                    "run_control.session.an_incomplete_reconstructed_time_could",
                    e = e
                )))
            }
        }
        // REL-14: a resume never starts from a time the solver was cut off writing.
        if starts_from_latest_time(case_dir) {
            match set_aside_incomplete_times(case_dir) {
                Ok(aside) => {
                    for (time, renamed) in aside {
                        log_text.push_str(&ui_text::tr!(
                            "run_control.session.orion_time_is_incomplete_cut_off",
                            time = time,
                            renamed = renamed
                        ));
                    }
                }
                Err(e) => {
                    return Err(BackendError::ProcessError(ui_text::tr!(
                        "run_control.session.an_incomplete_time_could_not_be",
                        e = e
                    )))
                }
            }
        }
        let mut recovering_times = Vec::new();
        let mut archive_id = None;
        let (initial, source) = case_writer::initial_conditions::from_case(case_dir);
        let fresh = starts_from_the_beginning(case_dir);
        let source_arg = match (&source, fresh) {
            (Some(source), true) => Some(previous_solution_arg(source)?),
            _ => None,
        };
        let pre_solve = initial
            .pre_solve_command(&case_dir_arg, source_arg.as_deref())
            .filter(|_| fresh);
        let stage = if let Some((program, args)) = pre_solve {
            log_text.push_str(&ui_text::tr!(
                "run_control.session.orion_initialising_the_fields_with_before",
                program = program
            ));
            backend.start(distribution, program, &args)?;
            Stage::Initializing {
                program,
                text: initial.stage_text(),
            }
        } else if num_cores > 1 {
            // Issue #79: collated/ranged layouts are not handled — refused, never deleted.
            let collated = collated_dirs(case_dir);
            if !collated.is_empty() {
                return Err(BackendError::ProcessError(ui_text::tr!(
                    "run_control.session.the_case_folder_holds_collated_processor",
                    collated = collated.join(", ")
                )));
            }
            if let Some(time) = resume_time_in_processors(case_dir) {
                // Issue #79: the run resumes from time `time`, which a stopped parallel run
                // wrote only in `processor<N>` — rebuild just that one time at the case root
                // before those folders are archived. Earlier times stay in the archive.
                log_text.push_str(&ui_text::tr!(
                    "run_control.session.reconstructing_time_which_the_previous",
                    time = time
                ));
                // Issue #84: marked like any reconstruct, so a stop part-way never leaves a
                // half-written root time that would then look reconstructed.
                let missing = vec![time];
                begin_reconstruct_marker_for(case_dir, &missing)
                    .map_err(BackendError::ProcessError)?;
                if let Err(e) = backend.start(
                    distribution,
                    "reconstructPar",
                    &with_regions(
                        case_dir,
                        recovery_reconstruct_args(case_dir_arg.clone(), &missing[0]),
                    ),
                ) {
                    let _ = std::fs::remove_file(case_dir.join(RECONSTRUCT_MARKER));
                    return Err(e);
                }
                recovering_times = missing;
                Stage::RecoveringResults
            } else {
                archive_id = start_decompose(
                    backend.as_mut(),
                    distribution,
                    case_dir,
                    &case_dir_arg,
                    num_cores,
                )?;
                Stage::Decomposing
            }
        } else {
            let mut args = solver.args.clone();
            args.extend(["-case".to_string(), case_dir_arg.clone()]);
            // REL-11: detached, so the solve carries on if the app stops.
            if detach {
                let files = solver_run_files(&case_dir_arg, solver.program);
                backend.start_detached(distribution, solver.program, &args, &files)?;
            } else {
                backend.start(distribution, solver.program, &args)?;
            }
            Stage::Solving
        };

        let archive_note = archive_id.map(|id| archive_note(case_dir, &id));
        if let Some(note) = &archive_note {
            log_text.push_str(&ui_text::tr!("run_control.session.orion", note = note));
        }

        let mut session = Self::assemble(
            backend,
            installation,
            case_dir,
            case_dir_arg,
            num_cores,
            stage,
        );
        session.detach = detach;
        session.recovering_times = recovering_times;
        session.archive_note = archive_note;
        session.log_text = log_text;
        session.force_coeffs_tail = force_coeffs_tail;
        session.field_min_max_tail = field_min_max_tail;
        Ok(session)
    }

    /// REL-11: reconnects to the solver of an earlier run of the app that kept running after
    /// the app stopped (`process`, from the Run History). Its whole log is read again from the
    /// first line, so every residual sample is rebuilt (the history has no gap), and the run
    /// carries on as if this session had started it: live residuals, Stop, convergence and,
    /// for a parallel run, the reconstruct once it ends. A solver that has already ended is
    /// read to its end and reported Converged/Finished/Failed by its exit code (or log).
    pub fn reattach(
        installation: &OpenFoamInstallation,
        case_dir: &Path,
        mut backend: Box<dyn Backend + Send>,
        num_cores: u32,
        process: &DetachedProcess,
    ) -> Result<Self, BackendError> {
        let case_dir_arg = wsl2_bridge::windows_to_wsl_path(case_dir)
            .map_err(|e| BackendError::ProcessError(e.to_string()))?;
        backend.reattach(&installation.distribution, process)?;
        let mut session = Self::assemble(
            backend,
            installation,
            case_dir,
            case_dir_arg,
            num_cores.max(1),
            Stage::Solving,
        );
        session.reattached = true;
        session.detach = true;
        session.log_text = ui_text::tr!(
            "run_control.session.orion_reconnected_to_linux_process_which",
            program = process.program,
            pid = process.pid
        );
        Ok(session)
    }

    /// RUN-02 "post only": brings the final time of a parallel run whose results are only in
    /// its `processor<N>` folders to the case root (`reconstructPar -latestTime -newTimes`),
    /// with no mesh and no solver, so Post-Processing can open it. The run is `Finished` once
    /// the reconstruct exits 0 and `Failed` (naming reconstructPar) otherwise; Stop works as in
    /// any stage, and a stopped or failed reconstruct leaves no half-written root time behind
    /// (issue #84). A case with no `processor<N>` folder is refused before anything starts.
    pub fn reconstruct_only(
        installation: &OpenFoamInstallation,
        case_dir: &Path,
        backend: Box<dyn Backend + Send>,
    ) -> Result<Self, BackendError> {
        if let Some(reason) = wsl2_bridge::unconfirmed_refusal(case_dir) {
            return Err(BackendError::ProcessError(reason));
        }
        let processors = processor_dirs(case_dir).len();
        if processors == 0 {
            return Err(BackendError::ProcessError(
                ui_text::tr!("run_control.session.could_not_reconstruct_the_results_the")
                    .to_string(),
            ));
        }
        let case_dir_arg = wsl2_bridge::windows_to_wsl_path(case_dir)
            .map_err(|e| BackendError::ProcessError(e.to_string()))?;
        let mut session = Self::assemble(
            backend,
            installation,
            case_dir,
            case_dir_arg,
            processors as u32,
            Stage::Reconstructing,
        );
        session.log_text =
            ui_text::tr!("run_control.session.orion_reconstructing_the_final_time_of").to_string();
        session.start_reconstruct();
        Ok(session)
    }

    fn assemble(
        backend: Box<dyn Backend + Send>,
        installation: &OpenFoamInstallation,
        case_dir: &Path,
        case_dir_arg: String,
        num_cores: u32,
        stage: Stage,
    ) -> Self {
        Self {
            backend,
            distribution: installation.distribution.clone(),
            installation: installation.clone(),
            solver: solver_command_for_case(installation, case_dir),
            case_dir: case_dir.to_path_buf(),
            case_dir_arg,
            num_cores,
            stage,
            reattached: false,
            detach: false,
            recovering_times: Vec::new(),
            archive_note: None,
            accumulator: ResidualAccumulator::default(),
            warnings: crate::run_warnings::WarningTracker::default(),
            quantities: crate::log_quantities::QuantityTracker::default(),
            samples: Vec::new(),
            force_coeff_samples: Vec::new(),
            force_coeffs_tail: ForceCoeffsTail::default(),
            field_min_max_tail: crate::field_min_max::FieldMinMaxTail::default(),
            force_coeff_floor: None,
            residual_floor: None,
            log_text: String::new(),
            earlier_log: std::sync::Arc::from(""),
            status: RunStatus::Running,
            failure: None,
            convergence_criterion: None,
            divergence_guard: None,
            continuity_watch: crate::divergence::ContinuityWatch::default(),
            diverged: None,
            diverged_from: None,
            wall_time_limit: None,
            solving_since: std::time::Instant::now(),
            paused_since: None,
            wall_time_reached: None,
            memory_limit: None,
            memory_limit_reached: None,
            converged_criterion_name: None,
            residual_targets: ResidualTargets::for_case(case_dir),
            final_write_timeout: FINAL_WRITE_TIMEOUT,
            final_write_rewrite_interval: FINAL_WRITE_REWRITE_INTERVAL,
            final_write_rewritten_at: None,
            stop_timeout: STOP_TIMEOUT,
            force_stop_grace: FORCE_STOP_GRACE,
            stop_note: None,
            cleanup: None,
            cleanup_thread: None,
            process_unconfirmed: false,
            mark_failed: false,
            final_write_note: None,
            residual_notice: None,
            original_stop_at: None,
            user_final_write: false,
        }
    }

    /// REL-11: the solver process this run is waiting on, once the backend knows its Linux id
    /// — what the Run History records so a later start of the app can reconnect to it. `None`
    /// before the solve stage, and once it is over.
    pub fn solver_process(&self) -> Option<DetachedProcess> {
        if !self.detach
            || !matches!(self.stage, Stage::Solving | Stage::FinalWrite { .. })
            || self.status != RunStatus::Running
        {
            return None;
        }
        let pid = self.backend.process_id()?;
        let program = if self.num_cores > 1 {
            "mpirun"
        } else {
            self.solver.program
        };
        Some(DetachedProcess {
            pid,
            program: program.to_string(),
            files: solver_run_files(&self.case_dir_arg, self.solver.program),
        })
    }

    /// Reads whatever the forceCoeffs output file gained since the last poll (an incremental
    /// tail from a saved byte offset — see `ForceCoeffsTail`) and returns `true` if a new
    /// sample arrived. TOR-04-PAzJ5Rl.
    fn poll_force_coeffs(&mut self) -> bool {
        match self.force_coeffs_tail.poll(&self.case_dir) {
            TailUpdate::Appended(samples) => {
                let floor = self.force_coeff_floor;
                let before = self.force_coeff_samples.len();
                self.force_coeff_samples.extend(
                    samples
                        .into_iter()
                        .filter(|s| floor.is_none_or(|f| s.iteration > f)),
                );
                self.force_coeff_samples.len() > before
            }
            TailUpdate::Reset(samples) => {
                // REL-15: a reset keeps the samples carried over from the stopped run.
                let floor = self.force_coeff_floor;
                self.force_coeff_samples
                    .retain(|s| floor.is_some_and(|f| s.iteration <= f));
                self.force_coeff_samples.extend(
                    samples
                        .into_iter()
                        .filter(|s| floor.is_none_or(|f| s.iteration > f)),
                );
                true
            }
        }
    }

    /// MON-07: reads the rows `fieldMinMax` wrote since the last poll into the field-range
    /// series; `true` when there were any.
    fn poll_field_min_max(&mut self) -> bool {
        let (rows, reset) = match self.field_min_max_tail.poll(&self.case_dir) {
            crate::field_min_max::RangeUpdate::Appended(rows) => (rows, false),
            crate::field_min_max::RangeUpdate::Reset(rows) => (rows, true),
        };
        if rows.is_empty() && !reset {
            return false;
        }
        self.quantities.add_field_ranges(&rows, reset);
        true
    }

    /// TOR-04-vLvHbD1: checks the monitored-quantity convergence criterion, if one is set, and
    /// stops the run with it if its window has filled and its spread has fallen under
    /// tolerance. Checked ahead of (and independent of) the residual-based criterion, so it can
    /// fire even while residuals are still above their own convergence criterion.
    fn check_monitored_convergence(&mut self) -> bool {
        let Some(criterion) = self.convergence_criterion else {
            return false;
        };
        let values: Vec<f64> = self
            .force_coeff_samples
            .iter()
            .map(|s| criterion.quantity.value(s))
            .collect();
        if !convergence::is_converged(&values, &criterion) {
            return false;
        }
        // TOR-04-vLvHbD1: "stop it with a final write" — ask the solver itself to write the
        // current time and stop (`stopAt writeNow;`; OpenFOAM re-reads a modified controlDict
        // at the next time step), then wait for it in `Stage::FinalWrite`.
        self.converged_criterion_name = Some(criterion.quantity.label().to_string());
        match set_stop_at(&self.case_dir, Some("writeNow")) {
            Ok(original) => {
                self.original_stop_at = Some(original);
                self.log_text.push_str(&ui_text::tr!(
                    "run_control.session.orion_converged_requested_a_final_write",
                    label = criterion.quantity.label()
                ));
                self.stage = Stage::FinalWrite {
                    requested_at: std::time::Instant::now(),
                };
            }
            Err(e) => {
                // The request could not be made: stop the process instead, and say so. Issue
                // #101: the run is Converged only once the process has really ended.
                self.final_write_note = Some(ui_text::tr!(
                    "run_control.session.the_final_write_could_not_be",
                    e = e
                ));
                let _ = self.begin_stopping(AfterStop::ConvergedWithoutFinalWrite);
            }
        }
        true
    }

    /// TOR-04-vLvHbD1: waits (bounded by `final_write_timeout`) for the solver to finish the
    /// final write it was asked for, then restores `controlDict`'s `stopAt` and makes the case
    /// resume from the time directory just written; a parallel run then reconstructs it at the
    /// case root. Past the timeout the solver is stopped instead, and the note says so.
    fn poll_final_write(&mut self, requested_at: std::time::Instant) -> RunEvent {
        let lines = self.backend.poll_output();
        for line in &lines {
            self.log_text.push_str(line);
            self.log_text.push('\n');
        }
        let finished = self.accumulator.feed(&lines);
        self.observe_warnings(&lines, &finished);
        self.check_residual_format();
        self.add_samples(finished);
        self.poll_force_coeffs();
        self.poll_field_min_max();
        let exited = match self.backend.try_wait() {
            Some(Ok(0)) => true,
            Some(Ok(code)) => {
                self.restore_stop_at();
                return self.fail(RunFailure::ProgramExited {
                    program: self.solver.program.to_string(),
                    code,
                });
            }
            Some(Err(_)) => {
                self.restore_stop_at();
                return self.unreachable();
            }
            None if requested_at.elapsed() >= self.final_write_timeout && self.user_final_write => {
                self.restore_stop_at();
                self.user_final_write = false;
                self.stop_note = Some(ui_text::tr!(
                    "run_control.session.the_solver_did_not_finish_its",
                    as_secs = self.final_write_timeout.as_secs()
                ));
                let _ = self.begin_stopping(AfterStop::Stopped);
                return RunEvent::Progress;
            }
            None if requested_at.elapsed() >= self.final_write_timeout => {
                self.final_write_note = Some(ui_text::tr!(
                    "run_control.session.the_solver_did_not_finish_its_2",
                    as_secs = self.final_write_timeout.as_secs()
                ));
                // Issue #101: nothing is reconstructed until the process has really ended.
                let _ = self.begin_stopping(AfterStop::FinalWriteTimedOut);
                return RunEvent::Progress;
            }
            None => {
                self.renew_final_write_request(requested_at);
                return RunEvent::NoChange;
            }
        };
        if exited {
            if let Some(last) = self.accumulator.finish() {
                self.add_samples([last]);
            }
        }
        self.after_final_write()
    }

    /// The solver has not acted on the final write it was asked for: writes `stopAt writeNow;`
    /// again once `final_write_rewrite_interval` has passed since the last request, so a solver
    /// that missed the first edit (see `FINAL_WRITE_REWRITE_INTERVAL`) sees a new one.
    fn renew_final_write_request(&mut self, requested_at: std::time::Instant) {
        let last = self.final_write_rewritten_at.unwrap_or(requested_at);
        if last.elapsed() < self.final_write_rewrite_interval {
            return;
        }
        self.final_write_rewritten_at = Some(std::time::Instant::now());
        match set_stop_at(&self.case_dir, Some("writeNow")) {
            Ok(_) => tracing::debug!("the final write was asked for again"),
            Err(e) => tracing::warn!("the final write could not be asked for again: {e}"),
        }
    }

    /// TOR-04-vLvHbD1: once the solver has ended after its final write (or after being stopped
    /// for not finishing it), restores `stopAt`, makes the case resumable, and — for a parallel
    /// run — reconstructs the final time; a serial run is then Converged.
    fn after_final_write(&mut self) -> RunEvent {
        self.restore_stop_at();
        if let Err(e) = ensure_resumable(&self.case_dir) {
            self.final_write_note = Some(e);
        }
        if std::mem::take(&mut self.user_final_write) {
            // RUN-07: the user's Stop — the time just written is where Resume starts. A parallel
            // run's processor folders are reconstructed by the next run (`RecoveringResults`).
            self.status = RunStatus::Stopped;
            return RunEvent::Stopped;
        }
        if self.num_cores > 1 {
            self.start_reconstruct()
        } else {
            self.status = RunStatus::Converged;
            RunEvent::Converged
        }
    }

    /// TOR-04-RGQuJRC / issue #84: starts `reconstructPar -latestTime -newTimes`. When the final
    /// time is not at the case root yet, `RECONSTRUCT_MARKER` names it first, so a reconstruct
    /// that is stopped or fails never leaves a half-written root time folder that `-newTimes`
    /// would then skip on every later reconstruct (see `discard_incomplete_reconstruct`).
    fn start_reconstruct(&mut self) -> RunEvent {
        // Issue #101: never start a reconstruct over a process that may still be writing.
        if let Some(reason) = wsl2_bridge::unconfirmed_refusal(&self.case_dir) {
            return self.fail(RunFailure::StartFailed(reason));
        }
        if let Err(e) = begin_reconstruct_marker(&self.case_dir) {
            return self.fail(RunFailure::StartFailed(e));
        }
        let case_dir_arg = self.case_dir_arg.clone();
        match self.backend.start(
            &self.distribution,
            "reconstructPar",
            &with_regions(
                &self.case_dir,
                if self.is_transient() {
                    transient_reconstruct_args(case_dir_arg)
                } else {
                    reconstruct_args(case_dir_arg)
                },
            ),
        ) {
            Ok(()) => {
                self.stage = Stage::Reconstructing;
                RunEvent::Progress
            }
            Err(e) => {
                // Nothing started, so nothing was written.
                let _ = std::fs::remove_file(self.case_dir.join(RECONSTRUCT_MARKER));
                self.fail(RunFailure::from_start_error(e))
            }
        }
    }

    /// Says so — once, in the log and on screen — when the solver prints `Time = …` lines this
    /// parser cannot read, rather than recording nothing silently.
    fn check_residual_format(&mut self) {
        if self.residual_notice.is_some() {
            return;
        }
        if let Some(value) = self.accumulator.unreadable_time_format() {
            tracing::warn!("residuals could not be read: unrecognised time format '{value}'");
            self.residual_notice = Some(ui_text::tr!(
                "run_control.session.residuals_could_not_be_read_from",
                value = value
            ));
        }
    }

    /// Puts `controlDict`'s `stopAt` back as it was before the final-write request.
    fn restore_stop_at(&mut self) {
        if let Some(original) = self.original_stop_at.take() {
            if let Err(e) = restore_stop_at_line(&self.case_dir, original) {
                self.final_write_note = Some(ui_text::tr!(
                    "run_control.session.system_controldict_still_says_stopat",
                    e = e
                ));
            }
        }
    }

    /// TOR-04-alxx3vv: drains whatever output has arrived since the last call, finalizing a
    /// `ResidualSample` per iteration boundary; TOR-04-TOXhzlQ: on exit, marks the run Converged
    /// or Finished depending on the last sample's residuals. TOR-04-PAzJ5Rl / TOR-04-vLvHbD1:
    /// also tails the forceCoeffs file and checks the monitored-quantity convergence criterion.
    /// TOR-04-RGQuJRC: while `num_cores > 1`, residual/force-coeff handling only applies in the
    /// `Solving` stage — `Decomposing`/`Reconstructing` just wait for their own process to exit.
    pub fn poll(&mut self) -> RunEvent {
        if self.status != RunStatus::Running {
            return RunEvent::NoChange;
        }

        match self.stage {
            Stage::Initializing { program, .. } => self.poll_initializing(program),
            Stage::RecoveringResults => self.poll_recovering_results(),
            Stage::Decomposing => self.poll_decomposing(),
            Stage::Reconstructing => self.poll_reconstructing(),
            Stage::Solving => self.poll_solving(),
            Stage::FinalWrite { requested_at } => self.poll_final_write(requested_at),
            Stage::Stopping {
                since,
                forced_at,
                then,
            } => self.poll_stopping(since, forced_at, then),
            Stage::Cleaning { then } => self.poll_cleaning(then),
        }
    }

    /// Marks the run Failed with `failure` and returns the matching event.
    fn fail(&mut self, failure: RunFailure) -> RunEvent {
        let failure = classify_exit(failure, &self.installation);
        self.status = RunStatus::Failed;
        self.failure = Some(failure.clone());
        RunEvent::Failed(failure)
    }

    /// TOR-04-g5MAzhl: waiting on the process failing (or `wsl.exe` itself failing, which the
    /// bridge reports as `Unreachable`) means the distribution was lost — never the solver's
    /// own exit.
    fn unreachable(&mut self) -> RunEvent {
        let distribution = self.distribution.clone();
        self.fail(RunFailure::Unreachable { distribution })
    }

    fn drain_output_into_log(&mut self) {
        for line in self.backend.poll_output() {
            self.log_text.push_str(&line);
            self.log_text.push('\n');
        }
    }

    /// PHY-17: waits for the field initialisation; once it has ended well, the solve starts
    /// as it would have (decomposed first on more than one core).
    fn poll_initializing(&mut self, program: &'static str) -> RunEvent {
        self.drain_output_into_log();
        match self.backend.try_wait() {
            Some(Ok(0)) => {
                if self.num_cores > 1 {
                    match start_decompose(
                        self.backend.as_mut(),
                        &self.distribution,
                        &self.case_dir,
                        &self.case_dir_arg,
                        self.num_cores,
                    ) {
                        Ok(archived) => {
                            if let Some(id) = archived {
                                let note = archive_note(&self.case_dir, &id);
                                self.log_text.push_str(&ui_text::tr!(
                                    "run_control.session.orion",
                                    note = note
                                ));
                                self.archive_note = Some(note);
                            }
                            self.stage = Stage::Decomposing;
                            RunEvent::Progress
                        }
                        Err(e) => self.fail(RunFailure::from_start_error(e)),
                    }
                } else {
                    let mut args = self.solver.args.clone();
                    args.extend(["-case".to_string(), self.case_dir_arg.clone()]);
                    let start_result = if self.detach {
                        let files = solver_run_files(&self.case_dir_arg, self.solver.program);
                        self.backend.start_detached(
                            &self.distribution,
                            self.solver.program,
                            &args,
                            &files,
                        )
                    } else {
                        self.backend
                            .start(&self.distribution, self.solver.program, &args)
                    };
                    match start_result {
                        Ok(()) => {
                            self.stage = Stage::Solving;
                            self.solving_since = std::time::Instant::now();
                            RunEvent::Progress
                        }
                        Err(e) => self.fail(RunFailure::from_start_error(e)),
                    }
                }
            }
            Some(Ok(code)) => self.fail(RunFailure::ProgramExited {
                program: program.to_string(),
                code,
            }),
            Some(Err(_)) => self.unreachable(),
            None => RunEvent::NoChange,
        }
    }

    /// Issue #79: once the previous run's last time is reconstructed at the case root, the old
    /// `processor<N>` folders are replaced by a fresh decomposition.
    fn poll_recovering_results(&mut self) -> RunEvent {
        self.drain_output_into_log();
        match self.backend.try_wait() {
            Some(Ok(0)) => {
                // Issue #79: the processor folders are replaced only once every time they held
                // alone is at the case root.
                let absent: Vec<String> = self
                    .recovering_times
                    .iter()
                    .filter(|t| !self.case_dir.join(t).is_dir())
                    .cloned()
                    .collect();
                if !absent.is_empty() {
                    self.discard_incomplete_reconstruct_into_log();
                    return self.fail_recovery(ui_text::tr!(
                        "run_control.session.reconstructpar_finished_but_did_not_write",
                        absent = absent.join(", ")
                    ));
                }
                // Issue #84: the recovered times are complete at the case root.
                let _ = std::fs::remove_file(self.case_dir.join(RECONSTRUCT_MARKER));
                match start_decompose(
                    self.backend.as_mut(),
                    &self.distribution,
                    &self.case_dir,
                    &self.case_dir_arg,
                    self.num_cores,
                ) {
                    Ok(archived) => {
                        if let Some(id) = archived {
                            let note = archive_note(&self.case_dir, &id);
                            self.log_text
                                .push_str(&ui_text::tr!("run_control.session.orion", note = note));
                            self.archive_note = Some(note);
                        }
                        self.stage = Stage::Decomposing;
                        RunEvent::Progress
                    }
                    Err(e) => self.fail(RunFailure::from_start_error(e)),
                }
            }
            Some(Ok(code)) => {
                self.discard_incomplete_reconstruct_into_log();
                match classify_exit(
                    RunFailure::ProgramExited {
                        program: "reconstructPar".to_string(),
                        code,
                    },
                    &self.installation,
                ) {
                    RunFailure::ProgramExited { code, .. } => self.fail_recovery(ui_text::tr!(
                        "run_control.session.reconstructpar_exited_with_code",
                        code = code
                    )),
                    other => self.fail(other),
                }
            }
            Some(Err(_)) => {
                self.discard_incomplete_reconstruct_into_log();
                self.unreachable()
            }
            None => RunEvent::NoChange,
        }
    }

    /// Issue #79: the run fails because the stopped run's results could not be recovered. The
    /// `processor<N>` folders were not touched, so the results are still there.
    fn fail_recovery(&mut self, cause: String) -> RunEvent {
        let times = self.recovering_times.join(", ");
        self.fail(RunFailure::StartFailed(ui_text::tr!(
            "run_control.session.could_not_recover_the_stopped_run",
            times = times,
            cause = cause
        )))
    }

    fn poll_decomposing(&mut self) -> RunEvent {
        self.drain_output_into_log();
        match self.backend.try_wait() {
            Some(Ok(0)) => {
                let case_dir_arg = self.case_dir_arg.clone();
                let case_dir_arg_for_files = case_dir_arg.clone();
                self.log_text.push_str(&ui_text::tr!(
                    "run_control.session.running_in_parallel_on_processes",
                    program = self.solver.program,
                    num_cores = self.num_cores
                ));
                let mut args = vec![
                    "-np".to_string(),
                    self.num_cores.to_string(),
                    self.solver.program.to_string(),
                ];
                args.extend(self.solver.args.iter().cloned());
                args.extend(["-parallel".to_string(), "-case".to_string(), case_dir_arg]);
                // REL-11: detached, so the solve carries on if the app stops.
                let start_result = if self.detach {
                    let files = solver_run_files(&case_dir_arg_for_files, self.solver.program);
                    self.backend
                        .start_detached(&self.distribution, "mpirun", &args, &files)
                } else {
                    self.backend.start(&self.distribution, "mpirun", &args)
                };
                match start_result {
                    Ok(()) => {
                        self.stage = Stage::Solving;
                        // RUN-11: the wall-time limit counts from the solve, not the decompose.
                        self.solving_since = std::time::Instant::now();
                        RunEvent::Progress
                    }
                    Err(e) => self.fail(RunFailure::from_start_error(e)),
                }
            }
            Some(Ok(code)) => self.fail(RunFailure::ProgramExited {
                program: "decomposePar".to_string(),
                code,
            }),
            Some(Err(_)) => self.unreachable(),
            None => RunEvent::NoChange,
        }
    }

    fn poll_reconstructing(&mut self) -> RunEvent {
        self.drain_output_into_log();
        match self.backend.try_wait() {
            Some(Ok(0)) => {
                // Issue #84: the final time is complete at the case root.
                let _ = std::fs::remove_file(self.case_dir.join(RECONSTRUCT_MARKER));
                self.finish_after_solve();
                match self.status {
                    RunStatus::Converged => RunEvent::Converged,
                    _ => RunEvent::FinishedNotConverged,
                }
            }
            Some(Ok(code)) => {
                self.discard_incomplete_reconstruct_into_log();
                self.fail(RunFailure::ProgramExited {
                    program: "reconstructPar".to_string(),
                    code,
                })
            }
            Some(Err(_)) => {
                self.discard_incomplete_reconstruct_into_log();
                self.unreachable()
            }
            None => RunEvent::NoChange,
        }
    }

    /// Issue #84: removes the root time folder an unfinished reconstruct was writing (see
    /// `discard_incomplete_reconstruct`), and says so in the log.
    fn discard_incomplete_reconstruct_into_log(&mut self) {
        let line = cleanup_log_line(discard_incomplete_reconstruct(&self.case_dir), "");
        self.log_text.push_str(&line);
    }

    fn poll_solving(&mut self) -> RunEvent {
        let lines = self.backend.poll_output();
        let mut progressed = !lines.is_empty();
        for line in &lines {
            self.log_text.push_str(line);
            self.log_text.push('\n');
        }
        let finished = self.accumulator.feed(&lines);
        self.observe_warnings(&lines, &finished);
        self.check_residual_format();
        progressed |= !finished.is_empty();
        let diverging = self.check_divergence(&lines, &finished);
        self.add_samples(finished);
        progressed |= self.poll_force_coeffs();
        progressed |= self.poll_field_min_max();
        if diverging || self.check_wall_time() || self.check_memory_limit() {
            return RunEvent::Progress;
        }

        if self.check_monitored_convergence() {
            return if self.status == RunStatus::Converged {
                RunEvent::Converged
            } else {
                RunEvent::Progress
            };
        }

        match self.backend.try_wait() {
            Some(Ok(code)) => {
                if let Some(last) = self.accumulator.finish() {
                    self.add_samples([last]);
                }
                if code == wsl2_bridge::REATTACH_EXIT_UNKNOWN && self.reattached {
                    return self.fail(RunFailure::EndedUnobserved {
                        program: self.solver.program.to_string(),
                    });
                }
                if code != 0 {
                    return self.fail(RunFailure::ProgramExited {
                        program: self.solver.program.to_string(),
                        code,
                    });
                }
                if self.num_cores > 1 {
                    self.start_reconstruct()
                } else {
                    self.finish_after_solve();
                    match self.status {
                        RunStatus::Converged => RunEvent::Converged,
                        _ => RunEvent::FinishedNotConverged,
                    }
                }
            }
            Some(Err(_)) => self.unreachable(),
            None if progressed => RunEvent::Progress,
            None => RunEvent::NoChange,
        }
    }

    /// RUN-11: once the solver has run longer than `wall_time_limit`, stops it with a final
    /// write (as Stop does) and says why in the log.
    fn check_wall_time(&mut self) -> bool {
        let Some(limit) = self.wall_time_limit else {
            return false;
        };
        if self.wall_time_reached.is_some()
            || self.paused_since.is_some()
            || self.solving_since.elapsed() < limit
        {
            return false;
        }
        let text = crate::eta::duration_text(limit.as_secs_f64());
        self.log_text.push_str(&ui_text::tr!(
            "run_control.session.orion_the_run_reached_its_wall",
            text = text
        ));
        tracing::info!("run stopped at its wall-time limit");
        self.wall_time_reached = Some(text);
        if let Err(e) = self.stop_with_final_write() {
            self.stop_note = Some(e);
        }
        true
    }

    /// RUN-11: once the solver uses more memory than `memory_limit`, stops it with a final
    /// write (as Stop does) and says why in the log.
    fn check_memory_limit(&mut self) -> bool {
        let Some(limit) = self.memory_limit else {
            return false;
        };
        if self.memory_limit_reached.is_some() || self.wall_time_reached.is_some() {
            return false;
        }
        let Some(used) = self.backend.memory_used_bytes() else {
            return false;
        };
        if used <= limit {
            return false;
        }
        let text = ui_text::tr!(
            "run_control.session.it_used_of_memory_above_its",
            used = gigabytes_text(used),
            limit = gigabytes_text(limit)
        );
        self.log_text.push_str(&ui_text::tr!(
            "run_control.session.orion_the_run_reached_its_memory",
            text = text
        ));
        tracing::info!("run stopped at its memory cap");
        self.memory_limit_reached = Some(text);
        if let Err(e) = self.stop_with_final_write() {
            self.stop_note = Some(e);
        }
        true
    }

    /// RUN-13: when the guard is on and a new sample trips it, stops the solver at once (no
    /// final write: the fields are already bad) and records why. `finish_stop` then sets the
    /// bad times aside so the case resumes from the last good one.
    fn check_divergence(&mut self, lines: &[String], new: &[ResidualSample]) -> bool {
        let Some(guard) = self.divergence_guard else {
            return false;
        };
        if self.diverged.is_some() {
            return false;
        }
        let from_continuity = self.continuity_watch.feed(lines);
        if from_continuity.is_some() {
            self.diverged_from = self.continuity_watch.time();
        }
        let Some(reason) = new.iter().find_map(|s| guard.check(s)).or(from_continuity) else {
            return false;
        };
        self.log_text.push_str(&ui_text::tr!(
            "run_control.session.orion_divergence_guard_stopping_the",
            reason = reason
        ));
        tracing::warn!("divergence guard stopped the run: {reason}");
        self.diverged = Some(reason);
        if let Err(e) = self.cancel() {
            self.stop_note = Some(e);
        }
        true
    }

    /// Sets the final status once the solver (and, for a parallel run, its reconstruct stage)
    /// has exited 0 — Converged if the last residual sample met criteria, Finished otherwise. A
    /// monitored-quantity convergence (`check_monitored_convergence`) already sets `Converged`
    /// and returns before this is ever reached for that path.
    fn finish_after_solve(&mut self) {
        if self.status != RunStatus::Running {
            return; // already finalized by check_monitored_convergence
        }
        if self.converged_criterion_name.is_some()
            || self
                .samples
                .last()
                .is_some_and(|s| is_converged_with(s, &self.residual_targets))
        {
            self.status = RunStatus::Converged;
        } else {
            self.status = RunStatus::Finished;
        }
    }

    /// RUN-07: Pause — freezes the solver and everything it started (the backend's `pause`)
    /// without losing any state; the run stays `Running` and `is_paused` until `unpause`. Does
    /// nothing unless the run is running and not stopping. An `Err` names what failed and the
    /// next action; the run goes on running.
    pub fn pause(&mut self) -> Result<(), String> {
        if self.status != RunStatus::Running || self.is_stopping() || self.paused_since.is_some() {
            return Ok(());
        }
        self.backend.pause().map_err(|e| {
            ui_text::tr!(
                "run_control.session.the_run_could_not_be_paused",
                describe = e.describe()
            )
        })?;
        self.paused_since = Some(std::time::Instant::now());
        self.log_text.push_str(ui_text::tr!(
            "run_control.session.orion_paused_the_solver_is_frozen"
        ));
        Ok(())
    }

    /// RUN-07: lets a paused run go on. Does nothing when the run is not paused. An `Err` names
    /// what failed; the run then stays paused.
    pub fn unpause(&mut self) -> Result<(), String> {
        let Some(since) = self.paused_since else {
            return Ok(());
        };
        self.backend.unpause().map_err(|e| {
            ui_text::tr!(
                "run_control.session.the_run_could_not_be_resumed",
                describe = e.describe()
            )
        })?;
        self.paused_since = None;
        self.solving_since += since.elapsed();
        self.log_text.push_str(ui_text::tr!(
            "run_control.session.orion_resumed_the_solver_goes_on"
        ));
        Ok(())
    }

    /// RUN-07: whether the run is paused (frozen, not stopped).
    pub fn is_paused(&self) -> bool {
        self.status == RunStatus::Running && self.paused_since.is_some()
    }

    /// RUN-07: Stop with a final write — asks the solver itself to write the current time and
    /// end (`stopAt writeNow;`; OpenFOAM re-reads a modified controlDict at its next time step),
    /// so the case restarts from the time it had reached. The run stays `Running` and
    /// `is_stopping` until the solver has written and ended (then `RunEvent::Stopped`); "Stop
    /// now" (`kill_now`) cuts the wait short, and past `final_write_timeout` the solver is
    /// stopped at once. Outside the solver stage (decomposing, reconstructing) there is nothing
    /// to write, so this stops at once (`cancel`).
    pub fn stop_with_final_write(&mut self) -> Result<(), String> {
        if self.status != RunStatus::Running || self.is_stopping() {
            return Ok(());
        }
        // A frozen solver would never see the request.
        self.unpause()?;
        if self.stage == Stage::Solving && self.original_stop_at.is_none() {
            match set_stop_at(&self.case_dir, Some("writeNow")) {
                Ok(original) => {
                    self.original_stop_at = Some(original);
                    self.user_final_write = true;
                    self.log_text.push_str(ui_text::tr!(
                        "run_control.session.orion_stop_requested_asked_the_solver"
                    ));
                    self.stage = Stage::FinalWrite {
                        requested_at: std::time::Instant::now(),
                    };
                    return Ok(());
                }
                Err(e) => {
                    self.stop_note = Some(ui_text::tr!(
                        "run_control.session.the_final_write_could_not_be_2",
                        e = e
                    ));
                }
            }
        }
        self.cancel()
    }

    /// TOR-04-J9U9MFT / issue #101: asks the running process to stop (on the real backend,
    /// SIGTERM to the Linux process inside the distribution — see `Wsl2Bridge::cancel`) and
    /// returns at once. The run stays `Running` in its Stopping stage (`is_stopping`,
    /// `stage_text` "Stopping the solver") until `poll` sees the process really end — then it
    /// is `Stopped` (`RunEvent::Stopped`) and the case resumable: the time directories already
    /// written stay on disk, and `system/controlDict` starts from `latestTime`
    /// (`ensure_resumable`). A process that has not ended within `stop_timeout` is killed with
    /// everything it started (`Backend::force_stop`), and `stop_note` says so. An `Err` names
    /// a signal that could not be sent and the next action; the run is still stopping.
    pub fn cancel(&mut self) -> Result<(), String> {
        if self.status != RunStatus::Running || self.is_stopping() {
            return Ok(());
        }
        // A frozen process does not act on SIGTERM until it is continued.
        self.unpause()?;
        self.restore_stop_at();
        let cancel_result = self.begin_stopping(AfterStop::Stopped);
        cancel_result.map_err(|e| {
            let detail = match e {
                BackendError::Unreachable { distribution } => {
                    ui_text::tr!(
                        "run_control.session.wsl2_distribution_could_not_be_reached",
                        distribution = distribution
                    )
                }
                BackendError::ProcessError(message) => message,
            };
            ui_text::tr!(
                "run_control.session.the_solver_could_not_be_stopped",
                detail = detail
            )
        })
    }

    /// Issue #101: whether the run is waiting for a process it stopped to end. Nothing else may
    /// run on the case (Resume, Re-solve, a re-mesh) until it has.
    pub fn is_stopping(&self) -> bool {
        self.status == RunStatus::Running
            && (matches!(self.stage, Stage::Stopping { .. } | Stage::Cleaning { .. })
                || self.user_final_write && matches!(self.stage, Stage::FinalWrite { .. }))
    }

    /// Issue #101 review (UX Baseline: anything over 10 s can be cancelled): whether "Kill now"
    /// is on offer — the run is waiting for a stopped process that has not been killed yet.
    pub fn can_kill_now(&self) -> bool {
        self.status == RunStatus::Running
            && (matches!(
                self.stage,
                Stage::Stopping {
                    forced_at: None,
                    ..
                }
            ) || self.user_final_write && matches!(self.stage, Stage::FinalWrite { .. }))
    }

    /// Issue #101 review: the user has ended the unconfirmed process themselves (`wsl
    /// --shutdown`): Resume and Run are allowed again.
    pub fn acknowledge_process_gone(&mut self) {
        self.process_unconfirmed = false;
        self.mark_failed = false;
        if let Err(e) = wsl2_bridge::clear_unconfirmed(&self.case_dir) {
            self.log_text.push_str(&ui_text::tr!(
                "run_control.session.orion_the_unconfirmed_process_mark_could",
                e = e
            ));
        }
    }

    /// Issue #101 review: SIGKILLs the process tree. `false` (and a log line naming the next
    /// action) when the kill could not even be sent — the caller must then not claim it ended;
    /// the run waits out the grace period and takes the unconfirmed path.
    fn force_stop_logged(&mut self) -> bool {
        match self.backend.force_stop() {
            Ok(()) => true,
            Err(e) => {
                self.log_text.push_str(&ui_text::tr!(
                    "run_control.session.orion_the_solver_could_not_be",
                    describe = e.describe()
                ));
                false
            }
        }
    }

    /// Issue #101 review: what a kill means for the case, by what was running.
    fn kill_note(&self, lead: &str) -> String {
        if self.case_dir.join(RECONSTRUCT_MARKER).exists() {
            ui_text::tr!(
                "run_control.session.while_it_was_reconstructing_the_final",
                lead = lead
            )
        } else {
            ui_text::tr!(
                "run_control.session.before_it_finished_its_time_step",
                lead = lead
            )
        }
    }

    /// Issue #101 review (BAS-08): "Kill now" — ends the stopping process and everything it
    /// started at once (`Backend::force_stop`) instead of waiting out `stop_timeout`; the run
    /// then waits until the process tree is confirmed gone. Does nothing unless `can_kill_now`,
    /// or when the process has already ended.
    pub fn kill_now(&mut self) {
        if self.status == RunStatus::Running
            && self.user_final_write
            && matches!(self.stage, Stage::FinalWrite { .. })
        {
            // RUN-07: stop immediately instead of waiting for the final write.
            self.restore_stop_at();
            self.user_final_write = false;
            let _ = self.begin_stopping(AfterStop::Stopped);
        }
        let Stage::Stopping {
            since,
            forced_at: None,
            then,
        } = self.stage
        else {
            return;
        };
        if self.status != RunStatus::Running {
            return;
        }
        if self.backend.try_wait().is_some() {
            // Already ended: no signal to a possibly reused id, no false "killed" note.
            return;
        }
        if self.force_stop_logged() {
            self.stop_note = Some(self.kill_note(ui_text::tr!(
                "run_control.session.the_solver_was_ended_with_kill"
            )));
            self.log_text.push_str(ui_text::tr!(
                "run_control.session.orion_kill_now_ending_the_solver"
            ));
        }
        self.stage = Stage::Stopping {
            since,
            forced_at: Some(std::time::Instant::now()),
            then,
        };
    }

    /// Issue #101: asks the current process to stop and enters the Stopping stage; a signal
    /// that could not be sent escalates to `force_stop` at once.
    fn begin_stopping(&mut self, then: AfterStop) -> Result<(), BackendError> {
        let now = std::time::Instant::now();
        let result = self.backend.cancel();
        let forced_at = if result.is_err() {
            self.force_stop_logged();
            Some(now)
        } else {
            None
        };
        self.log_text.push_str(ui_text::tr!(
            "run_control.session.orion_stopping_the_solver_waiting_for"
        ));
        self.stage = Stage::Stopping {
            since: now,
            forced_at,
            then,
        };
        result
    }

    /// Issue #101: waits for the stopped process to end. Past `stop_timeout` it is killed with
    /// everything it started; if even that is not reported within `FORCE_STOP_GRACE`, the run
    /// stops waiting and says the process may still be running.
    fn poll_stopping(
        &mut self,
        since: std::time::Instant,
        forced_at: Option<std::time::Instant>,
        then: AfterStop,
    ) -> RunEvent {
        self.drain_output_into_log();
        let mut confirmed = true;
        if self.backend.try_wait().is_none() {
            match forced_at {
                None if since.elapsed() >= self.stop_timeout => {
                    if self.force_stop_logged() {
                        let lead = ui_text::tr!(
                            "run_control.session.the_solver_did_not_stop_within",
                            as_secs = self.stop_timeout.as_secs()
                        );
                        self.stop_note = Some(self.kill_note(&lead));
                    }
                    self.stage = Stage::Stopping {
                        since,
                        forced_at: Some(std::time::Instant::now()),
                        then,
                    };
                    return RunEvent::Progress;
                }
                Some(at) if at.elapsed() >= self.force_stop_grace => {
                    confirmed = false;
                    self.process_unconfirmed = true;
                    let marked = wsl2_bridge::mark_unconfirmed(&self.case_dir);
                    self.stop_note = Some(
                        ui_text::tr!("run_control.session.the_solver_could_not_be_confirmed")
                            .to_string(),
                    );
                    if let Err(e) = marked {
                        self.mark_failed = true;
                        // The case could not be protected: say so, never pretend it is.
                        let note = self.stop_note.get_or_insert_with(String::new);
                        note.push_str(&ui_text::tr!(
                            "run_control.session.the_case_folder_could_not_be",
                            e = e
                        ));
                    }
                }
                _ => return RunEvent::NoChange,
            }
        }
        self.drain_output_into_log();
        if !self.case_dir.join(RECONSTRUCT_MARKER).exists() {
            return self.finish_stop(then);
        }
        if !confirmed {
            // Issue #101 review: the process may still be writing the half-finished time, so it
            // is not touched; the marker stays and the next start cleans it up.
            self.log_text.push_str(ui_text::tr!(
                "run_control.session.orion_the_stopped_reconstruct_could_not"
            ));
            return self.finish_stop(then);
        }
        // Issue #84: a reconstruct that was stopped has ended for good now, so its half-written
        // root time goes (a whole one is kept, issue #134) — on a worker thread, so a large
        // case never stalls the UI.
        let (tx, rx) = std::sync::mpsc::channel();
        let case_dir = self.case_dir.clone();
        let handle = std::thread::spawn(move || {
            let _ = tx.send(discard_incomplete_reconstruct(&case_dir));
        });
        self.cleanup_thread = Some(handle);
        self.cleanup = Some(rx);
        self.stage = Stage::Cleaning { then };
        RunEvent::Progress
    }

    /// Issue #101 review: waits for the worker thread that removes the stopped reconstruct's
    /// half-written time.
    fn poll_cleaning(&mut self, then: AfterStop) -> RunEvent {
        use std::sync::mpsc::TryRecvError;
        let Some(rx) = &self.cleanup else {
            return self.finish_stop(then);
        };
        match rx.try_recv() {
            Ok(result) => {
                self.cleanup = None;
                if let Some(h) = self.cleanup_thread.take() {
                    let _ = h.join();
                }
                let line = cleanup_log_line(result, "");
                self.log_text.push_str(&line);
                self.finish_stop(then)
            }
            Err(TryRecvError::Empty) => RunEvent::NoChange,
            Err(TryRecvError::Disconnected) => {
                self.cleanup = None;
                if let Some(h) = self.cleanup_thread.take() {
                    let _ = h.join();
                }
                self.log_text.push_str(ui_text::tr!(
                    "run_control.session.orion_the_half_written_reconstructed_time"
                ));
                self.finish_stop(then)
            }
        }
    }

    /// Issue #101: the stopped process is gone (or given up on): the run ends as `then` says.
    fn finish_stop(&mut self, then: AfterStop) -> RunEvent {
        match then {
            AfterStop::Stopped => {
                self.status = RunStatus::Stopped;
                // RUN-13: a diverged run keeps its last good time as the one it resumes from.
                if let Some(reason) = self.diverged.clone() {
                    self.stop_note = Some(
                        match crate::divergence::set_aside_bad_times(
                            &self.case_dir,
                            self.diverged_from,
                        ) {
                            Ok((aside, latest)) => {
                                let kept = latest.map_or_else(
                                    || {
                                        ui_text::tr!(
                                            "run_control.session.no_good_time_was_written_yet"
                                        )
                                        .to_string()
                                    },
                                    |t| {
                                        ui_text::tr!(
                                            "run_control.session.the_case_resumes_from_time_the",
                                            t = t
                                        )
                                    },
                                );
                                let aside = if aside.is_empty() {
                                    String::new()
                                } else {
                                    ui_text::tr!(
                                        "run_control.session.times_holding_non_finite_values_were",
                                        aside = aside.join(", ")
                                    )
                                };
                                ui_text::tr!(
                                    "run_control.session.stopped_by_the_divergence_guard_lower",
                                    reason = reason,
                                    kept = kept,
                                    aside = aside
                                )
                            }
                            Err(e) => ui_text::tr!(
                                "run_control.session.stopped_by_the_divergence_guard_the",
                                reason = reason,
                                e = e
                            ),
                        },
                    );
                }
                if let Err(e) = ensure_resumable(&self.case_dir) {
                    self.stop_note = Some(e);
                }
                RunEvent::Stopped
            }
            AfterStop::ConvergedWithoutFinalWrite => {
                let _ = ensure_resumable(&self.case_dir);
                self.status = RunStatus::Converged;
                RunEvent::Converged
            }
            // The solver may still be running (its kill could not be confirmed): leave the case
            // alone — no controlDict rewrite, no reconstruct reading what it may still be
            // writing — and end as Stopped, with the unconfirmed-process note already set.
            AfterStop::FinalWriteTimedOut if self.process_unconfirmed => {
                self.status = RunStatus::Stopped;
                RunEvent::Stopped
            }
            AfterStop::FinalWriteTimedOut => self.after_final_write(),
        }
    }

    /// Issue #84 / UX Baseline "Progress feedback": what a running parallel run is doing while
    /// it is not iterating the solver — `Some` while it decomposes the case or reconstructs the
    /// final time, so S-04 can show that stage (with Stop still available) instead of a bare
    /// "Running".
    pub fn stage_text(&self) -> Option<&'static str> {
        if self.status != RunStatus::Running {
            return None;
        }
        match self.stage {
            Stage::Initializing { text, .. } => Some(text),
            Stage::RecoveringResults => Some(ui_text::tr!(
                "run_control.session.reconstructing_the_stopped_run_s_last"
            )),
            Stage::Decomposing => Some(ui_text::tr!("run_control.session.decomposing_the_case")),
            Stage::Reconstructing if self.is_transient() => Some(ui_text::tr!(
                "run_control.session.reconstructing_the_written_times"
            )),
            Stage::Reconstructing => Some(ui_text::tr!(
                "run_control.session.reconstructing_the_final_time"
            )),
            Stage::Stopping { .. } => Some(ui_text::tr!("run_control.session.stopping_the_solver")),
            Stage::Cleaning { .. } => Some(ui_text::tr!(
                "run_control.session.removing_the_stopped_run_s_incomplete"
            )),
            // RUN-07: the user's Stop is waiting for the solver's final write.
            Stage::FinalWrite { .. } if self.user_final_write => {
                Some(ui_text::tr!("run_control.session.stopping_the_solver"))
            }
            Stage::Solving | Stage::FinalWrite { .. } => None,
        }
    }

    /// The case directory this run solves.
    /// PRJ-05: the solver command this run starts, e.g. `foamRun -solver incompressibleFluid`.
    /// RUN-17: the solver's full log in the case folder (`log.<solver>`, written by a detached
    /// solve — the GUI's — and read back by the in-app log view).
    pub fn solver_log_file(&self) -> PathBuf {
        self.case_dir.join(format!("log.{}", self.solver.program))
    }

    pub fn solver_label(&self) -> String {
        std::iter::once(self.solver.program.to_string())
            .chain(self.solver.args.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The number of processes the run solves on (1 for a serial run).
    pub fn num_cores(&self) -> u32 {
        self.num_cores
    }

    pub fn case_dir(&self) -> &Path {
        &self.case_dir
    }

    pub fn samples(&self) -> &[ResidualSample] {
        &self.samples
    }

    /// TOR-04-PAzJ5Rl: every Cl/Cd/Cm sample tailed from the forceCoeffs output file so far.
    pub fn force_coeff_samples(&self) -> &[ForceCoeffSample] {
        &self.force_coeff_samples
    }

    pub fn log_text(&self) -> &str {
        &self.log_text
    }

    /// RUN-17: what came before `log.<solver>` in a resumed run (`continue_from`) — empty for
    /// a run that was not resumed.
    pub fn earlier_log(&self) -> std::sync::Arc<str> {
        std::sync::Arc::clone(&self.earlier_log)
    }

    fn observe_warnings(&mut self, lines: &[String], finished: &[ResidualSample]) {
        self.warnings.feed_lines(lines);
        self.quantities.feed_lines(lines);
        self.warnings.set_transient(self.is_transient());
        for sample in finished {
            self.warnings.observe_sample(sample);
        }
    }

    /// MON-02: whether the run is transient (its `Time =` lines are fractional), so its residual
    /// samples are numbered by time step and the plots' x axis is a time, not an iteration.
    pub fn is_transient(&self) -> bool {
        self.accumulator.counts_time_steps()
    }

    /// MON-07: the continuity errors and the bounded fields' minima and maxima read from the log
    /// so far, by name, each as `[time, value]` points.
    pub fn log_quantities(&self) -> &std::collections::BTreeMap<String, Vec<[f64; 2]>> {
        self.quantities.series()
    }

    /// MON-22: the problems found in this run so far (residual growth, a high Courant number,
    /// negative values), oldest first.
    pub fn run_warnings(&self) -> &[crate::run_warnings::RunWarning] {
        self.warnings.warnings()
    }

    /// MON-22: sets the Courant number above which a warning is raised (default 1); call before
    /// the solver's output is polled.
    pub fn set_courant_warning_limit(&mut self, limit: f64) {
        self.warnings = crate::run_warnings::WarningTracker::new(limit);
    }

    /// Records finished residual samples; after a resume (REL-15) only those past the
    /// carried-over ones.
    fn add_samples(&mut self, samples: impl IntoIterator<Item = ResidualSample>) {
        let floor = self.residual_floor;
        self.samples.extend(
            samples
                .into_iter()
                .filter(|s| floor.is_none_or(|f| s.iteration > f)),
        );
    }

    /// RUN-09: puts `line` first in the run's log (the restart option and its start time).
    pub fn prepend_log_line(&mut self, line: &str) {
        self.log_text.insert_str(0, &format!("{line}\n"));
    }

    /// REL-15: a resumed run continues `previous` (the same case's stopped run): its residual
    /// and force-coefficient samples and its log come first, so the plots, the convergence
    /// check and the saved log carry on from where it stopped instead of starting empty.
    /// `start_time` is the time the resumed solver starts from: anything the stopped run
    /// computed after its last write is dropped (the solver computes it again), and the new
    /// run's samples are added only after it, so no iteration appears twice.
    pub fn continue_from(&mut self, previous: &RunSession, start_time: Option<f64>) {
        let keep = |iteration: u32| start_time.is_none_or(|t| f64::from(iteration) <= t);
        let mut samples: Vec<ResidualSample> = previous
            .samples
            .iter()
            .filter(|s| keep(s.iteration))
            .cloned()
            .collect();
        let floor = samples.last().map(|s| s.iteration);
        samples.extend(
            self.samples
                .drain(..)
                .filter(|s| floor.is_none_or(|f| s.iteration > f)),
        );
        self.samples = samples;
        self.residual_floor = floor;
        // The resumed solver writes its coefficients in a new start-time folder.
        let mut coeffs: Vec<ForceCoeffSample> = previous
            .force_coeff_samples
            .iter()
            .filter(|s| keep(s.iteration))
            .cloned()
            .collect();
        let floor = coeffs.last().map(|s| s.iteration);
        coeffs.extend(
            self.force_coeff_samples
                .drain(..)
                .filter(|s| floor.is_none_or(|f| s.iteration > f)),
        );
        self.force_coeff_samples = coeffs;
        self.force_coeff_floor = floor;
        if let Some(t) = start_time.or(floor.map(f64::from)) {
            self.force_coeffs_tail.min_start = Some(t);
        }
        // RUN-17: the resumed solver rewrites `log.<solver>`; the in-app log view shows this
        // first, so the stopped run's lines are not lost from it.
        self.earlier_log = std::sync::Arc::from(previous.log_text.as_str());
        let mut log = previous.log_text.clone();
        if !log.is_empty() && !log.ends_with('\n') {
            log.push('\n');
        }
        log.push_str(&self.log_text);
        self.log_text = log;
    }
}

/// PHY-10: the solver that runs `case_dir`: the application its `controlDict` names (Case
/// Setup writes `simpleFoam`, `pimpleFoam`, `rhoSimpleFoam` or `rhoPimpleFoam` by solver
/// family), as the installation's version runs it. A case with no readable application runs
/// the steady incompressible solver, as before solver families existed.
pub fn solver_command_for_case(
    installation: &OpenFoamInstallation,
    case_dir: &Path,
) -> SolverCommand {
    let application = std::fs::read_to_string(case_dir.join("system/controlDict"))
        .ok()
        .and_then(|text| control_dict_application(&text));
    installation
        .version
        .solver_command_for(application.as_deref())
}

/// The top-level `application <name>;` of a `controlDict`'s text.
fn control_dict_application(text: &str) -> Option<String> {
    let mut depth = 0i32;
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("");
        if depth == 0 {
            if let Some(rest) = line.trim().strip_prefix("application") {
                if rest.starts_with(char::is_whitespace) {
                    let value = rest.trim().trim_end_matches(';').trim();
                    if !value.is_empty() {
                        return Some(value.to_string());
                    }
                }
            }
        }
        depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
    }
    None
}

#[cfg(test)]
mod tests {
    /// Full-app test: a multi-region case is decomposed and reconstructed with -allRegions.
    #[test]
    fn test_multi_region_case_decomposes_and_reconstructs_all_regions() {
        let dir = std::env::temp_dir().join(format!("orion-with-regions-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("constant")).unwrap();
        let args = vec!["-case".to_string(), "c".to_string()];
        assert_eq!(with_regions(&dir, args.clone()), args);
        std::fs::write(dir.join("constant/regionProperties"), "regions ();\n").unwrap();
        assert_eq!(with_regions(&dir, args.clone())[0], "-allRegions");
        assert_eq!(with_regions(&dir, args).len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;
    use stub_backend::StubBackend;
    use wsl2_bridge::OpenFoamVersion;

    fn v2406() -> OpenFoamInstallation {
        OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406",
            OpenFoamVersion::V2406,
        )
    }

    fn v11() -> OpenFoamInstallation {
        OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11)
    }

    /// Epic 5VCJdAl review (no silent fallback): a solver printing `Time = 12 CAD` gets a notice,
    /// not an empty plot that looks like nothing happened.
    #[test]
    fn test_unreadable_time_format_gives_a_notice() {
        let dir = unique_dir("cad");
        let backend = StubBackend::new()
            .with_output(vec![
                "Time = 12 CAD".to_string(),
                "smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.1, No Iterations 3".to_string(),
                "ExecutionTime = 0.1 s  ClockTime = 0 s".to_string(),
            ])
            .with_exit_code(0);
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert!(session.samples().is_empty());
        // Nothing could be judged, so the run is never reported Converged.
        assert_eq!(session.status, RunStatus::Finished);
        assert_eq!(
            session.residual_notice.as_deref(),
            Some(
                "Residuals could not be read from this solver's output (unrecognised time format \
                 '12 CAD'), so convergence on residuals cannot be detected."
            )
        );
    }

    fn residual_lines(iterations: u32) -> Vec<String> {
        (1..=iterations)
            .flat_map(|i| {
                [
                    format!("Time = {i}"),
                    "smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = \
                     0.1, No Iterations 3"
                        .to_string(),
                    "ExecutionTime = 0.1 s  ClockTime = 0 s".to_string(),
                ]
            })
            .collect()
    }

    /// REL-11: the GUI's start runs the solver detached, with its log and exit code in the
    /// case folder, and names the process for the Run History until the run is over; a plain
    /// `start` (a headless sweep) does neither.
    #[test]
    fn test_rel_11_a_detached_start_names_its_solver_process() {
        let dir = unique_dir("rel11-detached");
        let case = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
        let backend = StubBackend::new()
            .with_output(residual_lines(2))
            .with_delay_polls(2)
            .with_exit_code(0);
        let detached = backend.detached_starts();
        let mut session =
            RunSession::start_with(&v2406(), &dir, Box::new(backend), 1, true).unwrap();
        let files = RunFiles {
            log: format!("{case}/log.simpleFoam"),
            exit_file: format!("{case}/{SOLVER_EXIT_FILE}"),
        };
        assert_eq!(
            *detached.lock().unwrap(),
            vec![("simpleFoam".to_string(), files.clone())]
        );
        assert_eq!(
            session.solver_process(),
            Some(DetachedProcess {
                pid: stub_backend::STUB_PID,
                program: "simpleFoam".to_string(),
                files,
            })
        );
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.solver_process(), None);

        let backend = StubBackend::new().with_exit_code(0);
        let detached = backend.detached_starts();
        let session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
        assert!(detached.lock().unwrap().is_empty());
        assert_eq!(session.solver_process(), None);
    }

    /// REL-11: reconnecting to a solver that kept running reads its log again from the first
    /// line — every residual sample is rebuilt, so the history has no gap — and the run then
    /// ends by the solver's own exit code.
    #[test]
    fn test_rel_11_reattach_rebuilds_the_whole_residual_history() {
        let dir = unique_dir("rel11-reattach");
        let process = DetachedProcess {
            pid: 777,
            program: "simpleFoam".to_string(),
            files: solver_run_files("/mnt/c/case", "simpleFoam"),
        };
        let backend = StubBackend::new()
            .with_output(residual_lines(3))
            .with_delay_polls(1)
            .with_exit_code(0);
        let reattached = backend.reattached();
        let mut session =
            RunSession::reattach(&v2406(), &dir, Box::new(backend), 1, &process).unwrap();
        assert_eq!(*reattached.lock().unwrap(), vec![process.clone()]);
        assert_eq!(session.status, RunStatus::Running);
        assert!(
            session.solver_process().is_some(),
            "Stop and the record still apply"
        );
        while session.status == RunStatus::Running {
            session.poll();
        }
        let iterations: Vec<u32> = session.samples().iter().map(|s| s.iteration).collect();
        assert_eq!(iterations, vec![1, 2, 3]);
        assert_eq!(session.status, RunStatus::Finished);
        assert!(session.log_text().contains("reconnected to simpleFoam"));
    }

    /// RUN-07: Pause freezes the run without ending it, Resume lets it go on, and the log says
    /// both; pausing twice or resuming an unpaused run changes nothing.
    #[test]
    fn test_run_07_pause_and_resume_freeze_and_continue_the_run() {
        let dir = unique_dir("run07-pause");
        let backend = StubBackend::new()
            .with_output(residual_lines(3))
            .with_delay_polls(50)
            .with_exit_code(0);
        let pauses = backend.pauses();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
        assert!(!session.is_paused());
        session.unpause().unwrap();
        assert!(pauses.lock().unwrap().is_empty(), "nothing to resume yet");

        session.pause().unwrap();
        session.pause().unwrap();
        assert!(session.is_paused());
        assert_eq!(session.status, RunStatus::Running, "paused is not stopped");
        assert!(session.log_text().contains("Paused"));
        assert_eq!(*pauses.lock().unwrap(), vec![true], "one signal only");

        session.unpause().unwrap();
        assert!(!session.is_paused());
        assert!(session.log_text().contains("Resumed"));
        assert_eq!(*pauses.lock().unwrap(), vec![true, false]);
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished);
    }

    /// RUN-07: a frozen solver would never see "stopAt writeNow" or act on SIGTERM, so every
    /// way of stopping resumes it first; a pause that fails says what to do and the run goes on
    /// unpaused.
    #[test]
    fn test_run_07_stopping_a_paused_run_resumes_it_first() {
        for stop_with_final_write in [true, false] {
            let dir = unique_dir("run07-stop-paused");
            let backend = StubBackend::new().with_delay_polls(50).with_exit_code(0);
            let pauses = backend.pauses();
            let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
            session.pause().unwrap();
            if stop_with_final_write {
                session.stop_with_final_write().unwrap();
            } else {
                session.cancel().unwrap();
            }
            assert_eq!(
                *pauses.lock().unwrap(),
                vec![true, false],
                "resumed before stopping (final write: {stop_with_final_write})"
            );
            assert!(!session.is_paused());
        }

        let dir = unique_dir("run07-pause-fails");
        let backend = StubBackend::new()
            .with_delay_polls(50)
            .with_pause_failing("the solver has not started yet");
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
        let error = session.pause().unwrap_err();
        assert!(
            error.contains("could not be paused") && error.contains("use Stop"),
            "{error}"
        );
        assert!(!session.is_paused());
    }

    /// RUN-02 "post only": a parallel run's results are reconstructed alone — only
    /// `reconstructPar -latestTime -newTimes` runs, no mesher and no solver — and the run ends
    /// Finished; a failing reconstruct fails naming it; a case with no processor folders is
    /// refused before anything starts.
    #[test]
    fn test_run_02_post_only_reconstructs_without_meshing_or_solving() {
        let dir = unique_dir("run02-post");
        std::fs::create_dir_all(dir.join("processor0/100")).unwrap();
        std::fs::create_dir_all(dir.join("processor1/100")).unwrap();
        let backend = StubBackend::new().with_delay_polls(1).with_exit_code(0);
        let obs = backend.observations();
        let mut session = RunSession::reconstruct_only(&v2406(), &dir, Box::new(backend)).unwrap();
        assert_eq!(session.stage_text(), Some("Reconstructing the final time"));
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished);
        let launched: Vec<(String, Vec<String>)> = obs
            .lock()
            .unwrap()
            .iter()
            .map(|o| (o.launched.clone(), o.args.clone()))
            .collect();
        assert_eq!(launched.len(), 1, "{launched:?}");
        assert_eq!(launched[0].0, "reconstructPar");
        assert_eq!(launched[0].1[..2], ["-latestTime", "-newTimes"]);
        assert!(!dir.join(RECONSTRUCT_MARKER).exists());

        let failing = StubBackend::new().with_delay_polls(1).with_exit_code(1);
        let mut session = RunSession::reconstruct_only(&v2406(), &dir, Box::new(failing)).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Failed);
        assert!(
            matches!(&session.failure, Some(RunFailure::ProgramExited { program, .. }) if program == "reconstructPar"),
            "{:?}",
            session.failure
        );

        let empty = unique_dir("run02-post-empty");
        let refused = RunSession::reconstruct_only(&v2406(), &empty, Box::new(StubBackend::new()));
        match refused {
            Err(BackendError::ProcessError(why)) => {
                assert!(why.contains("no processor folders"), "{why}");
                assert!(why.ends_with("first."), "{why}");
            }
            other => panic!("expected a refusal, got {:?}", other.map(|s| s.status)),
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    /// REL-13 — Given a run whose GUI crashed mid-solve (the session is lost without any
    /// cleanup), When the app starts again and reconnects to the solver, Then the residual
    /// history and the force history both show from iteration 1 with zero missing points: both
    /// are rebuilt from the files on disk (the solver log, postProcessing/forceCoeffs), not from
    /// anything the crashed GUI held in memory.
    #[test]
    fn test_rel_13_crash_and_restart_shows_every_residual_and_force_point() {
        let dir = unique_dir("rel13-crash");
        let post = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&post).unwrap();
        let force_rows = |n: u32| {
            let mut text = "# Time Cm Cd Cl\n".to_string();
            for i in 1..=n {
                text.push_str(&format!("{i} 0.01 0.0{i} 0.03\n"));
            }
            text
        };
        std::fs::write(post.join("forceCoeffs.dat"), force_rows(3)).unwrap();

        // The first run of the app sees three iterations, then crashes: nothing it held in
        // memory survives, and its Drop never runs.
        let mut batches = vec![residual_lines(3)];
        batches.extend(std::iter::repeat_n(Vec::new(), 50));
        let backend = StubBackend::new()
            .with_output_per_poll(batches)
            .with_exit_code(0);
        let mut first = RunSession::start_with(&v2406(), &dir, Box::new(backend), 1, true).unwrap();
        for _ in 0..10 {
            first.poll();
        }
        assert_eq!(first.samples().len(), 3, "the first run saw iterations 1-3");
        assert_eq!(first.force_coeff_samples().len(), 3);
        std::mem::forget(first);

        // The solver carries on to iteration 6 while the app is down.
        std::fs::write(post.join("forceCoeffs.dat"), force_rows(6)).unwrap();
        let process = DetachedProcess {
            pid: 4242,
            program: "simpleFoam".to_string(),
            files: solver_run_files("/mnt/c/case", "simpleFoam"),
        };
        let backend = StubBackend::new()
            .with_output(residual_lines(6))
            .with_delay_polls(1)
            .with_exit_code(0);
        let mut session =
            RunSession::reattach(&v2406(), &dir, Box::new(backend), 1, &process).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        let residual_points: Vec<u32> = session.samples().iter().map(|s| s.iteration).collect();
        assert_eq!(residual_points, (1..=6).collect::<Vec<_>>());
        let force_points: Vec<u32> = session
            .force_coeff_samples()
            .iter()
            .map(|s| s.iteration)
            .collect();
        assert_eq!(force_points, (1..=6).collect::<Vec<_>>());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-11: a solver that ended unobserved, with no exit code and no `End` line, fails under
    /// its own name; the same code from a solver this session started is just its exit code.
    #[test]
    fn test_rel_11_an_unobserved_end_is_named() {
        let dir = unique_dir("rel11-unknown");
        let process = DetachedProcess {
            pid: 777,
            program: "simpleFoam".to_string(),
            files: solver_run_files("/mnt/c/case", "simpleFoam"),
        };
        let backend = StubBackend::new().with_exit_code(wsl2_bridge::REATTACH_EXIT_UNKNOWN);
        let mut session =
            RunSession::reattach(&v2406(), &dir, Box::new(backend), 1, &process).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(
            session.failure,
            Some(RunFailure::EndedUnobserved {
                program: "simpleFoam".to_string()
            })
        );

        let backend = StubBackend::new().with_exit_code(wsl2_bridge::REATTACH_EXIT_UNKNOWN);
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert!(matches!(
            session.failure,
            Some(RunFailure::ProgramExited { code: 122, .. })
        ));
    }

    /// (launched program, args) of every start the stub saw.
    fn started(
        obs: &std::sync::Arc<std::sync::Mutex<Vec<stub_backend::StartObservation>>>,
    ) -> Vec<(String, Vec<String>)> {
        obs.lock()
            .unwrap()
            .iter()
            .map(|o| (o.launched.clone(), o.args.clone()))
            .collect()
    }

    /// TOR-04-YpbpMsh / TOR-04-FYjFDY2: with OpenFOAM 11 chosen, the run starts `foamRun
    /// -solver incompressibleFluid` in that installation's distribution; with v2406 chosen it
    /// starts `simpleFoam`. A failure names the program that actually ran.
    #[test]
    fn test_tor_04_ypbpmsh_tor_04_fyjfdy2_solver_follows_the_chosen_version() {
        let dir = unique_dir("dialect-11");
        let backend = StubBackend::new().with_exit_code(3);
        let obs = backend.observations();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 1).unwrap();
        let case = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
        assert_eq!(
            started(&obs),
            vec![(
                "foamRun".to_string(),
                vec![
                    "-solver".to_string(),
                    "incompressibleFluid".to_string(),
                    "-case".to_string(),
                    case,
                ]
            )]
        );
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(
            session.failure,
            Some(RunFailure::ProgramExited {
                program: "foamRun".to_string(),
                code: 3
            })
        );

        let backend = StubBackend::new().with_exit_code(0);
        let obs = backend.observations();
        let _session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
        assert_eq!(started(&obs)[0].0, "simpleFoam");
    }

    /// TOR-04-YpbpMsh: a parallel OpenFOAM 11 run starts `mpirun -np 4 foamRun -solver
    /// incompressibleFluid -parallel`.
    #[test]
    fn test_tor_04_ypbpmsh_parallel_v11_runs_foamrun_under_mpirun() {
        let dir = unique_dir("dialect-11-parallel");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(4, "1000");
        let obs = backend.observations();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 4).unwrap();
        session.poll();
        let programs = started(&obs);
        assert_eq!(programs[1].0, "mpirun");
        assert_eq!(
            programs[1].1[..7],
            [
                "-np",
                "4",
                "foamRun",
                "-solver",
                "incompressibleFluid",
                "-parallel",
                "-case"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The bridge's missing-environment exit names the chosen installation's own bashrc and
    /// the Settings screen, for any version.
    #[test]
    fn test_missing_installation_names_its_bashrc() {
        let failure = classify_exit(
            RunFailure::ProgramExited {
                program: "foamRun".to_string(),
                code: wsl2_bridge::OPENFOAM_ENV_MISSING_EXIT_CODE,
            },
            &v11(),
        );
        let text = failure.to_string();
        assert!(text.contains("'/opt/openfoam11/etc/bashrc'"), "{text}");
        assert!(text.contains("Settings > OpenFOAM"), "{text}");
        assert!(!text.contains("v2406"), "{text}");
    }

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(|l| l.to_string()).collect()
    }

    /// TOR-04-alxx3vv: a new sample is added each time a batch of output arrives — the
    /// structural proof a new plot point appears per iteration, since `poll` is called every UI
    /// frame, far under the 1-second bound the TOR names.
    #[test]
    fn test_poll_adds_a_new_sample_as_each_iterations_lines_arrive() {
        let backend = StubBackend::new()
            .with_output_per_poll(vec![
                lines("Time = 1\nsmoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.1, No Iterations 3"),
                lines("Time = 2\nsmoothSolver:  Solving for Ux, Initial residual = 0.1, Final residual = 0.05, No Iterations 2"),
                lines("Time = 3\nsmoothSolver:  Solving for Ux, Initial residual = 0.05, Final residual = 0.02, No Iterations 2"),
                Vec::new(), // trailing empty batch so the 3rd poll above doesn't also see the exit
            ])
            .with_exit_code(0);
        let mut session = RunSession::start(&v2406(), &unique_dir("case"), Box::new(backend), 1)
            .expect("stub backend should start");

        let e1 = session.poll();
        assert_eq!(e1, RunEvent::Progress);
        assert_eq!(session.samples().len(), 0, "iteration 1 is still open");

        let e2 = session.poll();
        assert_eq!(e2, RunEvent::Progress);
        assert_eq!(session.samples().len(), 1, "Time=2 finalized iteration 1");

        let e3 = session.poll();
        assert_eq!(e3, RunEvent::Progress);
        assert_eq!(session.samples().len(), 2, "Time=3 finalized iteration 2");
    }

    /// TOR-04-J9U9MFT: cancelling stops the backend process and marks the run Stopped, keeps
    /// the written time directories, and makes `controlDict` restart from `latestTime` (only its
    /// `startFrom` line changes).
    #[test]
    fn test_cancel_stops_process_keeps_time_dirs_and_makes_case_resumable() {
        let dir = unique_dir("cancel");
        std::fs::create_dir_all(dir.join("100")).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("100/U"), b"fake time directory").unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application     simpleFoam;\nstartFrom       startTime;\nendTime         1000;\n",
        )
        .unwrap();

        let backend = StubBackend::new()
            .with_keeps_running()
            .with_exit_after_cancel_polls(2);
        let running = backend.running_flag();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 1)
            .expect("stub backend should start");
        assert!(running.load(std::sync::atomic::Ordering::SeqCst));

        assert_eq!(session.cancel(), Ok(()));
        // Issue #101: not Stopped (and not resumable) until the process has really ended.
        for _ in 0..2 {
            assert!(session.is_stopping());
            assert_eq!(session.status, RunStatus::Running);
            assert_eq!(session.stage_text(), Some("Stopping the solver"));
            assert!(running.load(std::sync::atomic::Ordering::SeqCst));
            assert_eq!(session.poll(), RunEvent::NoChange);
        }
        assert_eq!(session.poll(), RunEvent::Stopped);
        assert!(!session.is_stopping());
        assert_eq!(session.stop_note, None);
        assert_eq!(session.status, RunStatus::Stopped);
        assert!(!running.load(std::sync::atomic::Ordering::SeqCst));
        assert!(
            dir.join("100/U").exists(),
            "cancel must not touch the case directory's time directories"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("system/controlDict")).unwrap(),
            "application     simpleFoam;\nstartFrom       latestTime;\nendTime         1000;\n"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101: a process that ignores the stop request is ended (with everything it
    /// started) once `stop_timeout` passes; the run is then Stopped and the note says the last
    /// time step was not finished.
    #[test]
    fn test_issue_101_a_process_that_does_not_stop_is_killed_after_the_timeout() {
        let dir = unique_dir("cancel-ignored");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_ignores_cancel();
        let running = backend.running_flag();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 1).unwrap();
        session.stop_timeout = std::time::Duration::from_millis(50);
        assert_eq!(session.cancel(), Ok(()));
        assert_eq!(
            session.poll(),
            RunEvent::NoChange,
            "still within the timeout"
        );
        assert!(running.load(std::sync::atomic::Ordering::SeqCst));
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert_eq!(session.poll(), RunEvent::Progress, "killed");
        assert!(!running.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(session.poll(), RunEvent::Stopped);
        let note = session.stop_note.clone().expect("says so");
        assert!(note.contains("did not stop within 0 s"), "{note}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review (UX Baseline: over 10 s can be cancelled): while the run waits for a
    /// stopping process, "Kill now" ends it and everything it started at once — long before
    /// `stop_timeout` — and the run is then Stopped with a note saying so. It does nothing when
    /// the run is not stopping, or was already killed.
    #[test]
    fn test_issue_101_kill_now_ends_a_stopping_process_before_the_timeout() {
        let dir = unique_dir("kill-now");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_ignores_cancel();
        let running = backend.running_flag();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 1).unwrap();
        session.stop_timeout = std::time::Duration::from_secs(600);
        session.kill_now();
        assert!(!session.can_kill_now(), "not stopping: nothing to kill");
        assert!(running.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(session.cancel(), Ok(()));
        assert!(session.can_kill_now());
        assert_eq!(session.poll(), RunEvent::NoChange, "ignoring the stop");
        assert!(running.load(std::sync::atomic::Ordering::SeqCst));
        session.kill_now();
        assert!(!running.load(std::sync::atomic::Ordering::SeqCst), "killed");
        assert!(!session.can_kill_now(), "once");
        assert!(session.is_stopping(), "still waiting for it to be gone");
        assert_eq!(session.poll(), RunEvent::Stopped);
        assert!(session.stop_note.clone().unwrap().contains("Kill now"));
        assert!(session.log_text().contains("Kill now"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: Kill now does nothing once the process has already ended (no signal to
    /// a possibly reused id, no false "ended with Kill now" note).
    #[test]
    fn test_issue_101_kill_now_after_the_process_ended_does_nothing() {
        let dir = unique_dir("kill-now-ended");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        let backend = StubBackend::new().with_keeps_running();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 1).unwrap();
        assert_eq!(session.cancel(), Ok(()));
        assert!(session.can_kill_now());
        session.kill_now();
        assert!(session.can_kill_now(), "nothing was killed");
        assert!(session.stop_note.is_none());
        assert!(!session.log_text().contains("Kill now"));
        assert_eq!(session.poll(), RunEvent::Stopped);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: a kill that could not be sent is reported with its next action and is
    /// never claimed as "ended": after the grace period the run is Stopped with
    /// `process_unconfirmed`, which keeps Resume off until the user says the solver is gone.
    #[test]
    fn test_issue_101_a_failed_kill_is_reported_and_leaves_the_process_unconfirmed() {
        let dir = unique_dir("kill-fails");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_force_stop_error();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 1).unwrap();
        session.force_stop_grace = std::time::Duration::from_millis(30);
        assert_eq!(session.cancel(), Ok(()));
        session.kill_now();
        assert!(session.log_text().contains("could not be ended"));
        assert!(session.log_text().contains("wsl --shutdown"));
        assert!(!session.log_text().contains("Kill now; ending"));
        assert!(session.stop_note.is_none(), "never claimed as ended");
        let mut polls = 0;
        while session.status == RunStatus::Running {
            session.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
            polls += 1;
            assert!(polls < 2000);
        }
        assert!(session.process_unconfirmed);
        assert!(
            wsl2_bridge::unconfirmed_refusal(&dir).is_some(),
            "the case is marked"
        );
        assert!(session.stop_note.clone().unwrap().contains("Resume is off"));
        session.acknowledge_process_gone();
        assert!(!session.process_unconfirmed);
        assert_eq!(
            wsl2_bridge::unconfirmed_refusal(&dir),
            None,
            "the mark is cleared"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: what a kill means is said per stage — during the reconstruct it is the
    /// half-written time that is rebuilt, not "the last complete time directory".
    #[test]
    fn test_issue_101_the_kill_note_names_the_stage() {
        let (dir, backend) = reconstruct_case("issue-101-kill-note");
        let backend = backend.with_delay_polls(3).with_ignores_cancel();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        poll_to_reconstruct(&mut session);
        session.cancel().unwrap();
        session.kill_now();
        let note = session.stop_note.clone().unwrap();
        assert!(note.contains("reconstructing the final time"), "{note}");
        assert!(note.contains("Resume"), "{note}");
        assert!(!note.contains("before it finished its time step"), "{note}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: while the cleanup runs the session is still Running and stopping (so a
    /// new run, a project switch and closing the project are refused on screen), and dropping it
    /// never blocks on the cleanup thread.
    #[test]
    fn test_issue_101_a_cleaning_session_stays_running_and_dropping_it_does_not_wait() {
        let (dir, backend) = reconstruct_case("issue-101-drop-cleaning");
        let backend = backend.with_delay_polls(3).with_exit_after_cancel_polls(1);
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        poll_to_reconstruct(&mut session);
        session.cancel().unwrap();
        let mut polls = 0;
        while !matches!(session.stage, Stage::Cleaning { .. }) {
            session.poll();
            polls += 1;
            assert!(polls < 2000, "never cleaning");
        }
        assert_eq!(session.status, RunStatus::Running);
        assert!(session.is_stopping());
        assert_eq!(
            session.stage_text(),
            Some("Removing the stopped run's incomplete time")
        );
        let began = std::time::Instant::now();
        drop(session);
        assert!(began.elapsed() < std::time::Duration::from_secs(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: a case with an unconfirmed process refuses every start in it, with the
    /// reason and the next action, until the user confirms the process is gone.
    #[test]
    fn test_issue_101_a_case_with_an_unconfirmed_process_refuses_to_start() {
        let dir = unique_dir("unconfirmed-start");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        wsl2_bridge::mark_unconfirmed(&dir).unwrap();
        let Err(BackendError::ProcessError(reason)) =
            RunSession::start(&v2406(), &dir, Box::new(StubBackend::new()), 1)
        else {
            panic!("a start was allowed");
        };
        assert!(reason.contains("wsl --shutdown"), "{reason}");
        wsl2_bridge::clear_unconfirmed(&dir).unwrap();
        assert!(RunSession::start(&v2406(), &dir, Box::new(StubBackend::new()), 1).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: a stopped reconstruct's half-written time is removed on a worker
    /// thread — the run stays stopping (nothing else may run) until it reports, and the case is
    /// not touched on the polling thread.
    #[test]
    fn test_issue_101_cleanup_after_a_stopped_reconstruct_runs_off_the_polling_thread() {
        let (dir, backend) = reconstruct_case("issue-101-cleanup-thread");
        let backend = backend.with_delay_polls(3).with_exit_after_cancel_polls(1);
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        poll_to_reconstruct(&mut session);
        session.cancel().unwrap();
        let mut saw_cleaning = false;
        let mut polls = 0;
        while session.status == RunStatus::Running {
            session.poll();
            if session.status == RunStatus::Running
                && matches!(session.stage, Stage::Cleaning { .. })
            {
                saw_cleaning = true;
                assert!(session.is_stopping(), "still stopping while cleaning");
                assert_eq!(
                    session.stage_text(),
                    Some("Removing the stopped run's incomplete time")
                );
            }
            polls += 1;
            assert!(polls < 2000);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(saw_cleaning, "the cleanup ran as its own stage");
        assert_eq!(session.status, RunStatus::Stopped);
        assert!(!dir.join("1000").exists());
        assert!(!dir.join(RECONSTRUCT_MARKER).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: when the stopped process cannot be confirmed gone (even Kill did not
    /// end it), its half-written time is NOT deleted — it may still be writing it. The marker
    /// stays for the next start to clean up, and the log and `stop_note` say so.
    #[test]
    fn test_issue_101_an_unconfirmed_process_keeps_its_time_and_marker_for_the_next_start() {
        let (dir, backend) = reconstruct_case("issue-101-unconfirmed");
        let backend = backend.with_delay_polls(3).with_survives_force_stop();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        poll_to_reconstruct(&mut session);
        session.stop_timeout = std::time::Duration::ZERO;
        session.force_stop_grace = std::time::Duration::from_millis(30);
        session.cancel().unwrap();
        let mut polls = 0;
        while session.status == RunStatus::Running {
            session.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
            polls += 1;
            assert!(polls < 1000);
        }
        assert_eq!(session.status, RunStatus::Stopped);
        assert!(session
            .stop_note
            .clone()
            .unwrap()
            .contains("could not be confirmed stopped"));
        assert!(dir.join("1000").is_dir(), "half-written time left in place");
        assert!(dir.join(RECONSTRUCT_MARKER).is_file(), "marker kept");
        assert!(session.log_text().contains("could not be confirmed ended"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #134 review: a marked root time with no `processor0/<time>` to check it against (the
    /// processor folders were removed) is kept — it could not be rebuilt if deleted — and only
    /// the stale marker goes; the log says so.
    #[test]
    fn test_issue_134_a_marked_time_without_a_processor_copy_is_kept() {
        let dir = unique_dir("issue-134-no-copy");
        std::fs::create_dir_all(dir.join("1000")).unwrap();
        std::fs::write(dir.join("1000/U"), "FoamFile {}\n").unwrap();
        std::fs::write(dir.join(RECONSTRUCT_MARKER), "1000").unwrap();
        let session = RunSession::start(&v2406(), &dir, Box::new(StubBackend::new()), 1).unwrap();
        assert!(dir.join("1000/U").is_file(), "kept");
        assert!(!dir.join(RECONSTRUCT_MARKER).exists(), "marker cleared");
        assert!(session
            .log_text()
            .contains("no processor copy of it to check it against"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101: a parallel converged run whose solver missed its final write is stopped, and
    /// F27: a transient run rebuilds every new written time; a steady one the final time only.
    #[test]
    fn a_transient_reconstruct_rebuilds_every_new_time() {
        let t = transient_reconstruct_args("/c".into());
        assert_eq!(t, ["-newTimes", "-case", "/c"]);
        assert_eq!(reconstruct_args("/c".into())[0], "-latestTime");
    }

    /// `reconstructPar` starts only once the stopped solver has ended — never while it may still
    /// be writing the processor folders.
    #[test]
    fn test_issue_101_final_write_timeout_reconstructs_only_after_the_solver_ended() {
        let dir = converging_case("monitored-timeout-parallel");
        let backend = StubBackend::new()
            .with_keeps_running_program("simpleFoam")
            .with_exit_after_cancel_polls(3)
            .with_simulated_decomposition(2, "101");
        let obs = backend.observations();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        session.convergence_criterion = Some(cd_criterion());
        session.final_write_timeout = std::time::Duration::ZERO;
        let mut polls = 0;
        while !session.is_stopping() {
            session.poll();
            polls += 1;
            assert!(polls < 20, "never stopped the solver");
        }
        for _ in 0..3 {
            assert_eq!(
                obs.lock().unwrap().len(),
                2,
                "no reconstruct while stopping"
            );
            session.poll();
        }
        assert_eq!(session.poll(), RunEvent::Progress, "reconstructing");
        let programs: Vec<String> = obs
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.program.clone())
            .collect();
        assert_eq!(programs, ["decomposePar", "simpleFoam", "reconstructPar"]);
        assert_eq!(session.poll(), RunEvent::Converged);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-J9U9MFT: a case with no `controlDict` cannot be made resumable, and says so with
    /// the next action rather than silently claiming success.
    #[test]
    fn test_ensure_resumable_names_a_missing_control_dict() {
        let dir = unique_dir("no-control-dict");
        std::fs::create_dir_all(&dir).unwrap();
        let err = ensure_resumable(&dir).unwrap_err();
        assert!(
            err.contains("system/controlDict could not be read"),
            "{err}"
        );
        assert!(
            err.contains("Write the case again from Case Setup"),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Item 10 (security baseline / WSL2 paths): the solver gets the case's `/mnt/<drive>/...`
    /// WSL2 path as its own `-case` argument — never the raw Windows path.
    #[test]
    #[cfg_attr(not(windows), ignore = "uses Windows paths")]
    fn test_start_passes_the_wsl_path_of_the_case() {
        let dir = unique_dir("wsl-path");
        std::fs::create_dir_all(&dir).unwrap();
        let expected = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
        let backend = StubBackend::new().with_keeps_running();
        let session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap();
        assert_eq!(session.case_dir_arg, expected);
        assert!(expected.starts_with("/mnt/"));
        assert!(!expected.contains('\\'));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-21: starting a run sets the residuals function object ORION wrote to the
    /// starting installation's type name — `residuals` for OpenFOAM 11, `solverInfo` for v2406.
    /// (Starting refuses a non-Windows path on Linux, so this is confirmed by Windows CI.)
    #[test]
    fn test_phy_21_start_sets_the_residuals_type_for_the_version() {
        use case_writer::function_objects::{apply_function_objects, FunctionObjectsConfig};
        let dir = unique_dir("residuals-type");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        let config = FunctionObjectsConfig {
            residual_fields: Some(vec!["p".into(), "U".into()]),
            ..FunctionObjectsConfig::default()
        };
        std::fs::write(
            dir.join("system/controlDict"),
            apply_function_objects("application simpleFoam;\n", &config),
        )
        .unwrap();
        let control = || std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        let backend = StubBackend::new().with_keeps_running();
        drop(RunSession::start(&v11(), &dir, Box::new(backend), 1).unwrap());
        assert!(
            control().contains("type            residuals;"),
            "{}",
            control()
        );
        assert!(!control().contains("solverInfo"), "{}", control());
        let backend = StubBackend::new().with_keeps_running();
        drop(RunSession::start(&v2406(), &dir, Box::new(backend), 1).unwrap());
        assert!(
            control().contains("type            solverInfo;"),
            "{}",
            control()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-g5MAzhl: losing the distribution mid-run is reported as `Unreachable`, while a
    /// solver that ran and exited non-zero is reported as its own named crash.
    #[test]
    fn test_mid_run_unreachable_and_solver_crash_are_distinct_failures() {
        let backend = StubBackend::new()
            .with_output_per_poll(vec![lines("Time = 1")])
            .with_unreachable_after_output();
        let mut session =
            RunSession::start(&v2406(), &unique_dir("case"), Box::new(backend), 1).unwrap();
        assert_eq!(
            session.poll(),
            RunEvent::Failed(RunFailure::Unreachable {
                distribution: "Ubuntu".to_string()
            })
        );

        let backend = StubBackend::new()
            .with_output_per_poll(vec![lines("Time = 1")])
            .with_exit_code(139);
        let mut session =
            RunSession::start(&v2406(), &unique_dir("case"), Box::new(backend), 1).unwrap();
        assert_eq!(
            session.poll(),
            RunEvent::Failed(RunFailure::ProgramExited {
                program: "simpleFoam".to_string(),
                code: 139
            })
        );
    }

    /// TOR-04-TOXhzlQ: once residuals cross the written `fvSolution` criteria on a successful
    /// exit, the run is marked Converged.
    #[test]
    fn test_poll_marks_converged_once_residuals_cross_criteria() {
        let backend = StubBackend::new()
            .with_output_per_poll(vec![lines(
                "Time = 1
smoothSolver:  Solving for Ux, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
smoothSolver:  Solving for Uy, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
smoothSolver:  Solving for Uz, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
GAMG:  Solving for p, Initial residual = 0.00005, Final residual = 0.000005, No Iterations 5",
            )])
            .with_exit_code(0);
        let mut session = RunSession::start(&v2406(), &unique_dir("case"), Box::new(backend), 1)
            .expect("stub backend should start");

        // The single batch both delivers the converging residuals and empties the backend's
        // queue, so this one `poll` call both parses them and detects the exit.
        let event = session.poll();
        assert_eq!(event, RunEvent::Converged);
        assert_eq!(session.status, RunStatus::Converged);
    }

    /// The "Converged" label follows the residual targets the wizard wrote into the case's
    /// `fvSolution`: the same residuals that are Converged under the defaults are only Finished
    /// when the user asked for tighter targets.
    #[test]
    fn test_converged_follows_the_cases_own_residual_targets() {
        let case = unique_dir("case");
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(
            case.join("system/fvSolution"),
            "SIMPLE\n{\n    residualControl\n    {\n        p 1e-6;\n        U 1e-7;\n    }\n}\n",
        )
        .unwrap();
        let backend = StubBackend::new()
            .with_output_per_poll(vec![lines(
                "Time = 1
smoothSolver:  Solving for Ux, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
smoothSolver:  Solving for Uy, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
GAMG:  Solving for p, Initial residual = 0.00005, Final residual = 0.000005, No Iterations 5",
            )])
            .with_exit_code(0);
        let mut session = RunSession::start(&v2406(), &case, Box::new(backend), 1)
            .expect("stub backend should start");
        assert_eq!(session.residual_targets.p, 1e-6);
        assert_eq!(session.poll(), RunEvent::FinishedNotConverged);
        assert_eq!(session.status, RunStatus::Finished);
    }

    /// TOR-04-g5MAzhl: a backend unreachable at start never produces a session — the caller
    /// gets the error directly, the same shape REIorbV used for an unreachable mesh stage.
    #[test]
    fn test_unreachable_backend_fails_to_start() {
        let backend = StubBackend::forced_unreachable("Ubuntu");
        let result = RunSession::start(&v2406(), &unique_dir("case"), Box::new(backend), 1);
        assert_eq!(
            result.err(),
            Some(BackendError::Unreachable {
                distribution: "Ubuntu".to_string()
            })
        );
    }

    /// Security hardening: a case path containing a shell metacharacter is refused before ever
    /// reaching the backend, rather than passed through to `wsl.exe`/the distribution's shell.
    #[test]
    fn test_start_rejects_case_path_with_shell_metacharacters() {
        let backend = StubBackend::new();
        let result = RunSession::start(
            &v2406(),
            std::path::Path::new("/tmp/case; rm -rf ~"),
            Box::new(backend),
            1,
        );
        assert!(
            result.is_err(),
            "a path with a shell metacharacter must be rejected"
        );
    }

    /// REL-15: a resumed run starts with the stopped run's residual samples, coefficients and
    /// log, so the plots and log continue with no gap and nothing is counted twice.
    #[test]
    fn test_rel_15_continue_from_carries_samples_and_log() {
        let dir = unique_dir("rel15-continue");
        let sample = |iteration: u32| ResidualSample {
            iteration,
            fields: [("p".to_string(), 1.0 / f64::from(iteration))].into(),
            ..Default::default()
        };
        let coeff = |iteration: u32| ForceCoeffSample {
            iteration,
            time: f64::from(iteration),
            cl: 0.1,
            cd: 0.2,
            cm: 0.0,
        };
        let mut previous = RunSession::assemble(
            Box::new(StubBackend::new()),
            &v2406(),
            &dir,
            "/c".into(),
            1,
            Stage::Solving,
        );
        previous.samples = (1..=3).map(sample).collect();
        previous.force_coeff_samples = (1..=3).map(coeff).collect();
        previous.log_text = "Time = 1\nTime = 2\nTime = 3\n".into();
        let mut resumed = RunSession::assemble(
            Box::new(StubBackend::new()),
            &v2406(),
            &dir,
            "/c".into(),
            1,
            Stage::Solving,
        );
        resumed.samples = vec![sample(4)];
        // A coefficient row the resumed solver repeats (time 3) is not added twice.
        resumed.force_coeff_samples = vec![coeff(3), coeff(4)];
        resumed.log_text = "Time = 4\n".into();
        // The restart line opens the resumed part of the one continuing log.
        resumed.prepend_log_line("ORION: restarting from the latest time: time 3");
        assert!(resumed.earlier_log().is_empty(), "not resumed yet");
        resumed.continue_from(&previous, None);
        // RUN-17: the stopped run's log is kept for the log view (the file is rewritten).
        assert_eq!(&*resumed.earlier_log(), "Time = 1\nTime = 2\nTime = 3\n");
        let iterations: Vec<u32> = resumed.samples().iter().map(|s| s.iteration).collect();
        assert_eq!(iterations, [1, 2, 3, 4], "no gap in the iteration numbers");
        let coeffs: Vec<u32> = resumed
            .force_coeff_samples()
            .iter()
            .map(|s| s.iteration)
            .collect();
        assert_eq!(coeffs, [1, 2, 3, 4]);
        assert_eq!(
            resumed.log_text(),
            "Time = 1\nTime = 2\nTime = 3\nORION: restarting from the latest time: time 3\n\
             Time = 4\n"
        );
    }

    fn unique_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-session-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    fn programs_of(
        obs: &std::sync::Arc<std::sync::Mutex<Vec<stub_backend::StartObservation>>>,
    ) -> Vec<String> {
        obs.lock()
            .unwrap()
            .iter()
            .map(|o| o.program.clone())
            .collect()
    }

    /// PHY-17: a potential-flow start runs `potentialFoam -writep -case <case>` first and the
    /// solver once it ended well (on one core and, decomposed first, on two); a resumed case
    /// (a time after 0) goes straight to the solver; a failed potentialFoam fails the run
    /// naming it, and the solver never starts.
    #[test]
    fn test_phy_17_potential_flow_runs_before_the_solver_only_from_the_beginning() {
        use case_writer::initial_conditions::{self, InitialCondition};
        let dir = unique_dir("phy17");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        std::fs::write(
            dir.join("system/fvSolution"),
            initial_conditions::marker(InitialCondition::PotentialFlow, None),
        )
        .unwrap();
        let backend = StubBackend::new().with_exit_code(0);
        let obs = backend.observations();
        let mut session =
            RunSession::start_with(&v2406(), &dir, Box::new(backend), 1, false).unwrap();
        assert_eq!(
            session.stage_text(),
            Some("Initialising the fields (potential flow)")
        );
        assert_eq!(programs_of(&obs), ["potentialFoam"]);
        let args = obs.lock().unwrap()[0].args.clone();
        assert_eq!(args[..2], ["-writep".to_string(), "-case".to_string()]);
        assert_eq!(session.poll(), RunEvent::Progress);
        assert_eq!(programs_of(&obs), ["potentialFoam", "simpleFoam"]);
        assert!(session
            .log_text()
            .contains("ORION: initialising the fields with potentialFoam before the solver"));

        // Two cores: potentialFoam, then decomposePar.
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(2, "100");
        let obs = backend.observations();
        let mut session =
            RunSession::start_with(&v2406(), &dir, Box::new(backend), 2, false).unwrap();
        assert_eq!(session.poll(), RunEvent::Progress);
        assert_eq!(programs_of(&obs), ["potentialFoam", "decomposePar"]);
        drop(session);
        for i in 0..2 {
            let _ = std::fs::remove_dir_all(dir.join(format!("processor{i}")));
        }

        // A failed potentialFoam.
        let backend = StubBackend::new().with_program_exit_code("potentialFoam", 1);
        let obs = backend.observations();
        let mut session =
            RunSession::start_with(&v2406(), &dir, Box::new(backend), 1, false).unwrap();
        assert!(matches!(
            session.poll(),
            RunEvent::Failed(RunFailure::ProgramExited { ref program, code: 1 }) if program == "potentialFoam"
        ));
        assert_eq!(programs_of(&obs), ["potentialFoam"]);

        // A resumed case: straight to the solver.
        std::fs::create_dir_all(dir.join("100")).unwrap();
        let backend = StubBackend::new().with_exit_code(0);
        let obs = backend.observations();
        let _session = RunSession::start_with(&v2406(), &dir, Box::new(backend), 1, false).unwrap();
        assert_eq!(programs_of(&obs), ["simpleFoam"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-17: a mapped start runs `mapFields <previous> -consistent -sourceTime latestTime
    /// -case <case>` and then the solver; a previous case that is missing or has no solution
    /// stops the run before anything starts, naming only its folder.
    #[test]
    fn test_phy_17_mapped_start_runs_map_fields_from_the_previous_solution() {
        use case_writer::initial_conditions::{self, InitialCondition};
        let root = unique_dir("phy17-map");
        let dir = root.join("fine");
        let coarse = root.join("coarse");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        std::fs::write(
            dir.join("system/fvSolution"),
            initial_conditions::marker(InitialCondition::MapFromPrevious, Some(&coarse)),
        )
        .unwrap();
        let err = RunSession::start_with(&v2406(), &dir, Box::new(StubBackend::new()), 1, false)
            .err()
            .expect("no previous solution: refused");
        let text = format!("{err:?}");
        assert!(
            text.contains("'coarse', was not found or has no solution yet"),
            "{text}"
        );
        assert!(!text.contains(&*root.to_string_lossy()), "{text}");
        std::fs::create_dir_all(coarse.join("system")).unwrap();
        std::fs::create_dir_all(coarse.join("200")).unwrap();
        std::fs::write(coarse.join("system/controlDict"), "endTime 200;\n").unwrap();
        let backend = StubBackend::new().with_exit_code(0);
        let obs = backend.observations();
        let mut session =
            RunSession::start_with(&v2406(), &dir, Box::new(backend), 1, false).unwrap();
        assert_eq!(
            session.stage_text(),
            Some("Mapping the fields from the previous solution")
        );
        let args = obs.lock().unwrap()[0].args.clone();
        assert_eq!(args[1..4], ["-consistent", "-sourceTime", "latestTime"]);
        assert!(args[0].ends_with("coarse"), "{args:?}");
        assert_eq!(session.poll(), RunEvent::Progress);
        assert_eq!(programs_of(&obs), ["mapFields", "simpleFoam"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// TOR-04-RGQuJRC: starting with a core count above 1 decomposes the case before the solver
    /// starts, and reconstructs the final time directory once the solver (run via `mpirun`)
    /// exits.
    #[test]
    fn test_parallel_run_decomposes_runs_parallel_and_reconstructs() {
        let dir = unique_dir("parallel");
        std::fs::create_dir_all(&dir).unwrap();

        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(4, "1000");
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 4).expect("should start");

        for i in 0..4 {
            assert!(
                dir.join(format!("processor{i}")).exists(),
                "processor{i} should exist before the solver started"
            );
        }

        let decompose_dict = std::fs::read_to_string(dir.join("system/decomposeParDict")).unwrap();
        assert!(decompose_dict.contains("numberOfSubdomains 4;"));

        // Decomposing -> Solving.
        let e1 = session.poll();
        assert_eq!(e1, RunEvent::Progress);
        // Solving -> Reconstructing.
        let e2 = session.poll();
        assert_eq!(e2, RunEvent::Progress);
        // Reconstructing -> done.
        let e3 = session.poll();
        assert_eq!(e3, RunEvent::FinishedNotConverged);

        assert!(dir.join("1000").exists(), "final time dir reconstructed");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes an empty file at `case_dir/relative`, creating its folders.
    fn touch(case_dir: &Path, relative: &str) {
        let path = case_dir.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    /// Issue #79 / TOR-04-RGQuJRC: a 6-core parallel mesh left `processor0..processor5` with its
    /// own processor meshes. A 2-core solve removes them all before `decomposePar -force` runs
    /// (OpenFOAM 11 refuses even `-force` over snappyHexMesh's processor meshes), keeps the case
    /// root's mesh and fields, and runs through to the reconstruct.
    #[test]
    fn test_issue_79_parallel_solve_replaces_a_parallel_mesh_runs_processor_folders() {
        let dir = unique_dir("issue-79-mesh-leftovers");
        touch(&dir, "constant/polyMesh/owner");
        touch(&dir, "0/U");
        for i in 0..6 {
            touch(&dir, &format!("processor{i}/constant/polyMesh/owner"));
            touch(&dir, &format!("processor{i}/0/U"));
        }
        touch(&dir, "processorX/keep");
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(2, "1000");
        let obs = backend.observations();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished, "{:?}", session.failure);
        let observations = obs.lock().unwrap().clone();
        let programs: Vec<&str> = observations.iter().map(|o| o.program.as_str()).collect();
        assert_eq!(programs, ["decomposePar", "simpleFoam", "reconstructPar"]);
        assert_eq!(observations[0].args[0], "-force");
        assert_eq!(
            observations[0].processor_dirs, 0,
            "the mesh run's processor folders are gone before decomposePar starts"
        );
        for i in 2..6 {
            assert!(!dir.join(format!("processor{i}")).exists(), "processor{i}");
        }
        assert!(
            dir.join("constant/polyMesh/owner").is_file(),
            "root mesh kept"
        );
        assert!(dir.join("0/U").is_file(), "root fields kept");
        assert!(
            dir.join("processorX/keep").is_file(),
            "not a processor<N> folder"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #79: a stopped parallel run left time 37 only inside its processor folders. The
    /// next parallel run reconstructs that time at the case root (`reconstructPar -latestTime`)
    /// before replacing the processor folders, so the resume continues from it.
    #[test]
    fn test_issue_79_stopped_parallel_results_are_reconstructed_before_decomposing() {
        let dir = unique_dir("issue-79-stopped-run");
        touch(&dir, "0/U");
        for i in 0..2 {
            touch(&dir, &format!("processor{i}/0/U"));
            touch(&dir, &format!("processor{i}/37/U"));
        }
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(2, "37");
        let obs = backend.observations();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 2).unwrap();
        assert!(session.log_text().contains("Reconstructing time 37"));
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished, "{:?}", session.failure);
        let observations = obs.lock().unwrap().clone();
        let programs: Vec<&str> = observations.iter().map(|o| o.program.as_str()).collect();
        assert_eq!(
            programs,
            [
                "reconstructPar",
                "decomposePar",
                "foamRun",
                "reconstructPar"
            ]
        );
        assert_eq!(observations[0].args[..2], ["-time", "37"]);
        assert!(!observations[0].args.iter().any(|a| a == "-latestTime"));
        assert_eq!(observations[0].processor_dirs, 2, "reconstructed from them");
        assert_eq!(observations[1].processor_dirs, 0, "then archived");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issues #79 / #84: Stop while the stopped run's last time is being recovered removes the
    /// half-written root copy, so it never passes for reconstructed: the processor folders are
    /// kept, and the next run recovers the time again.
    #[test]
    fn test_stop_during_recovery_keeps_the_processor_copy_and_recovers_again() {
        let dir = unique_dir("issue-79-84-stop-recovery");
        touch(&dir, "0/U");
        touch(&dir, "system/controlDict");
        for i in 0..2 {
            touch(&dir, &format!("processor{i}/37/U"));
        }
        let backend = StubBackend::new()
            .with_delay_polls(3)
            .with_exit_after_cancel_polls(2)
            .with_simulated_decomposition(2, "37");
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        assert_eq!(
            session.stage_text(),
            Some("Reconstructing the stopped run's last time")
        );
        assert!(dir.join("37").is_dir(), "being written");
        assert_eq!(
            std::fs::read_to_string(dir.join(RECONSTRUCT_MARKER)).unwrap(),
            "37"
        );
        session.cancel().unwrap();
        // Issue #101: Stop only asks. While the reconstructPar has not ended, the half-written
        // copy and its marker stay (Post-Processing refuses it), and no decomposePar starts.
        assert!(session.is_stopping());
        assert!(dir.join("37").is_dir());
        assert!(dir.join(RECONSTRUCT_MARKER).is_file());
        let mut polls = 0;
        while session.status == RunStatus::Running {
            session.poll();
            polls += 1;
            assert!(polls < 2000);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(session.status, RunStatus::Stopped);
        assert!(!dir.join("37").exists(), "incomplete root copy removed");
        assert!(!dir.join(RECONSTRUCT_MARKER).exists(), "marker cleared");
        assert!(!dir.join(ARCHIVE_DIR).exists(), "nothing archived");
        assert!(dir.join("processor0/37/U").is_file(), "processor copy kept");
        assert_eq!(resume_time_in_processors(&dir).as_deref(), Some("37"));
        let next = RunSession::start(
            &v2406(),
            &dir,
            Box::new(StubBackend::new().with_simulated_decomposition(2, "37")),
            2,
        )
        .unwrap();
        assert!(next.log_text().contains("Reconstructing time 37"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes `names` as result times (each with a `U`) in `processor0` and `processor1`.
    fn processor_times(dir: &Path, names: &[&str]) {
        for i in 0..2 {
            for t in names {
                touch(dir, &format!("processor{i}/{t}/U"));
            }
        }
    }

    /// The single archive folder `ARCHIVE_DIR/<id>` under `dir`.
    fn only_archive(dir: &Path) -> PathBuf {
        let mut ids: Vec<_> = std::fs::read_dir(dir.join(ARCHIVE_DIR))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        assert_eq!(ids.len(), 1, "{ids:?}");
        ids.remove(0)
    }

    /// Issue #79: which processor time a resume needs rebuilt — only the latest, only when it is
    /// newer than the root's and the case starts from `latestTime`.
    #[test]
    fn test_resume_time_in_processors() {
        let dir = unique_dir("issue-79-resume-time");
        assert_eq!(resume_time_in_processors(&dir), None, "no case folder");
        touch(&dir, "0/U");
        touch(&dir, "processor0/constant/polyMesh/owner");
        touch(&dir, "processor0/0/U");
        assert_eq!(resume_time_in_processors(&dir), None, "mesh-only leftovers");
        processor_times(&dir, &["10", "2", "notatime"]);
        processor_times(&dir, &["0.25"]);
        assert_eq!(
            resume_time_in_processors(&dir).as_deref(),
            Some("10"),
            "the latest, by value"
        );
        touch(&dir, "10.0/U");
        assert_eq!(resume_time_in_processors(&dir), None, "already at the root");
        touch(&dir, "processor3/1e+02/U");
        assert_eq!(resume_time_in_processors(&dir).as_deref(), Some("1e+02"));
        touch(&dir, "system/controlDict");
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom       startTime;\n",
        )
        .unwrap();
        assert_eq!(resume_time_in_processors(&dir), None, "a fresh re-run");
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom       latestTime;\n",
        )
        .unwrap();
        assert_eq!(resume_time_in_processors(&dir).as_deref(), Some("1e+02"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101: a time a stopped solver was still writing (seen on the real OpenFOAM 11: `p`
    /// cut off, `epsilon` never written) is passed over for the newest whole time before it.
    #[test]
    fn test_resume_time_in_processors_passes_over_a_cut_off_time() {
        let dir = unique_dir("issue-101-cut-off-time");
        touch(&dir, "0/U");
        let whole = "FoamFile\n{\n    class volScalarField;\n}\n(\n1\n2\n)\n\n\n// ************************************************************************* //\n";
        let cut = "FoamFile\n{\n    class volScalarField;\n}\n(\n1\n";
        let write = |rel: &str, text: &str| {
            touch(&dir, rel);
            std::fs::write(dir.join(rel), text).unwrap();
        };
        for i in 0..2 {
            for t in ["35", "36"] {
                write(&format!("processor{i}/{t}/U"), whole);
                write(&format!("processor{i}/{t}/p"), whole);
            }
            write(&format!("processor{i}/35/epsilon"), whole);
            write(&format!("processor{i}/36/epsilon"), whole);
        }
        assert_eq!(
            resume_time_in_processors(&dir).as_deref(),
            Some("36"),
            "whole"
        );
        write("processor0/36/p", cut);
        assert_eq!(
            resume_time_in_processors(&dir).as_deref(),
            Some("35"),
            "a field file without its closing line"
        );
        write("processor0/36/p", whole);
        std::fs::remove_file(dir.join("processor1/36/epsilon")).unwrap();
        assert_eq!(
            resume_time_in_processors(&dir).as_deref(),
            Some("35"),
            "a field the time before had is missing"
        );
        touch(&dir, "35/U");
        assert_eq!(
            resume_time_in_processors(&dir),
            None,
            "the newest whole time is already at the root"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #79: a fresh re-run (`startFrom startTime`) after a run that wrote 10..60 only in
    /// the processor folders: nothing is rebuilt, the folders are archived whole, and the run
    /// says so.
    #[test]
    fn test_issue_79_fresh_rerun_archives_every_processor_time_and_rebuilds_none() {
        let dir = unique_dir("issue-79-archive-fresh");
        touch(&dir, "0/U");
        touch(&dir, "system/controlDict");
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom       startTime;\n",
        )
        .unwrap();
        processor_times(&dir, &["0", "10", "20", "30", "40", "50", "60"]);
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(2, "60");
        let obs = backend.observations();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        let archive = only_archive(&dir);
        let id = archive.file_name().unwrap().to_string_lossy().into_owned();
        for i in 0..2 {
            for t in ["10", "20", "30", "40", "50", "60"] {
                assert!(
                    archive.join(format!("processor{i}/{t}/U")).is_file(),
                    "processor{i}/{t} kept in the archive"
                );
            }
        }
        for t in ["10", "20", "30", "40", "50", "60"] {
            assert!(!dir.join(t).exists(), "{t} not rebuilt at the root");
        }
        let note = session.archive_note.clone().expect("the S-04 note");
        assert_eq!(
            note.split(';').next().unwrap(),
            format!("Earlier parallel results kept in {ARCHIVE_DIR}/{id}")
        );
        assert!(note.contains("reconstruct them from there if needed"));
        assert!(note.contains("take disk space"));
        assert!(session.log_text().contains(&note));
        assert!(
            !note.contains(&dir.to_string_lossy().into_owned()),
            "no absolute path"
        );
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished, "{:?}", session.failure);
        let observations = obs.lock().unwrap().clone();
        let programs: Vec<&str> = observations.iter().map(|o| o.program.as_str()).collect();
        assert_eq!(
            programs,
            ["decomposePar", "simpleFoam", "reconstructPar"],
            "no recovery reconstruct"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #79: a resume after a run that wrote 10, 20 and 30 only in the processor folders
    /// rebuilds just time 30 (`-time 30`, marked), archives the folders afterwards, and the
    /// earlier times stay in the archive.
    #[test]
    fn test_issue_79_resume_rebuilds_only_the_needed_time_and_archives_the_rest() {
        let dir = unique_dir("issue-79-resume-only-needed");
        touch(&dir, "0/U");
        processor_times(&dir, &["0", "10", "20", "30"]);
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_delay_polls(2)
            .with_simulated_decomposition(2, "30")
            .with_program_files("reconstructPar", vec![("30/U".to_string(), String::new())]);
        let obs = backend.observations();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        assert!(session.log_text().contains("Reconstructing time 30,"));
        assert_eq!(
            std::fs::read_to_string(dir.join(RECONSTRUCT_MARKER)).unwrap(),
            "30"
        );
        assert!(dir.join("processor0/10/U").is_file(), "not archived yet");
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished, "{:?}", session.failure);
        assert!(dir.join("30").is_dir(), "the resume time is at the root");
        assert!(!dir.join("10").exists() && !dir.join("20").exists());
        assert!(!dir.join(RECONSTRUCT_MARKER).exists());
        let archive = only_archive(&dir);
        for t in ["10", "20", "30"] {
            assert!(archive.join(format!("processor0/{t}/U")).is_file(), "{t}");
        }
        assert!(session.archive_note.is_some());
        let observations = obs.lock().unwrap().clone();
        assert_eq!(observations[0].program, "reconstructPar");
        assert_eq!(observations[0].args[..2], ["-time", "30"]);
        assert_eq!(observations[0].processor_dirs, 2);
        assert_eq!(observations[1].program, "decomposePar");
        assert_eq!(observations[1].processor_dirs, 0, "archived first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #79: a stale root time newer than the processor times does not matter: the run
    /// resumes from the root's time, nothing is rebuilt, and every processor time is archived.
    #[test]
    fn test_issue_79_a_stale_newer_root_time_keeps_processor_times_in_the_archive() {
        let dir = unique_dir("issue-79-stale-root");
        touch(&dir, "0/U");
        touch(&dir, "500/U");
        processor_times(&dir, &["0", "10", "20"]);
        assert_eq!(resume_time_in_processors(&dir), None);
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(2, "20");
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 2).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished, "{:?}", session.failure);
        let archive = only_archive(&dir);
        assert!(archive.join("processor1/10/U").is_file());
        assert!(archive.join("processor1/20/U").is_file());
        assert!(dir.join("500").is_dir(), "the root's own time stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #79: a recovery that fails (a non-zero exit, or an exit 0 that leaves the time
    /// unwritten) fails the run with a named error and leaves every processor folder in place.
    #[test]
    fn test_issue_79_failed_recovery_keeps_the_processor_folders_and_names_the_error() {
        let make = |label: &str| {
            let dir = unique_dir(label);
            touch(&dir, "0/U");
            processor_times(&dir, &["10", "20", "30"]);
            dir
        };
        // reconstructPar exits 1 after writing a partial time 30.
        let dir = make("issue-79-failed-recovery");
        // The processor copy of time 30 has two fields; the partial root copy has one (#134).
        touch(&dir, "processor0/30/p");
        let backend = StubBackend::new()
            .with_simulated_decomposition(2, "constant/polyMesh")
            .with_program_exit_code("reconstructPar", 1)
            .with_program_files("reconstructPar", vec![("30/U".to_string(), String::new())]);
        let obs = backend.observations();
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Failed);
        let Some(RunFailure::StartFailed(message)) = session.failure.clone() else {
            panic!("{:?}", session.failure);
        };
        for needle in [
            "Could not recover the stopped run's results",
            "time 30 exists only in the processor folders",
            "reconstructPar exited with code 1",
            "processor folders were left untouched",
            "run again",
        ] {
            assert!(message.contains(needle), "{needle}: {message}");
        }
        for i in 0..2 {
            for t in ["10", "20", "30"] {
                assert!(dir.join(format!("processor{i}/{t}/U")).is_file());
            }
        }
        assert!(!dir.join("30").exists(), "the partial root time is removed");
        assert!(!dir.join(RECONSTRUCT_MARKER).exists());
        assert!(!dir.join(ARCHIVE_DIR).exists(), "nothing archived");
        assert_eq!(obs.lock().unwrap().len(), 1, "decomposePar never started");
        let _ = std::fs::remove_dir_all(&dir);

        // Exit 0 but time 30 missing at the root.
        let dir = make("issue-79-incomplete-recovery");
        let backend = StubBackend::new().with_simulated_decomposition(2, "constant/polyMesh");
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Failed);
        let Some(RunFailure::StartFailed(message)) = session.failure.clone() else {
            panic!("{:?}", session.failure);
        };
        assert!(message.contains("did not write time 30"), "{message}");
        assert!(dir.join("processor0/30/U").is_file());
        assert!(!dir.join(ARCHIVE_DIR).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #79: when a rename into the archive fails (here the archive already holds a
    /// non-empty `processor1`), the error names the folder, nothing is deleted, and the folder
    /// already moved is moved back. When the archive folder itself cannot be created, the start
    /// fails with a named error and nothing changes.
    #[test]
    fn test_issue_79_a_failed_archive_rename_deletes_nothing_and_names_the_error() {
        let dir = unique_dir("issue-79-rename-fails");
        touch(&dir, "0/U");
        processor_times(&dir, &["0", "10", "20"]);
        let target = dir.join(ARCHIVE_DIR).join("run-1");
        touch(&target, "processor1/blocker");
        let dirs = vec![dir.join("processor0"), dir.join("processor1")];
        let message = move_into(&dirs, &target, "run-1").unwrap_err();
        assert!(message.contains("could not move processor1"), "{message}");
        assert!(message.contains("Nothing was deleted"), "{message}");
        assert!(!message.contains("already moved"), "{message}");
        for i in 0..2 {
            for t in ["10", "20"] {
                assert!(
                    dir.join(format!("processor{i}/{t}/U")).is_file(),
                    "processor{i}/{t} back in the case folder"
                );
            }
        }
        assert!(target.join("processor1/blocker").is_file(), "untouched");
        assert!(!target.join("processor0").exists(), "moved back");
        let _ = std::fs::remove_dir_all(&dir);

        // The archive folder cannot be created: ARCHIVE_DIR is a file.
        let dir = unique_dir("issue-79-archive-uncreatable");
        touch(&dir, "0/U");
        processor_times(&dir, &["0", "10"]);
        touch(&dir, "10/U"); // already at the root: no recovery stage
        touch(&dir, ARCHIVE_DIR);
        let backend = StubBackend::new().with_simulated_decomposition(2, "10");
        let obs = backend.observations();
        let Err(BackendError::ProcessError(message)) =
            RunSession::start(&v2406(), &dir, Box::new(backend), 2)
        else {
            panic!("should fail");
        };
        assert!(message.contains("could not create"), "{message}");
        assert!(message.contains("Nothing was changed"), "{message}");
        assert!(dir.join("processor0/10/U").is_file());
        assert!(dir.join("processor1/10/U").is_file());
        assert!(obs.lock().unwrap().is_empty(), "nothing started");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #79: collated or ranged processor folders are refused with a named error before
    /// anything starts, and left exactly as they were.
    #[test]
    fn test_issue_79_collated_processor_folders_are_refused_not_deleted() {
        for name in ["processors2", "processors4_0-1"] {
            let dir = unique_dir("issue-79-collated");
            touch(&dir, "0/U");
            touch(&dir, &format!("{name}/10/U"));
            touch(&dir, "processor0/20/U");
            let backend = StubBackend::new().with_simulated_decomposition(2, "20");
            let obs = backend.observations();
            let Err(BackendError::ProcessError(message)) =
                RunSession::start(&v2406(), &dir, Box::new(backend), 2)
            else {
                panic!("{name}: should be refused");
            };
            assert!(message.contains(name), "{message}");
            assert!(
                message.contains("does not handle collated decompositions"),
                "{message}"
            );
            assert!(message.contains("run the case on one core"), "{message}");
            assert!(dir.join(format!("{name}/10/U")).is_file(), "{name} kept");
            assert!(dir.join("processor0/20/U").is_file(), "processor0 kept");
            assert!(obs.lock().unwrap().is_empty(), "nothing started");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A case set up for a 2-core run whose solver writes time 1000 into each processor folder,
    /// with a stub that "reconstructs" by creating `1000/` at the root as soon as reconstructPar
    /// starts.
    fn reconstruct_case(label: &str) -> (PathBuf, StubBackend) {
        let dir = unique_dir(label);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        let backend = StubBackend::new()
            .with_simulated_decomposition(2, "1000")
            .with_program_files(
                "simpleFoam",
                vec![
                    ("processor0/1000/U".to_string(), String::new()),
                    ("processor1/1000/U".to_string(), String::new()),
                ],
            );
        (dir, backend)
    }

    /// Polls until the run is in its reconstruct stage.
    fn poll_to_reconstruct(session: &mut RunSession) {
        let mut polls = 0;
        while session.stage_text() != Some("Reconstructing the final time") {
            session.poll();
            polls += 1;
            assert!(polls < 50, "never reached the reconstruct stage");
        }
    }

    /// Issues #84 / #101 / #134: Stop during the reconstruct waits for the reconstructPar to
    /// end (the half-written time stays, and the marker keeps Post-Processing off it), then
    /// removes the incomplete root time and the marker, so `-newTimes` cannot skip it later.
    #[test]
    fn test_issue_84_stop_during_reconstruct_removes_the_incomplete_root_time() {
        let (dir, backend) = reconstruct_case("issue-84-stop-reconstruct");
        let backend = backend.with_delay_polls(3).with_exit_after_cancel_polls(2);
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        poll_to_reconstruct(&mut session);
        assert!(dir.join("1000").is_dir(), "being written");
        assert_eq!(
            std::fs::read_to_string(dir.join(RECONSTRUCT_MARKER)).unwrap(),
            "1000"
        );
        session.cancel().unwrap();
        // Stopping: the process has not ended, so nothing is removed yet, and the marked time
        // is already refused by Post-Processing.
        assert!(session.is_stopping());
        assert!(dir.join("1000").is_dir());
        assert_eq!(
            post_processing::reconstruct_marker::incomplete_marked_time(&dir).as_deref(),
            Some("1000")
        );
        let mut polls = 0;
        while session.status == RunStatus::Running {
            session.poll();
            polls += 1;
            assert!(polls < 2000);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(session.status, RunStatus::Stopped);
        assert!(!dir.join("1000").exists(), "incomplete time removed");
        assert!(!dir.join(RECONSTRUCT_MARKER).exists(), "marker cleared");
        assert!(session
            .log_text()
            .contains("removed the incomplete reconstructed time 1000"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #134: a stale marker left by a crash, with the time reconstructed by hand
    /// afterwards (a whole copy of the processor results), does not discard that time: the next
    /// run keeps it, clears the marker, and says so.
    #[test]
    fn test_issue_134_a_whole_hand_reconstructed_time_is_kept() {
        let dir = unique_dir("issue-134-keep");
        let whole = "FoamFile {}\n// ************************************ //\n";
        for f in ["U", "p"] {
            for sub in ["processor0/1000", "1000"] {
                std::fs::create_dir_all(dir.join(sub)).unwrap();
                std::fs::write(dir.join(sub).join(f), whole).unwrap();
            }
        }
        std::fs::write(dir.join(RECONSTRUCT_MARKER), "1000").unwrap();
        let session = RunSession::start(&v2406(), &dir, Box::new(StubBackend::new()), 1).unwrap();
        assert!(dir.join("1000/U").is_file(), "the whole time is kept");
        assert!(!dir.join(RECONSTRUCT_MARKER).exists());
        assert!(session
            .log_text()
            .contains("kept the reconstructed time 1000 left by an earlier run"));
        // A cut-off copy of the same time is not kept.
        std::fs::write(dir.join("1000/p"), "FoamFile {}\n(1 2").unwrap();
        std::fs::write(dir.join(RECONSTRUCT_MARKER), "1000").unwrap();
        let session = RunSession::start(&v2406(), &dir, Box::new(StubBackend::new()), 1).unwrap();
        assert!(!dir.join("1000").exists());
        assert!(session
            .log_text()
            .contains("removed the incomplete reconstructed time 1000"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #84: a reconstruct that fails removes its incomplete root time and the marker; one
    /// that succeeds keeps the time and removes the marker.
    #[test]
    fn test_issue_84_failed_reconstruct_removes_its_time_and_a_good_one_keeps_it() {
        let (dir, backend) = reconstruct_case("issue-84-failed-reconstruct");
        let backend = backend.with_program_exit_code("reconstructPar", 1);
        let mut session = RunSession::start(&v2406(), &dir, Box::new(backend), 2).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Failed);
        assert!(!dir.join("1000").exists());
        assert!(!dir.join(RECONSTRUCT_MARKER).exists());

        let (dir2, backend) = reconstruct_case("issue-84-good-reconstruct");
        let mut session = RunSession::start(&v2406(), &dir2, Box::new(backend), 2).unwrap();
        while session.status == RunStatus::Running {
            session.poll();
        }
        assert_eq!(session.status, RunStatus::Finished);
        assert!(dir2.join("1000").is_dir());
        assert!(!dir2.join(RECONSTRUCT_MARKER).exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// Issue #84: no marker when the final time is already at the root (`-newTimes` writes
    /// nothing then) or there is no processor time; a garbage marker never removes anything.
    #[test]
    fn test_issue_84_reconstruct_marker_rules() {
        let dir = unique_dir("issue-84-marker");
        std::fs::create_dir_all(dir.join("processor0/0.5")).unwrap();
        std::fs::create_dir_all(dir.join("0.5")).unwrap();
        begin_reconstruct_marker(&dir).unwrap();
        assert!(
            !dir.join(RECONSTRUCT_MARKER).exists(),
            "already at the root"
        );
        std::fs::create_dir_all(dir.join("processor0/0.75")).unwrap();
        begin_reconstruct_marker(&dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(RECONSTRUCT_MARKER)).unwrap(),
            "0.75"
        );
        std::fs::write(dir.join(RECONSTRUCT_MARKER), "../system").unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        assert_eq!(discard_incomplete_reconstruct(&dir).unwrap(), None);
        assert!(
            dir.join("system").is_dir(),
            "only a time name is ever removed"
        );
        assert!(dir.join("0.5").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #84 / TOR-04-RGQuJRC: the post-solve reconstruct asks for the final time only, and
    /// only if it is not already at the case root (`reconstructPar -latestTime -newTimes`); the
    /// run names its decompose and reconstruct stages while they run; the parallel log line
    /// names the version's own solver.
    #[test]
    fn test_issue_84_reconstructs_only_the_new_final_time_and_names_each_stage() {
        let dir = unique_dir("issue-84");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(2, "1000");
        let obs = backend.observations();
        let mut session = RunSession::start(&v11(), &dir, Box::new(backend), 2).unwrap();
        assert_eq!(session.stage_text(), Some("Decomposing the case"));
        assert_eq!(session.poll(), RunEvent::Progress);
        assert_eq!(session.stage_text(), None, "iterating the solver");
        assert_eq!(session.poll(), RunEvent::Progress);
        assert_eq!(session.stage_text(), Some("Reconstructing the final time"));
        assert_eq!(session.poll(), RunEvent::FinishedNotConverged);
        assert_eq!(session.stage_text(), None);
        let programs = started(&obs);
        let case_arg = programs[0].1.last().unwrap().as_str();
        assert_eq!(programs[2].0, "reconstructPar");
        assert_eq!(
            programs[2].1,
            ["-latestTime", "-newTimes", "-case", case_arg]
        );
        assert!(session
            .log_text()
            .contains("Running foamRun in parallel on 2 processes"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-PAzJ5Rl: a forceCoeffs output file written to the case directory is tailed into
    /// live Cl/Cd/Cm samples, and the last sample matches the file's last row once the run ends.
    #[test]
    fn test_force_coeffs_file_is_tailed_into_live_samples() {
        let dir = unique_dir("force-coeffs");
        let post = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&post).unwrap();
        std::fs::write(
            post.join("forceCoeffs.dat"),
            "# Time Cm Cd Cl\n1 0.01 0.02 0.03\n",
        )
        .unwrap();

        let backend = StubBackend::new().with_delay_polls(1).with_exit_code(0);
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");

        session.poll();
        assert_eq!(session.force_coeff_samples().len(), 1);
        assert_eq!(session.force_coeff_samples()[0].cd, 0.02);

        // A second row arrives before the run ends — the last plotted values must equal this
        // new last row.
        std::fs::write(
            post.join("forceCoeffs.dat"),
            "# Time Cm Cd Cl\n1 0.01 0.02 0.03\n2 0.012 0.019 0.031\n",
        )
        .unwrap();
        session.poll();
        let last = session
            .force_coeff_samples()
            .last()
            .expect("should have a last sample");
        assert_eq!(last.iteration, 2);
        assert_eq!(last.cd, 0.019);
        assert_eq!(last.cl, 0.031);
        assert_eq!(last.cm, 0.012);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MON-07: a fieldMinMax file written to the case directory is tailed into the field-range
    /// series, and an earlier run's file (already there at the start) is not read.
    #[test]
    fn test_field_min_max_file_is_tailed_into_the_field_range_series() {
        let dir = unique_dir("field-min-max");
        let post = dir.join("postProcessing/fieldMinMax1/0");
        std::fs::create_dir_all(&post).unwrap();
        let file = post.join("fieldMinMax.dat");
        std::fs::write(&file, "# Time field min max\n1 p -9 9\n").unwrap();

        let backend = StubBackend::new().with_keeps_running();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.poll();
        assert!(
            session.log_quantities().get("max p").is_none(),
            "an earlier run's file is not read"
        );

        std::fs::write(
            &file,
            "# Time field min max\n1 p -9 9\n2 p -1 2\n3 p -0.5 1\n",
        )
        .unwrap();
        // Until a file is found the tree is searched only every few polls.
        for _ in 0..crate::field_min_max::FieldMinMaxTail::SEARCH_EVERY_POLLS {
            session.poll();
        }
        let q = session.log_quantities();
        assert_eq!(q["max p"], vec![[1.0, 9.0], [2.0, 2.0], [3.0, 1.0]]);
        assert_eq!(q["min p"].len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-PAzJ5Rl: ESI OpenFOAM v2406's `coefficient.dat` layout (`Time Cd Cs Cl CmRoll
    /// CmPitch CmYaw`) is tailed just as well as OpenFOAM 11's `forceCoeffs.dat` — the session
    /// doesn't care which distribution wrote the file.
    #[test]
    fn test_force_coeffs_file_tails_the_esi_layout_too() {
        let dir = unique_dir("force-coeffs-esi");
        let post = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&post).unwrap();
        std::fs::write(
            post.join("coefficient.dat"),
            "# Time Cd Cs Cl CmRoll CmPitch CmYaw\n1 0.02 0.0 0.03 0.0 0.01 0.0\n",
        )
        .unwrap();

        let backend = StubBackend::new().with_delay_polls(1_000_000);
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.poll();

        let sample = session
            .force_coeff_samples()
            .first()
            .expect("should have a sample");
        assert_eq!(sample.cd, 0.02);
        assert_eq!(sample.cl, 0.03);
        assert_eq!(
            sample.cm, 0.01,
            "Cm must come from CmPitch in the ESI layout"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A case directory with a real-shaped `controlDict` and 100 forceCoeffs rows whose Cd
    /// spread over the last 100 is 0.05% of the mean (under a 0.1% tolerance).
    fn converging_case(label: &str) -> PathBuf {
        let dir = unique_dir(label);
        let post = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&post).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application     simpleFoam;\nstartFrom       startTime;\nstopAt          endTime;\n\
             endTime         1000;\nwriteControl    timeStep;\nwriteInterval   50;\n",
        )
        .unwrap();
        let mut text = String::from("# Time Cm Cd Cl\n");
        for t in 1..=100 {
            let cd = if t == 100 { 1.0005 } else { 1.0 };
            text.push_str(&format!("{t} 0.0 {cd} 0.0\n"));
        }
        std::fs::write(post.join("forceCoeffs.dat"), text).unwrap();
        dir
    }

    fn cd_criterion() -> ConvergenceCriterion {
        ConvergenceCriterion {
            quantity: crate::force_coeffs::MonitoredQuantity::Cd,
            tolerance_percent: 0.1,
            window: 100,
        }
    }

    /// TOR-04-vLvHbD1: a Cd criterion of 0.1% over 100 iterations, met while residuals are
    /// still unconverged, asks the solver for a final write (`stopAt writeNow;` in controlDict)
    /// instead of killing it; the solver writes its final time directory and exits; controlDict
    /// gets its original `stopAt` back plus `startFrom latestTime;`, and the run is Converged on
    /// "Cd" — resumable from the time directory just written.
    #[test]
    fn test_monitored_convergence_stops_with_final_write_and_names_criterion() {
        let dir = converging_case("monitored-convergence");
        let backend = StubBackend::new()
            .with_output_per_poll(vec![lines(
                "Time = 100\nsmoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.1, No Iterations 3",
            )])
            .with_write_now_final_time("101");
        let running = backend.running_flag();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.convergence_criterion = Some(cd_criterion());

        assert_eq!(session.poll(), RunEvent::Progress, "final write requested");
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("stopAt          writeNow;\n"), "{control}");
        assert_eq!(session.status, RunStatus::Running, "still writing");
        assert!(
            running.load(std::sync::atomic::Ordering::SeqCst),
            "not killed"
        );

        assert_eq!(session.poll(), RunEvent::Converged);
        assert_eq!(session.status, RunStatus::Converged);
        assert_eq!(session.converged_criterion_name.as_deref(), Some("Cd"));
        assert!(dir.join("101/U").is_file(), "final time directory written");
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("stopAt          endTime;\n"), "{control}");
        assert!(!control.contains("writeNow"));
        assert!(control.contains("startFrom       latestTime;\n"));
        assert_eq!(session.final_write_note, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-07: Stop asks the solver for a final write instead of killing it: the solver writes
    /// the time it reached and ends, controlDict gets its `stopAt` back plus `startFrom
    /// latestTime;`, and the run is Stopped, resumable from that time.
    #[test]
    fn test_run_07_stop_writes_the_current_time_before_ending() {
        let dir = converging_case("run-07-stop-final-write");
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_write_now_final_time("57");
        let running = backend.running_flag();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        let _ = session.poll();

        assert_eq!(session.stop_with_final_write(), Ok(()));
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("stopAt          writeNow;\n"), "{control}");
        assert!(session.is_stopping(), "Stop is not offered twice");
        assert!(session.can_kill_now(), "an immediate stop is on offer");
        assert!(
            running.load(std::sync::atomic::Ordering::SeqCst),
            "not killed"
        );

        assert_eq!(session.poll(), RunEvent::Stopped);
        assert_eq!(session.status, RunStatus::Stopped);
        assert!(dir.join("57/U").is_file(), "the reached time was written");
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("stopAt          endTime;\n"), "{control}");
        assert!(
            control.contains("startFrom       latestTime;\n"),
            "{control}"
        );
        assert_eq!(session.stop_note, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-07: while the final write is pending, "Stop now" ends the solver immediately (well
    /// under 3 s) and the case is left resumable with controlDict restored.
    #[test]
    fn test_run_07_stop_now_ends_the_solver_without_waiting_for_the_final_write() {
        let dir = converging_case("run-07-stop-now");
        let backend = StubBackend::new().with_keeps_running();
        let running = backend.running_flag();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        let _ = session.poll();
        assert_eq!(session.stop_with_final_write(), Ok(()));
        assert_eq!(
            session.poll(),
            RunEvent::NoChange,
            "waiting for the final write"
        );

        let began = std::time::Instant::now();
        session.kill_now();
        let mut event = RunEvent::NoChange;
        while began.elapsed() < std::time::Duration::from_secs(3) {
            event = session.poll();
            if event != RunEvent::NoChange && event != RunEvent::Progress {
                break;
            }
        }
        assert_eq!(event, RunEvent::Stopped);
        assert!(began.elapsed() < std::time::Duration::from_secs(3));
        assert!(
            !running.load(std::sync::atomic::Ordering::SeqCst),
            "solver ended"
        );
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(!control.contains("writeNow"), "{control}");
        assert!(
            control.contains("startFrom       latestTime;\n"),
            "{control}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-11: a run that goes past its wall-time limit stops with a final write, and the log
    /// says why.
    #[test]
    fn test_run_11_wall_time_limit_stops_with_a_final_write_and_a_reason() {
        let dir = converging_case("run-11-wall-time");
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_write_now_final_time("37");
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.wall_time_limit = Some(std::time::Duration::from_millis(50));
        let _ = session.poll();
        assert!(session.wall_time_reached.is_none(), "not yet");
        std::thread::sleep(std::time::Duration::from_millis(60));
        let began = std::time::Instant::now();
        let mut event = RunEvent::NoChange;
        while began.elapsed() < std::time::Duration::from_secs(5) {
            event = session.poll();
            if event == RunEvent::Stopped {
                break;
            }
        }
        assert_eq!(event, RunEvent::Stopped);
        assert!(
            session.log_text().contains(
                "ORION: the run reached its wall-time limit of 0 s; stopping with a final write"
            ),
            "{}",
            session.log_text()
        );
        assert!(dir.join("37").is_dir(), "the final write was made");
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(!control.contains("writeNow"), "{control}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-11: a run that uses more memory than its cap stops with a final write, and the log
    /// says why with what it used and the cap.
    #[test]
    fn test_run_11_memory_cap_stops_with_a_final_write_and_a_reason() {
        let dir = converging_case("run-11-memory");
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_write_now_final_time("37")
            .with_memory_bytes(3_000_000_000);
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.memory_limit = Some(2_000_000_000);
        let began = std::time::Instant::now();
        let mut event = RunEvent::NoChange;
        while began.elapsed() < std::time::Duration::from_secs(5) {
            event = session.poll();
            if event == RunEvent::Stopped {
                break;
            }
        }
        assert_eq!(event, RunEvent::Stopped);
        assert_eq!(
            session.memory_limit_reached.as_deref(),
            Some("it used 3.00 GB of memory, above its cap of 2.00 GB")
        );
        assert!(
            session
                .log_text()
                .contains("ORION: the run reached its memory cap"),
            "{}",
            session.log_text()
        );
        assert!(dir.join("37").is_dir(), "the final write was made");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-11: under its cap the run is left alone.
    #[test]
    fn test_run_11_memory_under_the_cap_does_not_stop_the_run() {
        let dir = converging_case("run-11-memory-under");
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_memory_bytes(1_000_000_000);
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.memory_limit = Some(2_000_000_000);
        for _ in 0..20 {
            let _ = session.poll();
        }
        assert_eq!(session.status, RunStatus::Running);
        assert!(session.memory_limit_reached.is_none());
        let _ = session.cancel();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-14: a final time cut short by hand (one field file truncated, another missing) is
    /// found and set aside when the run resumes; the run continues from the time before it.
    #[test]
    fn test_rel_14_cut_off_final_time_is_skipped_and_the_run_continues_before_it() {
        let dir = unique_dir("rel-14-cut-off");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application     simpleFoam;\nstartFrom       latestTime;\nstopAt          endTime;\n\
             endTime         1000;\nwriteControl    timeStep;\nwriteInterval   100;\n",
        )
        .unwrap();
        let field = |body: &str| {
            format!(
                "FoamFile\n{{\n    class volScalarField;\n}}\n{body}\n\n\
                 // ************************************************************************* //\n"
            )
        };
        for t in ["0", "100", "200"] {
            std::fs::create_dir_all(dir.join(t)).unwrap();
            std::fs::write(dir.join(t).join("p"), field("internalField uniform 0;")).unwrap();
            std::fs::write(
                dir.join(t).join("U"),
                field("internalField uniform (1 0 0);"),
            )
            .unwrap();
        }
        // Time 300 cut short by hand: p truncated mid-list, U never written.
        std::fs::create_dir_all(dir.join("300")).unwrap();
        std::fs::write(
            dir.join("300/p"),
            "FoamFile\n{\n    class volScalarField;\n}\ninternalField nonuniform List<scalar> 4(1 2",
        )
        .unwrap();
        let backend = StubBackend::new().with_exit_code(0);
        let session = RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("starts");
        assert!(
            session
                .log_text()
                .contains("ORION: time 300 is incomplete (cut off while it was being written); set aside as 300.incomplete, the run continues from the time before it"),
            "{}",
            session.log_text()
        );
        assert!(dir.join("300.incomplete/p").is_file(), "kept, not deleted");
        assert!(!dir.join("300").exists());
        let latest = time_dirs(&dir)
            .into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, n)| n);
        assert_eq!(latest.as_deref(), Some("200"), "the run continues from 200");
        // A whole latest time is left alone.
        assert!(set_aside_incomplete_times(&dir).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MON-22: three injected problems (residual growth, a high Courant number, a negative
    /// bounded field) each raise a warning in the session within ten iterations of starting.
    #[test]
    fn test_mon_22_injected_problems_raise_warnings_within_ten_iterations() {
        let dir = converging_case("mon-22-warnings");
        let step = |i: u32, p: f64, courant: f64, bounding: Option<&str>| {
            let mut lines = vec![
                format!("Time = {i}"),
                format!("Courant Number mean: 0.1 max: {courant}"),
                format!(
                    "smoothSolver:  Solving for p, Initial residual = {p}, Final residual = 1e-6, No Iterations 2"
                ),
            ];
            if let Some(b) = bounding {
                lines.push(b.to_string());
            }
            lines.push("ExecutionTime = 1 s  ClockTime = 1 s".to_string());
            lines
        };
        // Quiet through iteration 10; from 11 the residual grows 1.6x per iteration, the Courant
        // number jumps to 3 and k goes negative.
        let mut script = Vec::new();
        for i in 1..=10 {
            script.push(step(i, 1e-2, 0.4, None));
        }
        let mut p = 1e-2;
        for i in 11..=20 {
            p *= 1.6;
            script.push(step(
                i,
                p,
                3.0,
                Some("bounding k, min: -0.002 max: 2 average: 0.1"),
            ));
        }
        let backend = StubBackend::new()
            .with_output_per_poll(script)
            .with_keeps_running();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        let mut first = std::collections::BTreeMap::new();
        let began = std::time::Instant::now();
        while began.elapsed() < std::time::Duration::from_secs(5) && first.len() < 3 {
            session.poll();
            let iteration = session.samples().last().map_or(0, |s| s.iteration);
            for w in session.run_warnings() {
                first.entry(w.kind.label()).or_insert(iteration);
            }
        }
        for kind in ["Residual growth", "High Courant number", "Negative values"] {
            let at = *first
                .get(kind)
                .unwrap_or_else(|| panic!("{kind}: {first:?}"));
            assert!(at <= 20, "{kind} raised at iteration {at}");
        }
        let warnings = session.run_warnings();
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.field == "k"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-13: with the guard on, a case that blows up is stopped as soon as a residual passes
    /// the limit, without a final write; the time written with NaN in it is set aside, and the
    /// case resumes from the last good time.
    #[test]
    fn test_run_13_unstable_case_stops_and_keeps_the_last_good_time() {
        let dir = converging_case("run-13-diverge");
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::write(dir.join("0/U"), "internalField uniform (1 0 0);\n").unwrap();
        std::fs::create_dir_all(dir.join("50")).unwrap();
        std::fs::write(dir.join("50/U"), "internalField uniform (1 0 0);\n").unwrap();
        // The solver wrote time 100 just as it went unstable.
        std::fs::create_dir_all(dir.join("100")).unwrap();
        std::fs::write(
            dir.join("100/U"),
            "internalField nonuniform List<vector> 2((1 0 0)(-nan 0 0));\n",
        )
        .unwrap();
        let line = |i: u32, r: &str| {
            vec![
                format!("Time = {i}"),
                format!(
                    "smoothSolver:  Solving for Ux, Initial residual = {r}, Final residual = {r}, No Iterations 2"
                ),
            ]
        };
        let backend = StubBackend::new()
            .with_output_per_poll(vec![
                line(99, "0.01"),
                line(100, "0.5"),
                line(101, "3.2e4"),
                line(102, "nan"),
                line(103, "nan"),
            ])
            .with_keeps_running();
        let running = backend.running_flag();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.divergence_guard = Some(crate::divergence::DivergenceGuard::default());
        let began = std::time::Instant::now();
        let mut event = RunEvent::NoChange;
        while began.elapsed() < std::time::Duration::from_secs(5) {
            event = session.poll();
            if event == RunEvent::Stopped {
                break;
            }
        }
        assert_eq!(event, RunEvent::Stopped);
        assert!(
            !running.load(std::sync::atomic::Ordering::SeqCst),
            "solver ended"
        );
        let reason = session.diverged.clone().unwrap();
        assert!(
            reason.contains("Ux initial residual reached 3.200e4 at iteration"),
            "{reason}"
        );
        // The stop was asked for as soon as the iteration over the limit was complete, before
        // the solver went on to the NaN steps that followed.
        let log = session.log_text();
        let guard_at = log.find("ORION: divergence guard").unwrap();
        assert!(
            log.find("Time = 103").is_none_or(|at| at > guard_at),
            "{log}"
        );
        let note = session.stop_note.clone().unwrap();
        assert!(
            note.contains("resumes from time 50, the last good one."),
            "{note}"
        );
        assert!(note.contains("<time>.diverged: 100."), "{note}");
        assert!(dir.join("100.diverged/U").is_file());
        assert!(dir.join("50/U").is_file());
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(!control.contains("writeNow"), "no final write: {control}");
        assert!(
            control.contains("startFrom       latestTime;\n"),
            "{control}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-vLvHbD1 / TOR-04-RGQuJRC: in a parallel run the final write lands in each
    /// processor directory and `reconstructPar` then rebuilds it at the case root before the run
    /// is marked Converged.
    #[test]
    fn test_parallel_monitored_convergence_reconstructs_final_write() {
        let dir = converging_case("monitored-parallel");
        let backend = StubBackend::new()
            .with_write_now_final_time("101")
            .with_simulated_decomposition(2, "101");
        let observations = backend.observations();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 2).expect("should start");
        session.convergence_criterion = Some(cd_criterion());

        let mut events = Vec::new();
        for _ in 0..6 {
            let event = session.poll();
            events.push(event.clone());
            if event == RunEvent::Converged {
                break;
            }
        }
        assert_eq!(events.last(), Some(&RunEvent::Converged), "{events:?}");
        for i in 0..2 {
            assert!(dir.join(format!("processor{i}/101/U")).is_file());
        }
        assert!(dir.join("101").is_dir(), "reconstructed at the case root");
        let programs: Vec<String> = observations
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.program.clone())
            .collect();
        assert_eq!(programs, ["decomposePar", "simpleFoam", "reconstructPar"]);
        // Issue #84: the final write is reconstructed alone, not every written time.
        assert_eq!(
            observations.lock().unwrap()[2].args[..2],
            ["-latestTime", "-newTimes"]
        );
        assert_eq!(session.converged_criterion_name.as_deref(), Some("Cd"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-vLvHbD1: a solver that never finishes the requested final write is stopped once
    /// the (here zero) timeout passes — still Converged on Cd, with a note saying it was stopped
    /// rather than written, and controlDict restored and resumable.
    #[test]
    fn test_final_write_timeout_falls_back_to_stop_and_says_so() {
        let dir = converging_case("monitored-timeout");
        let backend = StubBackend::new().with_keeps_running();
        let running = backend.running_flag();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.convergence_criterion = Some(cd_criterion());
        session.final_write_timeout = std::time::Duration::ZERO;

        assert_eq!(session.poll(), RunEvent::Progress);
        // Issue #101: the solver is asked to stop, and the run is Converged once it has ended.
        assert_eq!(session.poll(), RunEvent::Progress);
        assert!(session.is_stopping());
        assert_eq!(session.poll(), RunEvent::Converged);
        assert!(
            !running.load(std::sync::atomic::Ordering::SeqCst),
            "stopped"
        );
        let note = session.final_write_note.clone().expect("says so");
        assert!(note.contains("did not finish its final write"), "{note}");
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("stopAt          endTime;\n"));
        assert!(control.contains("startFrom       latestTime;\n"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A solver that has not acted on the final write it was asked for sees the request written
    /// again (the file is rewritten, its modification time moves) every
    /// `final_write_rewrite_interval`, and `stopAt` still ends up restored.
    #[test]
    fn test_final_write_request_is_written_again_while_the_solver_has_not_acted() {
        let dir = converging_case("rewrite-request");
        let backend = StubBackend::new().with_keeps_running();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.convergence_criterion = Some(cd_criterion());
        session.final_write_rewrite_interval = std::time::Duration::from_millis(30);
        assert_eq!(session.poll(), RunEvent::Progress);
        let control = dir.join("system/controlDict");
        let modified = |p: &std::path::Path| std::fs::metadata(p).unwrap().modified().unwrap();
        let first = modified(&control);
        assert!(std::fs::read_to_string(&control)
            .unwrap()
            .contains("stopAt          writeNow;"));
        std::thread::sleep(std::time::Duration::from_millis(60));
        session.poll();
        assert!(
            modified(&control) > first,
            "the request was written again after the interval"
        );
        assert!(std::fs::read_to_string(&control)
            .unwrap()
            .contains("stopAt          writeNow;"));
        // One request is not written twice in a row: nothing changes before the next interval.
        session.final_write_rewrite_interval = std::time::Duration::from_secs(3600);
        let second = modified(&control);
        session.poll();
        assert_eq!(modified(&control), second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101: when the solver that missed its final write cannot be confirmed ended after
    /// the kill, the run ends Stopped (not Converged) and the case is left alone — controlDict is
    /// not rewritten under a process that may still be reading it, and no reconstruct starts.
    #[test]
    fn test_final_write_timeout_with_an_unconfirmed_kill_leaves_the_case_alone() {
        let dir = converging_case("monitored-timeout-unconfirmed");
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_force_stop_error();
        let mut session =
            RunSession::start(&v2406(), &dir, Box::new(backend), 1).expect("should start");
        session.convergence_criterion = Some(cd_criterion());
        session.final_write_timeout = std::time::Duration::ZERO;
        session.stop_timeout = std::time::Duration::ZERO;
        session.force_stop_grace = std::time::Duration::from_millis(30);

        let mut polls = 0;
        while session.status == RunStatus::Running {
            session.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
            polls += 1;
            assert!(polls < 2000, "never ended");
        }
        assert_eq!(session.status, RunStatus::Stopped);
        assert!(session.process_unconfirmed);
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(
            control.contains("stopAt          writeNow;\n"),
            "controlDict untouched after the unconfirmed kill: {control}"
        );
        session.acknowledge_process_gone();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `set_stop_at` replaces only the `stopAt` line and reports what it replaced.
    #[test]
    fn test_set_stop_at_replaces_and_restores_only_that_line() {
        let dir = unique_dir("stop-at");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        let original = "startFrom       startTime;\nstopAt          endTime;\nendTime 10;\n";
        std::fs::write(dir.join("system/controlDict"), original).unwrap();
        let replaced = set_stop_at(&dir, Some("writeNow")).unwrap();
        assert_eq!(replaced.as_deref(), Some("stopAt          endTime;"));
        restore_stop_at_line(&dir, replaced).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("system/controlDict")).unwrap(),
            original
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The rename to ORION: `wsl2_bridge::migrate_legacy_case_markers` renames to these exact
    /// names, so a marker a StokesFOAM build left is honoured.
    #[test]
    fn test_orion_rename_marker_names_match_the_migration() {
        assert_eq!(RECONSTRUCT_MARKER, ".orion-reconstructing");
        assert_eq!(
            wsl2_bridge::UNCONFIRMED_MARKER,
            ".orion-unconfirmed-process"
        );
        let dir = unique_dir("orion-rename-markers");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".stokesfoam-reconstructing"), "60").unwrap();
        std::fs::write(dir.join(".stokesfoam-unconfirmed-process"), "x").unwrap();
        assert!(wsl2_bridge::unconfirmed_refusal(&dir).is_some());
        assert!(dir.join(RECONSTRUCT_MARKER).is_file());
        assert!(dir.join(wsl2_bridge::UNCONFIRMED_MARKER).is_file());
        wsl2_bridge::clear_unconfirmed(&dir).unwrap();
        assert!(wsl2_bridge::unconfirmed_refusal(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod archive_note_tests {
    use super::*;

    /// Full-app test item 6: the first run of a case meshed in parallel moves the mesher's
    /// `processor<N>` meshes aside; the note says so instead of "Earlier parallel results".
    #[test]
    fn the_archive_note_tells_mesh_folders_from_results() {
        let case = std::env::temp_dir().join(format!("orion-archive-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        let archive = case.join(ARCHIVE_DIR).join("run-1");
        std::fs::create_dir_all(archive.join("processor0/constant/polyMesh")).unwrap();
        std::fs::create_dir_all(archive.join("processor0/0")).unwrap();
        let note = archive_note(&case, "run-1");
        assert!(note.contains("they hold no results"), "{note}");
        assert!(!note.starts_with("Earlier parallel results"), "{note}");
        std::fs::create_dir_all(archive.join("processor1/0.5")).unwrap();
        let note = archive_note(&case, "run-1");
        assert!(
            note.starts_with("Earlier parallel results kept in"),
            "{note}"
        );
        let _ = std::fs::remove_dir_all(&case);
    }
}
