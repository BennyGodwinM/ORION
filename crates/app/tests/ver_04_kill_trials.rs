//! VER-04: the application loses no data when it is killed at random times during editing,
//! meshing and solving. Every trial starts a child process, kills it with no warning (SIGKILL /
//! TerminateProcess, no clean-up code runs) at a random moment, and checks what the dead
//! process left on disk against the limits of REL-01 (edits) and REL-12 (a solve).
//!
//! - Editing (`test_ver_04_editing_*`): a child edits a project state every millisecond, writes
//!   a recovery segment through ORION's own `BackgroundWriter` every `INTERVAL` and saves the
//!   project file now and then. After the kill, `autosave::recover` must give back a project
//!   that opens (the newest readable file, no "could not be recovered" note) and that holds every
//!   edit made up to `INTERVAL + SLACK` before the kill. The real interval is 60 s (REL-01); the
//!   test scales it to 30 ms so 1,000 kills run in minutes, because the limit is a ratio of the
//!   writer's schedule and the kill time, not of wall-clock seconds. The default run does 60
//!   trials; `ORION_VER04_EDIT_TRIALS=1000` (or the `--ignored` full test) does the 1,000.
//! - Solving (opt-in, OpenFOAM v2406): ORION writes pitzDaily, `simpleFoam` is killed after a
//!   random time, and the case must hold a written time at most one write interval behind the
//!   last logged iteration (REL-12); `apply_restart(Latest)` then resumes from it and the run
//!   ends with `End`. `ORION_VER04_SOLVE_TRIALS` (default 30).
//! - Meshing (opt-in): `blockMesh` is killed after a random time, `checkMesh` says whether the
//!   partial result is a whole mesh or not, and the same command run again always makes a mesh
//!   that passes `checkMesh`. `ORION_VER04_MESH_TRIALS` (default 30).
//!
//! `cargo test -p app --test ver_04_kill_trials -- --include-ignored --nocapture` with
//! `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc`.

mod real_common;

use project_store::atomic_write::atomic_write;
use project_store::autosave::{recover, BackgroundWriter, Generation};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CHILD_ENV: &str = "ORION_VER04_CHILD_DIR";
const NAME: &str = "Trial";
/// The scaled autosave interval (REL-01's 60 s).
const INTERVAL: Duration = Duration::from_millis(30);
/// What a loaded machine may add to the interval before the write has reached the disk.
const SLACK: Duration = Duration::from_millis(250);

fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
}

fn state(edits: u64) -> serde_json::Value {
    serde_json::json!({
        "edits": edits,
        "domain": { "length": 1.0 + edits as f64 * 0.001, "cells": edits * 3 },
        "notes": "x".repeat((edits as usize * 31) % 1500),
    })
}

/// The child: edits forever, autosaving and saving on its own schedule, printing
/// `<edit count> <unix ns>` after every edit.
fn editing_child(dir: &Path) {
    let project_file = dir.join(format!("{NAME}.orion.json"));
    atomic_write(&project_file, &serde_json::to_vec(&state(0)).unwrap()).unwrap();
    let writer = BackgroundWriter::new().unwrap();
    let mut generation = Generation::A;
    let mut last_autosave = std::time::Instant::now();
    let mut last_save = std::time::Instant::now();
    println!("ready");
    let mut edits: u64 = 1;
    loop {
        std::thread::sleep(Duration::from_millis(1));
        if last_autosave.elapsed() >= INTERVAL {
            writer.write_recovery_segment(dir, NAME, state(edits), generation);
            generation = generation.next();
            last_autosave = std::time::Instant::now();
        }
        if last_save.elapsed() >= Duration::from_millis(400) {
            atomic_write(&project_file, &serde_json::to_vec(&state(edits)).unwrap()).unwrap();
            last_save = std::time::Instant::now();
        }
        println!("{edits} {}", now_ns());
        edits += 1;
    }
}

