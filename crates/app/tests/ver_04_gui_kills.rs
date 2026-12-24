//! VER-04 on the real `orion` executable: the GUI is started on a virtual display with a project
//! open, edited by real key presses (xdotool), and killed with SIGKILL at a random moment. The
//! project is then read by ORION's own loader (`autosave::recover`), and the application is
//! started again, "Recover" is clicked, and Ctrl+S must write the recovered project.
//!
//! Limits: REL-01 (only the edits of the last autosave interval may be lost). The interval is
//! the one set in Settings > General — 1 s here, the smallest allowed, and the declared default
//! of 60 s in the few `default interval` trials — plus `SLACK` for the write to reach the disk.
//!
//! Two kinds of edit, both checked: a Case Setup text field (the inlet velocity) and a Mesh
//! Workspace field (the base cell size), which also goes to the change history.
//!
//! Opt-in (Linux with `Xvfb` and `xdotool`):
//! `cargo test -p app --test ver_04_gui_kills -- --ignored --nocapture`.
//! `ORION_VER04_GUI_TRIALS` (default 30, per kind), `ORION_VER04_GUI_DEFAULT_TRIALS`
//! (default 4), `ORION_VER04_GUI_WORKERS` (default 2).
#![cfg(target_os = "linux")]

use app::project_state::ProjectState;
use case_writer::wizard_state::SolverFamily;
use project_store::autosave::{load_stamped, recover, save_stamped};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const NAME: &str = "Wing Study";
/// What a loaded machine may add to the interval before the write has reached the disk (a
/// frame of the software renderer and the write).
const SLACK: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// The inlet velocity field of Case Setup: each key appends a digit.
    CaseSetup,
    /// The base cell size of the Mesh Workspace: each step types a new number.
    Mesh,
}

impl Kind {
    fn tab(self) -> u32 {
        match self {
            Kind::CaseSetup => 2,
            Kind::Mesh => 1,
        }
    }
}

/// A deterministic pseudo-random number in 0..1 for trial `i`.
fn unit(i: u64) -> f64 {
    let mut x = i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x % 1_000_003) as f64 / 1_000_003.0
}

struct Display {
    server: Child,
    name: String,
}

