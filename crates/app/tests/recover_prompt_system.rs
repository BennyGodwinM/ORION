//! Issue #146 — system-level check of TOR-08-9pSr1Ek: after an unclean shutdown, the real
//! `orion` binary shows the "Recover Project?" prompt within 3 seconds of process launch.
//!
//! The unit tests time the prompt from `OrionApp::from_persisted`; they leave out the state
//! file load, the window and graphics set-up and the saver thread. This test starts the built
//! binary as a separate process, against a state folder (`--app-data`) holding a last project
//! whose lock file is still there (what a force-stop leaves behind), and reads the process's own
//! stderr: the frame that first draws the prompt writes `Recover Project? prompt painted`
//! (`RECOVER_PROMPT_PAINTED`). The clock runs from just before the process is spawned to the
//! moment that line is read, so process creation, state load, window and GPU set-up are all in
//! the time. The log line is written while the frame that builds the prompt is built, so the
//! time is a LOWER BOUND: the pixels reach the screen one to two frames later (about 16 to 33 ms
//! at 60 Hz) and the measurement does not include that. The line also carries the window's state
//! (`window_note`): a run whose window is minimized or has no size fails, so the prompt was in a
//! window that could be seen; whether that window is on the display the log cannot say, and the
//! 1920x1080 reference display is not set up by the test.
//!
//! Every launch is warm: the binary, the graphics driver and the shader caches have been used a
//! moment before by the previous launch, as in the later launches of a working session. A first
//! launch after a reboot or an install is slower and is not what this measures.
//!
//! It opens a real window per run, so it needs a desktop session and is `#[ignore]`d in the
//! ordinary `cargo test`. The validation pass runs it against the release build:
//!
//! ```text
//! cargo test --release -p app --test recover_prompt_system -- --ignored --nocapture
//! ```
//!
//! `ORION_SYSTEM_BIN` points it at another binary instead (an installed build).
//!
//! Margin: every one of the 20 runs must be under the TOR's 3 s. The test prints each time and the
//! margin left by the slowest; it does not loosen the bound to make a slow machine pass.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PROMPT_LINE: &str = "Recover Project? prompt painted";
const PROJECT_NAME: &str = "Recover Probe";
/// The TOR's bound: the prompt is visible within 3 seconds of relaunch.
const BOUND: Duration = Duration::from_secs(3);
/// How long a run is waited for before it counts as having shown no prompt at all.
const GIVE_UP: Duration = Duration::from_secs(20);
const RUNS: usize = 20;

fn binary() -> PathBuf {
    std::env::var_os("ORION_SYSTEM_BIN")
        .or_else(|| std::env::var_os("STOKESFOAM_SYSTEM_BIN"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_orion")))
}

fn scratch(label: &str, n: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "orion-recover-system-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The state a previous run left: the last project recorded in `app-state.json`, and (when
/// `unclean`) its lock file still present because the process was force-stopped before it could
/// release it. Returns the app-data folder to launch with.
fn leave_state(label: &str, n: usize, unclean: bool) -> PathBuf {
    let root = scratch(label, n);
    let app_data = root.join("app-data");
    let project_dir = root.join("projects");
    std::fs::create_dir_all(&app_data).unwrap();
    std::fs::create_dir_all(&project_dir).unwrap();
    let state = serde_json::json!({
        "window": null,
        "active_tab": 0,
        "last_project_dir": project_dir,
        "last_project_name": PROJECT_NAME,
    });
    std::fs::write(app_data.join("app-state.json"), state.to_string()).unwrap();
    let project_file = project_dir.join(format!("{PROJECT_NAME}.orion.json"));
    if unclean {
        project_store::lock::acquire_lock(&project_file).unwrap();
        assert!(project_store::lock::was_unclean_shutdown(&project_file)
            .expect("the lock can be examined"));
    }
    app_data
}

/// Launches the real binary on `app_data` and returns the child and the lines it writes to
/// stderr, each with the instant it was read.
fn launch(app_data: &Path) -> (Child, Instant, mpsc::Receiver<(Instant, String)>) {
    let started = Instant::now();
    let mut child = Command::new(binary())
        .arg("--app-data")
        .arg(app_data)
        // The line is INFO: a `RUST_LOG` in the developer's environment must not hide it.
        .env("RUST_LOG", "info")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orion binary starts");
    let stderr = child.stderr.take().expect("stderr is piped");
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if sender.send((Instant::now(), line)).is_err() {
                break;
            }
        }
    });
    (child, started, receiver)
}