fn editing_trials(trials: u64, test_name: &str) {
    if let Ok(dir) = std::env::var(CHILD_ENV) {
        editing_child(Path::new(&dir));
        return;
    }
    let root = std::env::temp_dir().join(format!("orion-ver04-edit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut worst_loss = Duration::ZERO;
    for trial in 0..trials {
        let dir = root.join(format!("t{trial}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test_name, "--include-ignored", "--nocapture"])
            .env(CHILD_ENV, &dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the child");
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        // The child is running when it says so; then it is killed after a random time (a
        // spread from the first millisecond to several autosave intervals and a save).
        loop {
            let line = lines.next().expect("the child ended early").unwrap();
            if line.trim() == "ready" {
                break;
            }
        }
        let kill_after = Duration::from_micros(500 + (trial * 7919 + trial * trial * 31) % 450_000);
        let started = std::time::Instant::now();
        let mut seen: Vec<(u64, u64)> = Vec::new();
        while started.elapsed() < kill_after {
            if let Some(Ok(line)) = lines.next() {
                let mut parts = line.split_whitespace();
                if let (Some(Ok(n)), Some(Ok(t))) = (
                    parts.next().map(str::parse::<u64>),
                    parts.next().map(str::parse::<u64>),
                ) {
                    seen.push((n, t));
                }
            }
        }
        child.kill().expect("kill the child");
        let killed_at = now_ns();
        let _ = child.wait();

        // Recovery on what the dead process left.
        let project_file = dir.join(format!("{NAME}.orion.json"));
        let outcome = recover::<serde_json::Value>(&dir, NAME, &project_file);
        let recovered = outcome
            .state
            .unwrap_or_else(|| panic!("trial {trial}: nothing recovered"));
        assert_eq!(
            outcome.unrecoverable, None,
            "trial {trial}: recovery reported damage"
        );
        let edits = recovered["edits"].as_u64().expect("an edit count");
        assert_eq!(
            recovered,
            state(edits),
            "trial {trial}: the recovered project is not a whole state"
        );
        // REL-01: every edit older than the interval (plus slack) is in the recovered project.
        let limit = (INTERVAL + SLACK).as_nanos() as u64;
        let must_have = seen
            .iter()
            .filter(|(_, t)| *t + limit <= killed_at)
            .map(|(n, _)| *n)
            .max()
            .unwrap_or(0);
        assert!(
            edits >= must_have,
            "trial {trial}: recovered {edits} edits, but edit {must_have} was made more than \
             {limit} ns before the kill"
        );
        if let Some((n, t)) = seen.last() {
            if *n > edits {
                worst_loss = worst_loss.max(Duration::from_nanos(
                    t.saturating_sub(recovered_edit_time(&seen, edits).unwrap_or(*t)),
                ));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    eprintln!(
        "VER-04 editing: {trials} kills, recovery whole every time, worst loss {worst_loss:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// When edit `n` was made, if the parent saw it.
fn recovered_edit_time(seen: &[(u64, u64)], n: u64) -> Option<u64> {
    seen.iter().find(|(e, _)| *e == n).map(|(_, t)| *t)
}

#[test]
fn test_ver_04_editing_kills_recover_a_whole_project_within_the_autosave_interval() {
    let trials = std::env::var("ORION_VER04_EDIT_TRIALS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    editing_trials(
        trials,
        "test_ver_04_editing_kills_recover_a_whole_project_within_the_autosave_interval",
    );
}

#[test]
#[ignore = "1,000 kills (a few minutes)"]
fn test_ver_04_editing_1000_kills_recover_a_whole_project_within_the_autosave_interval() {
    editing_trials(
        1000,
        "test_ver_04_editing_1000_kills_recover_a_whole_project_within_the_autosave_interval",
    );
}

// ---- solving and meshing: the real OpenFOAM v2406 -----------------------------------------

use case_writer::dict_writer::write_case;
use case_writer::preflight::mesh_patches;
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};

fn trials_from(var: &str) -> u64 {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30)
}

/// A deterministic pseudo-random number in 0..1 for trial `i` (a fixed sequence, so a failing
/// trial can be run again).
fn unit(i: u64) -> f64 {
    let mut x = i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x % 1_000_003) as f64 / 1_000_003.0
}

fn orion_pitzdaily(dest: &Path, iterations: u32) {
    real_common::pitzdaily_copy(dest);
    real_common::foam_logged(dest, "blockMesh");
    std::fs::remove_dir_all(dest.join("0")).ok();
    let boundary = std::fs::read_to_string(dest.join("constant/polyMesh/boundary")).unwrap();
    let patches: Vec<MeshPatch> = mesh_patches(&boundary)
        .iter()
        .map(|p| MeshPatch {
            name: p.name.clone(),
            patch_type: Some(p.patch_type.clone()),
        })
        .collect();
    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: "10".into(),
        turbulence_intensity_text: "5".into(),
        turbulence_length_scale_text: "0.001".into(),
        kinematic_viscosity_text: "1e-5".into(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    state.seed_patch_roles(&patches);
    for a in state.patch_roles.iter_mut() {
        a.role = match a.patch_name.as_str() {
            "inlet" => Some(PatchRole::Inlet),
            "outlet" => Some(PatchRole::Outlet),
            "upperWall" | "lowerWall" => Some(PatchRole::Wall),
            _ => None,
        };
    }
    state.prefill_declared_defaults(None);
    state.turbulence_length_scale_text = "0.001".into();
    state.kinematic_viscosity_text = "1e-5".into();
    state.controls.iterations_text = iterations.to_string();
    write_case(dest, &state, Some(LengthUnit::Metre)).unwrap_or_else(|e| panic!("{e:?}"));
}

/// Starts `program` in `case` with OpenFOAM loaded (the shell replaces itself with the
/// program, so killing the child kills the solver) and its output in `log.<program>`.
fn start_foam(case: &Path, program: &str) -> std::process::Child {
    Command::new("bash")
        .arg("-c")
        .arg(r#"b=$1; d=$2; p=$3; load() { source "$b"; }; load >/dev/null 2>&1; cd "$d" || exit 97; exec "$p" > "log.$p" 2>&1"#)
        .arg("_")
        .arg(real_common::bashrc())
        .arg(case)
        .arg(program)
        .spawn()
        .unwrap()
}

fn last_logged_iteration(case: &Path) -> u64 {
    std::fs::read_to_string(case.join("log.simpleFoam"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("Time = "))
        .filter_map(|t| t.trim().parse::<f64>().ok())
        .map(|t| t as u64)
        .max()
        .unwrap_or(0)
}

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn test_ver_04_solving_kills_leave_a_restart_point_within_one_write_interval() {
    let trials = trials_from("ORION_VER04_SOLVE_TRIALS");
    let work = real_common::scratch("ver04-solve");
    let base: PathBuf = work.join("base");
    let iterations = 400u32;
    orion_pitzdaily(&base, iterations);
    let policy = case_writer::dict_writer::RestartWritePolicy::for_iterations(iterations as u64);
    let interval = policy.write_interval;
    let mut worst = 0u64;
    let mut cut_off = 0;
    for trial in 0..trials {
        let case = work.join(format!("t{trial}"));
        real_common::copy_dir(&base, &case);
        let mut child = start_foam(&case, "simpleFoam");
        // From before the first iteration to near the end of the run.
        std::thread::sleep(Duration::from_millis(200 + (unit(trial) * 4500.0) as u64));
        let finished = child.try_wait().unwrap().is_some();
        if !finished {
            child.kill().expect("kill the solver");
        }
        let _ = child.wait();
        // A kill can land while a time is being written. Resume sets such a time aside first
        // (REL-14), so the restart point is the newest whole written time.
        let aside = run_control::session::set_aside_incomplete_times(&case).unwrap();
        cut_off += aside.len();
        let logged = last_logged_iteration(&case);
        let times = run_control::restart::written_times(&case);
        let latest: u64 = times.last().and_then(|t| t.parse().ok()).unwrap_or(0);
        // REL-12: a restart loses at most one write interval (one in-flight iteration more is
        // the log line the dead process had not finished).
        let lost = logged.saturating_sub(latest);
        worst = worst.max(lost);
        assert!(
            lost <= interval + 1,
            "trial {trial}: logged iteration {logged}, newest written time {latest}, \
             write interval {interval}"
        );
        // Resume from the latest written time and run on a few iterations.
        let plan = run_control::restart::apply_restart(
            &case,
            &run_control::restart::RestartPoint::Latest,
            false,
        )
        .unwrap_or_else(|e| panic!("trial {trial}: {e}"));
        assert_eq!(plan.start_time.parse::<u64>().unwrap_or(0), latest);
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let control: String = control
            .lines()
            .map(|l| {
                if l.trim_start().starts_with("endTime") {
                    format!("endTime         {};\n", latest + 5)
                } else {
                    format!("{l}\n")
                }
            })
            .collect();
        std::fs::write(case.join("system/controlDict"), control).unwrap();
        let (code, log) = real_common::foam(&case, "simpleFoam", &[]);
        assert_eq!(
            code,
            0,
            "trial {trial}: resume failed:\n{}",
            real_common::tail(&log)
        );
        assert!(
            log.contains(&format!("Time = {}", latest + 1)) || latest + 1 > iterations as u64,
            "trial {trial}: the resumed run did not continue from {latest}"
        );
        assert!(
            log.trim_end().ends_with("End"),
            "{}",
            real_common::tail(&log)
        );
        let _ = std::fs::remove_dir_all(&case);
    }
    eprintln!(
        "VER-04 solving: {trials} kills, write interval {interval}, worst loss {worst} iterations, \
         {cut_off} cut-off times set aside"
    );
    let _ = std::fs::remove_dir_all(&work);
}

const BLOCK_MESH_DICT: &str = "FoamFile { version 2.0; format ascii; class dictionary; object blockMeshDict; }
convertToMeters 1;
vertices ((0 0 0) (1 0 0) (1 1 0) (0 1 0) (0 0 1) (1 0 1) (1 1 1) (0 1 1));
blocks (hex (0 1 2 3 4 5 6 7) (80 80 80) simpleGrading (1 1 1));
edges ();
boundary ( walls { type wall; faces ((0 4 7 3) (2 6 5 1) (1 5 4 0) (3 7 6 2) (0 3 2 1) (4 5 6 7)); } );
mergePatchPairs ();
";

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn test_ver_04_meshing_kills_are_always_recoverable_by_running_the_mesher_again() {
    let trials = trials_from("ORION_VER04_MESH_TRIALS");
    let work = real_common::scratch("ver04-mesh");
    let mut partial = 0;
    for trial in 0..trials {
        let case = work.join(format!("t{trial}"));
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(case.join("system/blockMeshDict"), BLOCK_MESH_DICT).unwrap();
        std::fs::write(
            case.join("system/controlDict"),
            "FoamFile { version 2.0; format ascii; class dictionary; object controlDict; }\n\
             application simpleFoam; startFrom startTime; startTime 0; stopAt endTime; endTime 1; \
             deltaT 1; writeControl timeStep; writeInterval 1;\n",
        )
        .unwrap();
        for (file, body) in [("fvSchemes", "ddtSchemes{default steadyState;} gradSchemes{default Gauss linear;} divSchemes{default none;} laplacianSchemes{default Gauss linear corrected;} interpolationSchemes{default linear;} snGradSchemes{default corrected;}"), ("fvSolution", "solvers{}")] {
            std::fs::write(
                case.join("system").join(file),
                format!("FoamFile {{ version 2.0; format ascii; class dictionary; object {file}; }}\n{body}\n"),
            )
            .unwrap();
        }
        let project_file = work.join(format!("t{trial}.orion.json"));
        let project = serde_json::to_vec(&state(trial)).unwrap();
        atomic_write(&project_file, &project).unwrap();
        let mut child = start_foam(&case, "blockMesh");
        std::thread::sleep(Duration::from_millis(
            100 + (unit(trial + 9000) * 1400.0) as u64,
        ));
        let finished = child.try_wait().unwrap().is_some();
        if !finished {
            child.kill().expect("kill the mesher");
        }
        let _ = child.wait();
        // The project file is the same bytes: meshing never touches it, and it opens.
        assert_eq!(
            std::fs::read(&project_file).unwrap(),
            project,
            "trial {trial}"
        );
        // A partial mesh is not passed off as a whole one: checkMesh either passes (the mesher
        // had finished) or refuses; either way the same command makes a good mesh again.
        let (code, _) = real_common::foam(&case, "checkMesh", &[]);
        if code != 0 {
            partial += 1;
        }
        real_common::foam_logged(&case, "blockMesh");
        let (code, log) = real_common::foam(&case, "checkMesh", &[]);
        assert_eq!(code, 0, "trial {trial}:\n{}", real_common::tail(&log));
        assert!(
            log.contains("Mesh OK"),
            "trial {trial}:\n{}",
            real_common::tail(&log)
        );
        let _ = std::fs::remove_dir_all(&case);
    }
    eprintln!("VER-04 meshing: {trials} kills, {partial} left a mesh checkMesh refused, every re-run gave Mesh OK");
    let _ = std::fs::remove_dir_all(&work);
}
