//! A shared `Backend` interface for driving OpenFOAM, implemented for real by spawning
//! `wsl.exe` (this crate) and, for fast tests, by `stub-backend` with the same trait.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// The configured WSL2 distribution could not be reached.
    Unreachable { distribution: String },
    /// The underlying process could not be started or failed.
    ProcessError(String),
}

impl BackendError {
    /// Issue #101 review: the error as one sentence for a log or a banner.
    pub fn describe(&self) -> String {
        match self {
            BackendError::Unreachable { distribution } => {
                ui_text::tr!(
                    "wsl2_bridge.the_wsl2_distribution_could_not_be",
                    distribution = distribution
                )
            }
            BackendError::ProcessError(message) => message.clone(),
        }
    }
}

/// TOR-02-yyvFKQN / TOR-02-eWkXWt8: a backend that only started a process gave Mesh Generation
/// no way to show progress, detect completion, or cancel. `poll_output`/`try_wait`/`cancel` are
/// this epic's addition — `docs/architecture.md`'s own Backend-trait section names Mesh
/// Generation as the epic that adds them.
pub trait Backend {
    /// Starts a command inside the backend's environment and returns immediately; callers
    /// stream output via `poll_output`. Never builds a shell string — every argument is a
    /// separate `.arg()`, so this can't be driven by shell metacharacters in a path.
    fn start(
        &mut self,
        distribution: &str,
        program: &str,
        args: &[String],
    ) -> Result<(), BackendError>;

    /// Returns every output line received since the last call (stdout and stderr interleaved
    /// in arrival order). Empty when nothing new has arrived.
    fn poll_output(&mut self) -> Vec<String>;

    /// `None` while the process is still running. `Some(Ok(code))` once it exits, with its exit
    /// code. `Some(Err(_))` if waiting on the process itself failed.
    fn try_wait(&mut self) -> Option<Result<i32, BackendError>>;

    /// Asks the running process to stop and returns at once. Issue #101: the process may still
    /// be finishing (writing a time step, `mpirun` ending its ranks) when this returns. A later
    /// `try_wait` reports it as exited (not necessarily with a meaningful code) only once it has
    /// really ended, so a caller that must not touch the case before then polls `try_wait`.
    fn cancel(&mut self) -> Result<(), BackendError>;

    /// Issue #101: ends the process and everything it started without letting it finish, for a
    /// process that did not stop after `cancel`. A later `try_wait` reports it as exited.
    /// Backends whose `cancel` already ends the process at once need not override this.
    fn force_stop(&mut self) -> Result<(), BackendError> {
        self.cancel()
    }

    /// RUN-07: freezes the running program and everything it started (SIGSTOP to its whole
    /// Linux session, an `mpirun`'s ranks included) so it uses no CPU until `unpause`. The
    /// solver loses no state. Backends that cannot freeze a process say so.
    fn pause(&mut self) -> Result<(), BackendError> {
        Err(BackendError::ProcessError(
            ui_text::tr!("wsl2_bridge.this_backend_cannot_pause_a_run").to_string(),
        ))
    }

    /// RUN-07: lets a run frozen by `pause` go on (SIGCONT to its whole Linux session).
    fn unpause(&mut self) -> Result<(), BackendError> {
        Err(BackendError::ProcessError(
            ui_text::tr!("wsl2_bridge.this_backend_cannot_pause_a_run").to_string(),
        ))
    }

    /// REL-11: starts `program` like `start`, but so that it keeps running when ORION
    /// stops: in its own Linux session, with its output going to the log file `files.log`
    /// (which is streamed back through `poll_output` while the app runs) and its exit code
    /// written to `files.exit_file` when it ends. Backends that cannot detach a process run it
    /// like `start`.
    fn start_detached(
        &mut self,
        distribution: &str,
        program: &str,
        args: &[String],
        files: &RunFiles,
    ) -> Result<(), BackendError> {
        let _ = files;
        self.start(distribution, program, args)
    }

    /// RUN-11: the memory the running program and everything it started (an `mpirun`'s ranks
    /// included) last used, in bytes: the most recent reading, taken in the background so
    /// this never blocks. `None` while no reading has been made yet, or when the backend
    /// cannot tell.
    fn memory_used_bytes(&mut self) -> Option<u64> {
        None
    }

    /// REL-11: the Linux process id of the program started last, once known — recorded in the
    /// Run History so a later start of the app can reconnect to it. `None` when unknown.
    fn process_id(&self) -> Option<u32> {
        None
    }

    /// REL-11: reconnects to a process `start_detached` started (possibly by an earlier run of
    /// the app). `poll_output` then gives its whole log from the first line (so the residual
    /// history has no gap), live while it runs; `try_wait` reports its exit code once it has
    /// ended, `REATTACH_EXIT_UNKNOWN` when it ended unobserved and left no code, and
    /// `cancel`/`force_stop` stop it as if this backend had started it.
    fn reattach(
        &mut self,
        distribution: &str,
        process: &DetachedProcess,
    ) -> Result<(), BackendError> {
        let _ = (distribution, process);
        Err(BackendError::ProcessError(
            ui_text::tr!("wsl2_bridge.this_backend_cannot_reconnect_to_a").to_string(),
        ))
    }
}

/// REL-11: where a detached program's output and exit code go, as paths inside the WSL2
/// distribution (both in the case folder, so they outlive the app).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunFiles {
    pub log: String,
    pub exit_file: String,
}

/// REL-11: a program `start_detached` started, as the Run History records it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetachedProcess {
    /// The Linux id of the program (the leader of its own session).
    pub pid: u32,
    /// The program's name as `pgrep -x` sees it (`simpleFoam`, or `mpirun` for a parallel run):
    /// a reused id running something else is never taken for the solver.
    pub program: String,
    pub files: RunFiles,
}

/// REL-11: what `reattach`'s `try_wait` reports for a process that ended while nothing watched
/// it and left no exit code, and whose log does not end with OpenFOAM's `End` line.
pub const REATTACH_EXIT_UNKNOWN: i32 = 122;

/// The part of `OPENFOAM_ENV_SCRIPT` and `OPENFOAM_DETACHED_SCRIPT` that leaves the launch
/// folder and replaces a `-case` path containing whitespace (and every argument under it) with
/// a link without spaces (see `OPENFOAM_ENV_SCRIPT`).
macro_rules! space_free_case_link {
    () => {
        r#"cd /tmp || cd /; for ((__sf_i = 1; __sf_i < ${#__sf_argv[@]}; __sf_i++)); do [ "${__sf_argv[__sf_i - 1]}" = -case ] || continue; __sf_case="${__sf_argv[__sf_i]}"; case "$__sf_case" in *[[:space:]]*) ;; *) continue ;; esac; __sf_key=$(printf '%s' "$__sf_case" | sha256sum); __sf_dir="$HOME/.orion/links/${__sf_key%% *}"; if ! { mkdir -p "$__sf_dir" && { [ "$(readlink "$__sf_dir/case")" = "$__sf_case" ] || ln -sfn "$__sf_case" "$__sf_dir/case"; }; }; then printf '%s\n' "The case path contains spaces and a link without them could not be made in '$HOME/.orion'. Free disk space in the WSL2 distribution, or move the case to a folder with no spaces, then run again." >&2; exit 1; fi; __sf_argv[__sf_i]="$__sf_dir/case"; for ((__sf_j = 0; __sf_j < ${#__sf_argv[@]}; __sf_j++)); do case "${__sf_argv[__sf_j]}" in "$__sf_case"/*) __sf_argv[__sf_j]="$__sf_dir/case/${__sf_argv[__sf_j]#"$__sf_case"/}" ;; esac; done; done; "#
    };
}

/// REL-11: the wrapper `start_detached` runs instead of `OPENFOAM_ENV_SCRIPT`. Positional
/// arguments: `$1` the environment file, `$2` the log file, `$3` the exit-code file, then the
/// program and its arguments. Same environment checks and exit codes as `OPENFOAM_ENV_SCRIPT`;
/// then the program is started with `setsid` (its own session, so it does not end with the
/// `wsl.exe` that started it, and `kill_session_argv` reaches every `mpirun` rank), SIGHUP
/// ignored, stdin from `/dev/null` and its output into the log. A background job of a
/// non-interactive bash is in bash's process group, so it is never a group leader and `setsid`
/// does not fork: `$!` is the program itself. Its id goes out as the usual `PID_MARKER` line,
/// `tail --pid` streams the log until it ends (if the app has gone, tail ends on the broken
/// pipe and nothing else writes to it), and the program's exit code is written to the exit
/// file and returned, so `try_wait` and `cancel` work exactly as with `start`. A `-case` path
/// with a space is linked exactly as `OPENFOAM_ENV_SCRIPT` does (a parallel run of a project
/// named "Q4 check" failed with "cannot open case directory .../Q4check.case/processor0").
pub const OPENFOAM_DETACHED_SCRIPT: &str = concat!(
    r#"__sf_env="$1"; __sf_log="$2"; __sf_exit="$3"; shift 3; __sf_argv=("$@"); set --; if [ ! -f "$__sf_env" ]; then printf '%s\n' "OpenFOAM environment file '$__sf_env' was not found in this WSL2 distribution: the chosen OpenFOAM installation is missing. Install it again, or choose another installation, then run again." >&2; exit 120; fi; . "$__sf_env"; if ! command -v -- "${__sf_argv[0]}" >/dev/null 2>&1; then printf '%s\n' "OpenFOAM program '${__sf_argv[0]}' was not found after loading '$__sf_env': the OpenFOAM installation is incomplete. Reinstall it in full, or choose another installation, then run again." >&2; exit 121; fi; "#,
    space_free_case_link!(),
    r#"trap '' HUP; rm -f -- "$__sf_exit"; setsid "${__sf_argv[@]}" </dev/null >"$__sf_log" 2>&1 & __sf_pid=$!; printf '%s %s\n' __ORION_PID__ "$__sf_pid" >&2; tail -n +1 -F -s 0.2 --pid="$__sf_pid" -- "$__sf_log" 2>/dev/null; wait "$__sf_pid"; __sf_code=$?; printf '%s\n' "$__sf_code" >"$__sf_exit"; exit "$__sf_code""#
);

