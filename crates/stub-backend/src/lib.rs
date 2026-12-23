//! A fake OpenFOAM backend implementing `wsl2_bridge::Backend`, for fast tests that don't
//! need a real WSL2 distribution installed, plus a forced-failure mode for error-path TORs.

pub mod fixtures;
pub mod probe;
pub use probe::FixtureProbe;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use wsl2_bridge::{Backend, BackendError, DetachedProcess, RunFiles};

/// MON-09: makes the n-th poll's output lines (`StubBackend::with_output_generator`).
pub type OutputGenerator = fn(u64) -> Vec<String>;

/// TOR-02-yyvFKQN / TOR-02-eWkXWt8: configurable canned behavior so a fast test can prove the
/// progress-indicator and cancel-before-done paths deterministically, without a real process.
pub struct StubBackend {
    pub force_unreachable: Option<String>,
    /// Generic output: handed (once) to the first run that has no program-specific output.
    output: Vec<String>,
    /// TOR-04-alxx3vv: when set, each `poll_output` call pops the next batch instead of
    /// returning `output` all at once — simulates residual lines streaming in over several
    /// frames. `try_wait` reports "still running" until every batch has been popped.
    output_per_poll: Option<VecDeque<Vec<String>>>,
    /// UIX-18: the per-poll batches go to solver runs only (`with_solver_output_per_poll`), so
    /// the `decomposePar` of a parallel run does not take them.
    per_poll_solver_only: bool,
    /// MON-09: when set, each `poll_output` call returns `generator(n)` for n = 0, 1, 2, ... and
    /// the run never ends by itself — a long run without holding every batch in memory.
    output_generator: Option<(OutputGenerator, u64)>,
    exit_code: i32,
    /// TOR-02-8ZWRzWX: per-program exit codes, keyed by the OpenFOAM program actually run (for
    /// an `mpirun -np N <program> ...` start, `<program>`), overriding `exit_code` — lets a test
    /// make exactly `snappyHexMesh` fail while `blockMesh` before it succeeds.
    program_exit_codes: HashMap<String, i32>,
    /// Per-program output, overriding the generic `output` for that program's run.
    program_outputs: HashMap<String, Vec<String>>,
    /// Files (case-relative path, contents) a program "writes" into the `-case` directory when
    /// it starts — e.g. `checkMesh` writing `constant/polyMesh/sets/skewFaces`.
    program_files: HashMap<String, Vec<(String, String)>>,
    /// The output and exit code of the run currently in flight (set by `start`).
    current_output: Vec<String>,
    current_exit_code: i32,
    /// How many `try_wait` calls return "still running" before the configured exit happens.
    delay_polls: usize,
    polls_so_far: usize,
    cancelled: bool,
    /// Issue #101: how many `try_wait` calls after `cancel` still report "running" (the
    /// process finishing its time step), and whether it ignores `cancel` until `force_stop`.
    exit_after_cancel_polls: usize,
    /// Issue #101: programs (by the OpenFOAM program actually run) that keep running until
    /// cancelled, whatever `after_output` says for the others.
    keep_running_programs: Vec<String>,
    ignores_cancel: bool,
    /// Issue #101 review: even `force_stop` does not end it (a process that cannot be confirmed
    /// gone); implies `ignores_cancel`.
    survives_force_stop: bool,
    /// Issue #101 review: `force_stop` fails (the kill could not be sent) and does nothing.
    force_stop_fails: bool,
    polls_since_cancel: usize,
    force_stopped: bool,
    /// TOR-02-beIdTso / TOR-04-RGQuJRC: every `(program, args)` this backend has been started
    /// with, in call order — lets a fast test assert the exact parallel-run sequence (e.g.
    /// "snappyHexMesh ran with 4 processes") without a real OpenFOAM/mpirun installation.
    pub programs_started: Vec<(String, Vec<String>)>,
    /// When set, `start` fabricates the on-disk side effect a real `decomposePar` /
    /// `reconstructParMesh` / `reconstructPar` would have on the case directory named in the
    /// `-case <dir>` argument: `decomposePar` creates `processor0..processor(n-1)`;
    /// `reconstructParMesh`/`reconstructPar` creates the given marker path (a mesh test passes
    /// `constant/polyMesh`, a solve test passes the final time directory's name) under the case
    /// root, and so does a serial `snappyHexMesh` (no `-parallel`, issue #80), which writes its
    /// mesh at the case root itself. This is what lets a fast test assert on-disk decomposition/reconstruction state
    /// without installing OpenFOAM.
    simulate_decomposition: Option<(u32, String)>,
    /// What happens once the configured output/delay is used up: exit with the configured
    /// code (the default), keep running until cancelled, or lose the distribution.
    after_output: AfterOutput,
    /// The distribution the current run was started in.
    distribution: String,
    /// TOR-04-J9U9MFT: `true` from a successful `start` until the run is observed to have
    /// exited (`try_wait` returns `Some`) or is cancelled — the stand-in for "the solver process
    /// is alive", shared so a test can watch it after the backend is boxed into a session.
    running: Arc<AtomicBool>,
    /// TOR-02-beIdTso / TOR-04-RGQuJRC: what the case directory looked like as each program
    /// started — shared, so a test can read it after the backend has been boxed into a run.
    observations: Arc<Mutex<Vec<StartObservation>>>,
    /// TOR-02-beIdTso / TOR-02-u3UOhXx: a `snappyHexMesh` run with no output of its own prints
    /// `fixtures::SNAPPY_PARALLEL_LAYERS` with its `nProcs` line set to the real `-np` count.
    golden_snappy_log: bool,
    /// TOR-04-vLvHbD1: a solver run that would otherwise keep iterating instead honours a
    /// `stopAt writeNow;` written into its `system/controlDict`: it writes this time directory
    /// (under each `processorN` for a `-parallel` run, else at the case root) and exits 0 — what
    /// a real solver does when it re-reads a modified controlDict.
    write_now_final_time: Option<String>,
    /// RUN-11: the memory the running program reports using (`memory_used_bytes`).
    memory_bytes: Option<u64>,
    /// The `-case` directory and `-parallel` flag of the run in flight.
    current_case_dir: Option<PathBuf>,
    current_parallel: bool,
    /// The OpenFOAM program actually running (the wrapped one for `mpirun`).
    current_program: String,
    /// REL-11: every `start_detached` (launched program, files), shared like `observations`.
    detached_starts: Arc<Mutex<Vec<(String, RunFiles)>>>,
    /// RUN-07: the pause (`true`) and resume (`false`) requests so far, in order.
    pauses: Arc<Mutex<Vec<bool>>>,
    /// RUN-07: when set, `pause` fails with this message.
    pause_fails: Option<String>,
    /// REL-11: every `reattach`, shared like `observations`.
    reattached: Arc<Mutex<Vec<DetachedProcess>>>,
}

