//! RUN-07 against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1 nightly validation): "The user shall be able to start,
//! pause, resume, stop with a final write, and stop immediately. A stop with a final write
//! gives a time directory that can restart in less than 10 s. An immediate stop ends all solver
//! processes in less than 3 s. No orphan process remains." Run with `cargo test -p run-control
//! --test real_run_07_pause_and_stop -- --ignored --nocapture`.

use run_control::session::{RunEvent, RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const RESTART_LIMIT: Duration = Duration::from_secs(10);
const KILL_LIMIT: Duration = Duration::from_secs(3);

/// Runs `program args` to completion through the bridge; returns its exit code and output.
fn run_program(
    installation: &OpenFoamInstallation,
    program: &str,
    args: &[String],
) -> (i32, String) {
    let mut bridge = Wsl2Bridge::for_installation(installation);
    bridge
        .start(&installation.distribution, program, args)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(600);
    let mut log = String::new();
    loop {
        for line in bridge.poll_output() {
            log.push_str(&line);
            log.push('\n');
        }
        if let Some(code) = bridge.try_wait() {
            std::thread::sleep(Duration::from_millis(200));
            for line in bridge.poll_output() {
                log.push_str(&line);
                log.push('\n');
            }
            return (code.unwrap(), log);
        }
        assert!(Instant::now() < deadline, "{program} timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The tutorial meshed in a fresh folder, with no `residualControl` and an endTime far away, so
/// the run goes on until the test stops it.
fn long_running_case(installation: &OpenFoamInstallation, tutorial: &str, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-run07-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let base = wsl2_bridge::windows_to_wsl_path(&dir).unwrap();
    let (code, log) = run_program(
        installation,
        "foamCloneCase",
        &[tutorial.to_string(), format!("{base}/case")],
    );
    assert_eq!(code, 0, "{log}");
    let (code, log) = run_program(
        installation,
        "blockMesh",
        &["-case".to_string(), format!("{base}/case")],
    );
    assert_eq!(code, 0, "{log}");
    let case = dir.join("case");
    let solution = std::fs::read_to_string(case.join("system/fvSolution")).unwrap();
    let start = solution.find("residualControl").expect("residualControl");
    let open = start + solution[start..].find('{').unwrap();
    let (mut depth, mut end) = (0, open);
    for (i, c) in solution[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let stripped = format!("{}{}", &solution[..start], &solution[end..]);
    std::fs::write(case.join("system/fvSolution"), stripped).unwrap();
    let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    let control = run_control::sweep::set_top_level_entry(&control, "endTime", "1000000")
        .and_then(|c| run_control::sweep::set_top_level_entry(&c, "writeInterval", "50"))
        .expect("endTime and writeInterval set");
    std::fs::write(case.join("system/controlDict"), control).unwrap();
    case
}

fn start(installation: &OpenFoamInstallation, case: &Path) -> RunSession {
    RunSession::start(
        installation,
        case,
        Box::new(Wsl2Bridge::for_installation(installation)),
        2,
    )
    .expect("the 2-core run starts")
}

fn poll_for(session: &mut RunSession, label: &str, span: Duration) {
    let until = Instant::now() + span;
    while Instant::now() < until {
        if let RunEvent::Failed(f) = session.poll() {
            panic!("{label}: {f}\n{}", session.log_text());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn poll_until_samples(session: &mut RunSession, label: &str, n: usize) {
    let deadline = Instant::now() + Duration::from_secs(600);
    while session.samples().len() < n {
        if let RunEvent::Failed(f) = session.poll() {
            panic!("{label}: {f}\n{}", session.log_text());
        }
        assert_eq!(session.status, RunStatus::Running, "{label}");
        assert!(Instant::now() < deadline, "{label}: no samples");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn poll_until_stopped(session: &mut RunSession, label: &str) -> Duration {
    let began = Instant::now();
    while session.status == RunStatus::Running {
        if let RunEvent::Failed(f) = session.poll() {
            panic!("{label}: {f}\n{}", session.log_text());
        }
        assert!(
            began.elapsed() < Duration::from_secs(120),
            "{label}: never stopped"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    began.elapsed()
}

/// The process states (`R`, `S`, `T` …) of every process whose command line holds `needle`.
fn process_states(installation: &OpenFoamInstallation, needle: &str) -> Vec<String> {
    let (_, out) = run_program(
        installation,
        "ps",
        &["-eo".to_string(), "stat=,args=".to_string()],
    );
    out.lines()
        // Only the solver and its `mpirun`: not this `ps`, and not the wrapper shell that
        // loads the OpenFOAM environment (which a pause need not stop).
        .filter(|l| {
            l.contains(needle)
                && !l.contains("ps -eo")
                && !l.contains("wsl.exe")
                && !l.contains(wsl2_bridge::OPENFOAM_ENV_SCRIPT_NAME)
        })
        .map(|l| l.trim().chars().next().unwrap().to_string())
        .collect()
}

fn processes_left(installation: &OpenFoamInstallation, case_arg: &str) -> String {
    let (_, out) = run_program(
        installation,
        "pgrep",
        &["-a".to_string(), "-f".to_string(), case_arg.to_string()],
    );
    // Not the `pgrep` itself (or a shell that wraps it).
    out.lines()
        .filter(|l| !l.contains("pgrep") && !l.contains("wsl.exe"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// RUN-07 — On each version's pitzDaily on 2 cores: Pause freezes every solver process (state
/// `T`) so no iteration is logged, Continue lets it iterate again; Stop with a final write
/// leaves a whole time directory to restart from, with `startFrom latestTime`, in under 10 s;
/// and a second run, paused and then stopped immediately (Stop, then Stop now), has no solver
/// process left in under 3 s.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_run_07_real_pause_resume_stop_with_final_write_and_stop_now_on_both_versions() {
    for (installation, tutorial) in [
        (
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
            "/usr/lib/openfoam/openfoam2406/tutorials/incompressible/simpleFoam/pitzDaily",
        ),
        (
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            "/opt/openfoam11/tutorials/incompressibleFluid/pitzDailySteady",
        ),
    ] {
        // On Windows the installation lives inside WSL2 and cannot be checked from here.
        if !cfg!(windows) && !Path::new(&installation.path).exists() {
            eprintln!("skipping {}: not installed", installation.version.label());
            continue;
        }
        let label = installation.version.label();

        // Pause, Continue, Stop with a final write.
        let case = long_running_case(&installation, tutorial, &format!("final-{label}"));
        let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        let mut session = start(&installation, &case);
        poll_until_samples(&mut session, label, 30);
        session.pause().expect("pause");
        assert!(session.is_paused(), "{label}");
        poll_for(&mut session, label, Duration::from_millis(1500)); // let the signal land
        let states = process_states(&installation, &case_arg);
        assert!(
            !states.is_empty() && states.iter().all(|s| s == "T"),
            "{label}: every solver process is stopped while paused: {states:?}"
        );
        let frozen = session.samples().len();
        poll_for(&mut session, label, Duration::from_secs(3));
        assert_eq!(
            session.samples().len(),
            frozen,
            "{label}: no iteration while paused"
        );
        assert_eq!(session.status, RunStatus::Running, "{label}");
        session.unpause().expect("continue");
        assert!(!session.is_paused(), "{label}");
        poll_until_samples(&mut session, label, frozen + 30);
        let states = process_states(&installation, &case_arg);
        assert!(
            states.iter().all(|s| s != "T"),
            "{label}: the solver runs again: {states:?}"
        );

        // The final-write stop writes the current time itself, so keep clear of a write
        // interval that would hand the test a restartable time anyway.
        let asked = Instant::now();
        session
            .stop_with_final_write()
            .expect("stop with a final write");
        poll_until_stopped(&mut session, label);
        let restartable_in = asked.elapsed();
        assert_eq!(session.status, RunStatus::Stopped, "{label}");
        let time = run_control::session::resume_time_in_processors(&case)
            .expect("a whole time directory to restart from");
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        assert!(
            control.contains("latestTime"),
            "{label}: restarts from latestTime"
        );
        assert_eq!(
            processes_left(&installation, &case_arg),
            "",
            "{label}: no process after the stop"
        );
        eprintln!(
            "{label}: stop with a final write: restartable time {time} after {:.2} s",
            restartable_in.as_secs_f64()
        );
        assert!(
            restartable_in < RESTART_LIMIT,
            "{label}: restartable only after {restartable_in:?}"
        );
        let _ = std::fs::remove_dir_all(case.parent().unwrap());

        // Pause, then stop immediately: Stop (asks the solver to end) and Stop now (kills it).
        let case = long_running_case(&installation, tutorial, &format!("now-{label}"));
        let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        let mut session = start(&installation, &case);
        poll_until_samples(&mut session, label, 30);
        session.pause().expect("pause");
        poll_for(&mut session, label, Duration::from_millis(1000));
        let asked = Instant::now();
        session.cancel().expect("stop");
        session.kill_now();
        poll_until_stopped(&mut session, label);
        let ended_in = asked.elapsed();
        eprintln!(
            "{}",
            session
                .log_text()
                .lines()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert_eq!(session.status, RunStatus::Stopped, "{label}");
        assert_eq!(
            processes_left(&installation, &case_arg),
            "",
            "{label}: no orphan solver process"
        );
        eprintln!(
            "{label}: stop now: every solver process ended after {:.2} s",
            ended_in.as_secs_f64()
        );
        assert!(
            ended_in < KILL_LIMIT,
            "{label}: ended only after {ended_in:?}"
        );
        let _ = std::fs::remove_dir_all(case.parent().unwrap());
    }
}