/// REL-11: the script `reattach` runs. Positional arguments: `$1` the program's Linux id, `$2`
/// its name, `$3` the log file, `$4` the exit-code file. Only a process with that id leading
/// its own session under that name counts as the solver (`pgrep -s <id> -x <name>`); it is
/// reported with the usual `PID_MARKER` line (so Stop works) and its log streamed from the
/// first line until it ends. A solver that has already ended has its log printed once. The exit
/// code is the one the wrapper wrote (waited for briefly — the wrapper writes it just after the
/// solver ends); with none, 0 if the log ends with OpenFOAM's `End` line, else
/// `REATTACH_EXIT_UNKNOWN`.
pub const OPENFOAM_REATTACH_SCRIPT: &str = r#"__sf_pid="$1"; __sf_prog="$2"; __sf_log="$3"; __sf_exit="$4"; set --; if pgrep -s "$__sf_pid" -x -- "$__sf_prog" >/dev/null 2>&1; then printf '%s %s\n' __ORION_PID__ "$__sf_pid" >&2; tail -n +1 -F -s 0.2 --pid="$__sf_pid" -- "$__sf_log" 2>/dev/null; else cat -- "$__sf_log" 2>/dev/null; fi; for __sf_i in 1 2 3 4 5 6 7 8 9 10; do [ -f "$__sf_exit" ] && break; sleep 0.2; done; if [ -f "$__sf_exit" ]; then read -r __sf_code <"$__sf_exit"; case "$__sf_code" in ''|*[!0-9]*) ;; *) exit "$__sf_code";; esac; fi; if tail -n 40 -- "$__sf_log" 2>/dev/null | grep -qx 'End'; then exit 0; fi; exit 122"#;

/// REL-11: the argv (after `wsl.exe`) for `start_detached`: like `openfoam_exec_argv`, with the
/// log and exit-code paths as their own arguments after the environment file.
pub fn openfoam_detached_argv(
    distribution: &str,
    openfoam_bashrc: &str,
    files: &RunFiles,
    program: &str,
    args: &[String],
) -> Vec<String> {
    let mut argv = vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "bash".to_string(),
        "-c".to_string(),
        OPENFOAM_DETACHED_SCRIPT.to_string(),
        OPENFOAM_ENV_SCRIPT_NAME.to_string(),
        openfoam_bashrc.to_string(),
        files.log.clone(),
        files.exit_file.clone(),
        program.to_string(),
    ];
    argv.extend(args.iter().cloned());
    argv
}

/// REL-11: the argv (after `wsl.exe`) for `reattach`. Every value is its own argument.
pub fn reattach_argv(distribution: &str, process: &DetachedProcess) -> Vec<String> {
    vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "bash".to_string(),
        "-c".to_string(),
        OPENFOAM_REATTACH_SCRIPT.to_string(),
        OPENFOAM_ENV_SCRIPT_NAME.to_string(),
        process.pid.to_string(),
        process.program.clone(),
        process.files.log.clone(),
        process.files.exit_file.clone(),
    ]
}

/// TOR-02-beIdTso / TOR-04-RGQuJRC: the default parallel core count for both parallel meshing
/// and a parallel solve — physical cores minus one, clamped to at least 1. Pure/parameterized so
/// a test can check the exact TOR example ("8 physical cores" -> 7) without depending on the
/// test machine's own core count.
pub fn default_core_count_from(available_cores: u32) -> u32 {
    available_cores.saturating_sub(1).max(1)
}

/// TOR-04-RGQuJRC: this machine's number of *physical* processor cores (not logical/SMT
/// threads), from Windows' `GetLogicalProcessorInformationEx(RelationProcessorCore)`, which
/// returns one record per physical core. An `Err` names why it could not be determined — the
/// caller shows it and asks for a core count rather than guessing one.
#[cfg(windows)]
pub fn physical_core_count() -> Result<u32, String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalProcessorInformationEx(
            relationship: i32,
            buffer: *mut u8,
            returned_length: *mut u32,
        ) -> i32;
        fn GetLastError() -> u32;
    }
    const RELATION_PROCESSOR_CORE: i32 = 0;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

    let mut len: u32 = 0;
    // SAFETY: a null buffer with a zero length is the documented way to ask for the size.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, std::ptr::null_mut(), &mut len)
    };
    // SAFETY: no preconditions.
    let last_error = unsafe { GetLastError() };
    if ok != 0 || last_error != ERROR_INSUFFICIENT_BUFFER || len == 0 {
        return Err(ui_text::tr!(
            "wsl2_bridge.windows_did_not_report_the_processor",
            last_error = last_error
        ));
    }
    // u64 storage keeps the records 8-byte aligned, as the API's structures require.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buffer` holds at least `len` writable bytes, and `len` says so.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RELATION_PROCESSOR_CORE,
            buffer.as_mut_ptr().cast::<u8>(),
            &mut len,
        )
    };
    if ok == 0 {
        // SAFETY: no preconditions.
        let error = unsafe { GetLastError() };
        return Err(ui_text::tr!(
            "wsl2_bridge.windows_did_not_report_the_processor_2",
            error = error
        ));
    }
    let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_le_bytes()).collect();
    let bytes = &bytes[..(len as usize).min(bytes.len())];
    count_processor_core_records(bytes)
}

/// Non-Windows builds (development and CI hosts only; ORION ships on Windows) have no
/// physical-core query, so they count the logical cores this process may use instead.
#[cfg(not(windows))]
pub fn physical_core_count() -> Result<u32, String> {
    std::thread::available_parallelism()
        .map(|n| u32::try_from(n.get()).unwrap_or(u32::MAX))
        .map_err(|e| ui_text::tr!("wsl2_bridge.the_number_of_cores_could_not", e = e))
}

/// Counts the `RelationProcessorCore` records in a `SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX`
/// buffer: each record starts with its `Relationship` (u32) and its total `Size` (u32).
pub fn count_processor_core_records(bytes: &[u8]) -> Result<u32, String> {
    let mut offset = 0usize;
    let mut cores = 0u32;
    while offset + 8 <= bytes.len() {
        let field = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let relationship = field(offset);
        let size = field(offset + 4) as usize;
        if size < 8 {
            return Err(
                ui_text::tr!("wsl2_bridge.windows_returned_a_malformed_processor").to_string(),
            );
        }
        if relationship == 0 {
            cores += 1;
        }
        offset += size;
    }
    if cores == 0 {
        return Err(ui_text::tr!("wsl2_bridge.windows_reported_no_processor_cores").to_string());
    }
    Ok(cores)
}

/// TOR-04-RGQuJRC: the default core count for this machine (physical cores − 1), or why it
/// could not be determined.
pub fn detected_default_core_count() -> Result<u32, String> {
    physical_core_count().map(default_core_count_from)
}

/// Defense in depth for a case path that reaches `wsl.exe` as an argument: even though every
/// argument is passed as its own argv element (never a concatenated shell string), reject a
/// path containing characters a shell could reinterpret, so a future regression to a shell
/// string could not be driven by a crafted folder name. Backslash is allowed: it is the normal
/// Windows path separator.
pub fn contains_shell_metacharacters(s: &str) -> bool {
    s.contains([';', '&', '|', '$', '`', '"', '\'', '<', '>', '\n', '\r'])
}

/// Why a Windows case path could not be turned into the path WSL2 sees it at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WslPathError {
    /// `\\server\share\...` or `\\?\UNC\...` — WSL2 only auto-mounts local drive letters under
    /// `/mnt/<letter>`.
    NetworkPath(String),
    /// Not an absolute `<drive>:\...` path (relative, drive-relative `C:foo`, or no drive).
    NotAbsoluteDrivePath(String),
    /// Contains characters a shell could reinterpret (see `contains_shell_metacharacters`).
    UnsafeCharacters(String),
}

impl std::fmt::Display for WslPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WslPathError::NetworkPath(p) => write!(
                f,
                "{}",
                ui_text::tr!("wsl2_bridge.the_case_folder_is_on_a", p = p)
            ),
            WslPathError::NotAbsoluteDrivePath(p) => write!(
                f,
                "{}",
                ui_text::tr!("wsl2_bridge.the_case_folder_is_not_a", p = p)
            ),
            WslPathError::UnsafeCharacters(p) => write!(
                f,
                "{}",
                ui_text::tr!("wsl2_bridge.the_folder_in_the_case_s", p = p)
            ),
        }
    }
}

/// Translates an absolute Windows path on a local drive (`C:\Users\me\case`, or the verbatim
/// `\\?\C:\...` form `canonicalize` returns) into the path WSL2's automount shows it at
/// (`/mnt/c/Users/me/case`). Pure string work — no file-system access — so it is unit tested
/// directly. Network (UNC) paths, relative paths, and drive-relative paths are rejected with a
/// named error rather than guessed at.
///
/// Known limitation: a network share mapped to a drive letter (`Z:\...`) looks like a local
/// drive here and passes, but WSL2 does not automount mapped network drives, so the program
/// started inside WSL then fails to find `/mnt/z/...` (its own error is shown). Telling the two
/// apart needs the Windows drive-type API, which this pure function does not call; projects
/// belong on a local drive.
/// Calls `f` with each line of `reader` (without its `\n` / `\r\n`) until end of file or a read
/// error. A line that is not valid UTF-8 — `wsl.exe` writes its own messages as UTF-16, and a
/// localized one is not valid UTF-8 — is decoded lossily rather than ending the read: stopping
/// there would lose every later line, including the pid marker `cancel` and `force_stop` need.
fn for_each_line_lossy(mut reader: impl BufRead, mut f: impl FnMut(String)) {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                if buf.last() == Some(&b'\n') {
                    buf.pop();
                    if buf.last() == Some(&b'\r') {
                        buf.pop();
                    }
                }
                f(String::from_utf8_lossy(&buf).into_owned());
            }
        }
    }
}