impl Display {
    fn start() -> Self {
        let mut server = Command::new("Xvfb")
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1024x768x24",
                "-nolisten",
                "tcp",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start Xvfb");
        let mut line = String::new();
        BufReader::new(server.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        Display {
            name: format!(":{}", line.trim()),
            server,
        }
    }

    fn xdo(&self, args: &[&str]) -> String {
        let out = Command::new("xdotool")
            .env("DISPLAY", &self.name)
            .args(args)
            .output()
            .expect("xdotool");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn click(&self, x: u32, y: u32) {
        self.xdo(&["mousemove", &x.to_string(), &y.to_string(), "click", "1"]);
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

struct App(Child);

impl App {
    fn kill(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.kill();
    }
}

fn wait_for(what: &str, file: &Path, needle: &str, app: &mut App) {
    let start = Instant::now();
    loop {
        if std::fs::read_to_string(file)
            .unwrap_or_default()
            .contains(needle)
        {
            return;
        }
        assert!(
            app.0.try_wait().unwrap().is_none(),
            "the app ended while waiting for {what}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "no {what} within 120 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Starts the real `orion` on `display` with the project of `root` open and waits until it
/// has drawn and its window has the keyboard.
fn start_app(display: &Display, root: &Path) -> App {
    let data = root.join("data");
    let _ = std::fs::remove_file(data.join("access.log"));
    let err = root.join("stderr.txt");
    let tmp = root.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_orion"))
        .env("DISPLAY", &display.name)
        .env("TMPDIR", &tmp)
        .env("XDG_RUNTIME_DIR", &tmp)
        .env("ORION_LOG_DIR", root.join("logs"))
        .args(["--app-data"])
        .arg(&data)
        .args(["--backend", "stub"])
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&err).unwrap())
        .spawn()
        .expect("start orion");
    let mut app = App(child);
    wait_for("first frame", &err, "first frame drawn", &mut app);
    std::thread::sleep(Duration::from_millis(1500));
    let window = display.xdo(&["search", "--name", "ORION"]);
    let window = window.lines().next().expect("the ORION window");
    display.xdo(&["windowfocus", "--sync", window]);
    app
}

/// The template project: the golden project with a solver family chosen, saved as a current one.
fn template(dir: &Path) -> PathBuf {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/7c0afdb/Wing Study.stokesfoam.json");
    let (mut state, at) = load_stamped::<ProjectState>(&golden).expect("the golden project");
    state.case_setup.wizard.solver_family = Some(SolverFamily::SteadyIncompressibleRans);
    state.case_setup.wizard.inlet_velocity_text.clear();
    state.case_setup.step_index = 1;
    let path = dir.join(format!("{NAME}.orion.json"));
    save_stamped(&path, &state, at).unwrap();
    path
}

fn prepare(root: &Path, template: &Path, kind: Kind, autosave_secs: u64) {
    let (data, project) = (root.join("data"), root.join("project"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    std::fs::copy(template, project.join(format!("{NAME}.orion.json"))).unwrap();
    std::fs::write(
        data.join("settings.txt"),
        format!("Autosave interval (seconds) = {autosave_secs}\n"),
    )
    .unwrap();
    std::fs::write(
        data.join("app-state.json"),
        serde_json::json!({
            "last_project_dir": project,
            "last_project_name": NAME,
            "active_tab": kind.tab(),
            "tour_done": true,
        })
        .to_string(),
    )
    .unwrap();
}

/// What the project holds of the edits: how many of the typed steps are in it, or an error.
fn edits_in(kind: Kind, state: &ProjectState, typed: &[String]) -> Result<usize, String> {
    match kind {
        Kind::CaseSetup => {
            let have = &state.case_setup.wizard.inlet_velocity_text;
            let all: String = typed.concat();
            if all.starts_with(have.as_str()) {
                Ok(have.len())
            } else {
                Err(format!(
                    "inlet velocity {have:?} is not a prefix of what was typed"
                ))
            }
        }
        Kind::Mesh => {
            let size = state.mesh.mesh_settings.base_cell_size;
            // The golden project's own value: no step is in it yet.
            if size.is_none_or(|s| s < 100.0) {
                return Ok(0);
            }
            let size = size.unwrap_or(0.0);
            typed
                .iter()
                .position(|t| t.parse::<f64>() == Ok(size))
                .map(|i| i + 1)
                .or_else(|| {
                    // A number only partly typed when the autosave ran is a whole edit too.
                    typed.iter().position(|t| t.starts_with(&format!("{size}")))
                })
                .ok_or_else(|| format!("base cell size {size} was never typed"))
        }
    }
}

struct Outcome {
    typed_steps: usize,
    lost: Duration,
    saves: usize,
    no_edits_kept: bool,
}

/// One kill: edits for `edit_for`, killed, checked with the loader, then recovered in the app.
#[allow(clippy::too_many_arguments)]
fn trial(
    display: &Display,
    root: &Path,
    template: &Path,
    kind: Kind,
    seed: u64,
    autosave_secs: u64,
    edit_for: Duration,
    pause: Duration,
) -> Outcome {
    prepare(root, template, kind, autosave_secs);
    let mut app = start_app(display, root);
    match kind {
        Kind::CaseSetup => display.click(188, 295),
        Kind::Mesh => {
            display.xdo(&["mousemove", "500", "600"]);
            for _ in 0..6 {
                display.xdo(&["click", "5"]);
            }
            std::thread::sleep(Duration::from_millis(800));
            display.click(193, 567);
        }
    }
    std::thread::sleep(Duration::from_millis(300));

    let mut typed: Vec<String> = Vec::new();
    let mut at: Vec<Instant> = Vec::new();
    let mut saves = 0;
    let start = Instant::now();
    let mut step = 0u64;
    while start.elapsed() < edit_for {
        match kind {
            Kind::CaseSetup => {
                let key = ((step + seed) % 9 + 1).to_string();
                display.xdo(&["key", &key]);
                typed.push(key);
            }
            Kind::Mesh => {
                // A new number each step, typed over the old one.
                let number = (1000 + step).to_string();
                display.xdo(&["key", "ctrl+a"]);
                display.xdo(&["type", "--delay", "0", &number]);
                typed.push(number);
            }
        }
        at.push(Instant::now());
        // Now and then an explicit save (Ctrl+S) in the middle of typing.
        if unit(seed * 131 + step) < 0.02 {
            display.xdo(&["key", "ctrl+s"]);
            saves += 1;
        }
        step += 1;
        std::thread::sleep(pause.mul_f64(0.3 + 1.4 * unit(seed * 977 + step)));
    }
    app.kill();
    let killed = Instant::now();

    // ORION's own loader on what the dead process left.
    let project = root.join("project");
    let file = project.join(format!("{NAME}.orion.json"));
    let outcome = recover::<ProjectState>(&project, NAME, &file);
    assert_eq!(outcome.unrecoverable, None, "seed {seed}");
    let state = outcome.state.expect("nothing recovered");
    let kept = edits_in(kind, &state, &typed).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    let limit = Duration::from_secs(autosave_secs) + SLACK;
    let must_keep = at.iter().take_while(|t| killed - **t >= limit).count();
    let oldest_lost = at.get(kept).map_or(Duration::ZERO, |t| killed - *t);
    assert!(
        kept >= must_keep,
        "seed {seed}: {kept} of {} edits kept, but {must_keep} were made more than {limit:?} \
         before the kill (oldest lost edit {oldest_lost:?} old)",
        typed.len()
    );

    // The application itself: it offers the recovery, and Ctrl+S then writes the project.
    let mut app = start_app(display, root);
    display.click(545, 428); // "Recover"
    std::thread::sleep(Duration::from_millis(1500));
    display.xdo(&["key", "ctrl+s"]);
    let wanted = edits_in(kind, &state, &typed);
    let began = Instant::now();
    loop {
        let saved = load_stamped::<ProjectState>(&file).map(|(s, _)| edits_in(kind, &s, &typed));
        if saved.as_ref().is_ok_and(|s| *s == wanted) {
            break;
        }
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "seed {seed}: the relaunched app did not save the recovered project: {saved:?}, \
             wanted {wanted:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    app.kill();
    Outcome {
        typed_steps: typed.len(),
        lost: oldest_lost,
        saves,
        no_edits_kept: kept == 0,
    }
}

fn env_or(var: &str, default: u64) -> u64 {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn run(
    label: &str,
    kind: Kind,
    trials: u64,
    autosave_secs: u64,
    edit: (f64, f64),
    pause: Duration,
) {
    let root = std::env::temp_dir().join(format!("orion-ver04-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let template = template(&root);
    let next = AtomicU64::new(0);
    let workers = env_or("ORION_VER04_GUI_WORKERS", 2).max(1);
    let outcomes = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let display = Display::start();
                loop {
                    let seed = next.fetch_add(1, Ordering::SeqCst);
                    if seed >= trials {
                        break;
                    }
                    let dir = root.join(format!("t{seed}"));
                    let edit_for =
                        Duration::from_secs_f64(edit.0 + (edit.1 - edit.0) * unit(seed + 40));
                    let outcome = trial(
                        &display,
                        &dir,
                        &template,
                        kind,
                        seed,
                        autosave_secs,
                        edit_for,
                        pause,
                    );
                    eprintln!(
                        "  {label} trial {seed}: {} edits in {edit_for:?}, oldest lost {:?}",
                        outcome.typed_steps, outcome.lost
                    );
                    outcomes.lock().unwrap().push(outcome);
                    let _ = std::fs::remove_dir_all(&dir);
                }
            });
        }
    });
    let outcomes = outcomes.into_inner().unwrap();
    assert_eq!(outcomes.len() as u64, trials);
    let worst = outcomes.iter().map(|o| o.lost).max().unwrap_or_default();
    let saves: usize = outcomes.iter().map(|o| o.saves).sum();
    let empty = outcomes.iter().filter(|o| o.no_edits_kept).count();
    eprintln!(
        "VER-04 {label}: {trials} GUI kills at autosave {autosave_secs} s, every project \
         recovered and saved; oldest lost edit {worst:?}; {saves} Ctrl+S during typing; {empty} \
         trials killed before any edit was stored"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[ignore = "needs Xvfb and xdotool; several minutes"]
fn test_ver_04_gui_case_setup_edit_kills() {
    run(
        "gui-case-setup",
        Kind::CaseSetup,
        env_or("ORION_VER04_GUI_TRIALS", 30),
        1,
        (0.3, 7.0),
        Duration::from_millis(80),
    );
}

#[test]
#[ignore = "needs Xvfb and xdotool; several minutes"]
fn test_ver_04_gui_mesh_setting_edit_kills() {
    run(
        "gui-mesh",
        Kind::Mesh,
        env_or("ORION_VER04_GUI_TRIALS", 30),
        1,
        (0.3, 7.0),
        Duration::from_millis(120),
    );
}

#[test]
#[ignore = "needs Xvfb and xdotool; about two minutes a trial (autosave 60 s)"]
fn test_ver_04_gui_default_interval_kills() {
    run(
        "gui-60s",
        Kind::CaseSetup,
        env_or("ORION_VER04_GUI_DEFAULT_TRIALS", 4),
        60,
        (65.0, 130.0),
        Duration::from_millis(900),
    );
}