/// REL-11: the Linux id the stub reports for whatever it runs.
pub const STUB_PID: u32 = 4242;

/// The state of the case directory at the moment a program started (TOR-02-beIdTso /
/// TOR-04-RGQuJRC: "decomposed before … starts", "reconstructed before …").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartObservation {
    /// The OpenFOAM program actually run (the wrapped one for `mpirun`).
    pub program: String,
    /// The launched program and its arguments, exactly as passed to `start`.
    pub launched: String,
    pub args: Vec<String>,
    /// How many `processorN` directories the case directory held.
    pub processor_dirs: usize,
    /// Whether `constant/polyMesh` existed at the case root.
    pub case_root_poly_mesh: bool,
}

/// What a stub run does once its configured output (or delay) is used up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterOutput {
    Exit,
    KeepRunning,
    BecomeUnreachable,
}

impl StubBackend {
    pub fn new() -> Self {
        Self {
            force_unreachable: None,
            output: Vec::new(),
            output_per_poll: None,
            per_poll_solver_only: false,
            output_generator: None,
            exit_code: 0,
            program_exit_codes: HashMap::new(),
            program_outputs: HashMap::new(),
            program_files: HashMap::new(),
            current_output: Vec::new(),
            current_exit_code: 0,
            delay_polls: 0,
            polls_so_far: 0,
            cancelled: false,
            exit_after_cancel_polls: 0,
            keep_running_programs: Vec::new(),
            ignores_cancel: false,
            survives_force_stop: false,
            force_stop_fails: false,
            polls_since_cancel: 0,
            force_stopped: false,
            programs_started: Vec::new(),
            simulate_decomposition: None,
            after_output: AfterOutput::Exit,
            distribution: String::new(),
            running: Arc::new(AtomicBool::new(false)),
            observations: Arc::new(Mutex::new(Vec::new())),
            golden_snappy_log: false,
            write_now_final_time: None,
            memory_bytes: None,
            current_case_dir: None,
            current_parallel: false,
            current_program: String::new(),
            detached_starts: Default::default(),
            pauses: Default::default(),
            pause_fails: None,
            reattached: Default::default(),
        }
    }

    /// Issue #101: after `cancel`, the process takes `polls` more `try_wait` calls to end (a
    /// real solver finishes its time step and `mpirun` ends its ranks first); its running flag
    /// stays up until then.
    pub fn with_exit_after_cancel_polls(mut self, polls: usize) -> Self {
        self.exit_after_cancel_polls = polls;
        self
    }

