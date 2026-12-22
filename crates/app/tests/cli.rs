use assert_cmd::Command;
use predicates::prelude::*;
use std::io::Write;
use std::path::{Path, PathBuf};

/// TOR-01-SXtfmvw: The tool shall report its name and semantic version to standard output
/// when invoked with --version, exiting with code 0.
#[test]
fn test_version_flag() {
    Command::cargo_bin("orion")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::is_match(r"^orion v\d+\.\d+\.\d+\s*$").unwrap());
}

/// TOR-01-WdZJz4m: The tool shall exit with code 2 on invalid invocation.
#[test]
fn test_invalid_flag_exit_code() {
    Command::cargo_bin("orion")
        .unwrap()
        .arg("--bogus-flag")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Try 'orion --help' for usage."))
        // TOR-01-3Vko3rn: the problem is named, not only the usage hint.
        .stderr(predicate::str::contains(
            "Error: unknown option '--bogus-flag'.",
        ));
}

/// TOR-01-L7NStxy: The application shall emit a log line at startup containing its name and
/// semantic version.
#[test]
fn test_startup_log_line() {
    Command::cargo_bin("orion")
        .unwrap()
        .arg("self-check-logging")
        .env("RUST_LOG", "info")
        .assert()
        .success()
        .stderr(predicate::str::is_match(r"ORION v\d+\.\d+\.\d+ starting").unwrap());
}

/// TOR-01-p7EFKC0: The application shall emit log records at DEBUG, INFO, WARN, and ERROR
/// levels as human-readable plain text to stderr.
#[test]
fn test_log_levels() {
    let assert = Command::cargo_bin("orion")
        .unwrap()
        .arg("self-check-logging")
        .env("RUST_LOG", "debug")
        .assert()
        .success();
    let output = assert.get_output();
    let stderr = String::from_utf8_lossy(&output.stderr);
    for level in ["DEBUG", "INFO", "WARN", "ERROR"] {
        assert!(
            stderr.lines().any(|line| line.starts_with(level)),
            "expected a line starting with {level} in stderr: {stderr}"
        );
    }
}

fn unique_temp_dir(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("orion-cli-test-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A sweep folder holding a base case (`wing-case/`, with the dictionaries the sweep
/// parameters target), an existing project folder, and `sweep.toml` naming both by relative
/// path, with one `end_time = <10 * i>` combination per case. Returns (folder, sweep path).
fn sweep_folder(label: &str, cases: usize, concurrency: usize) -> (PathBuf, PathBuf) {
    let folder = unique_temp_dir(label);
    let base_case = folder.join("wing-case");
    std::fs::create_dir_all(base_case.join("system")).unwrap();
    std::fs::write(
        base_case.join("system/controlDict"),
        "application     simpleFoam;\nstartFrom       latestTime;\nendTime         1000;\n",
    )
    .unwrap();
    stub_backend::fixtures::write_runnable_case_files(&base_case).unwrap();
    std::fs::create_dir_all(folder.join("project")).unwrap();
    let sweep_path = folder.join("sweep.toml");
    let mut file = std::fs::File::create(&sweep_path).unwrap();
    write!(
        file,
        "project = \"project/Wing Study.orion.json\"\nbase_case = \"wing-case\"\n\
         concurrency = {concurrency}\n"
    )
    .unwrap();
    for i in 1..=cases {
        write!(file, "\n[[combinations]]\nend_time = {}\n", i * 10).unwrap();
    }
    (folder, sweep_path)
}

fn run_stub_sweep(sweep_path: &Path) -> std::process::Output {
    Command::cargo_bin("orion")
        .unwrap()
        .args([
            "run-script",
            sweep_path.to_str().unwrap(),
            "--headless",
            "--stub-backend",
        ])
        .output()
        .unwrap()
}

/// TOR-04-dOtQK8Z (missing-script Given/When/Then) / TOR-01-3Vko3rn: Given a sweep script whose
/// file does not exist, When the Tool is Run with 'run-script missing.toml --headless', Then
/// the exit code is exactly 2 and stderr names the problem and the next action.
#[test]
fn test_run_script_missing_file_exit_code_and_message() {
    Command::cargo_bin("orion")
        .unwrap()
        .args(["run-script", "missing.toml", "--headless"])
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("sweep file not found"))
        .stderr(predicate::str::contains("Check the path and try again."));
}

/// TOR-04-dOtQK8Z (unrecognised-flag Given/When/Then): Given an unrecognised flag, When the Tool
/// is Run with 'run-script sweep.toml --headless --bogus-flag', Then the exit code is exactly 2,
/// nothing starts, and stderr names the flag.
#[test]
fn test_tor_04_dotqk8z_unrecognised_flag_exits_2() {
    let (folder, sweep_path) = sweep_folder("dotqk8z-flag", 1, 1);
    Command::cargo_bin("orion")
        .unwrap()
        .args([
            "run-script",
            sweep_path.to_str().unwrap(),
            "--headless",
            "--bogus-flag",
        ])
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("--bogus-flag"));
    assert!(!folder.join("sweep-variants").exists());
    let _ = std::fs::remove_dir_all(&folder);
}

