//! RUN-08 against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1 nightly validation): "A change of the end time during a run
//! takes effect within one write interval. The application records the new value in the change
//! history." Run with `cargo test -p run-control --test real_run_08_live_end_time --
//! --ignored --nocapture`.

use run_control::live_parameters::{apply, LiveParameter};
use run_control::session::{RunEvent, RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const WRITE_INTERVAL: u32 = 50;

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

/// RUN-08 — On each version's pitzDaily on 2 cores, writing every 50 iterations, with an end
/// time far away: once the solver has run for a few seconds, the end time is changed to
/// 100 iterations ahead through the same code the Run screen's Apply uses. Then the run ends by
/// itself, at the new end time or within one write interval of it, with that time written; and
/// the change comes back as one entry with the old and the new value (what the change history
/// records).
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_run_08_real_end_time_change_takes_effect_within_one_write_interval() {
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
        let case = long_running_case(&installation, tutorial, label);
        let mut session = start(&installation, &case);
        // The solver ignores a controlDict edit made in its first seconds (seen on v2406).
        let began = Instant::now();
        poll_until_samples(&mut session, label, 40);
        while began.elapsed() < Duration::from_secs(6) {
            session.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        let now = session.samples().last().unwrap().iteration;
        // A multiple of the write interval, so the end time is also a written time: the
        // solver ends at any end time but, writing by time step, writes only on a multiple
        // (an end time of 647 ends at 647 and leaves 600 as the newest result).
        let new_end = (now + 100).div_ceil(WRITE_INTERVAL) * WRITE_INTERVAL;
        let changes = apply(&case, &[(LiveParameter::EndTime, new_end.to_string())])
            .expect("the end time is applied");
        assert_eq!(changes.len(), 1, "{label}");
        assert_eq!(changes[0].0, LiveParameter::EndTime, "{label}");
        assert_eq!(
            changes[0].1, "1000000",
            "{label}: the old value is recorded"
        );
        assert_eq!(
            changes[0].2,
            new_end.to_string(),
            "{label}: the new value is recorded"
        );
        let applied_at = Instant::now();

        let deadline = Instant::now() + Duration::from_secs(300);
        while session.status == RunStatus::Running {
            if let RunEvent::Failed(f) = session.poll() {
                panic!("{label}: {f}\n{}", session.log_text());
            }
            assert!(
                Instant::now() < deadline,
                "{label}: the run never ended at the new end time"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let last = session.samples().last().unwrap().iteration;
        eprintln!(
            "{label}: end time changed at iteration {now} to {new_end}; the run ended at iteration \
             {last} after {:.1} s",
            applied_at.elapsed().as_secs_f64()
        );
        assert!(
            last <= new_end + WRITE_INTERVAL,
            "{label}: ended at {last}, more than one write interval after {new_end}"
        );
        assert!(
            matches!(session.status, RunStatus::Finished | RunStatus::Converged),
            "{label}: {:?}",
            session.status
        );
        assert_eq!(last, new_end, "{label}: the run ends at the new end time");
        assert!(
            case.join(new_end.to_string()).is_dir(),
            "{label}: the end time is written"
        );
        let _ = std::fs::remove_dir_all(case.parent().unwrap());
    }
}
