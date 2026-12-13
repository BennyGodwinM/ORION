//! Epic czhzI0d (issue #156), Milestone A: a rollback survives a real force-stop.
//!
//! TOR-06-1nZkFiD (a rollback interrupted by a crash recovers to the state before it, nothing
//! partly applied) and TOR-06-0qWIpUu (snapshots survive a force-stop, so rollback still works).
//!
//! The force-stop is real: the test starts a copy of its own executable as a child process; the
//! child runs the apply and, at the chosen step, blocks after writing a marker file; the parent
//! waits for the marker and kills the process (TerminateProcess on Windows), exactly as Task
//! Manager would. The parent then runs recovery on what the dead process left on disk.

use project_store::rollback_journal::{apply_atomically, recover, Apply, Recovery, STEPS};
use project_store::snapshots::SnapshotStore;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const NAME: &str = "Study";
const PROJECT_BEFORE: &str = "{\"state\":\"before\"}";
const PROJECT_AFTER: &str = "{\"state\":\"after\"}";

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "stokesfoam-force-stop-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn project_file(dir: &Path) -> PathBuf {
    dir.join(format!("{NAME}.stokesfoam.json"))
}
fn history_file(dir: &Path) -> PathBuf {
    dir.join(format!("{NAME}.history.jsonl"))
}

/// A project with 3 recorded changes: project file, history and 3 snapshots.
fn project_with_three_changes(dir: &Path) {
    std::fs::write(project_file(dir), PROJECT_BEFORE).unwrap();
    std::fs::write(history_file(dir), "{\"n\":1}\n{\"n\":2}\n{\"n\":3}\n").unwrap();
    let store = SnapshotStore::open(dir, NAME).unwrap();
    for n in 1..=3u64 {
        store.write_entry(n, &json!({"after_change": n})).unwrap();
        store
            .write_delta(n, &json!({"section": "Geometry"}))
            .unwrap();
    }
}

fn apply_spec(dir: &Path) -> Apply {
    Apply {
        project_dir: dir.to_path_buf(),
        name: NAME.to_string(),
        new_project_bytes: PROJECT_AFTER.as_bytes().to_vec(),
        history_lines: vec!["{\"n\":4,\"kind\":\"rollback\"}".to_string()],
        new_entry: (4, json!({"after_change": 4})),
        new_delta: Some((4, json!({"section": "Geometry"}))),
    }
}

/// What the interrupted apply left, as one comparable value.
fn observed(dir: &Path) -> (String, String, Vec<u64>) {
    let store = SnapshotStore::open(dir, NAME).unwrap();
    let mut entries: Vec<u64> = (1..=10u64)
        .filter(|n| store.read_entry(*n).is_ok())
        .collect();
    entries.sort_unstable();
    (
        std::fs::read_to_string(project_file(dir)).unwrap(),
        std::fs::read_to_string(history_file(dir)).unwrap(),
        entries,
    )
}