/// TOR-04-QSCqMYm — Given a sweep script naming a base case and 20 parameter combinations,
/// When the Tool is Run with 'run-script sweep.toml --headless', Then 20 case variant
/// directories exist on disk, one per combination — each carrying its own combination's
/// `endTime`.
#[test]
fn test_tor_04_qscqmym_run_script_creates_one_variant_directory_per_combination() {
    let (folder, sweep_path) = sweep_folder("qscqmym", 20, 2);

    let output = run_stub_sweep(&sweep_path);
    assert_eq!(output.status.code(), Some(1));

    let variants_dir = folder.join("sweep-variants");
    let mut dirs: Vec<String> = std::fs::read_dir(&variants_dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    dirs.sort();
    let expected: Vec<String> = (1..=20).map(|i| format!("case-{i:04}")).collect();
    assert_eq!(dirs, expected);
    for i in 1..=20 {
        let control = std::fs::read_to_string(
            variants_dir
                .join(format!("case-{i:04}"))
                .join("system/controlDict"),
        )
        .unwrap();
        assert!(
            control.contains(&format!("endTime         {};\n", i * 10)),
            "case-{i:04} must carry its own end_time: {control}"
        );
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// TOR-04-QSCqMYm (validation): a combination naming a parameter with no known dictionary
/// target is an invalid invocation — exit 2, the parameter named, and no variant generated.
#[test]
fn test_run_script_unknown_parameter_exits_2_with_named_error() {
    let (folder, sweep_path) = sweep_folder("unknown-param", 1, 1);
    let mut text = std::fs::read_to_string(&sweep_path).unwrap();
    text.push_str("inlet_velocity = 3.0\n");
    std::fs::write(&sweep_path, text).unwrap();

    Command::cargo_bin("orion")
        .unwrap()
        .args(["run-script", sweep_path.to_str().unwrap(), "--headless"])
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains(
            "Error: sweep file is invalid: combination 1 sets unknown parameter \
             'inlet_velocity'. Use only end_time, delta_t, write_interval, kinematic_viscosity, \
             alpha_deg, beta_deg, inlet_speed, then try again.",
        ));
    assert!(!folder.join("sweep-variants").exists());
    let _ = std::fs::remove_dir_all(&folder);
}

/// A sweep run with `--stub-outcomes <outcomes>` (and an optional `case_timeout_minutes`).
fn run_stub_outcomes(
    label: &str,
    outcomes: &str,
    timeout_minutes: Option<f64>,
) -> (PathBuf, std::process::Output) {
    let cases = outcomes.split(',').count();
    let (folder, sweep_path) = sweep_folder(label, cases, 1);
    if let Some(minutes) = timeout_minutes {
        let text = std::fs::read_to_string(&sweep_path).unwrap();
        std::fs::write(
            &sweep_path,
            text.replacen(
                "concurrency",
                &format!("case_timeout_minutes = {minutes}\nconcurrency"),
                1,
            ),
        )
        .unwrap();
    }
    let output = Command::cargo_bin("orion")
        .unwrap()
        .args([
            "run-script",
            sweep_path.to_str().unwrap(),
            "--headless",
            "--stub-backend",
            "--stub-outcomes",
            outcomes,
        ])
        .output()
        .unwrap();
    (folder, output)
}

/// TOR-04-dOtQK8Z (ran-to-completion Given/When/Then): Given a sweep where all cases run to
/// completion but none converge, When run with 'run-script sweep.toml --headless', Then the
/// exit code is 0.
#[test]
fn test_tor_04_dotqk8z_cases_that_ran_but_did_not_converge_exit_zero() {
    let (folder, output) = run_stub_outcomes("dotqk8z-ok", "complete,complete,complete", None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("3 completed, 0 converged, 0 failed"),
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

/// TOR-04-dOtQK8Z (failed-case Given/When/Then): Given a sweep where one case fails (its
/// distribution cannot be reached) and one completes, When run, Then the exit code is 1 and
/// stderr names the failure, how many failed and the next action; stdout holds only the two
/// result lines.
#[test]
fn test_tor_04_dotqk8z_a_failed_case_exits_1() {
    let (folder, output) = run_stub_outcomes("dotqk8z-fail", "fail,complete", None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .collect::<Vec<_>>(),
        vec!["case-0001: failed", "case-0002: completed"]
    );
    assert!(
        stderr.contains("case-0001: failed (WSL2 distribution 'Ubuntu' could not be reached)"),
        "{stderr}"
    );
    assert!(
        stderr.contains(
            "Error: the sweep did not run every case to completion: 1 failed. Each one's line \
             above names the cause; fix the failed cases"
        ),
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

/// TOR-04-dOtQK8Z (timed-out Given/When/Then): Given a sweep where one case never finishes
/// within `case_timeout_minutes`, When run, Then the exit code is 1, the case is named as
/// timed out and the other case still ran. The cancelled Given is covered by
/// `cli::tests::test_tor_04_dotqk8z_unfinished_cases_message_per_outcome` and the run-control
/// cancel tests (a Ctrl+C cannot be sent to a child process portably).
#[test]
fn test_tor_04_dotqk8z_a_timed_out_case_exits_1() {
    // The "hang" case never ends, so any limit stops it; the limit must still be long enough for
    // the "complete" case's stub to start and finish on a slow Windows runner (0.001 minutes,
    // 60 ms, timed out that one too). 0.05 minutes is 3 s.
    let (folder, output) = run_stub_outcomes("dotqk8z-timeout", "hang,complete", Some(0.05));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("case-0001: failed (timed out after"),
        "{stderr}"
    );
    assert!(stderr.contains("case-0002: completed"), "{stderr}");
    assert!(
        stderr.contains("did not run every case to completion: 1 timed out."),
        "{stderr}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

/// TOR-01-wCJb3Tc — Given the args 'run-script sweep.toml --headless', When the Tool is Run,
/// Then stdout contains only the run results (one `case-NNNN: completed|failed` line per case,
/// nothing else), And stderr contains the progress and diagnostic lines.
#[test]
fn test_tor_01_wcjb3tc_stdout_has_only_results_and_stderr_has_progress() {
    let (folder, sweep_path) = sweep_folder("wcjb3tc", 5, 2);
    let output = run_stub_sweep(&sweep_path);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    // stdout: exactly the five result lines, in case order, and nothing else.
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        vec![
            "case-0001: failed",
            "case-0002: completed",
            "case-0003: completed",
            "case-0004: completed",
            "case-0005: completed",
        ],
        "stdout: {stdout}"
    );
    let result_line = predicate::str::is_match(r"^case-\d{4}: (completed|failed)$").unwrap();
    assert!(stdout.lines().all(|l| result_line.eval(l)));

    // stderr: the startup log line, the sweep's start, every case's progress, the failure's
    // cause, and the summary — and none of that on stdout.
    let stderr_lines: Vec<&str> = stderr.lines().collect();
    let has = |line: &str| stderr_lines.contains(&line);
    assert!(
        stderr.contains("ORION v") && stderr.contains("starting"),
        "{stderr}"
    );
    assert!(has("Starting sweep: 5 case(s), concurrency 2."), "{stderr}");
    for i in 1..=5 {
        assert!(has(&format!("case-{i:04}: started")), "{stderr}");
    }
    assert!(
        has("case-0001: failed (WSL2 distribution 'Ubuntu' could not be reached)"),
        "{stderr}"
    );
    for i in 2..=5 {
        assert!(
            has(&format!("case-{i:04}: completed (not converged)")),
            "{stderr}"
        );
    }
    assert!(
        has("Sweep finished: 4 completed, 0 converged, 1 failed, of 5 total."),
        "{stderr}"
    );
    for line in stdout.lines() {
        assert!(
            !stderr_lines.contains(&line),
            "{line:?} must only be on stdout"
        );
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// TOR-04-5XAwmFI (headless half): a sweep's cases land in the named project's own Run
/// History file — the very file the GUI reads — each with its own case directory, log, start
/// time, and the Headless source.
#[test]
fn test_run_script_records_each_case_in_the_projects_run_history() {
    let (folder, sweep_path) = sweep_folder("history", 3, 1);
    let output = run_stub_sweep(&sweep_path);
    assert_eq!(output.status.code(), Some(1));

    let history_path = folder.join("project").join("Wing Study.runs.json");
    let history = run_control::history::RunHistory::load(&history_path)
        .unwrap_or_else(|e| panic!("expected the project's run history at {history_path:?}: {e}"));
    assert_eq!(history.records.len(), 3);
    for (i, record) in history.records.iter().enumerate() {
        assert_eq!(
            record.source,
            run_control::history::RunSource::Headless("sweep.toml".to_string())
        );
        let case_dir = folder
            .join("sweep-variants")
            .join(format!("case-{:04}", i + 1));
        assert_eq!(record.case_dir.as_deref(), Some(case_dir.as_path()));
        if i > 0 {
            assert_eq!(record.log_path, Some(case_dir.join("run.log")));
            assert!(case_dir.join("run.log").is_file());
        }
        assert!(record.started_at.ends_with('Z'));
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// TOR-04-QSCqMYm — When the Tool is Run with exactly 'run-script sweep.toml --headless' (a path
/// relative to the working directory, the scenario's own command), Then a variant directory
/// exists per combination, And every case path handed to the backend is a full path: the run
/// translates it to its WSL path (which refuses a relative one — "not a full path on a local
/// drive"), so the cases run, and the Run History records each case at an absolute path.
#[test]
fn test_tor_04_qscqmym_relative_sweep_path_hands_backend_absolute_case_paths() {
    let (folder, _sweep_path) = sweep_folder("qscqmym-relative", 3, 1);
    let output = Command::cargo_bin("orion")
        .unwrap()
        .current_dir(&folder)
        .args(["run-script", "sweep.toml", "--headless", "--stub-backend"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(!stderr.contains("not a full path"), "{stderr}");
    // case-0001 is the stub's fixed unreachable distribution; the rest must actually run.
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        vec![
            "case-0001: failed",
            "case-0002: completed",
            "case-0003: completed"
        ],
        "{stderr}"
    );

    let history = run_control::history::RunHistory::load(
        &folder.join("project").join("Wing Study.runs.json"),
    )
    .unwrap();
    assert_eq!(history.records.len(), 3);
    for (i, record) in history.records.iter().enumerate() {
        let case_dir = record.case_dir.as_deref().expect("case dir recorded");
        assert!(case_dir.is_absolute(), "{}", case_dir.display());
        assert_eq!(
            case_dir,
            folder
                .join("sweep-variants")
                .join(format!("case-{:04}", i + 1))
        );
        assert!(case_dir.is_dir());
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// A sweep file named by its bare file name, with its project file in the same folder (the
/// layout of the downloadable examples): the project folder is the current folder, not a
/// missing one.
#[test]
fn test_relative_sweep_path_with_project_beside_it() {
    let (folder, _sweep_path) = sweep_folder("project-beside-sweep", 2, 1);
    let text = std::fs::read_to_string(folder.join("sweep.toml"))
        .unwrap()
        .replace("project/Wing Study.orion.json", "Wing Study.orion.json");
    std::fs::write(folder.join("sweep.toml"), text).unwrap();
    let output = Command::cargo_bin("orion")
        .unwrap()
        .current_dir(&folder)
        .args(["run-script", "sweep.toml", "--headless", "--stub-backend"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("does not exist"), "{stderr}");
    assert!(
        folder.join("Wing Study.runs.json").is_file(),
        "the run history is written beside the project: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&folder);
}

/// CLAUDE.md "Local Environment": `orion --headless <script>` is `run-script <script>
/// --headless` — same validation, same exit codes, same error text.
#[test]
fn test_headless_flag_is_an_alias_of_run_script() {
    Command::cargo_bin("orion")
        .unwrap()
        .args(["--headless", "missing.toml"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "sweep file not found. Check the path and try again.",
        ));
}

// ---- Epic 5VCJdAl: which OpenFOAM installation a headless run uses -------------------------

/// Both reference installations, as `--stub-installations` describes them.
const BOTH: &str = "Ubuntu|v2406|/usr/lib/openfoam/openfoam2406;Ubuntu|11|/opt/openfoam11";

/// An app state file (the GUI's own format) holding `chosen` as the Settings > OpenFOAM choice.
fn app_state(folder: &Path, chosen: Option<(&str, &str)>) -> PathBuf {
    let path = folder.join("app-state.json");
    let chosen = match chosen {
        Some((path, version)) => {
            format!(r#"{{"distribution":"Ubuntu","path":"{path}","version":"{version}"}}"#)
        }
        None => "null".to_string(),
    };
    std::fs::write(
        &path,
        format!(r#"{{"active_tab":0,"openfoam":{{"chosen":{chosen},"added":[]}}}}"#),
    )
    .unwrap();
    path
}

/// `run-script <sweep> --headless --stub-backend` with the given fixture installations, saved
/// state and extra arguments.
fn run_headless(
    sweep_path: &Path,
    installations: &str,
    state: &Path,
    extra: &[&str],
) -> std::process::Output {
    Command::cargo_bin("orion")
        .unwrap()
        .args([
            "run-script",
            sweep_path.to_str().unwrap(),
            "--headless",
            "--stub-backend",
            "--stub-installations",
            installations,
            "--app-state",
            state.to_str().unwrap(),
        ])
        .args(extra)
        .output()
        .unwrap()
}

/// Nothing started: no case variant (so no mesher, no solver, no log) was made.
fn nothing_started(folder: &Path) {
    assert!(
        !folder.join("sweep-variants").exists(),
        "a case variant was made, so something could have started"
    );
}

/// TOR-04-xubz6h0 — Given v2406 and 11 are the only installations in "Ubuntu" and a sweep
/// naming one base case, When run with `--openfoam Ubuntu:12`, Then nothing starts, the exit
/// code is 2, and stderr names the installation and the ones to use instead.
#[test]
fn test_tor_04_xubz6h0_unknown_openfoam_option_exits_2() {
    let (folder, sweep) = sweep_folder("xubz6h0", 1, 1);
    let state = app_state(&folder, None);
    let out = run_headless(&sweep, BOTH, &state, &["--openfoam", "Ubuntu:12"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(
            "Error: OpenFOAM installation 'Ubuntu:12' was not found. Use one of: Ubuntu:v2406, \
             Ubuntu:11."
        ),
        "{stderr}"
    );
    nothing_started(&folder);
    let _ = std::fs::remove_dir_all(folder);
}

/// TOR-04-LbVVre3 — v2406 and 11 installed, neither chosen, no option: nothing starts, exit 1.
#[test]
fn test_tor_04_lbvvre3_several_installations_none_chosen_exits_1() {
    let (folder, sweep) = sweep_folder("lbvvre3", 1, 1);
    let state = app_state(&folder, None);
    let out = run_headless(&sweep, BOTH, &state, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains(
        "Error: no OpenFOAM installation is chosen. Pass --openfoam <distribution>:<version>, or \
         choose one in Settings > OpenFOAM."
    ));
    nothing_started(&folder);
    let _ = std::fs::remove_dir_all(folder);
}

/// TOR-04-8860YfY — no installation in any distribution (none at all, or a distribution
/// without one): nothing starts, exit 1.
#[test]
fn test_tor_04_8860yfy_no_installation_found_exits_1() {
    for (label, installations) in [("8860yfy-none", "none"), ("8860yfy-empty", "Ubuntu")] {
        let (folder, sweep) = sweep_folder(label, 1, 1);
        let state = app_state(&folder, None);
        let out = run_headless(&sweep, installations, &state, &[]);
        assert_eq!(out.status.code(), Some(1), "{label}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(
            "Error: no OpenFOAM installation was found in any WSL2 distribution. Install OpenFOAM \
             v2406 or OpenFOAM 11 in WSL2, then run again."
        ));
        nothing_started(&folder);
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// TOR-04-uNb7Htu — 11 at /opt/openfoam11 was chosen and has since been removed: nothing
/// starts, exit 1, and stderr names it and both ways out.
#[test]
fn test_tor_04_unb7htu_chosen_installation_missing_exits_1() {
    let (folder, sweep) = sweep_folder("unb7htu", 1, 1);
    let state = app_state(&folder, Some(("/opt/openfoam11", "11")));
    let out = run_headless(
        &sweep,
        "Ubuntu|v2406|/usr/lib/openfoam/openfoam2406",
        &state,
        &[],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains(
        "Error: the chosen OpenFOAM installation 'Ubuntu:11' at /opt/openfoam11 no longer \
         exists. Choose another in Settings > OpenFOAM, or pass --openfoam \
         <distribution>:<version>."
    ));
    nothing_started(&folder);
    let _ = std::fs::remove_dir_all(folder);
}

/// (label, fixture installations, saved choice, extra arguments, expected stderr line)
type ResolutionCase<'a> = (
    &'a str,
    &'a str,
    Option<(&'a str, &'a str)>,
    &'a [&'a str],
    &'a str,
);

/// TOR-04-MVwrYN1 / TOR-04-b7idm8a / TOR-04-bUeOlDv (resolution order, stub backend): the
/// saved choice is used when no option is given; `--openfoam` overrides it; with nothing
/// chosen and one installation, that one is used. The version each run reports in its log
/// headers is checked against the real solvers (`gui::tests::…_real_headless…`).
#[test]
fn test_tor_04_mvwryn1_b7idm8a_bueoldv_resolution_order() {
    let cases: [ResolutionCase; 3] = [
        (
            "mvwryn1",
            BOTH,
            Some(("/opt/openfoam11", "11")),
            &[],
            "Using OpenFOAM 11 at /opt/openfoam11 in WSL2 distribution 'Ubuntu'.",
        ),
        (
            "b7idm8a",
            BOTH,
            Some(("/opt/openfoam11", "11")),
            &["--openfoam", "Ubuntu:v2406"],
            "Using OpenFOAM v2406 at /usr/lib/openfoam/openfoam2406 in WSL2 distribution 'Ubuntu'.",
        ),
        (
            "bueoldv",
            "Ubuntu|v2406|/usr/lib/openfoam/openfoam2406",
            None,
            &[],
            "Using OpenFOAM v2406 at /usr/lib/openfoam/openfoam2406 in WSL2 distribution 'Ubuntu'.",
        ),
    ];
    for (label, installations, chosen, extra, expected) in cases {
        let (folder, sweep) = sweep_folder(label, 2, 1);
        let state = app_state(&folder, chosen);
        let mut args = extra.to_vec();
        args.extend(["--stub-outcomes", "complete,complete"]);
        let out = run_headless(&sweep, installations, &state, &args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{label}: {stderr}");
        assert!(stderr.contains(expected), "{label}: {stderr}");
        assert!(
            folder.join("sweep-variants/case-0002/run.log").is_file(),
            "{label}"
        );
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// Review fix: a missing WSL is named as itself — the problem and the next action — not as "no
/// OpenFOAM installation was found"; nothing starts and the exit code is 1.
#[test]
fn test_missing_wsl_is_named_not_reported_as_no_installation() {
    let (folder, sweep) = sweep_folder("wsl-missing", 1, 1);
    let state = app_state(&folder, None);
    let out = run_headless(
        &sweep,
        "wsl-missing",
        &state,
        &["--openfoam", "Ubuntu:v2406"],
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(
            "Error: WSL is not installed on this computer, so no OpenFOAM installation can be \
             found. Install WSL2 with OpenFOAM v2406 or OpenFOAM 11 in a distribution, then run \
             again."
        ),
        "{stderr}"
    );
    assert!(
        !stderr.contains("no OpenFOAM installation was found"),
        "{stderr}"
    );
    nothing_started(&folder);
    let _ = std::fs::remove_dir_all(folder);
}

fn app_data_scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-app-data-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Issue #146: `--app-data` is documented in `--help` under "Advanced/testing", not hidden.
#[test]
fn test_issue_146_help_documents_app_data_under_advanced_testing() {
    Command::cargo_bin("orion")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Advanced/testing:"))
        .stdout(predicate::str::contains("--app-data <DIR>"));
}

/// Issue #146: a `--app-data` that is a file is an invalid invocation (exit 2) that names the
/// folder and the fix, never the whole path.
#[test]
fn test_issue_146_app_data_that_is_a_file_exits_2() {
    let dir = app_data_scratch("file");
    let file = dir.join("not-a-folder.txt");
    std::fs::write(&file, "x").unwrap();
    Command::cargo_bin("orion")
        .unwrap()
        .arg("--app-data")
        .arg(&file)
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "Error: --app-data 'not-a-folder.txt' is a file, not a folder. Give --app-data a folder",
        ))
        .stderr(predicate::str::contains(dir.to_str().unwrap()).not());
    let _ = std::fs::remove_dir_all(dir);
}

/// Issue #146: a `--app-data` folder that cannot be created (here under a file) exits 2 with the
/// problem and the fix.
#[test]
fn test_issue_146_app_data_that_cannot_be_created_exits_2() {
    let dir = app_data_scratch("uncreatable");
    let file = dir.join("blocker");
    std::fs::write(&file, "x").unwrap();
    Command::cargo_bin("orion")
        .unwrap()
        .arg("--app-data")
        .arg(file.join("sub"))
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "Error: --app-data folder 'sub' could not be created",
        ))
        .stderr(predicate::str::contains(
            "Give --app-data a folder you can write to.",
        ))
        .stderr(predicate::str::contains(dir.to_str().unwrap()).not());
    let _ = std::fs::remove_dir_all(dir);
}

/// Issue #146: `--app-data` is for the GUI; with `--headless` it is an invalid invocation.
#[test]
fn test_issue_146_app_data_with_headless_exits_2() {
    let dir = app_data_scratch("headless");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("--headless")
        .arg("sweep.toml")
        .arg("--app-data")
        .arg(&dir)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--app-data"));
    let _ = std::fs::remove_dir_all(dir);
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A case with a real (OpenFOAM v2406-written) mesh, after a parallel run.
fn export_fixture_case(label: &str) -> std::path::PathBuf {
    let root =
        std::env::temp_dir().join(format!("orion-cli-export-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let case = root.join("wing.case");
    copy_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../meshing/tests/golden/issue-112/sheared-asc-v2406/constant/polyMesh"),
        &case.join("constant/polyMesh"),
    );
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "application simpleFoam;\nsolver incompressibleFluid;\n",
    )
    .unwrap();
    std::fs::create_dir_all(case.join("0")).unwrap();
    std::fs::write(case.join("0/U"), "internalField uniform (1 0 0);\n").unwrap();
    std::fs::create_dir_all(case.join("processor0")).unwrap();
    std::fs::write(case.join("log.simpleFoam"), "Time = 1\n").unwrap();
    case
}

/// PRJ-07: `orion export-case <CASE> <DEST>` writes a clean copy with an Allrun, prints the
/// outcome on stdout, and exits 0.
#[test]
fn test_prj07_export_case_writes_a_clean_copy() {
    let case = export_fixture_case("ok");
    let dest = case.parent().unwrap().join("portable");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-case")
        .arg(&case)
        .arg(&dest)
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "to 'portable'. Run it from a WSL terminal with ./Allrun.",
        ));
    assert!(dest.join("Allrun").is_file());
    assert!(dest.join("constant/polyMesh/faces").is_file());
    assert!(dest.join("0/U").is_file());
    assert!(!dest.join("processor0").exists());
    assert!(!dest.join("log.simpleFoam").exists());
    let _ = std::fs::remove_dir_all(case.parent().unwrap());
}

/// PRJ-07: a destination that is not empty is refused (exit 1, the fix on stderr), untouched.
#[test]
fn test_prj07_export_case_refuses_a_folder_that_is_not_empty() {
    let case = export_fixture_case("busy");
    let dest = case.parent().unwrap().join("busy");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("mine.txt"), "keep").unwrap();
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-case")
        .arg(&case)
        .arg(&dest)
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("Error: Could not export the case: the chosen folder is not empty. Choose an empty folder"));
    assert_eq!(
        std::fs::read_to_string(dest.join("mine.txt")).unwrap(),
        "keep"
    );
    let _ = std::fs::remove_dir_all(case.parent().unwrap());
}

/// MIL-06: `orion import-evidence <PACKAGE> <DEST>` checks every hash and writes the case
/// (exit 0); a package with a changed file is refused (exit 1, the file named), nothing written.
#[test]
fn test_mil_06_import_evidence_checks_hashes_then_writes_the_case() {
    let case = export_fixture_case("evidence");
    let root = case.parent().unwrap();
    let marking = project_store::marking::HandlingMarking::default();
    let lines = vec!["Credibility record - run run-1".to_string()];
    let pkg = root.join("pkg");
    app::evidence_package::export_package(
        &app::evidence_package::PackageInputs {
            project_dir: root,
            project_name: "wing",
            case_dir: &case,
            run_id: "run-1",
            run_log: None,
            credibility_lines: &lines,
            vv_report: "# Verification and Validation Report\n",
            faa_report: "# Validation and Analysis Report\n",
            compliance: &[],
            now: "2026-12-17T09:00:00Z",
            marking: &marking,
        },
        &pkg,
    )
    .unwrap();
    let dest = root.join("again");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("import-evidence")
        .arg(&pkg)
        .arg(&dest)
        .assert()
        .code(0)
        .stdout(predicate::str::contains(
            "Imported the evidence package of run run-1",
        ));
    assert!(dest.join("Allrun").is_file());
    assert!(dest.join("constant/polyMesh/faces").is_file());

    std::fs::write(pkg.join("case/0/U"), "internalField uniform (9 0 0);\n").unwrap();
    let blocked = root.join("blocked");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("import-evidence")
        .arg(&pkg)
        .arg(&blocked)
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("case/0/U (changed)"));
    assert!(!blocked.exists());
    let _ = std::fs::remove_dir_all(root);
}

/// MIL-14: `orion version-description FILES --out FILE` writes the six items; the listed hash is
/// the delivered file's SHA-256 (exit 0); an unreadable file is exit 1 with the next action.
#[test]
fn test_mil_14_version_description_lists_the_delivered_hash() {
    let dir = std::env::temp_dir().join(format!("orion-svd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("orion-setup.msi");
    std::fs::write(&file, b"abc").unwrap();
    let out = dir.join("svd.md");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("version-description")
        .arg(&file)
        .arg("--out")
        .arg(&out)
        .assert()
        .code(0)
        .stdout(predicate::str::contains("with 1 delivered files"));
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("| orion-setup.msi | ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad |"), "{text}");
    assert!(text.contains("## 5. Build environment"));
    Command::cargo_bin("orion")
        .unwrap()
        .arg("version-description")
        .arg(dir.join("missing.msi"))
        .arg("--out")
        .arg(dir.join("x.md"))
        .assert()
        .code(1)
        .stderr(predicate::str::contains("Check the file names"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A finished case at angle of attack `alpha` (degrees) whose forceCoeffs object is in wind
/// axes and whose last 60 samples hold `cl` and `cd`.
fn polar_case(dir: &Path, alpha: f64, cl: f64, cd: f64) {
    let a = alpha.to_radians();
    std::fs::create_dir_all(dir.join("0")).unwrap();
    std::fs::create_dir_all(dir.join("system")).unwrap();
    std::fs::write(
        dir.join("0/U"),
        format!(
            "internalField uniform ({} 0 {});\n",
            40.0 * a.cos(),
            40.0 * a.sin()
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("system/controlDict"),
        format!(
            "application simpleFoam;\nfunctions\n{{\n    forceCoeffs1\n    {{\n        type            forceCoeffs;\n        liftDir         ({} 0 {});\n        dragDir         ({} 0 {});\n        magUInf         40;\n        lRef            1;\n        Aref            1;\n        CofR            (0.25 0 0);\n    }}\n}}\n",
            -a.sin(),
            a.cos(),
            a.cos(),
            a.sin()
        ),
    )
    .unwrap();
    let out = dir.join("postProcessing/forceCoeffs1/0");
    std::fs::create_dir_all(&out).unwrap();
    let mut text = String::from("# Time Cm Cd Cl Cl(f) Cl(r)\n");
    for i in 1..=60 {
        text.push_str(&format!("{i}\t0\t{cd}\t{cl}\t0\t0\n"));
    }
    std::fs::write(out.join("forceCoeffs.dat"), text).unwrap();
}

/// ORN-C-005: `export-polar` on a folder of finished cases writes polar.csv, polar.json and the
/// `[aero_cfd]` block AVIDES reads, prints one line per file, and exits 0.
#[test]
fn test_export_polar_writes_the_avides_files() {
    let dir = unique_temp_dir("polar");
    for alpha in [0.0, 2.0, 4.0, 6.0] {
        let cl = 0.1 * alpha;
        polar_case(
            &dir.join(format!("a{alpha}")),
            alpha,
            cl,
            0.02 + 0.05 * cl * cl,
        );
    }
    let out = dir.join("polar-out");
    Command::cargo_bin("orion")
        .unwrap()
        .args(["export-polar", dir.to_str().unwrap(), "--out"])
        .arg(&out)
        .assert()
        .code(0)
        .stdout("polar.csv\npolar.json\naero_cfd.toml\n");
    let block: toml::Table = std::fs::read_to_string(out.join("aero_cfd.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let a = block["aero_cfd"].as_table().unwrap();
    assert!((a["cd0"].as_float().unwrap() - 0.02).abs() < 1e-5);
    assert!((a["k1"].as_float().unwrap() - 0.05).abs() < 1e-5);
    let csv = std::fs::read_to_string(out.join("polar.csv")).unwrap();
    assert_eq!(csv.lines().filter(|l| !l.starts_with('#')).count(), 5);
    assert!(csv.contains("# ORION v"), "{csv}");
    // ORN-C-011: polar.json names each point's source files by case-relative path and hash.
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("polar.json")).unwrap()).unwrap();
    assert_eq!(json["producer"]["tool"], "ORION");
    assert!(json["converged"].is_boolean());
    for point in json["points"].as_array().unwrap() {
        let files = point["source_files"].as_array().unwrap();
        assert_eq!(files.len(), 3, "{point}");
        for f in files {
            assert_eq!(f["sha256"].as_str().unwrap().len(), 64, "{f}");
            assert!(!f["path"].as_str().unwrap().contains(dir.to_str().unwrap()));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// MIL-07: cases of projects marked Distribution Statement D with the export-control warning
/// give polar files that all carry both (`#` lines in CSV and TOML, a "marking" list in JSON),
/// and the files still parse. Cases whose projects carry different statements are refused.
#[test]
fn test_mil_07_export_polar_carries_the_projects_marking() {
    use project_store::marking::{Distribution, HandlingMarking, EXPORT_CONTROL_WARNING};
    let dir = unique_temp_dir("polar-marked");
    let marking = HandlingMarking {
        distribution: Some(Distribution::D),
        reason: "Critical Technology".into(),
        date: "13 Dec 2026".into(),
        office: "AFRL/RQ".into(),
        export_control: true,
        cui: false,
    };
    let statement = marking.distribution_text().unwrap();
    for alpha in [0.0, 2.0, 4.0, 6.0] {
        let cl = 0.1 * alpha;
        let name = format!("a{alpha}");
        polar_case(
            &dir.join(format!("{name}.case")),
            alpha,
            cl,
            0.02 + 0.05 * cl * cl,
        );
        marking.save(&dir, &name).unwrap();
    }
    let out = dir.join("polar-out");
    Command::cargo_bin("orion")
        .unwrap()
        .args(["export-polar", dir.to_str().unwrap(), "--out"])
        .arg(&out)
        .assert()
        .code(0)
        .stdout("polar.csv\npolar.json\naero_cfd.toml\n");
    for file in ["polar.csv", "polar.json", "aero_cfd.toml"] {
        let text = std::fs::read_to_string(out.join(file)).unwrap();
        assert!(text.contains(&statement), "{file}: {text}");
        assert!(text.contains(EXPORT_CONTROL_WARNING), "{file}: {text}");
    }
    let toml_text = std::fs::read_to_string(out.join("aero_cfd.toml")).unwrap();
    assert!(toml_text.parse::<toml::Table>().is_ok());
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("polar.json")).unwrap()).unwrap();
    assert_eq!(json["marking"][0].as_str(), Some(statement.as_str()));
    let csv = std::fs::read_to_string(out.join("polar.csv")).unwrap();
    assert_eq!(csv.lines().filter(|l| !l.starts_with('#')).count(), 5);

    // One case's project released for public release: the statements differ, nothing written.
    HandlingMarking {
        distribution: Some(Distribution::A),
        ..Default::default()
    }
    .save(&dir, "a0")
    .unwrap();
    let out2 = dir.join("polar-out-2");
    Command::cargo_bin("orion")
        .unwrap()
        .args(["export-polar", dir.to_str().unwrap(), "--out"])
        .arg(&out2)
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "different distribution statements",
        ));
    assert!(!out2.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// ORN-C-005: a case that cannot be read fails the export with exit 1, names the case on stderr,
/// and writes nothing.
#[test]
fn test_export_polar_unreadable_case_exits_1_and_writes_nothing() {
    let dir = unique_temp_dir("polar-bad");
    polar_case(&dir.join("good"), 2.0, 0.2, 0.02);
    std::fs::create_dir_all(dir.join("bad/system")).unwrap();
    std::fs::write(
        dir.join("bad/system/controlDict"),
        "application simpleFoam;\n",
    )
    .unwrap();
    let out = dir.join("polar-out");
    Command::cargo_bin("orion")
        .unwrap()
        .args(["export-polar"])
        .arg(dir.join("good"))
        .arg(dir.join("bad"))
        .arg("--out")
        .arg(&out)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("case 'bad'"));
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// TOR-06-CGM1u0g (headless): Given a project file that marks its mesh out of date because
/// change #4 was suppressed, When the Tool is Run with 'run-script sweep.toml --headless', Then
/// no case starts, the exit code is exactly 1, and stderr names change #4 and the next action —
/// the same text the GUI's refused Run shows. A project whose mesh is current runs as before.
#[test]
fn test_tor_06_cgm1u0g_headless_run_is_refused_on_an_out_of_date_mesh() {
    use app::mesh_currency::{HowChanged, OutOfDate};
    use app::project_state::ProjectState;

    let (folder, sweep_path) = sweep_folder("cgm1u0g", 2, 1);
    let project_file = folder.join("project").join("Wing Study.orion.json");
    let mut state = ProjectState::default();
    state.mesh.out_of_date =
        Some(OutOfDate::new(4, "Domain upstream (chords)").with_how(HowChanged::Suppressed));
    std::fs::write(&project_file, serde_json::to_string(&state).unwrap()).unwrap();

    Command::cargo_bin("orion")
        .unwrap()
        .args([
            "run-script",
            sweep_path.to_str().unwrap(),
            "--headless",
            "--stub-backend",
        ])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("change #4"))
        .stderr(predicate::str::contains(
            "click \"Mesh\" on the Mesh Workspace (S-02)",
        ));
    assert!(
        !folder.join("sweep-variants").exists(),
        "a refused run writes nothing"
    );

    // The mesh is current again: the sweep goes ahead (the stub's first case fails: exit 1 with
    // its own message, and variants written).
    state.mesh.out_of_date = None;
    std::fs::write(&project_file, serde_json::to_string(&state).unwrap()).unwrap();
    let output = run_stub_sweep(&sweep_path);
    assert!(folder.join("sweep-variants").exists());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("out of date"));
    let _ = std::fs::remove_dir_all(&folder);
}

/// INT-13: `merge-studies` writes one table with no duplicate rows and prints the outcome (exit
/// 0); a file that is not a results table is refused with exit 1 and nothing written; a missing
/// `--out` is an invalid invocation (exit 2).
#[test]
fn test_int_13_merge_studies_writes_one_table() {
    let dir = unique_temp_dir("merge-studies");
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("wing-a.csv");
    let b = dir.join("wing-b.csv");
    std::fs::write(
        &a,
        "case,settings,alpha,time,Cd,Cl,status\n\
         case-001,alpha = 0,0,500,0.02,0.0,ok\n\
         case-002,alpha = 4,4,500,0.022,0.45,ok\n",
    )
    .unwrap();
    std::fs::write(
        &b,
        "case,settings,alpha,time,Cd,Cl,status\n\
         case-001,alpha = 4,4.0,600,0.0221,0.451,ok\n\
         case-002,alpha = 8,8,600,0.03,0.88,ok\n",
    )
    .unwrap();
    let out = dir.join("merged.csv");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("merge-studies")
        .arg(&a)
        .arg(&b)
        .arg("--out")
        .arg(&out)
        .assert()
        .code(0)
        .stdout("Merged 3 rows into merged.csv; 1 duplicate row was left out.\n");
    let text = std::fs::read_to_string(&out).unwrap();
    assert_eq!(
        text,
        "study,case,settings,alpha,time,Cd,Cl,Cd uncertainty,Cl uncertainty,status\n\
         wing-a,case-001,alpha = 0,0,500,0.02,0.0,unquantified,unquantified,ok\n\
         wing-b,case-001,alpha = 4,4.0,600,0.0221,0.451,unquantified,unquantified,ok\n\
         wing-b,case-002,alpha = 8,8,600,0.03,0.88,unquantified,unquantified,ok\n"
    );
    let bad = dir.join("notes.csv");
    std::fs::write(&bad, "hello\n").unwrap();
    let out2 = dir.join("merged2.csv");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("merge-studies")
        .arg(&a)
        .arg(&bad)
        .arg("--out")
        .arg(&out2)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("notes.csv"));
    assert!(!out2.exists());
    Command::cargo_bin("orion")
        .unwrap()
        .arg("merge-studies")
        .arg(&a)
        .arg(&b)
        .assert()
        .code(2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A study folder of `n` cases (`case-NNN/study_case.json` and a `forceCoeffs` file in the
/// solver's own format) whose Cl is `lift(alpha)`.
fn write_lift_study(dir: &Path, alphas: &[f64], lift: &dyn Fn(f64) -> f64) {
    for (i, alpha) in alphas.iter().enumerate() {
        let case = dir.join(format!("case-{:03}", i + 1));
        std::fs::create_dir_all(case.join("postProcessing/forceCoeffs1/0")).unwrap();
        std::fs::write(
            case.join("study_case.json"),
            format!(
                "{{\"case\": {n}, \"folder\": \"case-{n:03}\", \"label\": \"alpha = {alpha}\", \
                 \"parameters\": {{\"alpha\": {alpha}}}}}",
                n = i + 1
            ),
        )
        .unwrap();
        std::fs::write(
            case.join("postProcessing/forceCoeffs1/0/coefficient.dat"),
            format!(
                "# Force coefficients\n# Time\tCd\tCl\n100\t0.02\t{}\n",
                lift(*alpha)
            ),
        )
        .unwrap();
    }
}

/// NUM-11: `lhs-design` writes one row per sample with every sample inside its range, the same
/// seed gives the same file, a bad range is refused (exit 1, nothing written), and a missing
/// `--var` is an invalid invocation (exit 2). `propagate-uncertainty` gives the mean and
/// variance of a study's coefficient.
#[test]
fn test_num_11_lhs_design_and_propagate_uncertainty() {
    let dir = unique_temp_dir("num11");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("design.csv");
    let make = |out: &Path| {
        Command::cargo_bin("orion")
            .unwrap()
            .args([
                "lhs-design",
                "--var",
                "alpha=-2:8",
                "--var",
                "speed=normal:40:2",
            ])
            .args(["--samples", "20", "--seed", "5", "--out"])
            .arg(out)
            .assert()
    };
    make(&out)
        .code(0)
        .stdout(predicates::str::contains("20 samples over 2 parameters"));
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.starts_with("sample,alpha,speed\n"));
    assert_eq!(text.lines().count(), 21);
    for line in text.lines().skip(1) {
        let alpha: f64 = line.split(',').nth(1).unwrap().parse().unwrap();
        assert!((-2.0..=8.0).contains(&alpha));
    }
    let again = dir.join("again.csv");
    make(&again).code(0);
    assert_eq!(text, std::fs::read_to_string(&again).unwrap());
    let bad = dir.join("bad.csv");
    Command::cargo_bin("orion")
        .unwrap()
        .args(["lhs-design", "--var", "alpha=8:-2", "--out"])
        .arg(&bad)
        .assert()
        .code(1)
        .stderr(predicates::str::contains("lowest value below its highest"));
    assert!(!bad.exists());
    Command::cargo_bin("orion")
        .unwrap()
        .args(["lhs-design", "--out"])
        .arg(&bad)
        .assert()
        .code(2);

    let study = dir.join("wing.study");
    write_lift_study(&study, &[0.0, 2.0, 4.0, 6.0], &|a| 0.1 * a);
    Command::cargo_bin("orion")
        .unwrap()
        .arg("propagate-uncertainty")
        .arg(&study)
        .args(["--coefficient", "Cl"])
        .assert()
        .code(0)
        .stdout("Cl: mean 0.3, variance 0.066667, standard deviation 0.258199 over 4 samples\n");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("propagate-uncertainty")
        .arg(&study)
        .args(["--coefficient", "Cx"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains(
            "Choose one of them with --coefficient",
        ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// INT-14: `surrogate` prints the model error and the value at a point, flags an extrapolation,
/// and writes the table; a study with no varied parameter is refused with the next action.
#[test]
fn test_int_14_surrogate_command() {
    let dir = unique_temp_dir("int14");
    std::fs::create_dir_all(&dir).unwrap();
    let study = dir.join("wing.study");
    let alphas = [0.0, 1.5, 3.0, 4.5, 6.0, 7.5, 9.0];
    write_lift_study(&study, &alphas, &|a| 0.2 + 0.1 * a);
    let table = dir.join("table.csv");
    let out = Command::cargo_bin("orion")
        .unwrap()
        .arg("surrogate")
        .arg(&study)
        .args(["--coefficient", "Cl", "--at", "alpha=2.2", "--table"])
        .arg(&table)
        .assert()
        .code(0)
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.contains("Surrogate of Cl over alpha from 7 cases"),
        "{text}"
    );
    assert!(text.contains("Cl at alpha 2.2 = 0.42"), "{text}");
    let csv = std::fs::read_to_string(&table).unwrap();
    assert!(csv.starts_with("alpha,result,leave_one_out_error\n"));
    assert_eq!(csv.lines().count(), 8);
    Command::cargo_bin("orion")
        .unwrap()
        .arg("surrogate")
        .arg(&study)
        .args(["--coefficient", "Cl", "--at", "alpha=20"])
        .assert()
        .code(0)
        .stdout(predicates::str::contains("an extrapolation"));
    let flat = dir.join("flat.study");
    write_lift_study(&flat, &[2.0, 2.0, 2.0], &|a| a);
    Command::cargo_bin("orion")
        .unwrap()
        .arg("surrogate")
        .arg(&flat)
        .args(["--coefficient", "Cl"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("Vary a parameter in the study"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// INT-12: `optimize` runs the evaluator program exactly `--evals` times and finds the minimum
/// of the reference objective with the built-in search and with an external optimizer program;
/// a failing evaluator is exit 1 with the next action.
#[cfg(unix)]
#[test]
fn test_int_12_optimize_command() {
    let dir = unique_temp_dir("int12");
    std::fs::create_dir_all(&dir).unwrap();
    let evaluator = dir.join("evaluator.sh");
    let counter = dir.join("calls.txt");
    std::fs::write(
        &evaluator,
        format!(
            "#!/bin/sh\necho x >> {}\nfor a in \"$@\"; do case $a in alpha=*) al=${{a#alpha=}};; \
             flap=*) fl=${{a#flap=}};; esac; done\nawk -v a=$al -v f=$fl 'BEGIN {{ print 2 + (a - 1.5)^2 \
             + 0.5 * (f + 3)^2 + 0.3 * (a - 1.5) * (f + 3) }}'\n",
            counter.display()
        ),
    )
    .unwrap();
    let args = |extra: &[&str]| {
        let mut c = Command::cargo_bin("orion").unwrap();
        c.args(["optimize", "--var", "alpha=-5:5", "--var", "flap=-10:10"])
            .args(["--evaluator", "sh", "--evaluator-arg"])
            .arg(&evaluator)
            .args(["--evals", "20"])
            .args(extra);
        c
    };
    let out = args(&[]).assert().code(0).get_output().stdout.clone();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("evaluation,alpha,flap,objective\n"));
    assert_eq!(
        std::fs::read_to_string(&counter).unwrap().lines().count(),
        20
    );
    let best: Vec<f64> = text
        .lines()
        .last()
        .unwrap()
        .split(',')
        .skip(1)
        .map(|v| v.parse().unwrap())
        .collect();
    assert!(
        (best[0] - 1.5).abs() < 0.15 && (best[1] + 3.0).abs() < 0.15,
        "{best:?}"
    );

    // An external optimizer: a shell script that tries three alphas and ends.
    std::fs::remove_file(&counter).unwrap();
    let tool = dir.join("tool.sh");
    std::fs::write(
        &tool,
        "read hello\nfor a in 0 1.5 3; do printf '{\"evaluate\":{\"alpha\":%s,\"flap\":-3}}\\n' $a; \
         read r; done\nprintf '{\"done\":{}}\\n'\n",
    )
    .unwrap();
    let out = args(&["--tool", "sh", "--tool-arg"])
        .arg(&tool)
        .assert()
        .code(0)
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(
        std::fs::read_to_string(&counter).unwrap().lines().count(),
        3
    );
    assert!(
        text.lines().last().unwrap().starts_with("best,1.5,-3,"),
        "{text}"
    );

    Command::cargo_bin("orion")
        .unwrap()
        .args(["optimize", "--var", "alpha=-5:5", "--evaluator", "false"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains(
            "Run it by hand with the same arguments",
        ));
    Command::cargo_bin("orion")
        .unwrap()
        .args(["optimize", "--evaluator", "sh"])
        .assert()
        .code(2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// PRJ-10 and PRJ-11: `note` puts a note and tags on a project, a study case and a run (each
/// command is its own process, so they survive a restart), `search` finds them by tag, by a word
/// in the note, by solver and by kind, and a bad tag, target or date is exit 1 with the fix.
#[test]
fn test_prj_10_11_note_and_search_commands() {
    let dir = unique_temp_dir("prj1011");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Wing Study.orion.json"), "{}").unwrap();
    std::fs::write(dir.join("Pipe Flow.orion.json"), "{}").unwrap();
    for (name, solver) in [("Wing Study", "simpleFoam"), ("Pipe Flow", "pimpleFoam")] {
        let system = dir.join(format!("{name}.case/system"));
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(
            system.join("controlDict"),
            format!("application {solver};\n"),
        )
        .unwrap();
    }
    let study = dir.join("Wing Study.study");
    write_lift_study(&study, &[0.0, 4.0, 8.0], &|a| 0.1 * a);
    let note = |args: &[&str]| {
        let mut c = Command::cargo_bin("orion").unwrap();
        c.arg("note").arg(&dir).arg("Wing Study").args(args);
        c
    };
    note(&["--text", "Stall near the flap hinge", "--add-tag", "review"])
        .assert()
        .code(0)
        .stdout("project: tags [review]; note: Stall near the flap hinge\n");
    note(&[
        "--on",
        "case:case-002",
        "--add-tag",
        "Stall",
        "--add-tag",
        "alpha4",
    ])
    .assert()
    .code(0)
    .stdout(predicates::str::contains("tags [Stall, alpha4]"));
    note(&["--on", "run:run-1", "--text", "first converged run"])
        .assert()
        .code(0);
    // Shown by a later process.
    note(&["--on", "case:case-002"])
        .assert()
        .code(0)
        .stdout("case:case-002: tags [Stall, alpha4]; note: (none)\n");

    let search = |args: &[&str]| {
        let mut c = Command::cargo_bin("orion").unwrap();
        c.arg("search").arg(&dir).args(args);
        String::from_utf8(c.assert().code(0).get_output().stdout.clone()).unwrap()
    };
    let by_tag = search(&["--tag", "stall"]);
    assert!(by_tag.contains("case\tWing Study\tcase-002\t"), "{by_tag}");
    assert!(by_tag.ends_with("1 match\n"), "{by_tag}");
    let by_word = search(&["--text", "hinge"]);
    assert!(
        by_word.contains("project\tWing Study\tWing Study\t"),
        "{by_word}"
    );
    assert!(by_word.contains("simpleFoam"), "{by_word}");
    let by_solver = search(&["--solver", "pimpleFoam", "--kind", "project"]);
    assert!(
        by_solver.contains("Pipe Flow") && by_solver.ends_with("1 match\n"),
        "{by_solver}"
    );
    let none = search(&["--tag", "no-such-tag"]);
    assert_eq!(none, "0 matches\n");
    let all_cases = search(&["--kind", "case"]);
    assert!(all_cases.ends_with("3 matches\n"), "{all_cases}");

    note(&["--add-tag", "a,b"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("cannot contain a comma"));
    note(&["--on", "flap"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("Use project, case:<folder>"));
    note(&["--remove-tag", "missing"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("has no tag 'missing'"));
    Command::cargo_bin("orion")
        .unwrap()
        .arg("note")
        .arg(&dir)
        .arg("No Such Project")
        .assert()
        .code(1)
        .stderr(predicates::str::contains("There is no project"));
    Command::cargo_bin("orion")
        .unwrap()
        .arg("search")
        .arg(&dir)
        .args(["--since", "yesterday"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("YYYY-MM-DD"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Number of cells (and of `wing` faces) of the strip mesh `write_strip_mesh` writes.
const STRIP_CELLS: usize = 20;

/// A strip mesh of `STRIP_CELLS` hex cells stacked along y (each 0.5 x 0.1 x 1 m), its bottom
/// (z = 0) faces the wall patch `wing` (area 0.05 m2, normal out of the fluid -z), every other
/// boundary face one `type patch` patch `rest`; and a result time `2` with p = 100 + cell
/// index (kinematic, m2/s2) and a uniform U.
fn write_strip_mesh(dir: &Path) {
    let n = STRIP_CELLS;
    let (dx, dy) = (0.5, 0.1);
    let pt = |i: usize, j: usize, k: usize| i + 2 * (j + (n + 1) * k);
    let mut points = String::new();
    for k in 0..2 {
        for j in 0..=n {
            for i in 0..2 {
                points += &format!("({} {} {})\n", i as f64 * dx, j as f64 * dy, k as f64);
            }
        }
    }
    // (vertices, owner, neighbour)
    let quad = |a: [usize; 4]| format!("4({} {} {} {})", a[0], a[1], a[2], a[3]);
    let mut internal = Vec::new();
    for j in 1..n {
        internal.push((
            quad([pt(0, j, 0), pt(1, j, 0), pt(1, j, 1), pt(0, j, 1)]),
            j - 1,
            j,
        ));
    }
    let mut wing = Vec::new();
    for j in 0..n {
        wing.push((
            quad([pt(0, j, 0), pt(0, j + 1, 0), pt(1, j + 1, 0), pt(1, j, 0)]),
            j,
        ));
    }
    let mut rest = Vec::new();
    for j in 0..n {
        rest.push((
            quad([pt(0, j, 1), pt(1, j, 1), pt(1, j + 1, 1), pt(0, j + 1, 1)]),
            j,
        ));
        rest.push((
            quad([pt(0, j, 0), pt(0, j, 1), pt(0, j + 1, 1), pt(0, j + 1, 0)]),
            j,
        ));
        rest.push((
            quad([pt(1, j, 0), pt(1, j + 1, 0), pt(1, j + 1, 1), pt(1, j, 1)]),
            j,
        ));
    }
    rest.push((
        quad([pt(0, 0, 0), pt(1, 0, 0), pt(1, 0, 1), pt(0, 0, 1)]),
        0,
    ));
    rest.push((
        quad([pt(0, n, 0), pt(0, n, 1), pt(1, n, 1), pt(1, n, 0)]),
        n - 1,
    ));
    let header = |class: &str, object: &str, note: &str| {
        format!("FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    {note}object {object};\n}}\n")
    };
    let mut faces = String::new();
    let mut owner = String::new();
    let mut neighbour = String::new();
    for (f, o, nb) in &internal {
        faces += &format!("{f}\n");
        owner += &format!("{o}\n");
        neighbour += &format!("{nb}\n");
    }
    for (f, o) in wing.iter().chain(rest.iter()) {
        faces += &format!("{f}\n");
        owner += &format!("{o}\n");
    }
    let n_faces = internal.len() + wing.len() + rest.len();
    let write = |rel: &str, text: String| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    write(
        "constant/polyMesh/points",
        format!(
            "{}{}\n(\n{points})\n",
            header("vectorField", "points", ""),
            2 * (n + 1) * 2
        ),
    );
    write(
        "constant/polyMesh/faces",
        format!(
            "{}{n_faces}\n(\n{faces})\n",
            header("faceList", "faces", "")
        ),
    );
    let note = format!(
        "note \"nPoints:{} nCells:{n} nFaces:{n_faces} nInternalFaces:{}\";\n    ",
        2 * (n + 1) * 2,
        internal.len()
    );
    write(
        "constant/polyMesh/owner",
        format!(
            "{}{n_faces}\n(\n{owner})\n",
            header("labelList", "owner", &note)
        ),
    );
    write(
        "constant/polyMesh/neighbour",
        format!(
            "{}{}\n(\n{neighbour})\n",
            header("labelList", "neighbour", &note),
            internal.len()
        ),
    );
    write(
        "constant/polyMesh/boundary",
        format!(
            "{}2\n(\n    wing\n    {{\n        type wall;\n        nFaces {};\n        startFace {};\n    }}\n    rest\n    {{\n        type patch;\n        nFaces {};\n        startFace {};\n    }}\n)\n",
            header("polyBoundaryMesh", "boundary", ""),
            wing.len(),
            internal.len(),
            rest.len(),
            internal.len() + wing.len(),
        ),
    );
    let p_values: String = (0..n).map(|j| format!("{}\n", 100 + j)).collect();
    write(
        "2/p",
        format!("{}dimensions [0 2 -2 0 0 0 0];\ninternalField nonuniform List<scalar>\n{n}\n(\n{p_values})\n;\nboundaryField\n{{\n    wing {{ type zeroGradient; }}\n}}\n", header("volScalarField", "p", "")),
    );
    write(
        "2/U",
        format!("{}dimensions [0 1 -1 0 0 0 0];\ninternalField uniform (40 0 0);\nboundaryField\n{{\n    wing {{ type noSlip; }}\n}}\n", header("volVectorField", "U", "")),
    );
}

/// The `Fz` the strip mesh's pressure gives with rhoInf 1.2: `-1.2 * 0.05 * sum(p)`.
fn strip_mesh_lift() -> f64 {
    -1.2 * 0.05 * (0..STRIP_CELLS).map(|j| 100.0 + j as f64).sum::<f64>()
}

/// A finished OpenFOAM 11 case with forces (combined `forces.dat`) on `wing` and forceCoeffs,
/// as ORION writes them: wall patch `wing`, rhoInf 1.2, CofR (0.25 0 0), a solver log naming 11.
fn alder_case(dir: &Path, with_coeffs: bool) {
    let write = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let coeffs = if with_coeffs {
        "    forceCoeffs1\n    {\n        type            forceCoeffs;\n        patches         (wing);\n        rho             rhoInf;\n        rhoInf          1.2;\n        liftDir         (0 0 1);\n        dragDir         (1 0 0);\n        pitchAxis       (0 1 0);\n        magUInf         40;\n        lRef            1.5;\n        Aref            2;\n        CofR            (0.25 0 0);\n    }\n"
    } else {
        ""
    };
    write(
        "system/controlDict",
        &format!("application simpleFoam;\nfunctions\n{{\n    wing_forces\n    {{\n        type            forces;\n        patches         (wing);\n        rho             rhoInf;\n        rhoInf          1.2;\n        CofR            (0.25 0 0);\n    }}\n{coeffs}}}\n"),
    );
    write(
        "0/p",
        "dimensions      [0 2 -2 0 0 0 0];\ninternalField uniform 0;\n",
    );
    write("log.simpleFoam", "Build  : 11-abc\nExec   : simpleFoam\n");
    write(
        "postProcessing/wing_forces/0/forces.dat",
        "# Time forces(pressure viscous) moments(pressure viscous)\n1 ((1 0 10) (0.1 0 0)) ((0 -1 0) (0 -0.01 0))\n2 ((2 0 20) (0.2 0 0)) ((0 -2 0) (0 -0.02 0))\n",
    );
    write(
        "postProcessing/forceCoeffs1/0/forceCoeffs.dat",
        "# Time Cm Cd Cl Cl(f) Cl(r)\n1\t-0.05\t0.03\t0.3\t0\t0\n2\t-0.04\t0.02\t0.4\t0\t0\n",
    );
    write_strip_mesh(dir);
}

fn sha256_hex(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// ORN-C-008 / ORN-C-011: `export-alder` writes the orion-to-alder exchange: schema 0.1, ORION
/// and OpenFOAM identity, frame, references, per-patch and total forces, the last coefficients,
/// and the SHA-256 of each source `.dat` file.
#[test]
fn test_export_alder_writes_the_exchange_with_provenance_hashes() {
    let dir = unique_temp_dir("alder");
    let case = dir.join("wingcase");
    alder_case(&case, true);
    let out = dir.join("sub/aero.toml");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-alder")
        .arg(&case)
        .arg("--out")
        .arg(&out)
        .assert()
        .success()
        .stdout("aero.toml\n");
    let doc: toml::Table = std::fs::read_to_string(&out).unwrap().parse().unwrap();
    assert_eq!(doc["schema_version"].as_str(), Some("0.1"));
    let producer = doc["producer"].as_table().unwrap();
    assert_eq!(producer["tool"].as_str(), Some("ORION"));
    assert_eq!(
        producer["tool_version"].as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(producer["openfoam_flavour"].as_str(), Some("openfoam_org"));
    assert_eq!(producer["openfoam_version"].as_str(), Some("11-abc"));
    let c = doc["case"].as_table().unwrap();
    assert_eq!(c["name"].as_str(), Some("wingcase"));
    assert_eq!(c["solver"].as_str(), Some("simpleFoam"));
    assert_eq!(c["result_time"].as_float(), Some(2.0));
    assert_eq!(
        c["converged"].as_bool(),
        Some(false),
        "2 samples cannot settle"
    );
    let r = doc["reference"].as_table().unwrap();
    assert_eq!(r["area_m2"].as_float(), Some(2.0));
    assert_eq!(r["length_m"].as_float(), Some(1.5));
    assert_eq!(r["speed_ms"].as_float(), Some(40.0));
    assert_eq!(r["density_kgm3"].as_float(), Some(1.2));
    let f = doc["frame"].as_table().unwrap();
    for key in ["lift_dir", "drag_dir", "pitch_axis", "centre_of_rotation_m"] {
        assert_eq!(f[key].as_array().unwrap().len(), 3, "{key}");
    }
    let k = doc["coefficients"].as_table().unwrap();
    assert_eq!(k["cl"].as_float(), Some(0.4));
    assert_eq!(k["cd"].as_float(), Some(0.02));
    assert_eq!(k["cm_pitch"].as_float(), Some(-0.04));
    let forces = doc["forces"].as_array().unwrap();
    let patches: Vec<&str> = forces
        .iter()
        .map(|f| f["patch"].as_str().unwrap())
        .collect();
    assert_eq!(patches, ["wing", "__total__"]);
    assert_eq!(
        forces[0]["force_pressure_n"].as_array().unwrap()[2].as_float(),
        Some(20.0)
    );
    // ORN-C-009: the sectional loads, 20 strips along y, filed under the patch name.
    let sl = doc["sectional_loads"].as_array().unwrap();
    assert_eq!(sl.len(), 1);
    let sl = sl[0].as_table().unwrap();
    assert_eq!(sl["surface"].as_str(), Some("wing"));
    let eta: Vec<f64> = sl["eta"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_float().unwrap())
        .collect();
    assert_eq!(eta.len(), 20);
    assert!(eta.windows(2).all(|w| w[1] > w[0]) && eta[0] > 0.0 && eta[19] < 1.0);
    let n_prime: Vec<f64> = sl["normal_force_per_span_n_m"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_float().unwrap())
        .collect();
    assert_eq!(sl["moment_per_span_nm_m"].as_array().unwrap().len(), 20);
    assert_eq!(sl["axis_frac_chord"].as_float(), Some(0.25));
    // The face centres span y = 0.05..1.95 m, so each of the 20 strips is 0.095 m wide.
    let integrated = sl["integrated_normal_force_n"].as_float().unwrap();
    assert!(
        (integrated - strip_mesh_lift()).abs() < 1e-9 * strip_mesh_lift().abs(),
        "{integrated}"
    );
    let width = (1.95 - 0.05) / 20.0;
    let sum: f64 = n_prime.iter().map(|n| n * width).sum();
    assert!((sum - integrated).abs() < 1e-9 * integrated.abs());
    // `--sections` and `--surface` change the file.
    let out2 = dir.join("aero10.toml");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-alder")
        .arg(&case)
        .arg("--out")
        .arg(&out2)
        .args(["--sections", "10", "--surface", "main_wing"])
        .assert()
        .success();
    let doc2: toml::Table = std::fs::read_to_string(&out2).unwrap().parse().unwrap();
    let sl2 = doc2["sectional_loads"][0].as_table().unwrap();
    assert_eq!(sl2["surface"].as_str(), Some("main_wing"));
    assert_eq!(sl2["eta"].as_array().unwrap().len(), 10);
    // Each source file's hash is that file's SHA-256.
    let prov = doc["provenance"].as_array().unwrap();
    for (rel, covers) in [
        ("postProcessing/wing_forces/0/forces.dat", "forces (wing)"),
        (
            "postProcessing/forceCoeffs1/0/forceCoeffs.dat",
            "coefficients",
        ),
        ("system/controlDict", "reference and frame"),
    ] {
        let entry = prov
            .iter()
            .find(|p| p["source_file"].as_str() == Some(rel))
            .unwrap_or_else(|| panic!("no provenance for {rel}"));
        assert_eq!(entry["covers"].as_str(), Some(covers));
        assert_eq!(entry["basis"].as_str(), Some("computed"));
        assert_eq!(
            entry["source_file_sha256"].as_str().unwrap(),
            sha256_hex(&case.join(rel)),
            "{rel}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// ORN-C-008: a case with no forceCoeffs object exits 1, names what is missing and how to add
/// it, shows no full path, and writes nothing.
#[test]
fn test_export_alder_without_force_coeffs_exits_1_and_writes_nothing() {
    let dir = unique_temp_dir("alder-missing");
    let case = dir.join("c");
    alder_case(&case, false);
    let out = dir.join("aero.toml");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-alder")
        .arg(&case)
        .arg("--out")
        .arg(&out)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("no forceCoeffs function object"))
        .stderr(predicate::str::contains("Case Setup"))
        .stderr(predicate::str::contains("Nothing was exported."))
        .stderr(predicate::str::contains(dir.to_str().unwrap()).not());
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// ORN-C-008: bad flags and a missing --out exit 2.
#[test]
fn test_export_alder_invalid_invocation_exits_2() {
    let dir = unique_temp_dir("alder-bad-flags");
    alder_case(&dir, true);
    for args in [
        vec!["export-alder"],
        vec!["export-alder", dir.to_str().unwrap()],
        vec![
            "export-alder",
            dir.to_str().unwrap(),
            "--out",
            "x.toml",
            "--time",
            "5",
        ],
        vec![
            "export-alder",
            dir.to_str().unwrap(),
            "--out",
            "x.toml",
            "--bogus",
        ],
    ] {
        Command::cargo_bin("orion")
            .unwrap()
            .args(&args)
            .assert()
            .code(2)
            .stdout("");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADV-27 / MIL-11: `export-loads` writes the face CSV and, next to it, `<stem>-sections.csv`,
/// each headed by the load-case label, the flight condition and the units; the face forces and
/// the 20 strips both add up to the analytic force.
#[test]
fn test_export_loads_writes_face_and_section_csv_that_add_up() {
    let dir = unique_temp_dir("loads");
    let case = dir.join("wingcase");
    alder_case(&case, true);
    let out = dir.join("sub/loads.csv");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-loads")
        .arg(&case)
        .arg("--out")
        .arg(&out)
        .args(["--label", "cruise-1g"])
        .assert()
        .success()
        .stdout("loads.csv\nloads-sections.csv\n");
    let faces = std::fs::read_to_string(&out).unwrap();
    let sections = std::fs::read_to_string(dir.join("sub/loads-sections.csv")).unwrap();
    for text in [&faces, &sections] {
        assert!(text.contains("# load case: cruise-1g"), "{text}");
        assert!(
            text.contains("# flight condition: rho 1.2e0 kg/m3, U 4e1 m/s"),
            "{text}"
        );
        assert!(text.contains("# forces: PRESSURE ONLY"), "{text}");
        assert!(text.contains("body axes are the case frame"), "{text}");
    }
    assert!(faces.contains("SI units"));
    // ORN-C-011: tool, version, OpenFOAM identity, converged flag and each source file's hash.
    for text in [&faces, &sections] {
        assert!(
            text.contains(&format!(
                "# ORION v{} surface loads",
                env!("CARGO_PKG_VERSION")
            )),
            "{text}"
        );
        assert!(text.contains("# openfoam: "), "{text}");
        assert!(text.contains("# converged: "), "{text}");
        for covers in ["pressure", "mesh", "references"] {
            let line = text
                .lines()
                .find(|l| l.starts_with(&format!("# source {covers}: ")))
                .unwrap_or_else(|| panic!("no {covers} source in {text}"));
            let hash = line.rsplit(" sha256 ").next().unwrap();
            assert_eq!(hash.len(), 64, "{line}");
        }
        assert!(text.contains("# source references: system/controlDict sha256 "));
        assert!(
            !text.contains(dir.to_str().unwrap()),
            "full path leaked: {text}"
        );
    }
    let rows = |text: &str, header: &str| -> Vec<Vec<f64>> {
        let mut lines = text.lines().filter(|l| !l.starts_with('#'));
        assert_eq!(
            lines
                .next()
                .unwrap()
                .split(',')
                .collect::<Vec<_>>()
                .join(","),
            header
        );
        lines
            .map(|l| l.split(',').filter_map(|c| c.parse::<f64>().ok()).collect())
            .collect()
    };
    let face_rows = rows(&faces, "face,patch,x,y,z,ax,ay,az,p,fx,fy,fz");
    assert_eq!(face_rows.len(), STRIP_CELLS);
    let fz: f64 = face_rows.iter().map(|r| r[r.len() - 1]).sum();
    assert!(
        (fz - strip_mesh_lift()).abs() < 1e-9 * strip_mesh_lift().abs(),
        "{fz}"
    );
    // p in the file is Pa: kinematic 100 times rhoInf 1.2.
    assert!((face_rows[0][face_rows[0].len() - 4] - 120.0).abs() < 1e-9);
    let section_rows = rows(
        &sections,
        "section,axis_min_m,axis_max_m,station_m,width_m,faces,fx,fy,fz,mx,my,mz,normal_force_per_m,chord_m",
    );
    assert_eq!(section_rows.len(), 20);
    let sz: f64 = section_rows.iter().map(|r| r[8]).sum();
    assert!((sz - fz).abs() < 1e-12 * fz.abs(), "{sz} vs {fz}");
    // n' = Fz / width with lift dir +z; the strip width is 0.095 m.
    assert!((section_rows[0][12] - section_rows[0][8] / 0.095).abs() < 1e-9);
    assert!(!dir.join("sub").read_dir().unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("tmp")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADV-27: a missing value or an unknown patch exits 1 naming the fix, with no full path and
/// nothing written; bad flags exit 2.
#[test]
fn test_export_loads_exit_codes_and_messages() {
    let dir = unique_temp_dir("loads-errors");
    let case = dir.join("c");
    alder_case(&case, true);
    let out = dir.join("l.csv");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-loads")
        .arg(&case)
        .arg("--out")
        .arg(&out)
        .args(["--patches", "nope"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("'nope' is not a wall patch"))
        .stderr(predicate::str::contains("--patches"))
        .stderr(predicate::str::contains("Nothing was exported."))
        .stderr(predicate::str::contains(dir.to_str().unwrap()).not());
    let bare = dir.join("bare");
    alder_case(&bare, false);
    Command::cargo_bin("orion")
        .unwrap()
        .arg("export-loads")
        .arg(&bare)
        .arg("--out")
        .arg(&out)
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no forceCoeffs function object"));
    assert!(!out.exists());
    assert!(!dir.join("l-sections.csv").exists());
    for args in [
        vec!["export-loads"],
        vec!["export-loads", case.to_str().unwrap()],
        vec![
            "export-loads",
            case.to_str().unwrap(),
            "--out",
            "x.csv",
            "--axis",
            "w",
        ],
        vec![
            "export-loads",
            case.to_str().unwrap(),
            "--out",
            "x.csv",
            "--sections",
            "0",
        ],
        vec![
            "export-loads",
            case.to_str().unwrap(),
            "--out",
            "x.csv",
            "--bogus",
        ],
    ] {
        Command::cargo_bin("orion")
            .unwrap()
            .args(&args)
            .assert()
            .code(2)
            .stdout("");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// PST-10: `orion spectrum` on a probes output holding a 50 Hz test signal (two restarts'
/// start-time folders, OpenFOAM's file layout) writes the spectrum CSV and reports a peak at
/// 50 Hz within 1 percent; a missing probe exits 2 and a case without probes exits 1, each
/// writing nothing.
#[test]
fn test_pst_10_spectrum_of_a_50_hz_probe_signal() {
    let dir = unique_temp_dir("spectrum");
    let set = dir.join("case/postProcessing/probes");
    let header = "# Probe 0 (0.1 0 0)\n#     Probe 0\n#      Time\n";
    // The second run restarted at 0.15 s and wrote 0.15 again: the overlap is read once.
    for (start, range) in [("0", 0..200), ("0.15", 150..400)] {
        let (mut p, mut u) = (header.to_string(), header.to_string());
        for i in range {
            let t = i as f64 * 1e-3;
            let s = (2.0 * std::f64::consts::PI * 50.0 * t).sin();
            p.push_str(&format!("{t:e} {}\n", 100.0 + 3.0 * s));
            u.push_str(&format!("{t:e} ({s} 0 0)\n"));
        }
        std::fs::create_dir_all(set.join(start)).unwrap();
        std::fs::write(set.join(start).join("p"), p).unwrap();
        std::fs::write(set.join(start).join("U"), u).unwrap();
    }
    let case = dir.join("case");
    let out = dir.join("out/spectrum.csv");
    let assert = Command::cargo_bin("orion")
        .unwrap()
        .arg("spectrum")
        .arg(&case)
        .arg("--out")
        .arg(&out)
        .assert()
        .code(0);
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    let mut lines = stdout.lines();
    assert_eq!(lines.next(), Some("spectrum.csv"));
    let peak: f64 = lines
        .next()
        .unwrap()
        .strip_prefix("peak_hz ")
        .unwrap()
        .parse()
        .unwrap();
    assert!((peak - 50.0).abs() / 50.0 < 0.01, "{peak}");
    let amp: f64 = lines
        .next()
        .unwrap()
        .strip_prefix("peak_amplitude ")
        .unwrap()
        .parse()
        .unwrap();
    assert!(amp > 2.4 && amp < 3.15, "{amp}");
    let csv = std::fs::read_to_string(&out).unwrap();
    assert!(csv.starts_with("frequency_hz,amplitude\n"));
    // The vector field's x component carries the same tone.
    Command::cargo_bin("orion")
        .unwrap()
        .args([
            "spectrum",
            case.to_str().unwrap(),
            "--field",
            "U",
            "--component",
            "x",
        ])
        .arg("--out")
        .arg(dir.join("out/ux.csv"))
        .assert()
        .code(0)
        .stdout(predicates::str::contains("peak_hz 4.99"));
    // No probe 3: exit 2; no probes output: exit 1; nothing written either way.
    let missing = dir.join("out/missing.csv");
    Command::cargo_bin("orion")
        .unwrap()
        .args(["spectrum", case.to_str().unwrap(), "--probe", "3", "--out"])
        .arg(&missing)
        .assert()
        .code(2)
        .stderr(predicates::str::contains("Choose --probe 0 to 0"));
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    Command::cargo_bin("orion")
        .unwrap()
        .arg("spectrum")
        .arg(dir.join("empty"))
        .arg("--out")
        .arg(&missing)
        .assert()
        .code(1)
        .stderr(predicates::str::contains("Turn on probes in Case Setup"));
    assert!(!missing.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// PST-09: `orion average --field p --from T` on a probe holding a sine test signal (offset 100,
/// amplitude 3, 50 Hz) prints the mean and the RMS of the fluctuation within 0.1 percent of the
/// exact values (100 and 3 / √2); without forceCoeffs output the coefficient average exits 1
/// naming the fix, and a start after the last time exits 1.
#[test]
fn test_pst_09_average_of_a_sine_probe_signal() {
    let dir = unique_temp_dir("average");
    let start_dir = dir.join("case/postProcessing/probes/0");
    std::fs::create_dir_all(&start_dir).unwrap();
    let mut p = String::from("# Probe 0 (0.1 0 0)\n#      Time\n");
    // A start-up ramp before 0.1 s, then 20 whole periods (0.1 to 0.5 s).
    for i in 0..=5000 {
        let t = i as f64 * 1e-4;
        let s = 100.0 + 3.0 * (2.0 * std::f64::consts::PI * 50.0 * t).sin();
        let v = if t < 0.1 {
            s + 40.0 * (0.1 - t) / 0.1
        } else {
            s
        };
        p.push_str(&format!("{t:e} {v}\n"));
    }
    std::fs::write(start_dir.join("p"), p).unwrap();
    let case = dir.join("case");
    let assert = Command::cargo_bin("orion")
        .unwrap()
        .args([
            "average",
            case.to_str().unwrap(),
            "--field",
            "p",
            "--from",
            "0.1",
        ])
        .assert()
        .code(0);
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    let mut lines = stdout.lines();
    assert_eq!(lines.next(), Some("from 1e-1"));
    let words: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
    assert_eq!(&words[..2], ["p[0]", "mean"]);
    let mean: f64 = words[2].parse().unwrap();
    let rms: f64 = words[4].parse().unwrap();
    assert!((mean - 100.0).abs() / 100.0 < 1e-3, "{mean}");
    let exact = 3.0 / 2f64.sqrt();
    assert!((rms - exact).abs() / exact < 1e-3, "{rms}");
    Command::cargo_bin("orion")
        .unwrap()
        .args(["average", case.to_str().unwrap()])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("Turn on force coefficients"));
    Command::cargo_bin("orion")
        .unwrap()
        .args([
            "average",
            case.to_str().unwrap(),
            "--field",
            "p",
            "--from",
            "9",
        ])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("Choose an earlier start"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// PST-11: `orion compare` of two identical runs prints a zero difference for every field and
/// writes a VTK file of `<field>_diff` cell data; a run without results exits 1 and writes
/// nothing.
#[test]
fn test_pst_11_compare_identical_runs_gives_zero_everywhere() {
    let dir = unique_temp_dir("compare");
    let (a, b) = (dir.join("a"), dir.join("b"));
    alder_case(&a, true);
    alder_case(&b, true);
    let out = dir.join("out/diff.vtu");
    let assert = Command::cargo_bin("orion")
        .unwrap()
        .arg("compare")
        .arg(&a)
        .arg(&b)
        .arg("--out")
        .arg(&out)
        .assert()
        .code(0);
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines.iter().any(|l| l.starts_with("p ")), "{stdout}");
    assert!(lines.iter().any(|l| l.starts_with("U ")), "{stdout}");
    for line in &lines {
        assert!(line.ends_with(" max_abs 0e0 rms 0e0"), "{line}");
    }
    let vtu = std::fs::read_to_string(&out).unwrap();
    assert!(vtu.contains("Name=\"p_diff\""), "p_diff missing");
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let missing = dir.join("out/missing.vtu");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("compare")
        .arg(&a)
        .arg(&empty)
        .arg("--out")
        .arg(&missing)
        .assert()
        .code(1)
        .stderr(predicates::str::contains("Run the case first"));
    assert!(!missing.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// MSH-02: `orion o-grid` writes a multi-block O-grid blockMeshDict, reports its blocks and
/// cells, and refuses to replace an existing one without --overwrite.
#[test]
fn test_msh_02_o_grid_writes_block_mesh_dict() {
    let dir = std::env::temp_dir().join(format!("orion-ogrid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let run = |extra: &[&str]| {
        let mut c = Command::cargo_bin("orion").unwrap();
        c.arg("o-grid")
            .arg(&dir)
            .args(["--radius", "0.5", "--outer-radius", "5", "--sectors", "3"])
            .args(["--radial-cells", "8", "--cells-per-sector", "6"])
            .args(extra);
        c.assert()
    };
    run(&[])
        .code(0)
        .stdout(predicate::str::contains("blocks 3 cells 144"));
    let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
    assert_eq!(dict.matches("hex (").count(), 3, "{dict}");
    assert_eq!(dict.matches("arc ").count(), 12, "{dict}");
    assert!(dict.contains("simpleGrading (10.0 1.0 1.0)"), "{dict}");
    run(&[])
        .code(1)
        .stderr(predicate::str::contains("Give --overwrite"));
    run(&["--overwrite", "--span-cells", "2"])
        .code(0)
        .stdout(predicate::str::contains("cells 288"));
    Command::cargo_bin("orion")
        .unwrap()
        .arg("o-grid")
        .arg(&dir)
        .args(["--radius", "0.5", "--outer-radius", "0.1", "--overwrite"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("outer radius must be larger"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MSH-07: `orion wedge-pipe` writes an axisymmetric pipe blockMeshDict with two wedge patches
/// and refuses a wedge angle of 5 degrees or more.
#[test]
fn test_msh_07_wedge_pipe_writes_block_mesh_dict() {
    let dir = std::env::temp_dir().join(format!("orion-wedge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Command::cargo_bin("orion")
        .unwrap()
        .arg("wedge-pipe")
        .arg(&dir)
        .args(["--radius", "0.5", "--length", "10", "--radial-cells", "20"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("blocks 1 cells 2000"));
    let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
    assert_eq!(dict.matches("type wedge;").count(), 2, "{dict}");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("wedge-pipe")
        .arg(&dir)
        .args([
            "--radius",
            "0.5",
            "--length",
            "10",
            "--angle",
            "5",
            "--overwrite",
        ])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("less than 5 degrees"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// MSH-06: `orion airfoil-grid` writes a 2D NACA O-grid blockMeshDict (empty front and back)
/// and refuses a thickness outside 0 to 0.4.
#[test]
fn test_msh_06_airfoil_grid_writes_block_mesh_dict() {
    let dir = std::env::temp_dir().join(format!("orion-airfoil-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Command::cargo_bin("orion")
        .unwrap()
        .arg("airfoil-grid")
        .arg(&dir)
        .assert()
        .code(0)
        .stdout(predicate::str::contains("blocks 4 cells 9600"));
    let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
    assert_eq!(dict.matches("type empty;").count(), 2, "{dict}");
    assert_eq!(dict.matches("polyLine ").count(), 8, "{dict}");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("airfoil-grid")
        .arg(&dir)
        .args(["--thickness", "0.5", "--overwrite"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("between 0 and 0.4"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `orion airfoil-grid --plane xz` writes the same grid turned into the x-z plane: the empty
/// patches face the y direction, so ORION's angle of attack turns the inflow in the plane.
#[test]
fn test_airfoil_grid_plane_xz_turns_the_grid_into_the_xz_plane() {
    let dir = std::env::temp_dir().join(format!("orion-airfoil-xz-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Command::cargo_bin("orion")
        .unwrap()
        .arg("airfoil-grid")
        .arg(&dir)
        .args(["--plane", "xz", "--span", "0.1"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("blocks 4 cells 9600"));
    let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
    // The back plane (z = 0 in the x-y grid) is y = 0; the front (z = span) is y = -0.1.
    assert!(dict.contains("-0.1"), "{dict}");
    assert_eq!(dict.matches("type empty;").count(), 2, "{dict}");
    Command::cargo_bin("orion")
        .unwrap()
        .arg("airfoil-grid")
        .arg(&dir)
        .args(["--plane", "yz", "--overwrite"])
        .assert()
        .code(2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// ADV-32 / FAA-11: `orion droplet-case` writes the cloud files and the 5-field condition record
/// into the case from a JSON file; an invalid case is refused with exit 1 naming the field and the
/// fix, and writes nothing.
#[test]
fn test_adv_32_droplet_case_writes_the_cloud_files_and_the_condition_record() {
    let dir = unique_temp_dir("droplet-case");
    std::fs::create_dir_all(&dir).unwrap();
    let case = dir.join("case");
    let conditions = dir.join("droplets.json");
    let json = |lwc: f64| {
        format!(
            r#"{{"condition": {{"envelope": "AppendixCContinuousMaximum", "liquid_water_content_g_m3": {lwc},
            "median_volume_diameter_um": 20.0, "temperature_c": -10.0, "exposure_s": 60.0}},
            "speed_m_s": 50.0, "flow_direction": [1, 0, 0], "pressure_pa": 101325.0,
            "droplet_density_kg_m3": 1000.0, "air_viscosity_pa_s": null,
            "window": {{"origin": [-1, 0, 0], "u_extent": [0, 0.1, 0], "u_count": 10,
            "v_extent": [0, 0, 0], "v_count": 1, "depth_m": 0.2}},
            "release_velocity_m_s": null, "gravity_m_s2": [0, 0, 0], "delta_t_s": 0.0001, "end_time_s": 0.1}}"#
        )
    };
    std::fs::write(&conditions, json(0.5)).unwrap();
    Command::cargo_bin("orion")
        .unwrap()
        .arg("droplet-case")
        .arg(&case)
        .arg("--conditions")
        .arg(&conditions)
        .assert()
        .code(0)
        .stdout("droplet-case: wrote the droplet files (10 parcels, 3.000e-2 kg)\n");
    let record = std::fs::read_to_string(case.join("icing-condition.json")).unwrap();
    for key in [
        "14 CFR Part 25 Appendix C, continuous maximum",
        "\"liquid_water_content_g_m3\": 0.5",
        "\"median_volume_diameter_um\": 20",
        "\"temperature_c\": -10",
        "\"exposure_s\": 60",
        "Analytical ice shape",
    ] {
        assert!(record.contains(key), "{key} in {record}");
    }
    assert!(case.join("constant/kinematicCloudProperties").is_file());

    let bad = dir.join("bad-case");
    std::fs::write(&conditions, json(-1.0)).unwrap();
    Command::cargo_bin("orion")
        .unwrap()
        .arg("droplet-case")
        .arg(&bad)
        .arg("--conditions")
        .arg(&conditions)
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "Error: Liquid water content must be a number above 0 g/m3. Enter a value.",
        ));
    assert!(!bad.exists(), "nothing is written for an invalid case");
}

/// PRJ-02: `new-case` lists the three templates, writes each into a new folder with the steps that
/// run it, refuses a folder that holds another case without touching it, and an unknown template
/// is exit 2.
#[test]
fn test_prj_02_new_case_writes_each_template() {
    let listed = Command::cargo_bin("orion")
        .unwrap()
        .args(["new-case", "--list"])
        .assert()
        .code(0)
        .get_output()
        .stdout
        .clone();
    let listed = String::from_utf8_lossy(&listed).to_string();
    for slug in ["external-aero", "internal-flow", "icing-prep"] {
        assert!(listed.contains(slug), "{listed}");
        let dir = unique_temp_dir(&format!("prj02-{slug}"));
        Command::cargo_bin("orion")
            .unwrap()
            .arg("new-case")
            .arg(&dir)
            .args(["--template", slug])
            .assert()
            .code(0)
            .stdout(predicates::str::contains("step blockMesh"))
            .stdout(predicates::str::contains("step simpleFoam"));
        assert!(dir.join("system/blockMeshDict").exists());
        assert!(dir.join("system/controlDict").exists());
    }
    let mine = unique_temp_dir("prj02-mine");
    std::fs::create_dir_all(mine.join("system")).unwrap();
    std::fs::write(mine.join("system/controlDict"), "mine").unwrap();
    Command::cargo_bin("orion")
        .unwrap()
        .arg("new-case")
        .arg(&mine)
        .args(["--template", "external-aero"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("not this template"));
    assert_eq!(
        std::fs::read_to_string(mine.join("system/controlDict")).unwrap(),
        "mine"
    );
    Command::cargo_bin("orion")
        .unwrap()
        .arg("new-case")
        .arg(&mine)
        .args(["--template", "nope"])
        .assert()
        .code(2)
        .stderr(predicates::str::contains("new-case --list"));
}