pub fn windows_to_wsl_path(path: &std::path::Path) -> Result<String, WslPathError> {
    let raw = path.to_string_lossy().into_owned(); // path-ok: parsed here; errors carry only the folder name
                                                   // Issue #151: a message names the folder, never the whole path.
    let name = raw
        .rsplit(['\\', '/'])
        .find(|part| !part.is_empty())
        .unwrap_or(ui_text::tr!("wsl2_bridge.the_case_folder"))
        .to_string();
    let mut s = raw.as_str();
    if let Some(rest) = s.strip_prefix(r"\\?\").or_else(|| s.strip_prefix("//?/")) {
        // Compare bytes, not a `str` slice: byte 4 can fall inside a non-ASCII first folder
        // name (`\\?\D:\Études`), and slicing there would panic.
        if rest
            .as_bytes()
            .get(..4)
            .is_some_and(|p| p.eq_ignore_ascii_case(br"UNC\"))
        {
            return Err(WslPathError::NetworkPath(name));
        }
        s = rest;
    }
    if s.starts_with(r"\\") || s.starts_with("//") {
        return Err(WslPathError::NetworkPath(name));
    }
    let bytes = s.as_bytes();
    let has_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    // ORION ships only on Windows. On a Linux development or CI machine the "WSL2 side" is the
    // host itself, so an absolute Linux path already names the folder OpenFOAM sees: pass it
    // through (still refusing shell metacharacters) so the run, session and GUI tests exercise
    // the real code there instead of all failing on this one check.
    let native = cfg!(not(windows)) && !has_drive && s.starts_with('/');
    if !has_drive && !native {
        return Err(WslPathError::NotAbsoluteDrivePath(name));
    }
    let skip = if native { 1 } else { 3 };
    let mut out = if native {
        String::new()
    } else {
        format!("/mnt/{}", (bytes[0] as char).to_ascii_lowercase())
    };
    for part in s[skip..].split(['\\', '/']).filter(|part| !part.is_empty()) {
        out.push('/');
        out.push_str(part);
    }
    if out.is_empty() {
        out.push('/');
    }
    if contains_shell_metacharacters(&out) {
        // Name the folder that holds the unsafe character: it may be above the case folder.
        let folder = s[skip..]
            .split(['\\', '/'])
            .find(|part| contains_shell_metacharacters(part))
            .map_or(name, str::to_string);
        return Err(WslPathError::UnsafeCharacters(folder));
    }
    Ok(out)
}

/// The inverse of `windows_to_wsl_path` for `/mnt/<drive>/...` paths — used by the stub backend
/// to find the Windows folder a `-case /mnt/c/...` argument names, exactly as WSL2's automount
/// would. `None` for any path outside `/mnt/<single letter>`.
pub fn wsl_to_windows_path(wsl_path: &str) -> Option<std::path::PathBuf> {
    // Off Windows, `windows_to_wsl_path` passes absolute Linux paths through unchanged.
    if cfg!(not(windows)) && wsl_path.starts_with('/') && std::path::Path::new(wsl_path).exists() {
        return Some(std::path::PathBuf::from(wsl_path));
    }
    let rest = wsl_path.strip_prefix("/mnt/")?;
    let mut parts = rest.split('/');
    let drive = parts.next()?;
    if drive.len() != 1 || !drive.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    let mut out = format!("{}:\\", drive.to_ascii_uppercase());
    out.push_str(
        &parts
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("\\"),
    );
    Some(std::path::PathBuf::from(out))
}

pub mod installation;
pub use installation::{OpenFoamInstallation, OpenFoamVersion, SolverCommand};

/// The wrapper's own exit code when the OpenFOAM environment file does not exist in the
/// distribution (OpenFOAM is not installed there). Distinct from 127, which bash and any program
/// or user script may also return, so it names this cause and nothing else.
pub const OPENFOAM_ENV_MISSING_EXIT_CODE: i32 = 120;

/// The wrapper's own exit code when, after the environment loaded, the requested OpenFOAM program
/// is not on the `PATH` (an incomplete installation). Checked before `exec`, so a 127 from the
/// program itself (e.g. a command an `Allrun` script cannot find) is never mistaken for it.
pub const OPENFOAM_PROGRAM_MISSING_EXIT_CODE: i32 = 121;

/// The fixed script `bash -c` runs to load the OpenFOAM environment and then exec the requested
/// program. It never contains user data: the environment file, program, and every argument
/// arrive as positional parameters (`$1`, then the rest), which bash never re-parses as code.
/// The positional parameters are cleared (`set --`) before `.` sources the environment file,
/// because OpenFOAM's `etc/bashrc` interprets any arguments it is sourced with as settings
/// overrides.
///
/// OpenFOAM drops whitespace from file names and aborts when its working folder has any. The
/// script therefore leaves the folder ORION was launched from (`cd /tmp`), and replaces a
/// `-case` path containing whitespace with a link to it under `$HOME/.orion/links`, named by
/// the path's hash so repeated runs reuse it. Results are written to the real case folder.
/// Any other argument that starts with that case path (the mesh file a converter reads, for
/// example) is rewritten to the same link, because OpenFOAM drops the space from it too.
///
/// TOR-04-J9U9MFT: just before `exec`, the script prints `__ORION_PID__ <pid>` to stderr.
/// `exec` keeps the process id, so `<pid>` is the Linux id of the OpenFOAM program itself (or of
/// `mpirun`, which forwards SIGTERM to its ranks) — what `Wsl2Bridge::cancel` signals, because
/// killing `wsl.exe` alone leaves the Linux process running.
pub const OPENFOAM_ENV_SCRIPT: &str = concat!(
    r#"__sf_env="$1"; shift; __sf_argv=("$@"); set --; if [ ! -f "$__sf_env" ]; then printf '%s\n' "OpenFOAM environment file '$__sf_env' was not found in this WSL2 distribution: the chosen OpenFOAM installation is missing. Install it again, or choose another installation, then run again." >&2; exit 120; fi; . "$__sf_env"; if ! command -v -- "${__sf_argv[0]}" >/dev/null 2>&1; then printf '%s\n' "OpenFOAM program '${__sf_argv[0]}' was not found after loading '$__sf_env': the OpenFOAM installation is incomplete. Reinstall it in full, or choose another installation, then run again." >&2; exit 121; fi; "#,
    space_free_case_link!(),
    // not-ui-text: shell code bash runs; the PID line is read by ORION, not by a user.
    r#"printf '%s %s\n' __ORION_PID__ "$$" >&2; exec "${__sf_argv[@]}""#
);

/// The marker `OPENFOAM_ENV_SCRIPT` prints, followed by the Linux process id, before `exec`.
pub const PID_MARKER: &str = "__ORION_PID__";

/// `PID_MARKER` as builds from before the rename to ORION (StokesFOAM) printed it; still read, so
/// a run such a build started can be reattached to and stopped.
pub const LEGACY_PID_MARKER: &str = "__STOKESFOAM_PID__";

/// `wsl.exe`'s own exit code when it could not run anything in the distribution at all (no
/// such distribution, the WSL service stopped, the VM shut down) — `0xFFFFFFFF`, which
/// `ExitStatus::code` reports as -1. A program that ran and failed exits with its own code.
pub const WSL_UNREACHABLE_EXIT_CODE: i32 = -1;

/// The Linux process id in a `PID_MARKER` line, or `None` for any other line. Only a plain
/// decimal number above 1 is accepted, so nothing else can ever reach `kill_process_argv`.
pub fn parse_pid_marker(line: &str) -> Option<u32> {
    let line = line.trim();
    let rest = line
        .strip_prefix(PID_MARKER)
        .or_else(|| line.strip_prefix(LEGACY_PID_MARKER))?
        .strip_prefix(' ')?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok().filter(|pid| *pid > 1)
}

/// TOR-04-J9U9MFT: the exact argv (after `wsl.exe`) that sends SIGTERM to Linux process `pid`
/// in `distribution`: `-d <distribution> --exec kill -TERM -- <pid>`. The id is a number, so
/// the argument list carries no user text; `--exec` runs `kill` directly with no shell.
pub fn kill_process_argv(distribution: &str, pid: u32) -> Vec<String> {
    vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "kill".to_string(),
        "-TERM".to_string(),
        "--".to_string(),
        pid.to_string(),
    ]
}

/// Issue #101: the exact argv (after `wsl.exe`) that sends SIGKILL to every process in the
/// session of Linux process `pid`: `-d <distribution> --exec pkill -KILL -s <pid>`. The wrapper
/// runs as `wsl.exe --exec bash`, so its process (and the program it `exec`s) leads its own
/// session, and an `mpirun`'s ranks belong to that session too (each in its own process group,
/// so a process-group kill would miss them). As with `kill_process_argv`, the id is a number
/// and `--exec` runs `pkill` directly with no shell.
pub fn kill_session_argv(distribution: &str, pid: u32) -> Vec<String> {
    vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "pkill".to_string(),
        "-KILL".to_string(),
        "-s".to_string(),
        pid.to_string(),
    ]
}