/// Waits up to `wait` for the prompt line; the time from `started` to it, if it came.
fn prompt_time(
    started: Instant,
    lines: &mpsc::Receiver<(Instant, String)>,
    wait: Duration,
    seen: &mut Vec<String>,
) -> Option<Duration> {
    let deadline = started + wait;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match lines.recv_timeout(left) {
            Ok((at, line)) => {
                let is_prompt = line.contains(PROMPT_LINE);
                seen.push(format!("+{:.3} s {line}", (at - started).as_secs_f64()));
                if is_prompt {
                    return Some(at - started);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                // #179 review: stderr closed, so the process has ended (or closed its stderr).
                // Recorded, so the control test cannot read an ended process as "alive".
                seen.push(STDERR_CLOSED.to_string());
                break;
            }
        }
    }
    None
}

/// What `prompt_time` records when the child's stderr closes before the wait ends.
const STDERR_CLOSED: &str = "<stderr closed: the process ended>";

/// #179 review: the `WxH` size on a window-state log line, if both sides are known.
fn window_size(line: &str) -> Option<(f32, f32)> {
    line.split(|c: char| c.is_whitespace() || c == ',')
        .find_map(|token| {
            let (w, h) = token.split_once('x')?;
            Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
        })
}

/// The most CPU load (percent, all cores) the machine may be under when a launch is timed. The
/// 3 s bound is measured on the reference setup, an otherwise idle machine; a launch timed while
/// other builds fill every core measures those builds (seen: 1.0 s idle, 4.8 to 18.6 s with the
/// CPU at 100%). The bound is not loosened: the test waits for a quiet machine and says so if it
/// never gets one.
const MAX_LOAD_PERCENT: f64 = 50.0;
const QUIET_PATIENCE: Duration = Duration::from_secs(300);

/// The machine's CPU load over the last moment, as Windows reports it.
fn cpu_load_percent() -> f64 {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average",
        ])
        .output()
        .expect("powershell reports the CPU load");
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("a CPU load percentage")
}

/// Waits until the CPU load is at most `MAX_LOAD_PERCENT`; the load it settled at.
fn wait_for_quiet_machine() -> f64 {
    let give_up = Instant::now() + QUIET_PATIENCE;
    loop {
        let load = cpu_load_percent();
        if load <= MAX_LOAD_PERCENT {
            return load;
        }
        assert!(
            Instant::now() < give_up,
            "the machine stayed at {load}% CPU load for {QUIET_PATIENCE:?}; the 3 s bound is \
             measured on an idle machine, so this run measures nothing. Stop other builds and \
             run it again."
        );
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// Force-stops the process, as a crash or Task Manager would: no clean exit, no lock release. The
/// launch's loopback-port file (one per lock name, in the temp folder) is removed so 20 launches
/// leave nothing behind.
fn force_stop(mut child: Child, app_data: &Path) {
    let _ = child.kill();
    let _ = child.wait();
    let lock_name = app::single_instance::lock_name_for(app_data)
        .expect("the app-data folder exists, so its lock name resolves");
    let _ = std::fs::remove_file(app::single_instance::port_file(&lock_name));
}

/// The window the frame was drawn into is real: not minimized and not zero-sized, as the app's
/// own log line says (`window_note`). The line is the last frame-drawn line seen.
fn assert_window_is_shown(seen: &[String]) {
    let line = seen
        .iter()
        .rev()
        .find(|l| l.contains(app::gui::FIRST_FRAME_DRAWN) || l.contains(PROMPT_LINE))
        .unwrap_or_else(|| panic!("no frame-drawn line to read the window from: {seen:#?}"));
    assert!(
        !line.contains("minimized: Some(true)"),
        "the window was minimized when the frame was drawn: {line}"
    );
    let size = window_size(line);
    assert!(
        size.is_some_and(|(w, h)| w > 0.0 && h > 0.0),
        "the window had no size (or an unknown size) when the frame was drawn: {line}"
    );
}

#[test]
#[ignore = "opens a real window per run; the validation pass runs it with --ignored on the release build"]
fn test_issue_146_the_recover_prompt_is_painted_within_3_s_of_process_launch() {
    let mut times = Vec::new();
    for n in 0..RUNS {
        let load = wait_for_quiet_machine();
        let app_data = leave_state("unclean", n, true);
        let (child, started, lines) = launch(&app_data);
        let mut seen = Vec::new();
        let time = prompt_time(started, &lines, GIVE_UP, &mut seen);
        force_stop(child, &app_data);
        let time = time.unwrap_or_else(|| {
            panic!("run {n}: no \"{PROMPT_LINE}\" line within {GIVE_UP:?}; stderr was {seen:#?}")
        });
        assert_window_is_shown(&seen);
        eprintln!(
            "run {n:2}: prompt painted {:.3} s after launch (CPU load {load}% before)",
            time.as_secs_f64()
        );
        if time >= BOUND {
            eprintln!("run {n:2}: over the bound; stderr with times: {seen:#?}");
        }
        times.push(time);
        let _ = std::fs::remove_dir_all(app_data.parent().unwrap());
    }
    let mut sorted = times.clone();
    sorted.sort();
    let slowest = *sorted.last().unwrap();
    eprintln!(
        "recover prompt, {RUNS} launches: fastest {:.3} s, median {:.3} s, slowest {:.3} s; \
         margin under {BOUND:?} for the slowest: {:.3} s",
        sorted[0].as_secs_f64(),
        sorted[RUNS / 2].as_secs_f64(),
        slowest.as_secs_f64(),
        BOUND.as_secs_f64() - slowest.as_secs_f64(),
    );
    let over: Vec<(usize, Duration)> = times
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, t)| *t >= BOUND)
        .collect();
    assert!(
        over.is_empty(),
        "launches over the TOR's {BOUND:?} (run, time): {over:?}"
    );
}

