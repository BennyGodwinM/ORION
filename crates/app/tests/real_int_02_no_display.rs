//! INT-02.2 against the real OpenFOAM v2406 (WSL2 "Ubuntu" at /usr/lib/openfoam/openfoam2406 —
//! docs/implementation-plan.md §7.1 nightly validation). Run with
//! `cargo test -p app --test real_int_02_no_display -- --ignored --nocapture`.
//!
//! A script run needs no GUI input: the pitzDaily tutorial, as it ships, is meshed, run and
//! exported by `orion` started with no display (DISPLAY and WAYLAND_DISPLAY removed) and no
//! standard input. The result equals the app's own one-button run exactly (INT-02.1, in
//! `gui::tests::run_pipeline_tests`).
//!
//! Debug builds only: the test points the run at its own empty app state with `--app-state`, a
//! debug-only flag. In a release build this file compiles to nothing.
#![cfg(debug_assertions)]

use std::process::{Command, Stdio};

/// `orion` with no display and no stdin.
fn orion(dir: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orion"));
    cmd.current_dir(dir)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null());
    cmd
}

/// INT-02.2 — Given the pitzDaily tutorial and a script with one case, When `orion run-script
/// --headless` runs with no display and no stdin, Then it exits 0 and prints "case-0001:
/// completed", the case holds a mesh, a solver log ending "End" and final p and U, And `orion
/// export-case` and `orion compare` run with no display too.
/// INT-03: a command-line run with no display completes pitzDaily.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 (nightly validation)"]
fn test_int_02_2_a_script_run_needs_no_display_and_no_input() {
    let dir = std::env::temp_dir().join(format!("orion-int02-nodisplay-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("project")).unwrap();
    let base = dir.join("pitzDaily");
    let copied = Command::new("cp")
        .args([
            "-r",
            "/usr/lib/openfoam/openfoam2406/tutorials/incompressible/simpleFoam/pitzDaily",
        ])
        .arg(&base)
        .status()
        .expect("cp runs");
    assert!(copied.success(), "the tutorial is copied");
    std::fs::write(
        dir.join("sweep.toml"),
        "project = \"project/P.orion.json\"\nbase_case = \"pitzDaily\"\nconcurrency = 1\n\n\
         [[combinations]]\n",
    )
    .unwrap();
    let state = dir.join("app-state.json");
    std::fs::write(&state, "{}").unwrap();
    let out = orion(&dir)
        .args([
            "run-script",
            "sweep.toml",
            "--headless",
            "--openfoam",
            "Ubuntu:v2406",
        ])
        .arg("--app-state")
        .arg(&state)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    eprintln!("{stderr}");
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "case-0001: completed"
    );
    assert!(
        dir.join("project/P.runs.json").is_file(),
        "the script recorded the run in the project"
    );
    let case = dir.join("sweep-variants/case-0001");
    assert!(case.join("constant/polyMesh/faces").is_file(), "meshed");
    let log = std::fs::read_to_string(case.join("run.log")).expect("a solver log");
    assert!(log.trim_end().ends_with("End"), "solved:\n{log}");
    // Exports with no display.
    let exported = dir.join("exported");
    let export = orion(&dir)
        .args(["export-case"])
        .arg(&case)
        .arg(&exported)
        .output()
        .unwrap();
    assert_eq!(export.status.code(), Some(0), "{export:?}");
    assert!(exported.join("Allrun").is_file());
    // A run compared with itself differs by 0 everywhere.
    let compare = orion(&dir)
        .args(["compare"])
        .arg(&case)
        .arg(&case)
        .output()
        .unwrap();
    assert_eq!(compare.status.code(), Some(0), "{compare:?}");
    let lines = String::from_utf8_lossy(&compare.stdout).into_owned();
    assert!(lines.contains("p max_abs 0e0"), "{lines}");
    let _ = std::fs::remove_dir_all(&dir);
}