    /// Issue #101: `program` (e.g. `simpleFoam`, also when run under `mpirun`) keeps running
    /// until cancelled; other programs exit as configured.
    pub fn with_keeps_running_program(mut self, program: &str) -> Self {
        self.keep_running_programs.push(program.to_string());
        self
    }
    /// Issue #101 review: neither `cancel` nor `force_stop` ends the process — it can never be
    /// confirmed gone.
    pub fn with_survives_force_stop(mut self) -> Self {
        self.ignores_cancel = true;
        self.survives_force_stop = true;
        self
    }

    /// Issue #101 review: the process ignores `cancel` and `force_stop` fails with an error (the
    /// kill could not be sent), so it is never confirmed gone.
    pub fn with_force_stop_error(mut self) -> Self {
        self.ignores_cancel = true;
        self.force_stop_fails = true;
        self
    }

    /// Issue #101: the process ignores `cancel` (SIGTERM) and only ends on `force_stop`.
    pub fn with_ignores_cancel(mut self) -> Self {
        self.ignores_cancel = true;
        self
    }

    /// TOR-04-J9U9MFT: once the configured output is used up the run keeps going ("still
    /// iterating") until it is cancelled, instead of exiting.
    pub fn with_keeps_running(mut self) -> Self {
        self.after_output = AfterOutput::KeepRunning;
        self
    }

    /// TOR-04-g5MAzhl: once the configured output is used up, the distribution hosting the run
    /// becomes unreachable — `try_wait` reports `BackendError::Unreachable`, exactly what
    /// `Wsl2Bridge::try_wait` reports when `wsl.exe` itself fails mid-run.
    pub fn with_unreachable_after_output(mut self) -> Self {
        self.after_output = AfterOutput::BecomeUnreachable;
        self
    }

    /// TOR-02-beIdTso / TOR-02-u3UOhXx: see the `golden_snappy_log` field.
    pub fn with_golden_snappy_log(mut self) -> Self {
        self.golden_snappy_log = true;
        self
    }

    /// TOR-04-vLvHbD1: see the `write_now_final_time` field. Implies the run keeps iterating
    /// after its configured output until it is told to write and stop (or is cancelled).
    pub fn with_write_now_final_time(mut self, time: impl Into<String>) -> Self {
        self.write_now_final_time = Some(time.into());
        self
    }

    /// RUN-11: the running program reports using `bytes` of memory.
    pub fn with_memory_bytes(mut self, bytes: u64) -> Self {
        self.memory_bytes = Some(bytes);
        self
    }

    /// REL-11: every detached start so far (launched program and its files).
    pub fn detached_starts(&self) -> Arc<Mutex<Vec<(String, RunFiles)>>> {
        Arc::clone(&self.detached_starts)
    }

    /// RUN-07: every pause (`true`) and resume (`false`) request so far, in order.
    pub fn pauses(&self) -> Arc<Mutex<Vec<bool>>> {
        Arc::clone(&self.pauses)
    }

    /// RUN-07: makes `pause` fail with `message`, as a bridge that cannot reach the solver does.
    pub fn with_pause_failing(mut self, message: &str) -> Self {
        self.pause_fails = Some(message.to_string());
        self
    }

    /// REL-11: every reattach so far.
    pub fn reattached(&self) -> Arc<Mutex<Vec<DetachedProcess>>> {
        Arc::clone(&self.reattached)
    }

    /// TOR-02-beIdTso / TOR-04-RGQuJRC: every program start's view of the case directory.
    pub fn observations(&self) -> Arc<Mutex<Vec<StartObservation>>> {
        Arc::clone(&self.observations)
    }