/// The control: the same launch with no lock file (a clean shutdown) shows no prompt, so the log
/// line is the prompt and not something every start-up writes. It must also prove the process is
/// drawing frames (the "first frame drawn" line) and still alive at the end of the wait, so a
/// binary that dies at window creation cannot pass it by showing nothing.
#[test]
#[ignore = "opens a real window; the validation pass runs it with --ignored on the release build"]
fn test_issue_146_a_clean_shutdown_shows_no_recover_prompt() {
    const WAIT: Duration = Duration::from_secs(6);
    let app_data = leave_state("clean", 0, false);
    let (mut child, started, lines) = launch(&app_data);
    let mut seen = Vec::new();
    let time = prompt_time(started, &lines, WAIT, &mut seen);
    let alive = child
        .try_wait()
        .expect("the process can be queried")
        .is_none()
        && !seen.iter().any(|l| l == STDERR_CLOSED);
    force_stop(child, &app_data);
    assert!(
        time.is_none(),
        "a clean shutdown must not show the prompt; stderr was {seen:#?}"
    );
    assert!(
        seen.iter().any(|l| l.contains(app::gui::FIRST_FRAME_DRAWN)),
        "the process never drew a frame, so the missing prompt proves nothing: {seen:#?}"
    );
    assert!(
        alive,
        "the process was no longer running after {WAIT:?}; stderr was {seen:#?}"
    );
    assert_window_is_shown(&seen);
    let _ = std::fs::remove_dir_all(app_data.parent().unwrap());
}

/// #179 review: the window-size check reads both sides, so `800x0` and `0x600` count as no size,
/// and an unknown size is not mistaken for a real one.
#[test]
fn test_issue_146_window_size_reads_both_sides() {
    let line = |s: &str| format!("first frame drawn; window minimized: Some(false), {s}");
    assert_eq!(window_size(&line("1280x720")), Some((1280.0, 720.0)));
    assert_eq!(window_size(&line("800x0")), Some((800.0, 0.0)));
    assert_eq!(window_size(&line("unknown size")), None);
    let has_size = |s: &str| window_size(&line(s)).is_some_and(|(w, h)| w > 0.0 && h > 0.0);
    assert!(has_size("1280.5x720"));
    assert!(!has_size("800x0") && !has_size("0x600") && !has_size("unknown size"));
}