/// RUN-07: the argv (after `wsl.exe`) that sends `signal` (`STOP` to pause, `CONT` to go on) to
/// every process in the session of Linux process `pid`: `-d <distribution> --exec pkill
/// -<signal> -s <pid>`. As with `kill_session_argv`, the id is a number, `signal` is one of two
/// fixed words, and `--exec` runs `pkill` directly with no shell.
pub fn signal_session_argv(distribution: &str, signal: SessionSignal, pid: u32) -> Vec<String> {
    vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "pkill".to_string(),
        format!("-{}", signal.name()),
        "-s".to_string(),
        pid.to_string(),
    ]
}

/// RUN-07: the two signals that pause and resume a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionSignal {
    Stop,
    Continue,
}

impl SessionSignal {
    fn name(self) -> &'static str {
        match self {
            SessionSignal::Stop => "STOP",
            SessionSignal::Continue => "CONT",
        }
    }
}

/// Issue #101 review: the argv (after `wsl.exe`) that lists the processes of the Linux session
/// of `pid`: `-d <distribution> --exec pgrep -s <pid>` — exit 1 when there are none.
pub fn session_alive_argv(distribution: &str, pid: u32) -> Vec<String> {
    vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "pgrep".to_string(),
        "-s".to_string(),
        pid.to_string(),
    ]
}

/// RUN-11: the argv (after `wsl.exe`) that lists the resident memory, in KiB, of every process
/// in the Linux session of `pid`: `-d <distribution> --exec ps -o rss= -s <pid>`. The id is a
/// number and `--exec` runs `ps` directly with no shell.
pub fn session_memory_argv(distribution: &str, pid: u32) -> Vec<String> {
    vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "ps".to_string(),
        "-o".to_string(),
        "rss=".to_string(),
        "-s".to_string(),
        pid.to_string(),
    ]
}

/// RUN-11: the total of `ps -o rss=` lines (KiB each) in bytes; `None` when no line holds a
/// number (no process is left in the session).
pub fn parse_rss_total_bytes(text: &str) -> Option<u64> {
    let mut total: Option<u64> = None;
    for kib in text.lines().filter_map(|l| l.trim().parse::<u64>().ok()) {
        total = Some(total.unwrap_or(0).saturating_add(kib.saturating_mul(1024)));
    }
    total
}

/// RUN-11: how often the memory of a running program is read.
const MEMORY_SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// RUN-11: reads a running program's memory every `MEMORY_SAMPLE_INTERVAL` on its own thread,
/// until dropped or the program's session is empty.
struct MemorySampler {
    latest: Arc<Mutex<Option<u64>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl MemorySampler {
    fn start(distribution: &str, pid: u32) -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (into, stopped) = (Arc::clone(&latest), Arc::clone(&stop));
        let argv = session_memory_argv(distribution, pid);
        std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let mut command = Command::new("wsl.exe");
                for a in &argv {
                    command.arg(a);
                }
                command.stdin(Stdio::null()).stderr(Stdio::null());
                let Ok(output) = command.output() else {
                    return;
                };
                match parse_rss_total_bytes(&String::from_utf8_lossy(&output.stdout)) {
                    Some(bytes) => *into.lock().unwrap() = Some(bytes),
                    None => return,
                }
                std::thread::sleep(MEMORY_SAMPLE_INTERVAL);
            }
        });
        Self { latest, stop }
    }
}

impl Drop for MemorySampler {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

const KILL_PENDING: u8 = 0;
const KILL_CONFIRMED: u8 = 1;
const KILL_UNCONFIRMED: u8 = 2;
/// Issue #101 review: how long `force_stop`'s checker looks for the killed session to be empty.
/// The callers' grace periods (`FORCE_STOP_GRACE` in `run-control` and `meshing`) are this plus
/// a margin, so a confirmation the checker reaches in time is always seen before they give up.
pub const KILL_CONFIRM_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);
/// Issue #101 review: one `pgrep` call may take at most this long (a wedged WSL must not leak
/// a thread and a `wsl.exe` for ever); it is killed and tried again until `KILL_CONFIRM_LIMIT`.
const PGREP_CALL_LIMIT: std::time::Duration = std::time::Duration::from_secs(4);

/// What `try_wait` reports for a process that was ended by `force_stop` and then confirmed gone:
/// the conventional "killed by SIGKILL" code, never the meaningless code of the `wsl.exe` that
/// was killed with it. No caller reads the code of a force-stopped process (they only ask
/// whether it has ended), but it is now explicit.
pub const FORCE_STOPPED_EXIT_CODE: i32 = -9;