    /// TOR-04-J9U9MFT: whether the current run's (simulated) solver process is alive.
    pub fn running_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.running)
    }

    pub fn forced_unreachable(distribution: impl Into<String>) -> Self {
        Self {
            force_unreachable: Some(distribution.into()),
            ..Self::new()
        }
    }

    /// The output lines `poll_output` returns (all at once) once the first run without
    /// program-specific output finishes. A `checkMesh` run with no output of its own configured
    /// prints the passing golden fixture (`fixtures::CHECKMESH_PASS`), as a real run on a clean
    /// mesh would.
    pub fn with_output(mut self, lines: Vec<String>) -> Self {
        self.output = lines;
        self
    }

    /// The exit code `try_wait` reports once the run finishes, for every program without its
    /// own code (see `with_program_exit_code`).
    pub fn with_exit_code(mut self, code: i32) -> Self {
        self.exit_code = code;
        self
    }

    /// TOR-02-8ZWRzWX: `program` (e.g. `"snappyHexMesh"`, even when started via `mpirun`) exits
    /// with `code`; every other program keeps `with_exit_code`'s code.
    pub fn with_program_exit_code(mut self, program: &str, code: i32) -> Self {
        self.program_exit_codes.insert(program.to_string(), code);
        self
    }

    /// The output `program`'s run prints, instead of the generic output.
    pub fn with_program_output(mut self, program: &str, lines: Vec<String>) -> Self {
        self.program_outputs.insert(program.to_string(), lines);
        self
    }

    /// Files `program` writes into its `-case` directory when it starts (case-relative path,
    /// contents) — e.g. the `constant/polyMesh` a mesher produces, or the cell/face sets
    /// `checkMesh` writes for each failed check.
    pub fn with_program_files(mut self, program: &str, files: Vec<(String, String)>) -> Self {
        self.program_files
            .entry(program.to_string())
            .or_default()
            .extend(files);
        self
    }

    /// `try_wait` returns `None` ("still running") for this many calls before reporting the
    /// configured exit code — lets a test simulate a long-running mesh step without a real
    /// sleep, e.g. to exercise a progress indicator or a cancel-while-running path.
    pub fn with_delay_polls(mut self, n: usize) -> Self {
        self.delay_polls = n;
        self
    }

    /// Each `poll_output` call pops and returns the next batch (an empty `Vec` is a valid
    /// batch — "no new output that poll"); `try_wait` returns "still running" until every batch
    /// has been popped, then reports the configured exit code.
    pub fn with_output_per_poll(mut self, batches: Vec<Vec<String>>) -> Self {
        self.output_per_poll = Some(batches.into());
        self
    }

    /// UIX-18: as `with_output_per_poll`, but only solver runs (`simpleFoam`, `foamRun`, also
    /// under `mpirun`) take the batches; any other program (a parallel run's `decomposePar` or
    /// `reconstructPar`) prints nothing and exits at once.
    pub fn with_solver_output_per_poll(mut self, batches: Vec<Vec<String>>) -> Self {
        self.per_poll_solver_only = true;
        self.with_output_per_poll(batches)
    }

    /// MON-09: every `poll_output` call returns `generator(n)`, n counting from 0, for as long as
    /// the run lasts (it ends only when cancelled).
    pub fn with_output_generator(mut self, generator: OutputGenerator) -> Self {
        self.output_generator = Some((generator, 0));
        self
    }

    /// TOR-02-beIdTso / TOR-04-RGQuJRC: fabricates `decomposePar`'s/`reconstructParMesh`'s (or
    /// `reconstructPar`'s) on-disk side effects for every subsequent `start` call, keyed off the
    /// `-case <dir>` argument — see the struct doc for exactly what each program creates.
    pub fn with_simulated_decomposition(
        mut self,
        core_count: u32,
        reconstructed_marker: impl Into<String>,
    ) -> Self {
        self.simulate_decomposition = Some((core_count, reconstructed_marker.into()));
        self
    }
}

impl StubBackend {
    /// TOR-04-vLvHbD1: when configured, and the case's `system/controlDict` now says `stopAt
    /// writeNow;`, writes the final time directory (per processor for a parallel run) and
    /// reports `true` — the run then exits 0.
    fn honour_write_now(&mut self) -> bool {
        let (Some(time), Some(case_dir)) = (&self.write_now_final_time, &self.current_case_dir)
        else {
            return false;
        };
        let asked = std::fs::read_to_string(case_dir.join("system/controlDict"))
            .map(|text| {
                text.lines().any(|l| {
                    let l = l.trim();
                    l.starts_with("stopAt") && l.contains("writeNow")
                })
            })
            .unwrap_or(false);
        if !asked {
            return false;
        }
        let roots: Vec<PathBuf> = if self.current_parallel {
            std::fs::read_dir(case_dir)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| {
                            p.is_dir()
                                && p.file_name()
                                    .and_then(|n| n.to_str())
                                    .is_some_and(|n| n.starts_with("processor"))
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            vec![case_dir.clone()]
        };
        for root in roots {
            let dir = root.join(time);
            // Like a real solver's writeNow, every field of the latest written time is written
            // again at the final time (PHY-23 checks them all on Resume); with none, just `U`.
            let fields = latest_time_dir(&root, time)
                .and_then(|latest| std::fs::read_dir(latest).ok())
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|e| e.path().is_file())
                        .map(|e| e.path())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let _ = std::fs::create_dir_all(&dir);
            if fields.is_empty() {
                let _ = std::fs::write(dir.join("U"), "// final write\n");
            }
            for field in fields {
                if let Some(name) = field.file_name() {
                    let _ = std::fs::copy(&field, dir.join(name));
                }
            }
        }
        true
    }
}

/// The case root's numerically latest time folder other than `except` (`0`, `100`, ...).
fn latest_time_dir(root: &std::path::Path, except: &str) -> Option<PathBuf> {
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let t: f64 = name.parse().ok()?;
            (name != except && t.is_finite()).then_some((t, e.path()))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, path)| path)
}

/// Whether `program` is a solver that iterates until its controlDict says stop: a classic
/// `<name>Foam` solver, or OpenFOAM 11's modular `foamRun` / `foamMultiRun`.
impl StubBackend {
    /// Whether the running program takes the per-poll batches (see `per_poll_solver_only`).
    fn takes_batches(&self) -> bool {
        !self.per_poll_solver_only || is_solver_program(&self.current_program)
    }
}