/// The child: runs when `STOKESFOAM_FORCE_STOP_DIR` and `STOKESFOAM_FORCE_STOP_STEP` are set (the
/// parent sets them). Not a test of its own: with the variables unset it does nothing.
#[test]
fn child_apply_and_block_at_step() {
    let (Ok(dir), Ok(step)) = (
        std::env::var("STOKESFOAM_FORCE_STOP_DIR"),
        std::env::var("STOKESFOAM_FORCE_STOP_STEP"),
    ) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let stop_after: u32 = step.parse().unwrap();
    let marker = dir.join("blocked-at-step");
    let result = apply_atomically(&apply_spec(&dir), &mut |done| {
        if done == stop_after {
            std::fs::write(&marker, done.to_string()).unwrap();
            // Blocked mid-apply until the parent kills this process.
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    });
    // Reached only when `stop_after` is beyond the last step: the apply completed.
    std::fs::write(dir.join("completed"), format!("{result:?}")).unwrap();
}

/// Starts the child, waits until it is blocked after `step`, kills it, and returns.
fn force_stop_after(dir: &Path, step: u32) {
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(exe)
        .args(["--exact", "child_apply_and_block_at_step", "--nocapture"])
        .env("STOKESFOAM_FORCE_STOP_DIR", dir)
        .env("STOKESFOAM_FORCE_STOP_STEP", step.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the test executable starts as a child process");
    let marker = dir.join("blocked-at-step");
    let completed = dir.join("completed");
    let started = Instant::now();
    while !marker.exists() && !completed.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "the child never reached step {step}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    // A real force-stop: no cleanup code in the child runs.
    child.kill().expect("the child is killed");
    let status = child.wait().unwrap();
    assert!(
        !status.success() || completed.exists(),
        "the child was force-stopped"
    );
}

/// TOR-06-1nZkFiD: Given a rollback is in progress and the process is force-stopped before it
/// finishes, When the application is relaunched, Then the case equals the state it had before the
/// rollback began, with 0 differences, and no change of the interrupted rollback is partly applied.
#[test]
fn test_tor_06_1nzkfid_a_force_stop_at_every_step_recovers_to_the_state_before() {
    // `done` = the number of steps finished when the process is killed: 1 (journal written) up to
    // STEPS - 1 (everything but the final commit). Killing before the journal exists leaves the
    // case untouched, which is checked separately below.
    for step in 1..STEPS {
        let dir = scratch(&format!("step{step}"));
        project_with_three_changes(&dir);
        let before = observed(&dir);
        force_stop_after(&dir, step);

        // The relaunch: recovery runs before the project is opened.
        let outcome = recover(&dir, NAME).unwrap();
        assert_eq!(outcome, Recovery::RolledBackToBefore, "step {step}");
        let after_recovery = observed(&dir);
        assert_eq!(
            after_recovery, before,
            "step {step}: the state before the rollback, exactly"
        );
        assert_eq!(after_recovery.0, PROJECT_BEFORE);
        assert!(
            !dir.join(format!("{NAME}.rollback-journal.json")).exists(),
            "step {step}: the journal is gone"
        );
        // Recovery is idempotent: a second relaunch changes nothing.
        assert_eq!(recover(&dir, NAME).unwrap(), Recovery::Nothing);
        assert_eq!(observed(&dir), before);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A process killed before it wrote anything leaves the case as it was and nothing to recover.
#[test]
fn test_tor_06_1nzkfid_a_force_stop_before_the_first_step_leaves_the_case_untouched() {
    let dir = scratch("step0");
    project_with_three_changes(&dir);
    let before = observed(&dir);
    force_stop_after(&dir, 0);
    assert_eq!(recover(&dir, NAME).unwrap(), Recovery::Nothing);
    assert_eq!(observed(&dir), before);
    let _ = std::fs::remove_dir_all(dir);
}

/// A rollback that finished (killed only after the commit) is complete, never half: the new state,
/// its history entry and its snapshot are all there, and recovery has nothing to undo.
#[test]
fn test_tor_06_1nzkfid_a_force_stop_after_the_commit_keeps_the_whole_new_state() {
    let dir = scratch("committed");
    project_with_three_changes(&dir);
    force_stop_after(&dir, STEPS);
    assert_eq!(recover(&dir, NAME).unwrap(), Recovery::Nothing);
    let (project, history, entries) = observed(&dir);
    assert_eq!(project, PROJECT_AFTER);
    assert!(
        history.ends_with("{\"n\":4,\"kind\":\"rollback\"}\n"),
        "{history}"
    );
    assert_eq!(entries, vec![1, 2, 3, 4]);
    let _ = std::fs::remove_dir_all(dir);
}

/// TOR-06-0qWIpUu: Given a project with recorded changes whose process was force-stopped, When the
/// application is relaunched, Then every snapshot is still readable and its objects verify against
/// their hashes, so rolling back to any earlier change still works.
#[test]
fn test_tor_06_0qwipuu_snapshots_survive_a_force_stop_and_still_verify() {
    let dir = scratch("survive");
    project_with_three_changes(&dir);
    let store = SnapshotStore::open(&dir, NAME).unwrap();
    let hash = store.put_object(b"geometry bytes of change 2").unwrap();
    store
        .write_entry(2, &json!({"after_change": 2, "geometry_object": hash}))
        .unwrap();
    // Killed in the middle of a later apply.
    force_stop_after(&dir, 2);
    recover(&dir, NAME).unwrap();
    // The relaunch reads every snapshot written before the stop.
    let store = SnapshotStore::open(&dir, NAME).unwrap();
    for n in 1..=3u64 {
        assert_eq!(store.read_entry(n).unwrap()["after_change"], json!(n));
    }
    let entry = store.read_entry(2).unwrap();
    let object = entry["geometry_object"].as_str().unwrap();
    assert_eq!(
        store.get_object(object).unwrap(),
        b"geometry bytes of change 2"
    );
    let _ = std::fs::remove_dir_all(dir);
}