/// Runs `command` for at most `limit`: `Some(status)` when it ended in time, `None` (after
/// killing it) when it did not — so a command that never exits cannot leak.
pub fn status_within(
    mut command: Command,
    limit: std::time::Duration,
) -> Option<std::process::ExitStatus> {
    let mut child = command.spawn().ok()?;
    let began = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if began.elapsed() < limit => {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Issue #101 review: the file in a case folder that says a stopped solver or mesher could not
/// be confirmed ended. While it exists nothing may start in, copy, or mesh the case (a still
/// running process may be writing to it); it is removed when the user confirms the process is
/// gone. It outlives the app, so a restart does not forget.
pub const UNCONFIRMED_MARKER: &str = ".orion-unconfirmed-process";

/// The rename to ORION: the case-folder marker files StokesFOAM wrote, each with the ORION name
/// it now has (`post_processing::reconstruct_marker::MARKER` for the second).
const LEGACY_CASE_MARKERS: [(&str, &str); 2] = [
    (".stokesfoam-unconfirmed-process", UNCONFIRMED_MARKER),
    (".stokesfoam-reconstructing", ".orion-reconstructing"),
];

/// Renames the marker files a StokesFOAM build left in `case_dir` to their ORION names (never
/// over an ORION one), so an unconfirmed process or an interrupted reconstruct it recorded is
/// still honoured. Best effort: a marker that cannot be renamed is still refused on below.
pub fn migrate_legacy_case_markers(case_dir: &std::path::Path) {
    for (old, new) in LEGACY_CASE_MARKERS {
        let (old, new) = (case_dir.join(old), case_dir.join(new));
        if old.is_file() && !new.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
}

/// Why a start must be refused: the case has an unconfirmed process. `None` when it has none.
pub fn unconfirmed_refusal(case_dir: &std::path::Path) -> Option<String> {
    // Every start, mesh, copy and study asks this first, so a StokesFOAM marker is renamed here.
    migrate_legacy_case_markers(case_dir);
    (case_dir.join(UNCONFIRMED_MARKER).is_file()
        || case_dir.join(LEGACY_CASE_MARKERS[0].0).is_file())
    .then(|| ui_text::tr!("wsl2_bridge.a_solver_or_mesher_stopped_in").to_string())
}

/// Records that a stopped process in `case_dir` could not be confirmed ended. An error means the
/// case could not be protected — the caller must say so.
pub fn mark_unconfirmed(case_dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::write(
        case_dir.join(UNCONFIRMED_MARKER),
        ui_text::tr!("wsl2_bridge.a_stopped_process_could_not_be"),
    )
}

/// The user's confirmation that the process is gone: the case may be used again.
pub fn clear_unconfirmed(case_dir: &std::path::Path) -> std::io::Result<()> {
    for name in [UNCONFIRMED_MARKER, LEGACY_CASE_MARKERS[0].0] {
        match std::fs::remove_file(case_dir.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Runs `wsl.exe argv` without waiting: the child is reaped on a background thread, so the
/// caller (the UI thread) never blocks on it. Returns the error text if it could not start.
fn spawn_detached_wsl(argv: Vec<String>) -> Result<(), String> {
    let mut command = Command::new("wsl.exe");
    for a in argv {
        command.arg(a);
    }
    command.stdout(Stdio::null()).stderr(Stdio::null());
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// `$0` for the wrapper script (bash uses it in its own error messages).
pub const OPENFOAM_ENV_SCRIPT_NAME: &str = "orion-openfoam";

/// The exact argv (after `wsl.exe` itself) that runs `program args...` inside `distribution` with
/// the OpenFOAM environment loaded: `-d <distribution> --exec bash -c <fixed script>
/// orion-openfoam <bashrc> <program> <args...>`. `--exec` makes WSL start `bash` directly
/// rather than through the distribution's default shell, and every user-supplied value is its
/// own argv element after the fixed script — never interpolated into it.
pub fn openfoam_exec_argv(
    distribution: &str,
    openfoam_bashrc: &str,
    program: &str,
    args: &[String],
) -> Vec<String> {
    let mut argv = vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "bash".to_string(),
        "-c".to_string(),
        OPENFOAM_ENV_SCRIPT.to_string(),
        OPENFOAM_ENV_SCRIPT_NAME.to_string(),
        openfoam_bashrc.to_string(),
        program.to_string(),
    ];
    argv.extend(args.iter().cloned());
    argv
}

/// Drives OpenFOAM through a real WSL2 distribution via `wsl.exe`, with the OpenFOAM
/// environment loaded for every program it starts (see `openfoam_exec_argv`).
pub struct Wsl2Bridge {
    child: Option<Child>,
    output: Arc<Mutex<VecDeque<String>>>,
    openfoam_bashrc: String,
    /// The distribution the current process runs in (for `cancel`'s kill and `try_wait`'s
    /// unreachable error).
    distribution: String,
    /// The Linux id of the current program, once the wrapper script has reported it.
    linux_pid: Arc<Mutex<Option<u32>>>,
    /// Issue #101: `cancel` was called before the wrapper reported the Linux id; the SIGTERM is
    /// sent as soon as the id arrives (checked on every `poll_output`/`try_wait`).
    term_pending: bool,
    /// Issue #101 review: set by `force_stop` — the Linux session was sent SIGKILL and a checker
    /// thread is confirming (with `pgrep -s`) that nothing of it is left. `try_wait` reports the
    /// process as ended only once it says so.
    kill_check: Option<Arc<std::sync::atomic::AtomicU8>>,
    /// RUN-11: reads the current program's memory once something asks for it.
    memory: Option<MemorySampler>,
}

impl Wsl2Bridge {
    /// Epic 5VCJdAl: a bridge that loads `installation`'s own environment file before every
    /// program. There is no default installation — the caller always names the one the user
    /// chose (Settings > OpenFOAM, or `--openfoam`).
    pub fn for_installation(installation: &OpenFoamInstallation) -> Self {
        Self {
            child: None,
            output: Arc::new(Mutex::new(VecDeque::new())),
            openfoam_bashrc: installation.bashrc(),
            distribution: installation.distribution.clone(),
            linux_pid: Arc::new(Mutex::new(None)),
            term_pending: false,
            kill_check: None,
            memory: None,
        }
    }

    /// Issue #101: sends the SIGTERM a `cancel` deferred, once the Linux id is known.
    fn send_pending_term(&mut self) {
        if !self.term_pending {
            return;
        }
        if let Some(pid) = *self.linux_pid.lock().unwrap() {
            self.term_pending = false;
            let _ = spawn_detached_wsl(kill_process_argv(&self.distribution, pid));
        }
    }

    /// The environment file this bridge sources.
    pub fn openfoam_bashrc(&self) -> &str {
        &self.openfoam_bashrc
    }
}

impl Drop for Wsl2Bridge {
    /// Issue #101: a `cancel` that arrived before the wrapper reported the Linux id could not
    /// signal the program yet. If the bridge is dropped in that state (a caller that cancels
    /// and returns, like the meshing runner), the program must not be left running unsignalled:
    /// signal it if its id has arrived since, else end `wsl.exe` (the wrapper has not yet
    /// started the program, so nothing else is running).
    fn drop(&mut self) {
        if !self.term_pending {
            return;
        }
        let pid = *self.linux_pid.lock().unwrap();
        match pid {
            Some(pid) => {
                let _ = spawn_detached_wsl(kill_process_argv(&self.distribution, pid));
            }
            None => {
                if let Some(child) = self.child.as_mut() {
                    let _ = child.kill();
                }
            }
        }
    }
}

impl Wsl2Bridge {
    /// RUN-07: sends `signal` to every process of the program's Linux session. `Err` when the
    /// program has not reported its id yet (nothing to signal) or `wsl.exe` could not run.
    fn signal_session(&mut self, signal: SessionSignal) -> Result<(), BackendError> {
        let Some(pid) = *self.linux_pid.lock().unwrap() else {
            return Err(BackendError::ProcessError(
                ui_text::tr!("wsl2_bridge.the_solver_has_not_started_yet").to_string(),
            ));
        };
        spawn_detached_wsl(signal_session_argv(&self.distribution, signal, pid)).map_err(|e| {
            BackendError::ProcessError(ui_text::tr!(
                "wsl2_bridge.could_not_signal_the_solver_inside",
                e = e
            ))
        })
    }

    /// Runs `wsl.exe argv` as the bridge's current process, streaming its stdout and stderr
    /// into `poll_output` (and picking the `PID_MARKER` line out of them).
    fn spawn_streaming(
        &mut self,
        distribution: &str,
        argv: Vec<String>,
    ) -> Result<(), BackendError> {
        let mut cmd = Command::new("wsl.exe");
        for a in argv {
            cmd.arg(a);
        }
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                // No `wsl.exe` at all: WSL is not installed or not on PATH.
                BackendError::Unreachable {
                    distribution: distribution.to_string(),
                }
            } else {
                BackendError::ProcessError(e.to_string())
            }
        })?;
        self.distribution = distribution.to_string();
        // A fresh cell per process: a late reader thread of the previous program can never
        // report its id as this one's.
        self.linux_pid = Arc::new(Mutex::new(None));
        self.term_pending = false;
        self.kill_check = None;
        self.memory = None;

        // Reading stdout/stderr on their own threads into a shared buffer is what lets
        // `poll_output` be non-blocking — without it, the UI thread would stall waiting on the
        // child's output pipe every frame.
        for pipe_reader in [
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let output = Arc::clone(&self.output);
            let linux_pid = Arc::clone(&self.linux_pid);
            std::thread::spawn(move || {
                for_each_line_lossy(BufReader::new(pipe_reader), |line| {
                    // The wrapper's pid line is plumbing, not solver output.
                    if let Some(pid) = parse_pid_marker(&line) {
                        *linux_pid.lock().unwrap() = Some(pid);
                        return;
                    }
                    output.lock().unwrap().push_back(line);
                });
            });
        }

        self.child = Some(child);
        Ok(())
    }
}

impl Backend for Wsl2Bridge {
    fn start(
        &mut self,
        distribution: &str,
        program: &str,
        args: &[String],
    ) -> Result<(), BackendError> {
        let argv = openfoam_exec_argv(distribution, &self.openfoam_bashrc, program, args);
        self.spawn_streaming(distribution, argv)
    }

    fn start_detached(
        &mut self,
        distribution: &str,
        program: &str,
        args: &[String],
        files: &RunFiles,
    ) -> Result<(), BackendError> {
        let argv =
            openfoam_detached_argv(distribution, &self.openfoam_bashrc, files, program, args);
        self.spawn_streaming(distribution, argv)
    }

    fn process_id(&self) -> Option<u32> {
        *self.linux_pid.lock().unwrap()
    }

    fn memory_used_bytes(&mut self) -> Option<u64> {
        if self.memory.is_none() {
            let pid = (*self.linux_pid.lock().unwrap())?;
            self.memory = Some(MemorySampler::start(&self.distribution, pid));
        }
        *self.memory.as_ref()?.latest.lock().unwrap()
    }

    fn reattach(
        &mut self,
        distribution: &str,
        process: &DetachedProcess,
    ) -> Result<(), BackendError> {
        self.spawn_streaming(distribution, reattach_argv(distribution, process))
    }

    fn poll_output(&mut self) -> Vec<String> {
        self.send_pending_term();
        let mut guard = self.output.lock().unwrap();
        guard.drain(..).collect()
    }

    fn try_wait(&mut self) -> Option<Result<i32, BackendError>> {
        self.send_pending_term();
        if let Some(check) = &self.kill_check {
            if check.load(std::sync::atomic::Ordering::SeqCst) != KILL_CONFIRMED {
                // Not yet known to be gone (or could not be confirmed): `wsl.exe` ending is
                // not proof — an `mpirun` rank may outlive it.
                return None;
            }
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            return Some(Ok(FORCE_STOPPED_EXIT_CODE));
        }
        let child = self.child.as_mut()?;
        match child.try_wait() {
            // TOR-04-g5MAzhl: `wsl.exe` itself failing (not the program it ran) means the
            // distribution could no longer be reached.
            Ok(Some(status)) if status.code() == Some(WSL_UNREACHABLE_EXIT_CODE) => {
                Some(Err(BackendError::Unreachable {
                    distribution: self.distribution.clone(),
                }))
            }
            Ok(Some(status)) => Some(Ok(status.code().unwrap_or(-1))),
            Ok(None) => None,
            Err(e) => Some(Err(BackendError::ProcessError(e.to_string()))),
        }
    }

    /// TOR-04-J9U9MFT / issue #101: sends the Linux program itself SIGTERM (by the id the
    /// wrapper script reported — see `OPENFOAM_ENV_SCRIPT`) through its own `wsl.exe --exec
    /// kill` argument list, reaped on a background thread so the UI thread never waits on it.
    /// `wsl.exe` is left running: because the wrapper `exec`s the program, `wsl.exe` exits when
    /// the program does, so `try_wait` reports the real end of the solver (for `mpirun`, after
    /// its ranks have ended — measured on real v2406, about 1 s). Killing `wsl.exe` here, as
    /// before, made `try_wait` report "exited" while the solver was still writing time
    /// directories. If the id has not arrived yet, the SIGTERM goes out as soon as it does.
    fn cancel(&mut self) -> Result<(), BackendError> {
        if self.child.is_none() {
            return Ok(());
        }
        let pid = *self.linux_pid.lock().unwrap();
        match pid {
            Some(pid) => {
                spawn_detached_wsl(kill_process_argv(&self.distribution, pid)).map_err(|e| {
                    BackendError::ProcessError(ui_text::tr!(
                        "wsl2_bridge.could_not_signal_the_solver_inside",
                        e = e
                    ))
                })
            }
            None => {
                self.term_pending = true;
                Ok(())
            }
        }
    }

    /// RUN-07: SIGSTOP to the program's whole Linux session (`signal_session_argv`).
    fn pause(&mut self) -> Result<(), BackendError> {
        self.signal_session(SessionSignal::Stop)
    }

    /// RUN-07: SIGCONT to the program's whole Linux session.
    fn unpause(&mut self) -> Result<(), BackendError> {
        self.signal_session(SessionSignal::Continue)
    }

    /// Issue #101: SIGKILL to the program's whole Linux session (`kill_session_argv`, which
    /// reaches every `mpirun` rank). `wsl.exe` is NOT killed here: a checker thread polls
    /// `pgrep -s` until the session is empty, and only then does `try_wait` report the process
    /// as ended (review of PR #169: reporting an exit before the kill had run let the caller
    /// delete and resume while ranks still wrote). If that cannot be confirmed within
    /// `KILL_CONFIRM_LIMIT`, `try_wait` keeps answering "still running" and the caller takes
    /// its own unconfirmed path. `Err` when the kill could not be sent at all.
    fn force_stop(&mut self) -> Result<(), BackendError> {
        use std::sync::atomic::{AtomicU8, Ordering};
        let Some(child) = self.child.as_mut() else {
            return Ok(());
        };
        self.term_pending = false;
        let pid = *self.linux_pid.lock().unwrap();
        let Some(pid) = pid else {
            // The wrapper never reported a program: nothing but `wsl.exe` itself is running.
            child
                .kill()
                .map_err(|e| BackendError::ProcessError(e.to_string()))?;
            self.kill_check = Some(Arc::new(AtomicU8::new(KILL_CONFIRMED)));
            return Ok(());
        };
        spawn_detached_wsl(kill_session_argv(&self.distribution, pid)).map_err(|e| {
            BackendError::ProcessError(ui_text::tr!(
                "wsl2_bridge.could_not_end_the_solver_inside",
                e = e
            ))
        })?;
        let state = Arc::new(AtomicU8::new(KILL_PENDING));
        self.kill_check = Some(Arc::clone(&state));
        let argv = session_alive_argv(&self.distribution, pid);
        std::thread::spawn(move || {
            let began = std::time::Instant::now();
            while began.elapsed() < KILL_CONFIRM_LIMIT {
                let mut command = Command::new("wsl.exe");
                for a in &argv {
                    command.arg(a);
                }
                command.stdout(Stdio::null()).stderr(Stdio::null());
                // pgrep exits 1 when nothing matches and 0 while something does; anything else
                // (a failure, or no answer within the call limit) proves nothing.
                if let Some(status) = status_within(command, PGREP_CALL_LIMIT) {
                    if status.code() == Some(1) {
                        state.store(KILL_CONFIRMED, Ordering::SeqCst);
                        return;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            state.store(KILL_UNCONFIRMED, Ordering::SeqCst);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REL-11: the detached and reattach scripts run for real under bash (the same bash the
    /// WSL2 distribution runs them in; only `wsl.exe` itself is left out), with a stand-in
    /// solver on `PATH` that the environment file adds.
    #[cfg(unix)]
    mod detached_scripts {
        use super::super::*;
        use std::io::Read;
        use std::path::{Path, PathBuf};

        struct Case {
            dir: PathBuf,
            env: String,
            files: RunFiles,
        }

        fn case(tag: &str, solver_body: &str) -> Case {
            let dir = std::env::temp_dir().join(format!(
                "sf-rel11-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(dir.join("bin")).unwrap();
            let solver = dir.join("bin/fakeFoam");
            std::fs::write(&solver, format!("#!/bin/bash\n{solver_body}\n")).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&solver, std::fs::Permissions::from_mode(0o755)).unwrap();
            let env = dir.join("bashrc");
            std::fs::write(
                &env,
                format!("export PATH='{}':$PATH\n", dir.join("bin").display()),
            )
            .unwrap();
            let s = |p: &Path| p.to_string_lossy().into_owned();
            Case {
                files: RunFiles {
                    log: s(&dir.join("log.fakeFoam")),
                    exit_file: s(&dir.join(".exit")),
                },
                env: s(&env),
                dir,
            }
        }

        /// Runs `argv` (as `wsl.exe` would, minus `-d <distribution> --exec`) under bash.
        fn spawn(argv: &[String]) -> std::process::Child {
            assert_eq!(&argv[2..4], ["--exec", "bash"]);
            Command::new("bash")
                .args(&argv[4..])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        }

        fn finish(mut child: std::process::Child) -> (String, String, i32) {
            let status = child.wait().unwrap();
            let mut out = String::new();
            let mut err = String::new();
            child
                .stdout
                .take()
                .unwrap()
                .read_to_string(&mut out)
                .unwrap();
            child
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut err)
                .unwrap();
            (out, err, status.code().unwrap())
        }

        fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
            let began = std::time::Instant::now();
            while !done() {
                assert!(
                    began.elapsed() < std::time::Duration::from_secs(20),
                    "{what}"
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }

        fn pid_in(stderr: &str) -> u32 {
            stderr
                .lines()
                .find_map(parse_pid_marker)
                .expect("pid marker")
        }

        #[test]
        fn test_rel_11_detached_run_streams_its_log_and_returns_its_exit_code() {
            let c = case(
                "stream",
                "echo 'Time = 1'; echo 'Time = 2'; echo End; exit 3",
            );
            let argv = openfoam_detached_argv(
                "Ubuntu",
                &c.env,
                &c.files,
                "fakeFoam",
                &["-case".to_string(), "x".to_string()],
            );
            let (out, err, code) = finish(spawn(&argv));
            assert_eq!(code, 3);
            assert_eq!(out, "Time = 1\nTime = 2\nEnd\n");
            assert!(pid_in(&err) > 1);
            assert_eq!(std::fs::read_to_string(&c.files.log).unwrap(), out);
            assert_eq!(std::fs::read_to_string(&c.files.exit_file).unwrap(), "3\n");
            let _ = std::fs::remove_dir_all(&c.dir);
        }

        /// REL-11: the app goes away mid-run (its end of the pipes closes, then the `wsl.exe`
        /// it started is killed): the solver carries on, and a later reattach streams its whole
        /// log from the first line live, then reports its exit code.
        #[test]
        fn test_rel_11_solver_outlives_the_app_and_reattach_continues_without_a_gap() {
            let c = case(
                "outlive",
                "echo 'Time = 1'; while [ ! -f \"$0.go\" ]; do sleep 0.1; done; echo 'Time = 2'; echo End",
            );
            let argv = openfoam_detached_argv("Ubuntu", &c.env, &c.files, "fakeFoam", &[]);
            let mut child = spawn(&argv);
            let mut err = child.stderr.take().unwrap();
            let mut first = [0u8; 64];
            let n = err.read(&mut first).unwrap();
            let pid =
                parse_pid_marker(String::from_utf8_lossy(&first[..n]).lines().next().unwrap())
                    .expect("pid marker");
            wait_for("first line logged", || {
                std::fs::read_to_string(&c.files.log).is_ok_and(|l| l.contains("Time = 1"))
            });
            // The app closes: its pipe ends go, then its wsl.exe is killed outright.
            drop(err);
            drop(child.stdout.take());
            child.kill().unwrap();
            child.wait().unwrap();
            let process = DetachedProcess {
                pid,
                program: "fakeFoam".to_string(),
                files: c.files.clone(),
            };
            let alive = Command::new("pgrep")
                .args(["-s", &pid.to_string(), "-x", "fakeFoam"])
                .status()
                .unwrap();
            assert!(alive.success(), "the solver must still be running");

            let mut again = spawn(&reattach_argv("Ubuntu", &process));
            let mut stderr = again.stderr.take().unwrap();
            let mut marker = [0u8; 64];
            let n = stderr.read(&mut marker).unwrap();
            assert_eq!(
                parse_pid_marker(String::from_utf8_lossy(&marker[..n]).trim()),
                Some(pid)
            );
            std::fs::write(c.dir.join("bin/fakeFoam.go"), "").unwrap();
            let status = again.wait().unwrap();
            let mut out = String::new();
            again
                .stdout
                .take()
                .unwrap()
                .read_to_string(&mut out)
                .unwrap();
            assert_eq!(out, "Time = 1\nTime = 2\nEnd\n", "no gap, nothing twice");
            // The first wrapper was killed with the app, so no exit code was written: the log's
            // `End` line says the solver finished.
            assert_eq!(status.code(), Some(0));
            let _ = std::fs::remove_dir_all(&c.dir);
        }

        #[test]
        fn test_rel_11_reattach_to_an_ended_solver_prints_its_log_and_judges_its_end() {
            let c = case("ended", "true");
            let process = DetachedProcess {
                // No such session leader under this name: never followed.
                pid: std::process::id(),
                program: "fakeFoam".to_string(),
                files: c.files.clone(),
            };
            std::fs::write(&c.files.log, "Time = 1\nEnd\n").unwrap();
            let (out, err, code) = finish(spawn(&reattach_argv("Ubuntu", &process)));
            assert_eq!((out.as_str(), code), ("Time = 1\nEnd\n", 0));
            assert!(
                !err.contains(PID_MARKER),
                "an ended solver offers nothing to stop"
            );

            std::fs::write(&c.files.log, "Time = 1\n--> FOAM FATAL ERROR\n").unwrap();
            let (_, _, code) = finish(spawn(&reattach_argv("Ubuntu", &process)));
            assert_eq!(code, REATTACH_EXIT_UNKNOWN);

            std::fs::write(&c.files.exit_file, "1\n").unwrap();
            let (_, _, code) = finish(spawn(&reattach_argv("Ubuntu", &process)));
            assert_eq!(code, 1, "a recorded exit code wins");
            let _ = std::fs::remove_dir_all(&c.dir);
        }
    }

    #[test]
    fn test_rel_11_detached_and_reattach_argv_keep_user_data_out_of_the_scripts() {
        let files = RunFiles {
            log: "/mnt/c/x; rm -rf ~/log.simpleFoam".to_string(),
            exit_file: "/mnt/c/$(whoami)/.exit".to_string(),
        };
        let argv = openfoam_detached_argv("Ubuntu", "/opt/of/bashrc", &files, "simpleFoam", &[]);
        assert_eq!(argv[5], OPENFOAM_DETACHED_SCRIPT);
        assert_eq!(
            &argv[7..11],
            ["/opt/of/bashrc", &files.log, &files.exit_file, "simpleFoam"]
        );
        let process = DetachedProcess {
            pid: 4242,
            program: "simpleFoam".to_string(),
            files: files.clone(),
        };
        let argv = reattach_argv("Ubuntu", &process);
        assert_eq!(argv[5], OPENFOAM_REATTACH_SCRIPT);
        assert_eq!(
            &argv[7..],
            ["4242", "simpleFoam", &files.log, &files.exit_file]
        );
        for script in [OPENFOAM_DETACHED_SCRIPT, OPENFOAM_REATTACH_SCRIPT] {
            assert!(!script.contains("rm -rf") && !script.contains("whoami"));
        }
        assert!(OPENFOAM_REATTACH_SCRIPT.ends_with(&format!("exit {REATTACH_EXIT_UNKNOWN}")));
    }

    #[test]
    fn test_unreachable_error_carries_distribution_name() {
        let err = BackendError::Unreachable {
            distribution: "Ubuntu".to_string(),
        };
        match err {
            BackendError::Unreachable { distribution } => assert_eq!(distribution, "Ubuntu"),
            _ => panic!("expected Unreachable"),
        }
    }

    /// Issue #101 review: a force-stopped process is reported ended only once the kill is
    /// confirmed — pending and unconfirmed both read as still running — and then with the
    /// explicit force-stopped code, not the exit code of the killed `wsl.exe`.
    #[test]
    fn test_a_force_stopped_process_is_reported_ended_only_when_confirmed() {
        use std::sync::atomic::{AtomicU8, Ordering};
        let mut bridge = Wsl2Bridge::for_installation(&OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            OpenFoamVersion::V11,
        ));
        let state = Arc::new(AtomicU8::new(KILL_PENDING));
        bridge.kill_check = Some(Arc::clone(&state));
        assert_eq!(bridge.try_wait(), None, "pending");
        state.store(KILL_UNCONFIRMED, Ordering::SeqCst);
        assert_eq!(bridge.try_wait(), None, "could not be confirmed");
        state.store(KILL_CONFIRMED, Ordering::SeqCst);
        assert_eq!(bridge.try_wait(), Some(Ok(FORCE_STOPPED_EXIT_CODE)));
        assert_eq!(
            bridge.try_wait(),
            Some(Ok(FORCE_STOPPED_EXIT_CODE)),
            "stays ended"
        );
    }

    /// Issue #101 review: a check that never exits is killed at its limit (no leaked process),
    /// while a quick one reports its status.
    #[cfg(windows)]
    #[test]
    fn test_status_within_kills_a_command_that_never_exits() {
        let mut slow = Command::new("powershell.exe");
        slow.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 60"]);
        let began = std::time::Instant::now();
        assert_eq!(
            status_within(slow, std::time::Duration::from_millis(500)),
            None
        );
        assert!(began.elapsed() < std::time::Duration::from_secs(10));
        let mut quick = Command::new("cmd.exe");
        quick.args(["/C", "exit 3"]);
        let status = status_within(quick, std::time::Duration::from_secs(20)).unwrap();
        assert_eq!(status.code(), Some(3));
    }

    /// Issue #101 review: the unconfirmed-process marker refuses starts in its case folder only,
    /// and clearing it allows them again.
    #[test]
    fn test_the_unconfirmed_marker_refuses_starts_until_cleared() {
        let dir = std::env::temp_dir().join(format!("orion-unconfirmed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unconfirmed_refusal(&dir), None);
        mark_unconfirmed(&dir).unwrap();
        let reason = unconfirmed_refusal(&dir).unwrap();
        assert!(reason.contains("wsl --shutdown"), "{reason}");
        clear_unconfirmed(&dir).unwrap();
        assert_eq!(unconfirmed_refusal(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-yyvFKQN / TOR-02-eWkXWt8: a fresh bridge has nothing running — `try_wait` reports
    /// no process rather than panicking, and `poll_output`/`cancel` are no-ops. Exercising the
    /// trait shape itself (a real `wsl.exe` run is a nightly/weekly validation concern, not a
    /// fast unit test).
    #[test]
    fn test_fresh_bridge_has_no_running_process() {
        let mut bridge = Wsl2Bridge::for_installation(&OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            OpenFoamVersion::V11,
        ));
        assert_eq!(bridge.openfoam_bashrc(), "/opt/openfoam11/etc/bashrc");
        assert_eq!(bridge.try_wait(), None);
        assert_eq!(bridge.poll_output(), Vec::<String>::new());
        assert_eq!(bridge.cancel(), Ok(()));
    }

    /// TOR-02-yyvFKQN: a local-drive Windows case path becomes its `/mnt/<drive>/...` WSL2 path,
    /// with backslashes, forward slashes, the verbatim `\\?\` prefix, and an upper-case drive
    /// letter all handled.
    #[test]
    fn test_windows_to_wsl_path_translates_drive_paths() {
        use std::path::Path;
        assert_eq!(
            windows_to_wsl_path(Path::new(r"C:\Users\me\cases\wing")).unwrap(),
            "/mnt/c/Users/me/cases/wing"
        );
        assert_eq!(
            windows_to_wsl_path(Path::new("D:/data/run 1/")).unwrap(),
            "/mnt/d/data/run 1"
        );
        assert_eq!(
            windows_to_wsl_path(Path::new(r"\\?\E:\proj\case")).unwrap(),
            "/mnt/e/proj/case"
        );
        assert_eq!(windows_to_wsl_path(Path::new(r"C:\")).unwrap(), "/mnt/c");
    }

    /// An invalid UTF-8 line (a localized `wsl.exe` message) must not end the read: the lines
    /// after it, such as the pid marker, still arrive.
    #[test]
    fn test_output_lines_continue_past_invalid_utf8() {
        let bytes: &[u8] = b"first\r\n\xDC\x00berpr\xFCfung\nsecond\nlast-no-newline";
        let mut got = Vec::new();
        for_each_line_lossy(bytes, |line| got.push(line));
        assert_eq!(got.len(), 4, "{got:?}");
        assert_eq!(got[0], "first");
        assert_eq!(got[2], "second");
        assert_eq!(got[3], "last-no-newline");
    }

    /// A verbatim path whose first folder starts with a multi-byte character must translate,
    /// not panic on a `str` slice that splits that character.
    #[test]
    fn test_windows_to_wsl_path_handles_non_ascii_after_verbatim_prefix() {
        use std::path::Path;
        assert_eq!(
            windows_to_wsl_path(Path::new(r"\\?\D:\Études\case")).unwrap(),
            "/mnt/d/Études/case"
        );
        assert_eq!(
            windows_to_wsl_path(Path::new(r"\\?\C:\é")).unwrap(),
            "/mnt/c/é"
        );
    }

    /// TOR-02-yyvFKQN: paths WSL2 cannot reach by drive letter, or that carry shell
    /// metacharacters, are rejected with a named error — never guessed at.
    #[test]
    fn test_windows_to_wsl_path_rejects_unc_relative_and_unsafe_paths() {
        use std::path::Path;
        assert!(matches!(
            windows_to_wsl_path(Path::new(r"\\server\share\case")),
            Err(WslPathError::NetworkPath(_))
        ));
        assert!(matches!(
            windows_to_wsl_path(Path::new(r"\\?\UNC\server\share\case")),
            Err(WslPathError::NetworkPath(_))
        ));
        assert!(matches!(
            windows_to_wsl_path(Path::new(r"cases\wing")),
            Err(WslPathError::NotAbsoluteDrivePath(_))
        ));
        assert!(matches!(
            windows_to_wsl_path(Path::new("C:cases")),
            Err(WslPathError::NotAbsoluteDrivePath(_))
        ));
        assert!(matches!(
            windows_to_wsl_path(Path::new(r"C:\cases\a;rm -rf ~")),
            Err(WslPathError::UnsafeCharacters(_))
        ));
        assert!(matches!(
            windows_to_wsl_path(Path::new(r"C:\cases\$(whoami)")),
            Err(WslPathError::UnsafeCharacters(_))
        ));
        let message = windows_to_wsl_path(Path::new(r"\\server\share\case"))
            .unwrap_err()
            .to_string();
        assert!(message.contains("Move the project to a local drive"));
    }

    /// Issue #151: the refusal names the folder, never the whole path (no user or server name).
    #[test]
    fn test_issue_151_path_errors_name_only_the_folder() {
        for path in [
            r"\fileserver\share\case",
            r"C:cases\someone\case",
            r"Users\someone\case",
        ] {
            let message = windows_to_wsl_path(std::path::Path::new(path))
                .unwrap_err()
                .to_string();
            assert!(message.contains("'case'"), "{message}");
            assert!(
                !message.contains("someone") && !message.contains("fileserver"),
                "{message}"
            );
        }
    }

    /// Issue #151 review: the unsafe character may be in a folder above the case folder; the
    /// message names that folder, not the case folder and not the whole path.
    #[test]
    fn test_issue_151_unsafe_characters_name_the_offending_folder() {
        let message = windows_to_wsl_path(std::path::Path::new(r"C:\my;proj\case"))
            .unwrap_err()
            .to_string();
        assert!(message.contains("'my;proj'"), "{message}");
        assert!(!message.contains("'case'"), "{message}");
        assert!(!message.contains("C:"), "{message}");
        let in_case_folder = windows_to_wsl_path(std::path::Path::new(r"C:\users\me\ca$e"))
            .unwrap_err()
            .to_string();
        assert!(in_case_folder.contains("'ca$e'"), "{in_case_folder}");
        assert!(!in_case_folder.contains("users"), "{in_case_folder}");
    }

    #[test]
    fn test_wsl_to_windows_path_round_trips() {
        let wsl = windows_to_wsl_path(std::path::Path::new(r"C:\Users\me\case")).unwrap();
        assert_eq!(
            wsl_to_windows_path(&wsl).unwrap(),
            std::path::PathBuf::from(r"C:\Users\me\case")
        );
        assert_eq!(wsl_to_windows_path("/home/me/case"), None);
    }

    /// TOR-02-yyvFKQN (security baseline: argument lists only): the OpenFOAM environment is
    /// loaded by a fixed script, and the case path, program, and environment file only ever
    /// appear as their own argv elements after it — never inside the script string, even when
    /// they contain shell metacharacters.
    #[test]
    fn test_openfoam_exec_argv_keeps_user_data_out_of_the_script() {
        let hostile_case = "/mnt/c/x; rm -rf ~ && echo $(whoami)";
        let args = vec!["-case".to_string(), hostile_case.to_string()];
        let argv = openfoam_exec_argv("Ubuntu", "/opt/openfoam11/etc/bashrc", "blockMesh", &args);
        assert_eq!(
            argv,
            vec![
                "-d",
                "Ubuntu",
                "--exec",
                "bash",
                "-c",
                OPENFOAM_ENV_SCRIPT,
                OPENFOAM_ENV_SCRIPT_NAME,
                "/opt/openfoam11/etc/bashrc",
                "blockMesh",
                "-case",
                hostile_case,
            ]
        );
        for user_value in [
            hostile_case,
            "/opt/openfoam11/etc/bashrc",
            "blockMesh",
            "Ubuntu",
        ] {
            assert!(
                !OPENFOAM_ENV_SCRIPT.contains(user_value),
                "user value {user_value:?} must not be inside the script"
            );
        }
        // TOR-04-J9U9MFT: the script reports its own pid (which `exec` keeps) right before
        // exec, as a fixed literal marker.
        assert!(OPENFOAM_ENV_SCRIPT
            .contains(r#"printf '%s %s\n' __ORION_PID__ "$$" >&2; exec "${__sf_argv[@]}""#));
        // The environment is sourced with cleared positional parameters, then the saved argv
        // is exec'd verbatim.
        assert!(OPENFOAM_ENV_SCRIPT.contains("set --;"));
        assert!(OPENFOAM_ENV_SCRIPT.contains(r#"exec "${__sf_argv[@]}""#));
        // Its own failures use dedicated exit codes (never 127, which the program itself or bash
        // may return) and name an action that exists — there is no Settings screen yet.
        assert!(OPENFOAM_ENV_SCRIPT.contains(&format!("exit {OPENFOAM_ENV_MISSING_EXIT_CODE};")));
        assert!(
            OPENFOAM_ENV_SCRIPT.contains(&format!("exit {OPENFOAM_PROGRAM_MISSING_EXIT_CODE};"))
        );
        assert!(!OPENFOAM_ENV_SCRIPT.contains("exit 127"));
        assert!(!OPENFOAM_ENV_SCRIPT.contains("Settings"));
        let check = OPENFOAM_ENV_SCRIPT
            .find("command -v")
            .expect("program checked");
        assert!(check < OPENFOAM_ENV_SCRIPT.find("exec ").unwrap());
    }

    /// RUN-11: the memory reading lists the session's processes with no shell, and sums them.
    #[test]
    fn test_run_11_session_memory_argv_and_total() {
        assert_eq!(
            session_memory_argv("Ubuntu", 4242),
            vec!["-d", "Ubuntu", "--exec", "ps", "-o", "rss=", "-s", "4242"]
        );
        assert_eq!(parse_rss_total_bytes(" 1024\n  2048\n"), Some(3072 * 1024));
        assert_eq!(parse_rss_total_bytes(""), None);
    }

    /// TOR-04-J9U9MFT: Stop signals the Linux solver process itself — `kill -TERM -- <pid>`
    /// inside the named distribution, as an argument list with no shell.
    #[test]
    fn test_kill_process_argv_signals_the_linux_pid_without_a_shell() {
        assert_eq!(
            kill_process_argv("Ubuntu", 4242),
            vec!["-d", "Ubuntu", "--exec", "kill", "-TERM", "--", "4242"]
        );
    }

    /// Issue #101: the escalation kills the program's whole Linux session (every `mpirun`
    /// rank), as an argument list with no shell.
    #[test]
    fn test_kill_session_argv_kills_the_whole_session_without_a_shell() {
        assert_eq!(
            kill_session_argv("Ubuntu", 4242),
            vec!["-d", "Ubuntu", "--exec", "pkill", "-KILL", "-s", "4242"]
        );
    }

    /// RUN-07: pause and resume signal the whole session, with a plain number and one of two
    /// fixed words, through `pkill` directly (no shell).
    #[test]
    fn test_run_07_signal_session_argv_pauses_and_resumes_the_whole_session() {
        assert_eq!(
            signal_session_argv("Ubuntu", SessionSignal::Stop, 4242),
            vec!["-d", "Ubuntu", "--exec", "pkill", "-STOP", "-s", "4242"]
        );
        assert_eq!(
            signal_session_argv("Ubuntu", SessionSignal::Continue, 4242),
            vec!["-d", "Ubuntu", "--exec", "pkill", "-CONT", "-s", "4242"]
        );
    }

    /// TOR-04-J9U9MFT: only a plain decimal pid on a marker line is accepted — anything else
    /// (solver output, a crafted line) never becomes a kill target.
    #[test]
    fn test_parse_pid_marker_accepts_only_a_plain_pid() {
        assert_eq!(parse_pid_marker("__ORION_PID__ 4242"), Some(4242));
        assert_eq!(parse_pid_marker("  __ORION_PID__ 17\r"), Some(17));
        assert_eq!(parse_pid_marker("__ORION_PID__ -1"), None);
        assert_eq!(parse_pid_marker("__ORION_PID__ 1"), None, "never init");
        assert_eq!(parse_pid_marker("__ORION_PID__ 12; rm -rf ~"), None);
        assert_eq!(parse_pid_marker("__ORION_PID__"), None);
        assert_eq!(parse_pid_marker("Time = 1"), None);
    }

    /// TOR-04-RGQuJRC: the literal example the TOR names — 8 physical cores defaults to 7.
    #[test]
    fn test_default_core_count_is_physical_cores_minus_one() {
        assert_eq!(default_core_count_from(8), 7);
        assert_eq!(default_core_count_from(1), 1, "never goes below 1");
        assert_eq!(default_core_count_from(0), 1, "never goes below 1");
    }

    /// TOR-04-RGQuJRC: only `RelationProcessorCore` (0) records are counted, each record is
    /// skipped by its own `Size`, and a malformed or empty buffer is an error, never a guess.
    #[test]
    fn test_count_processor_core_records() {
        fn record(relationship: u32, size: u32) -> Vec<u8> {
            let mut r = relationship.to_le_bytes().to_vec();
            r.extend(size.to_le_bytes());
            r.resize(size as usize, 0);
            r
        }
        let mut buffer = Vec::new();
        for _ in 0..8 {
            buffer.extend(record(0, 48));
        }
        buffer.extend(record(2, 80)); // a cache record — not a core
        assert_eq!(count_processor_core_records(&buffer), Ok(8));
        assert!(count_processor_core_records(&record(2, 80)).is_err());
        let mut malformed = 0u32.to_le_bytes().to_vec();
        malformed.extend(4u32.to_le_bytes()); // a Size smaller than its own header
        assert!(count_processor_core_records(&malformed).is_err());
    }

    /// TOR-04-RGQuJRC: on this Windows machine the physical core count is detected and is at
    /// most the logical count.
    #[cfg(windows)]
    #[test]
    fn test_physical_core_count_is_detected_and_at_most_logical() {
        let physical = physical_core_count().expect("Windows reports its cores");
        let logical = std::thread::available_parallelism().unwrap().get() as u32;
        assert!(
            physical >= 1 && physical <= logical,
            "{physical} vs {logical}"
        );
    }

    #[test]
    fn detached_script_links_a_case_path_with_a_space() {
        if cfg!(windows) || !std::path::Path::new("/bin/bash").exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("orion-dlinks-{}", std::process::id()));
        let case = dir.join("Q4 check.case");
        std::fs::create_dir_all(&case).unwrap();
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let env_file = dir.join("bashrc");
        std::fs::write(&env_file, "").unwrap();
        let log = case.join("log.printf");
        let out = std::process::Command::new("/bin/bash")
            .env("HOME", &home)
            .arg("-c")
            .arg(OPENFOAM_DETACHED_SCRIPT)
            .arg("orion-openfoam")
            .arg(&env_file)
            .arg(&log)
            .arg(case.join(".orion-solver-exit"))
            .arg("printf")
            .arg("%s\\n")
            .arg("-case")
            .arg(&case)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let text = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.len() == 2 && !lines[1].contains(' '), "{lines:?}");
        assert!(lines[1].ends_with("/case"), "{lines:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn env_script_links_a_case_path_with_a_space_and_rewrites_paths_under_it() {
        // Real shell run (Linux only): the argument under the case path follows the case link.
        if cfg!(windows) || !std::path::Path::new("/bin/bash").exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("orion-links-{}", std::process::id()));
        let case = dir.join("My case");
        std::fs::create_dir_all(case.join("constant")).unwrap();
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let env_file = dir.join("bashrc");
        std::fs::write(&env_file, "").unwrap();
        let out = std::process::Command::new("/bin/bash")
            .env("HOME", &home)
            .arg("-c")
            .arg(OPENFOAM_ENV_SCRIPT)
            .arg("orion-openfoam")
            .arg(&env_file)
            .arg("printf")
            .arg("%s\\n")
            .arg(case.join("constant/imported.msh"))
            .arg("-case")
            .arg(&case)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines.len() == 3 && lines.iter().all(|l| !l.contains(' ')),
            "no argument may keep the space: {lines:?}"
        );
        assert!(
            lines[0].ends_with("/case/constant/imported.msh"),
            "{lines:?}"
        );
        assert!(lines[2].ends_with("/case"), "{lines:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