fn is_solver_program(program: &str) -> bool {
    program.ends_with("Foam") || program == "foamRun" || program == "foamMultiRun"
}

/// Extracts the directory following a `-case` argument, if present. A `/mnt/<drive>/...` path
/// (what the real runners pass, see `wsl2_bridge::windows_to_wsl_path`) is mapped back to the
/// Windows folder WSL2's automount exposes it as, so the stub touches the same files a real
/// distribution would.
fn case_dir_from_args(args: &[String]) -> Option<std::path::PathBuf> {
    let raw = args
        .iter()
        .position(|a| a == "-case")
        .and_then(|i| args.get(i + 1))?;
    Some(wsl2_bridge::wsl_to_windows_path(raw).unwrap_or_else(|| std::path::PathBuf::from(raw)))
}

/// The OpenFOAM program a start really runs: `program` itself, or for `mpirun -np N <program>
/// ...` the wrapped `<program>`.
pub fn effective_program(program: &str, args: &[String]) -> String {
    if program != "mpirun" {
        return program.to_string();
    }
    let mut i = 0;
    while i < args.len() {
        if args[i] == "-np" {
            i += 2;
            continue;
        }
        if !args[i].starts_with('-') {
            return args[i].clone();
        }
        i += 1;
    }
    program.to_string()
}

impl Default for StubBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for StubBackend {
    fn start(
        &mut self,
        distribution: &str,
        program: &str,
        args: &[String],
    ) -> Result<(), BackendError> {
        self.programs_started
            .push((program.to_string(), args.to_vec()));
        if let Some(forced) = &self.force_unreachable {
            return Err(BackendError::Unreachable {
                distribution: forced.clone(),
            });
        }
        self.distribution = distribution.to_string();
        let effective = effective_program(program, args);
        let case_dir = case_dir_from_args(args);
        if let Ok(mut observations) = self.observations.lock() {
            let processor_dirs = case_dir
                .as_ref()
                .and_then(|d| std::fs::read_dir(d).ok())
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|e| {
                            e.file_name()
                                .to_str()
                                .and_then(|n| n.strip_prefix("processor"))
                                .is_some_and(|n| {
                                    !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
                                })
                                && e.path().is_dir()
                        })
                        .count()
                })
                .unwrap_or(0);
            observations.push(StartObservation {
                program: effective.clone(),
                launched: program.to_string(),
                args: args.to_vec(),
                processor_dirs,
                case_root_poly_mesh: case_dir
                    .as_ref()
                    .is_some_and(|d| d.join("constant/polyMesh").is_dir()),
            });
        }
        self.current_case_dir = case_dir.clone();
        self.current_parallel = args.iter().any(|a| a == "-parallel");
        self.current_program = effective.clone();
        if let Some((core_count, marker)) = &self.simulate_decomposition {
            if let Some(case_dir) = &case_dir {
                match program {
                    "decomposePar" => {
                        for i in 0..*core_count {
                            let _ = std::fs::create_dir_all(case_dir.join(format!("processor{i}")));
                        }
                    }
                    "reconstructParMesh" | "reconstructPar" => {
                        let _ = std::fs::create_dir_all(case_dir.join(marker));
                    }
                    // Issue #80: a serial snappyHexMesh (launched directly, not under mpirun)
                    // writes its mesh at the case root itself.
                    "snappyHexMesh" if !args.iter().any(|a| a == "-parallel") => {
                        let _ = std::fs::create_dir_all(case_dir.join(marker));
                    }
                    _ => {}
                }
            }
        }
        if let (Some(files), Some(case_dir)) = (self.program_files.get(&effective), &case_dir) {
            for (relative, contents) in files {
                let path = case_dir.join(relative);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| BackendError::ProcessError(e.to_string()))?;
                }
                std::fs::write(&path, contents)
                    .map_err(|e| BackendError::ProcessError(e.to_string()))?;
            }
        }
        self.current_exit_code = self
            .program_exit_codes
            .get(&effective)
            .copied()
            .unwrap_or(self.exit_code);
        self.current_output = if let Some(lines) = self.program_outputs.get(&effective) {
            lines.clone()
        } else if !self.output.is_empty() {
            std::mem::take(&mut self.output)
        } else if effective == "checkMesh" {
            fixtures::lines(fixtures::CHECKMESH_PASS)
        } else if effective == "snappyHexMesh" && self.golden_snappy_log {
            let np = args
                .iter()
                .position(|a| a == "-np")
                .and_then(|i| args.get(i + 1))
                .cloned()
                .unwrap_or_else(|| "1".to_string());
            fixtures::lines(fixtures::SNAPPY_PARALLEL_LAYERS)
                .into_iter()
                .map(|l| {
                    if l.starts_with("nProcs :") {
                        format!("nProcs : {np}")
                    } else {
                        l
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        self.polls_so_far = 0;
        self.cancelled = false;
        self.polls_since_cancel = 0;
        self.force_stopped = false;
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn poll_output(&mut self) -> Vec<String> {
        if let Some((generator, next)) = &mut self.output_generator {
            if self.cancelled {
                return Vec::new();
            }
            *next += 1;
            return generator(*next - 1);
        }
        let takes_batches = self.takes_batches();
        if let Some(batches) = self.output_per_poll.as_mut().filter(|_| takes_batches) {
            return batches.pop_front().unwrap_or_default();
        }
        if self.cancelled {
            return Vec::new();
        }
        if self.polls_so_far >= self.delay_polls {
            std::mem::take(&mut self.current_output)
        } else {
            Vec::new()
        }
    }

    fn start_detached(
        &mut self,
        distribution: &str,
        program: &str,
        args: &[String],
        files: &RunFiles,
    ) -> Result<(), BackendError> {
        self.start(distribution, program, args)?;
        self.detached_starts
            .lock()
            .unwrap()
            .push((program.to_string(), files.clone()));
        Ok(())
    }

    fn process_id(&self) -> Option<u32> {
        self.running.load(Ordering::SeqCst).then_some(STUB_PID)
    }

    fn pause(&mut self) -> Result<(), BackendError> {
        if let Some(message) = &self.pause_fails {
            return Err(BackendError::ProcessError(message.clone()));
        }
        self.pauses.lock().unwrap().push(true);
        Ok(())
    }

    fn unpause(&mut self) -> Result<(), BackendError> {
        self.pauses.lock().unwrap().push(false);
        Ok(())
    }

    fn memory_used_bytes(&mut self) -> Option<u64> {
        self.memory_bytes
            .filter(|_| self.running.load(Ordering::SeqCst))
    }

    /// REL-11: plays the reattached solver like a started one — the output configured for its
    /// program (the generic output otherwise), then its exit code.
    fn reattach(
        &mut self,
        distribution: &str,
        process: &DetachedProcess,
    ) -> Result<(), BackendError> {
        if let Some(forced) = &self.force_unreachable {
            return Err(BackendError::Unreachable {
                distribution: forced.clone(),
            });
        }
        self.reattached.lock().unwrap().push(process.clone());
        self.distribution = distribution.to_string();
        let program = process.program.clone();
        self.current_program = program.clone();
        self.current_exit_code = self
            .program_exit_codes
            .get(&program)
            .copied()
            .unwrap_or(self.exit_code);
        self.current_output = match self.program_outputs.get(&program) {
            Some(lines) => lines.clone(),
            None => std::mem::take(&mut self.output),
        };
        self.polls_so_far = 0;
        self.cancelled = false;
        self.polls_since_cancel = 0;
        self.force_stopped = false;
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn try_wait(&mut self) -> Option<Result<i32, BackendError>> {
        if self.cancelled {
            if !self.force_stopped
                && (self.ignores_cancel || self.polls_since_cancel < self.exit_after_cancel_polls)
            {
                self.polls_since_cancel += 1;
                return None;
            }
            self.running.store(false, Ordering::SeqCst);
            return Some(Ok(-1));
        }
        let takes_batches = self.takes_batches();
        let still_producing = match &self.output_per_poll {
            _ if self.output_generator.is_some() => true,
            Some(batches) if takes_batches => !batches.is_empty(),
            Some(_) => false,
            None if self.polls_so_far < self.delay_polls => {
                self.polls_so_far += 1;
                true
            }
            None => false,
        };
        if still_producing {
            return None;
        }
        // TOR-04-vLvHbD1: a solver run in write-now mode keeps iterating until asked to stop.
        if self.write_now_final_time.is_some() && is_solver_program(&self.current_program) {
            if !self.honour_write_now() {
                return None;
            }
            self.running.store(false, Ordering::SeqCst);
            return Some(Ok(0));
        }
        if self.keep_running_programs.contains(&self.current_program) {
            return None;
        }
        let result = match self.after_output {
            AfterOutput::KeepRunning => return None,
            AfterOutput::Exit => Ok(self.current_exit_code),
            AfterOutput::BecomeUnreachable => Err(BackendError::Unreachable {
                distribution: self.distribution.clone(),
            }),
        };
        self.running.store(false, Ordering::SeqCst);
        Some(result)
    }

    fn cancel(&mut self) -> Result<(), BackendError> {
        self.cancelled = true;
        if self.exit_after_cancel_polls == 0 && !self.ignores_cancel {
            self.running.store(false, Ordering::SeqCst);
        }
        Ok(())
    }

    fn force_stop(&mut self) -> Result<(), BackendError> {
        if self.force_stop_fails {
            return Err(BackendError::ProcessError(
                "the kill could not be sent".to_string(),
            ));
        }
        if self.survives_force_stop {
            return Ok(());
        }
        self.cancelled = true;
        self.force_stopped = true;
        self.running.store(false, Ordering::SeqCst);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_forced_unreachable_returns_named_error() {
        let mut backend = StubBackend::forced_unreachable("Ubuntu");
        let result = backend.start("Ubuntu", "simpleFoam", &[]);
        assert_eq!(
            result,
            Err(BackendError::Unreachable {
                distribution: "Ubuntu".to_string()
            })
        );
    }

    /// TOR-04-vLvHbD1: OpenFOAM 11's `foamRun` honours `stopAt writeNow;` like a `<name>Foam`
    /// solver: it keeps iterating until asked, then writes the final time and exits 0. It used
    /// to exit at once, so the OpenFOAM 11 final-write path was never exercised.
    #[test]
    fn test_foam_run_honours_write_now_like_a_classic_solver() {
        assert!(is_solver_program("simpleFoam"));
        assert!(is_solver_program("foamRun"));
        assert!(is_solver_program("foamMultiRun"));
        assert!(!is_solver_program("blockMesh"));
        let case_dir = std::env::temp_dir().join(format!(
            "orion-stub-foamrun-write-now-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::write(case_dir.join("system/controlDict"), "stopAt endTime;\n").unwrap();
        let mut backend = StubBackend::new().with_write_now_final_time("42");
        let args = vec!["-case".to_string(), case_dir.display().to_string()];
        backend.start("Ubuntu", "foamRun", &args).unwrap();
        for _ in 0..5 {
            assert_eq!(
                backend.try_wait(),
                None,
                "keeps iterating until asked to stop"
            );
        }
        std::fs::write(case_dir.join("system/controlDict"), "stopAt writeNow;\n").unwrap();
        assert_eq!(backend.try_wait(), Some(Ok(0)));
        assert!(
            case_dir.join("42/U").is_file(),
            "the final time was written"
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_default_succeeds() {
        let mut backend = StubBackend::new();
        assert!(backend.start("Ubuntu", "simpleFoam", &[]).is_ok());
    }

    /// TOR-02-yyvFKQN: `try_wait` reports "still running" for exactly `delay_polls` calls, then
    /// the configured exit code and output — the shape a caller polls every frame to drive a
    /// progress indicator.
    #[test]
    fn test_delayed_output_then_exit_code() {
        let mut backend = StubBackend::new()
            .with_delay_polls(2)
            .with_output(vec!["done".to_string()])
            .with_exit_code(0);
        backend.start("Ubuntu", "blockMesh", &[]).unwrap();

        assert_eq!(backend.try_wait(), None);
        assert_eq!(backend.poll_output(), Vec::<String>::new());
        assert_eq!(backend.try_wait(), None);
        assert_eq!(backend.try_wait(), Some(Ok(0)));
        assert_eq!(backend.poll_output(), vec!["done".to_string()]);
    }

    /// TOR-02-eWkXWt8: once cancelled, `try_wait` reports the process as gone instead of ever
    /// reaching the configured exit code — the shape `cancel_mesh` relies on to stop a run.
    #[test]
    fn test_cancel_stops_further_output() {
        let mut backend = StubBackend::new()
            .with_delay_polls(100)
            .with_output(vec!["should never arrive".to_string()]);
        backend.start("Ubuntu", "snappyHexMesh", &[]).unwrap();

        assert_eq!(backend.try_wait(), None);
        backend.cancel().unwrap();
        assert_eq!(backend.try_wait(), Some(Ok(-1)));
        assert_eq!(backend.poll_output(), Vec::<String>::new());
    }

    /// UIX-18: solver-only batches pass over a parallel run's decomposePar and reach the
    /// solver under mpirun.
    #[test]
    fn test_uix_18_solver_batches_skip_decompose_par() {
        let mut backend = StubBackend::new()
            .with_solver_output_per_poll(vec![vec!["Time = 1".to_string()]])
            .with_exit_code(0);
        backend.start("Ubuntu", "decomposePar", &[]).unwrap();
        assert_eq!(backend.poll_output(), Vec::<String>::new());
        assert_eq!(backend.try_wait(), Some(Ok(0)));
        let args: Vec<String> = ["-np", "3", "simpleFoam", "-parallel"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        backend.start("Ubuntu", "mpirun", &args).unwrap();
        assert_eq!(backend.try_wait(), None, "the solver has output to give");
        assert_eq!(backend.poll_output(), vec!["Time = 1".to_string()]);
        assert_eq!(backend.try_wait(), Some(Ok(0)));
    }

    /// TOR-04-J9U9MFT / TOR-04-g5MAzhl: a run can keep going after its output until cancelled
    /// (its running flag drops on cancel), or lose its distribution once its output is used up.
    #[test]
    fn test_keeps_running_until_cancelled_and_unreachable_after_output() {
        let mut backend = StubBackend::new()
            .with_output_per_poll(vec![vec!["Time = 1".to_string()]])
            .with_keeps_running();
        let running = backend.running_flag();
        backend.start("Ubuntu", "simpleFoam", &[]).unwrap();
        assert!(running.load(Ordering::SeqCst));
        assert_eq!(backend.poll_output(), vec!["Time = 1".to_string()]);
        assert_eq!(backend.try_wait(), None, "still iterating after its output");
        backend.cancel().unwrap();
        assert!(!running.load(Ordering::SeqCst));
        assert_eq!(backend.try_wait(), Some(Ok(-1)));

        let mut backend = StubBackend::new()
            .with_output_per_poll(vec![vec!["Time = 1".to_string()]])
            .with_unreachable_after_output();
        backend.start("Ubuntu", "simpleFoam", &[]).unwrap();
        assert_eq!(backend.try_wait(), None);
        backend.poll_output();
        assert_eq!(
            backend.try_wait(),
            Some(Err(BackendError::Unreachable {
                distribution: "Ubuntu".to_string()
            }))
        );
    }

    /// TOR-02-8ZWRzWX: a per-program exit code applies to exactly that program — including when
    /// it is started through `mpirun` — while every other program keeps the default code.
    #[test]
    fn test_per_program_exit_code_applies_only_to_that_program() {
        let mut backend = StubBackend::new()
            .with_exit_code(0)
            .with_program_exit_code("snappyHexMesh", 1);
        backend.start("Ubuntu", "blockMesh", &[]).unwrap();
        assert_eq!(backend.try_wait(), Some(Ok(0)));
        let mpirun_args: Vec<String> = ["-np", "4", "snappyHexMesh", "-parallel"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        backend.start("Ubuntu", "mpirun", &mpirun_args).unwrap();
        assert_eq!(backend.try_wait(), Some(Ok(1)));
        backend.start("Ubuntu", "checkMesh", &[]).unwrap();
        assert_eq!(backend.try_wait(), Some(Ok(0)));
    }

    /// TOR-02-O3QQncJ: a `checkMesh` run with no output of its own prints the real-format
    /// passing golden fixture, ending in OpenFOAM's own "Mesh OK." summary line.
    #[test]
    fn test_checkmesh_defaults_to_golden_passing_output() {
        let mut backend = StubBackend::new();
        backend.start("Ubuntu", "checkMesh", &[]).unwrap();
        assert_eq!(backend.try_wait(), Some(Ok(0)));
        let output = backend.poll_output();
        assert!(output
            .iter()
            .any(|l| l.trim() == "Max skewness = 1.2e-16 OK."));
        assert!(output.iter().any(|l| l.trim() == "Mesh OK."));
    }

    /// TOR-02-Yo3vqyT: files configured for a program are written under the directory its
    /// `-case /mnt/<drive>/...` argument names, mapped back to the Windows folder.
    #[test]
    fn test_program_files_are_written_under_the_wsl_case_dir() {
        let dir = std::env::temp_dir().join(format!(
            "orion-stub-backend-files-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wsl_dir = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();

        let mut backend = StubBackend::new().with_program_files(
            "checkMesh",
            vec![(
                "constant/polyMesh/sets/skewFaces".to_string(),
                "x".to_string(),
            )],
        );
        backend
            .start("Ubuntu", "checkMesh", &["-case".to_string(), wsl_dir])
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("constant/polyMesh/sets/skewFaces")).unwrap(),
            "x"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-beIdTso / TOR-04-RGQuJRC: `decomposePar` fabricates the exact processor directory
    /// count, and `reconstructParMesh`/`reconstructPar` fabricates the named marker path, both
    /// under the case directory named in the `-case` argument.
    #[test]
    fn test_simulated_decomposition_creates_processor_dirs_and_reconstructed_marker() {
        let dir = std::env::temp_dir().join(format!(
            "orion-stub-backend-decomp-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut backend =
            StubBackend::new().with_simulated_decomposition(4, "constant/polyMesh".to_string());
        backend
            .start(
                "Ubuntu",
                "decomposePar",
                &["-case".to_string(), dir.to_string_lossy().into_owned()],
            )
            .unwrap();
        for i in 0..4 {
            assert!(dir.join(format!("processor{i}")).exists());
        }
        assert!(!dir.join("processor4").exists());

        backend
            .start(
                "Ubuntu",
                "reconstructParMesh",
                &["-case".to_string(), dir.to_string_lossy().into_owned()],
            )
            .unwrap();
        assert!(dir.join("constant/polyMesh").exists());

        assert_eq!(backend.programs_started.len(), 2);
        assert_eq!(backend.programs_started[0].0, "decomposePar");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
