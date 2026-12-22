//! Epic 5VCJdAl review: live residual monitoring and convergence auto-detection against the
//! real solvers of both versions (WSL2 "Ubuntu" with OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1 nightly validation). Each version's own steady pitzDaily
//! tutorial is meshed and solved through the real `Wsl2Bridge` and `RunSession`, the code S-04
//! drives. Run with `cargo test -p run-control --test real_solvers -- --ignored`.
//!
//! On a Linux machine with OpenFOAM installed (no Windows, no WSL2), put a `wsl.exe` stand-in
//! first on `PATH`: a script that reads `-d <distribution> --exec <command...>` and runs
//! `<command...>` directly. `ORION_REAL_ONLY=2406` (or `11`) limits the REL-06/11/17 and UIX-41
//! tests to the version that is installed.

use run_control::session::{RunEvent, RunSession, RunStatus};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

/// A fresh Windows folder for one case.
fn case_dir(label: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("orion-real-solvers-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Copies `tutorial` (inside WSL2) to `dir` and meshes it with blockMesh, all through the bridge.
fn prepare(installation: &OpenFoamInstallation, tutorial: &str, dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    let case = wsl2_bridge::windows_to_wsl_path(dir).unwrap();
    for (program, args) in [
        (
            "foamCloneCase",
            vec![tutorial.to_string(), format!("{case}/case")],
        ),
        (
            "blockMesh",
            vec!["-case".to_string(), format!("{case}/case")],
        ),
    ] {
        let mut bridge = Wsl2Bridge::for_installation(installation);
        bridge
            .start(&installation.distribution, program, &args)
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(300);
        let code = loop {
            let _ = bridge.poll_output();
            if let Some(code) = bridge.try_wait() {
                break code.unwrap();
            }
            assert!(Instant::now() < deadline, "{program} timed out");
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(code, 0, "{program} failed");
    }
}

/// TOR-04-alxx3vv / TOR-04-TOXhzlQ on OpenFOAM v2406 and OpenFOAM 11 — each version's steady
/// pitzDaily: a residual sample (Ux, p, …) arrives for every iteration — OpenFOAM 11's
/// `Time = 1s` lines included — and the run is detected Converged when the solver's own
/// residualControl stops it, before its endTime of 2000.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_tor_04_alxx3vv_toxhzlq_real_live_residuals_and_convergence_on_both_versions() {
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
        let label = installation.version.label();
        let dir = case_dir(label);
        prepare(&installation, tutorial, &dir);
        let case = dir.join("case");
        let mut session = RunSession::start(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            1,
        )
        .expect("the solver starts");
        let deadline = Instant::now() + Duration::from_secs(1200);
        let mut progress_events = 0;
        while session.status == RunStatus::Running {
            match session.poll() {
                RunEvent::Progress => progress_events += 1,
                RunEvent::Failed(f) => panic!("{label}: {f}\n{}", session.log_text()),
                _ => {}
            }
            assert!(Instant::now() < deadline, "{label}: solve timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
        let samples = session.samples();
        let last = samples.last().expect("samples recorded").iteration;
        assert_eq!(
            samples.len() as u32,
            last,
            "{label}: one sample per iteration"
        );
        assert!(
            samples[0].fields.contains_key("Ux"),
            "{label}: {:?}",
            samples[0]
        );
        assert!(
            samples[0].fields.contains_key("p"),
            "{label}: {:?}",
            samples[0]
        );
        assert!(progress_events > 1, "{label}: samples arrived while it ran");
        assert_eq!(
            session.status,
            RunStatus::Converged,
            "{label}: detected converged (last sample {:?})",
            samples.last()
        );
        assert!(
            last < 2000,
            "{label}: stopped by its residualControl at {last}"
        );
        eprintln!(
            "{label}: {} samples, converged at iteration {last}",
            samples.len()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Removes the `residualControl { … }` block from `system/fvSolution`, so the solver never
/// stops itself on its residuals.
fn remove_residual_control(case: &std::path::Path) {
    let path = case.join("system/fvSolution");
    let text = std::fs::read_to_string(&path).unwrap();
    let start = text
        .find("residualControl")
        .expect("the tutorial has residualControl");
    let open = start + text[start..].find('{').unwrap();
    let mut depth = 0;
    let mut end = open;
    for (i, c) in text[open..].char_indices() {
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
    let text = format!("{}{}", &text[..start], &text[end..]);
    assert!(!text.contains("residualControl"));
    std::fs::write(&path, text).unwrap();
}

/// TOR-04-vLvHbD1 on OpenFOAM v2406 and OpenFOAM 11 — the app's own convergence stop, with no
/// `residualControl` in the case (the solver would otherwise run to its endTime of 100000): the
/// live forceCoeffs output (the app's own `forceCoeffs1` function object on `lowerWall` —
/// `coefficient.dat` on v2406, `forceCoeffs.dat` on 11) is tailed, the monitored Cd criterion
/// is met, and the app stops the solver itself long before endTime — ending Converged, with
/// `stopAt` restored and the case resumable. The app asks for a final write (`stopAt writeNow`)
/// first, but on real WSL2 today neither version acts on that edit to `controlDict` on
/// `/mnt/c` (issue #89), so the stop comes from the app's FINAL_WRITE_TIMEOUT fallback, which
/// stops the process. The test records which path stopped each run and does not require a
/// clean final write until #89 is fixed.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_tor_04_vlvhbd1_real_app_stops_the_solver_on_its_own_criterion_on_both_versions() {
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
        let label = installation.version.label();
        let dir = case_dir(&format!("stop-{label}"));
        prepare(&installation, tutorial, &dir);
        let case = dir.join("case");
        remove_residual_control(&case);
        // A far-off endTime: OpenFOAM acts on a modified controlDict only after its
        // file-modification skew (about 10 s), and pitzDaily reaches 2000 iterations in well
        // under a minute, so only a long run shows the app's stop really stopping it.
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let control = run_control::sweep::set_top_level_entry(&control, "endTime", "100000")
            .expect("endTime set");
        std::fs::write(case.join("system/controlDict"), control).unwrap();
        case_writer::dict_writer::append_force_coeffs_function_object(
            &case,
            &case_writer::dict_writer::ForceCoeffsConfig {
                patches: vec!["lowerWall".to_string()],
                lift_dir: [0.0, 1.0, 0.0],
                drag_dir: [1.0, 0.0, 0.0],
                pitch_axis: [0.0, 0.0, 1.0],
                mag_u_inf: 10.0,
                rho_inf: 1.0,
                l_ref: 0.1,
                a_ref: 0.001,
                cof_r: [0.0, 0.0, 0.0],
                p_ref: 0.0,
            },
        )
        .unwrap();
        let mut session = RunSession::start(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            1,
        )
        .expect("the solver starts");
        // Converged once 10 Cd samples spread less than 50 % — reached within a few dozen
        // iterations, far before the solver's own endTime.
        session.convergence_criterion = Some(run_control::convergence::ConvergenceCriterion {
            quantity: run_control::force_coeffs::MonitoredQuantity::Cd,
            tolerance_percent: 50.0,
            window: 10,
        });
        let deadline = Instant::now() + Duration::from_secs(1200);
        while session.status == RunStatus::Running {
            if let RunEvent::Failed(f) = session.poll() {
                panic!("{label}: {f}\n{}", session.log_text());
            }
            assert!(Instant::now() < deadline, "{label}: timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
        let forces = session.force_coeff_samples().len();
        let last = session.samples().last().map(|s| s.iteration).unwrap_or(0);
        assert!(forces >= 10, "{label}: forceCoeffs tailed live: {forces}");
        assert_eq!(session.status, RunStatus::Converged, "{label}");
        assert_eq!(
            session.converged_criterion_name.as_deref(),
            Some("Cd"),
            "{label}"
        );
        assert!(
            session
                .log_text()
                .contains("converged; requested a final write (stopAt writeNow)"),
            "{label}"
        );
        // How the solver stopped: its own final write, or — when it did not act on the request
        // within FINAL_WRITE_TIMEOUT — the app stopping the process (the note says which).
        let how = session
            .final_write_note
            .clone()
            .unwrap_or_else(|| "the solver wrote its final time and stopped".to_string());
        assert!(last < 100_000, "{label}: stopped by the app at {last}");
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        assert!(!control.contains("writeNow"), "{label}: stopAt restored");
        assert!(control.contains("latestTime"), "{label}: resumable");
        eprintln!(
            "{label}: the app stopped the solver at iteration {last} ({forces} Cd samples): {how}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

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
    let deadline = Instant::now() + Duration::from_secs(3600);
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

/// The time directories directly under `dir`, sorted by value.
fn time_dirs(dir: &std::path::Path) -> Vec<String> {
    let mut times: Vec<(f64, String)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Some((name.parse::<f64>().ok()?, name))
        })
        .collect();
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    times.into_iter().map(|(_, n)| n).collect()
}

/// The tutorial meshed in a fresh folder named `name`, with no `residualControl`, writing every
/// iteration up to iteration 60. Returns the folder and its case.
fn prepared_60_case(
    installation: &OpenFoamInstallation,
    tutorial: &str,
    name: &str,
) -> (PathBuf, PathBuf) {
    let dir = case_dir(name);
    prepare(installation, tutorial, &dir);
    let case = dir.join("case");
    remove_residual_control(&case);
    let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    let control = run_control::sweep::set_top_level_entry(&control, "endTime", "60")
        .and_then(|c| run_control::sweep::set_top_level_entry(&c, "writeInterval", "1"))
        .expect("endTime and writeInterval set");
    std::fs::write(case.join("system/controlDict"), control).unwrap();
    (dir, case)
}

/// The reference for a reconstructed time 60: `case` copied to `reference` without its root
/// `60`, then a plain `reconstructPar -time 60` there. Returns the reference's `60` folder.
fn reference_time_60(
    installation: &OpenFoamInstallation,
    case: &std::path::Path,
    reference: &std::path::Path,
    label: &str,
) -> PathBuf {
    copy_dir(case, reference);
    std::fs::remove_dir_all(reference.join("60")).unwrap();
    let _ = std::fs::remove_file(reference.join(run_control::session::RECONSTRUCT_MARKER));
    let reference_arg = wsl2_bridge::windows_to_wsl_path(reference).unwrap();
    let (code, log) = run_program(
        installation,
        "reconstructPar",
        &[
            "-time".to_string(),
            "60".to_string(),
            "-case".to_string(),
            reference_arg,
        ],
    );
    assert_eq!(code, 0, "{label}: reference reconstruct\n{log}");
    reference.join("60")
}

/// Every file under `dir`, as `/`-separated paths relative to it, sorted.
fn list_tree(dir: &std::path::Path) -> Vec<String> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                out.push(
                    rel.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// Asserts the two folders hold the same files, recursively (subfolders such as `uniform/`
/// included), byte for byte. Returns the file list.
fn assert_same_tree(a: &std::path::Path, b: &std::path::Path, label: &str) -> Vec<String> {
    let files = list_tree(a);
    assert_eq!(files, list_tree(b), "{label}: different files");
    assert!(!files.is_empty(), "{label}: {} is empty", a.display());
    for file in &files {
        assert_eq!(
            std::fs::read(a.join(file)).unwrap(),
            std::fs::read(b.join(file)).unwrap(),
            "{label}: {file} differs between {} and {}",
            a.display(),
            b.display()
        );
    }
    files
}

/// Whether any Linux process still has the case path on its command line (`pgrep -f`; the
/// `pgrep` itself is never listed). Empty when none is left.
fn solver_processes_left(installation: &OpenFoamInstallation, case_arg: &str) -> String {
    let (code, out) = run_program(
        installation,
        "pgrep",
        &["-a".to_string(), "-f".to_string(), case_arg.to_string()],
    );
    if code == 1 {
        String::new()
    } else {
        format!("pgrep exit {code}: {out}")
    }
}

/// Copies a folder recursively (files only).
fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Issue #84 / TOR-04-RGQuJRC on OpenFOAM v2406 and OpenFOAM 11 — each version's steady
/// pitzDaily on 2 cores, writing every iteration (`writeInterval 1`, as the app's own cases do)
/// to iteration 60:
/// - the run's reconstruct stage rebuilds only the final time: the case root then holds `0` and
///   `60` and nothing in between, and the stage is named while it runs;
/// - reconstructing the unchanged case again (the run's own `reconstruct_args`) exits 0 and
///   reconstructs no time;
/// - the reconstructed `60` folder (`uniform/` included) is byte-identical to the one a plain
///   `reconstructPar -time 60` writes for a copy of the case;
/// - stopped while reconstructPar is writing `60`, the run is Stopped only once reconstructPar has ended (issue #101); the incomplete root `60` is then removed,
///   and reconstructing again as the next reconstruct stage does rebuilds it whole (byte-identical
///   to `reconstructPar -time 60`).
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_issue_84_real_reconstruct_rebuilds_only_the_new_final_time_on_both_versions() {
    let mut report = String::new();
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
        let label = installation.version.label();
        let (dir, case) =
            prepared_60_case(&installation, tutorial, &format!("reconstruct-{label}"));

        let mut session = RunSession::start(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            2,
        )
        .expect("the parallel run starts");
        let deadline = Instant::now() + Duration::from_secs(3600);
        let mut reconstruct_started = None;
        while session.status == RunStatus::Running {
            if let RunEvent::Failed(f) = session.poll() {
                panic!("{label}: {f}\n{}", session.log_text());
            }
            if reconstruct_started.is_none()
                && session.stage_text() == Some("Reconstructing the final time")
            {
                reconstruct_started = Some(Instant::now());
            }
            assert!(Instant::now() < deadline, "{label}: run timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
        let reconstruct_secs = reconstruct_started
            .expect("the reconstruct stage was named while it ran")
            .elapsed()
            .as_secs_f64();
        assert_eq!(session.status, RunStatus::Finished, "{label}");
        assert_eq!(
            session.samples().last().map(|s| s.iteration),
            Some(60),
            "{label}"
        );
        let processor_times = time_dirs(&case.join("processor0"));
        assert_eq!(
            processor_times.len(),
            61,
            "{label}: every iteration written"
        );
        assert_eq!(
            time_dirs(&case),
            ["0", "60"],
            "{label}: only the final time is reconstructed"
        );

        // Reconstructing the unchanged case again does no work.
        let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        let before = std::fs::metadata(case.join("60/U"))
            .unwrap()
            .modified()
            .unwrap();
        let started = Instant::now();
        let (code, again) = run_program(
            &installation,
            "reconstructPar",
            &run_control::session::reconstruct_args(case_arg.clone()),
        );
        let again_secs = started.elapsed().as_secs_f64();
        assert_eq!(code, 0, "{label}: second reconstruct\n{again}");
        assert!(
            !again.lines().any(|l| l.starts_with("Time = ")),
            "{label}: the second reconstruct reconstructed a time\n{again}"
        );
        let after = std::fs::metadata(case.join("60/U"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after, "{label}: 60/U untouched");

        // The fields are those a plain reconstructPar of time 60 writes. (The first round of
        // this PR also compared against a plain every-time reconstructPar: byte-identical.)
        let fields = assert_same_tree(
            &case.join("60"),
            &reference_time_60(&installation, &case, &dir.join("reference"), label),
            label,
        );
        for field in ["U", "p", "k", "nut", "uniform/time"] {
            assert!(fields.iter().any(|f| f == field), "{label}: {fields:?}");
        }
        // Issue #134, on real output: the whole reconstructed time passes the completeness check, so
        // a stale marker (a crash, then a by-hand reconstructPar) neither blocks Post-Processing
        // nor makes the next run discard it.
        assert!(
            post_processing::reconstruct_marker::time_folder_is_complete(&case, "60"),
            "{label}: a whole real reconstruction passes the completeness check"
        );
        std::fs::write(case.join(run_control::session::RECONSTRUCT_MARKER), "60").unwrap();
        assert_eq!(
            post_processing::reconstruct_marker::incomplete_marked_time(&case),
            None,
            "{label}: stale marker on a whole time"
        );
        let kept = RunSession::start(
            &installation,
            &case,
            Box::new(stub_backend::StubBackend::new()),
            1,
        )
        .expect("starts");
        assert!(
            kept.log_text().contains("kept the reconstructed time 60"),
            "{label}: {}",
            kept.log_text()
        );
        assert!(case.join("60/U").is_file(), "{label}: whole time kept");
        assert!(!case.join(run_control::session::RECONSTRUCT_MARKER).exists());

        // Stop during the reconstruct, then reconstruct again: the time comes out whole.
        let (dir2, case2) = prepared_60_case(&installation, tutorial, &format!("stop-{label}"));
        let case2_arg = wsl2_bridge::windows_to_wsl_path(&case2).unwrap();
        let mut session = RunSession::start(
            &installation,
            &case2,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            2,
        )
        .expect("the parallel run starts");
        let deadline = Instant::now() + Duration::from_secs(3600);
        // Stop once reconstructPar has written part of time 60 at the root.
        while !(session.stage_text() == Some("Reconstructing the final time")
            && !list_tree(&case2.join("60")).is_empty())
        {
            if let RunEvent::Failed(f) = session.poll() {
                panic!("{label}: {f}\n{}", session.log_text());
            }
            assert_eq!(
                session.status,
                RunStatus::Running,
                "{label}: the reconstruct ended before it could be stopped part-way"
            );
            assert!(Instant::now() < deadline, "{label}: run timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
        let partial = list_tree(&case2.join("60"));
        // Issue #134: while the root time is only partly written, the marker names it, and the
        // check (made on real solver output) says it is not a whole reconstruction.
        let marked = post_processing::reconstruct_marker::incomplete_marked_time(&case2);
        session.cancel().expect("stopping");
        // Issue #101: Stop only asks; the run is Stopping until the reconstructPar has ended.
        assert!(session.is_stopping(), "{label}");
        let asked = Instant::now();
        poll_until_done(&mut session, label, Duration::from_secs(120));
        assert_eq!(session.status, RunStatus::Stopped, "{label}");
        let stop_secs = asked.elapsed().as_secs_f64();
        let left = solver_processes_left(&installation, &case2_arg);
        assert!(
            left.is_empty(),
            "{label}: still running after Stopped: {left}"
        );
        assert!(
            !case2
                .join(run_control::session::RECONSTRUCT_MARKER)
                .exists(),
            "{label}: marker cleared"
        );
        // Either the half-written time was removed, or reconstructPar finished it before it
        // ended and it is a whole copy (kept, then `-newTimes` rightly has nothing to do).
        let removed = !case2.join("60").exists();
        if removed {
            assert_eq!(marked.as_deref(), Some("60"), "{label}: partial was marked");
        } else {
            assert!(
                post_processing::reconstruct_marker::time_folder_is_complete(&case2, "60"),
                "{label}: a kept time must be whole"
            );
        }
        // Reconstruct again as the next run's reconstruct stage does: any incomplete time is
        // discarded and marked, then `reconstruct_args` rebuilds it.
        run_control::session::begin_reconstruct_marker(&case2).unwrap();
        let (code, again2) = run_program(
            &installation,
            "reconstructPar",
            &run_control::session::reconstruct_args(case2_arg.clone()),
        );
        assert_eq!(code, 0, "{label}: reconstruct after the stop\n{again2}");
        // As the reconstruct stage does once reconstructPar has ended cleanly.
        let _ = std::fs::remove_file(case2.join(run_control::session::RECONSTRUCT_MARKER));
        if removed {
            assert!(again2
                .lines()
                .any(|l| l.trim() == "Time = 60" || l.trim() == "Time = 60s"));
        }
        assert!(
            post_processing::reconstruct_marker::time_folder_is_complete(&case2, "60"),
            "{label}: the rebuilt time is whole"
        );
        let fields2 = assert_same_tree(
            &case2.join("60"),
            &reference_time_60(&installation, &case2, &dir2.join("reference"), label),
            label,
        );

        let line = format!(
            "{label}: 61 written times; reconstruct stage {reconstruct_secs:.1} s for time 60 \
             only; second reconstruct {again_secs:.1} s, no time; 60/ tree {fields:?} \
             byte-identical to reconstructPar -time 60. Stopped mid-reconstruct with {} of its \
             files written: Stopped {stop_secs:.1} s after Stop with no process left, the \
             incomplete time was {}, then reconstructed whole ({} files byte-identical to \
             reconstructPar -time 60); a stale marker on the whole real time is kept and does \
             not block\n",
            partial.len(),
            if removed {
                "removed"
            } else {
                "finished before it ended, so kept"
            },
            fields2.len()
        );
        eprint!("{line}");
        report.push_str(&line);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }
    eprintln!("{report}");
}

/// Polls `session` until it is no longer Running (bounded); fails on a run failure.
fn poll_until_done(session: &mut RunSession, label: &str, limit: Duration) {
    let deadline = Instant::now() + limit;
    while session.status == RunStatus::Running {
        if let RunEvent::Failed(f) = session.poll() {
            panic!("{label}: {f}\n{}", session.log_text());
        }
        assert!(Instant::now() < deadline, "{label}: timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Polls `session` until `n` residual samples have arrived.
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

/// Every time directory in the case's processor folders and at its root.
fn all_times(case: &std::path::Path) -> Vec<(String, Vec<String>)> {
    let mut out = vec![("root".to_string(), time_dirs(case))];
    for p in ["processor0", "processor1"] {
        if case.join(p).is_dir() {
            out.push((p.to_string(), time_dirs(&case.join(p))));
        }
    }
    out
}

/// Issue #101 on OpenFOAM v2406 and OpenFOAM 11 — each version's steady pitzDaily on 2 cores
/// (`mpirun`), writing every iteration, stopped mid-run with the app's own Stop
/// (`RunSession::cancel`):
/// - the run shows the Stopping stage and becomes Stopped only once the solver has ended: at
///   that moment no process of the case is left (`pgrep`), and no time directory appears in the
///   case or its processor folders afterwards;
/// - a solver that has not ended within `stop_timeout` (here zero) is killed with all its
///   `mpirun` ranks (`pkill -KILL -s`), and the run says so.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_issue_101_real_stop_waits_for_the_solver_to_end_on_both_versions() {
    let mut report = String::new();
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
        let label = installation.version.label();
        let dir = case_dir(&format!("stop-wait-{label}"));
        prepare(&installation, tutorial, &dir);
        let case = dir.join("case");
        let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        remove_residual_control(&case);
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let control = run_control::sweep::set_top_level_entry(&control, "endTime", "100000")
            .and_then(|c| run_control::sweep::set_top_level_entry(&c, "writeInterval", "1"))
            .expect("endTime and writeInterval set");
        std::fs::write(case.join("system/controlDict"), control).unwrap();
        let start = || {
            RunSession::start(
                &installation,
                &case,
                Box::new(Wsl2Bridge::for_installation(&installation)),
                2,
            )
            .expect("the parallel run starts")
        };

        // Stop, and wait for the run itself to say Stopped.
        let mut session = start();
        poll_until_samples(&mut session, label, 20);
        let asked = Instant::now();
        assert_eq!(session.cancel(), Ok(()), "{label}");
        assert!(session.is_stopping(), "{label}");
        assert_eq!(session.stage_text(), Some("Stopping the solver"), "{label}");
        poll_until_done(&mut session, label, Duration::from_secs(120));
        let stop_secs = asked.elapsed().as_secs_f64();
        assert_eq!(session.status, RunStatus::Stopped, "{label}");
        assert_eq!(session.stop_note, None, "{label}: a clean stop");
        let left = solver_processes_left(&installation, &case_arg);
        assert!(
            left.is_empty(),
            "{label}: still running after Stopped: {left}"
        );
        let at_stop = all_times(&case);
        std::thread::sleep(Duration::from_secs(15));
        assert_eq!(all_times(&case), at_stop, "{label}: written after Stopped");
        assert!(
            at_stop.iter().any(|(_, t)| !t.is_empty()),
            "{label}: times written"
        );
        // The newest whole time: the SIGTERM can cut the newest one off mid-write (seen on
        // OpenFOAM 11), and Resume then continues from the one before it.
        let stopped_at: u32 = run_control::session::resume_time_in_processors(&case)
            .expect("a whole time in the processor folders")
            .parse()
            .unwrap();

        // Resume at once: the old processor folders are archived (#79), the stopped run's last
        // time is rebuilt at the root, and the run continues from it.
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        assert!(control.contains("latestTime"), "{label}: resumable");
        let control = run_control::sweep::set_top_level_entry(
            &control,
            "endTime",
            &(stopped_at + 5).to_string(),
        )
        .unwrap();
        std::fs::write(case.join("system/controlDict"), control).unwrap();

        // Stop during that resume reconstruct (stage RecoveringResults): it ends only once
        // reconstructPar has, the half-written root time goes, nothing is archived, and the
        // processor folders still hold the stopped run's last time.
        let mut recovering = start();
        assert_eq!(
            recovering.stage_text(),
            Some("Reconstructing the stopped run's last time"),
            "{label}"
        );
        recovering.cancel().expect("stopping the recovery");
        assert!(recovering.is_stopping(), "{label}");
        poll_until_done(&mut recovering, label, Duration::from_secs(300));
        assert_eq!(recovering.status, RunStatus::Stopped, "{label}");
        let left = solver_processes_left(&installation, &case_arg);
        assert!(left.is_empty(), "{label}: reconstructPar left: {left}");
        let stopped_name = stopped_at.to_string();
        assert!(
            !case.join(run_control::session::RECONSTRUCT_MARKER).exists(),
            "{label}: marker cleared"
        );
        assert!(
            !case.join(&stopped_name).exists()
                || post_processing::reconstruct_marker::time_folder_is_complete(
                    &case,
                    &stopped_name
                ),
            "{label}: a half-written root time {stopped_name} was left"
        );
        assert!(
            case.join("processor0").join(&stopped_name).is_dir(),
            "{label}: the processor copy is kept"
        );
        assert!(
            !case.join(run_control::session::ARCHIVE_DIR).exists(),
            "{label}"
        );
        let mut resumed = start();
        poll_until_done(&mut resumed, label, Duration::from_secs(900));
        assert_eq!(resumed.status, RunStatus::Finished, "{label}");
        assert_eq!(
            resumed.samples().first().map(|s| s.iteration),
            Some(stopped_at + 1),
            "{label}: resumed from {stopped_at}"
        );

        // A solver that does not end within the stop timeout is killed with its ranks.
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let control =
            run_control::sweep::set_top_level_entry(&control, "endTime", "100000").unwrap();
        std::fs::write(case.join("system/controlDict"), control).unwrap();
        let mut killed = start();
        poll_until_samples(&mut killed, label, 5);
        killed.stop_timeout = Duration::ZERO;
        let asked = Instant::now();
        assert_eq!(killed.cancel(), Ok(()), "{label}");
        poll_until_done(&mut killed, label, Duration::from_secs(120));
        let kill_secs = asked.elapsed().as_secs_f64();
        assert_eq!(killed.status, RunStatus::Stopped, "{label}");
        let note = killed.stop_note.clone().unwrap_or_default();
        assert!(note.contains("did not stop within 0 s"), "{label}: {note}");
        let left = solver_processes_left(&installation, &case_arg);
        assert!(
            left.is_empty(),
            "{label}: still running after the kill: {left}"
        );

        // Issue #101 review (BAS-08): "Kill now" during a parallel run. The run reports Stopped
        // only once the whole Linux session is confirmed gone — no process left, and nothing in
        // the case (time directories of every processor folder, the root) written or removed
        // after that. A SIGTERM that ends the run before Kill now lands is retried (up to 3 runs).
        let mut note_seen = false;
        for attempt in 1..=3 {
            // A SIGKILL can cut a time directory off mid-write, so every attempt gets its own
            // freshly prepared case (the one above was already killed).
            let kdir = case_dir(&format!("kill-now-{label}-{attempt}"));
            prepare(&installation, tutorial, &kdir);
            let case = kdir.join("case");
            let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
            remove_residual_control(&case);
            let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
            let control = run_control::sweep::set_top_level_entry(&control, "endTime", "100000")
                .and_then(|c| run_control::sweep::set_top_level_entry(&c, "writeInterval", "1"))
                .expect("endTime and writeInterval set");
            std::fs::write(case.join("system/controlDict"), control).unwrap();
            let mut hard = RunSession::start(
                &installation,
                &case,
                Box::new(Wsl2Bridge::for_installation(&installation)),
                2,
            )
            .expect("the parallel run starts");
            poll_until_samples(&mut hard, label, 5);
            assert_eq!(hard.cancel(), Ok(()), "{label}");
            hard.kill_now();
            let asked = Instant::now();
            poll_until_done(&mut hard, label, Duration::from_secs(120));
            let kill_now_secs = asked.elapsed().as_secs_f64();
            assert_eq!(hard.status, RunStatus::Stopped, "{label}");
            assert!(!hard.process_unconfirmed, "{label}: kill not confirmed");
            let left = solver_processes_left(&installation, &case_arg);
            assert!(
                left.is_empty(),
                "{label}: still running after Kill now: {left}"
            );
            let at_report = list_tree(&case);
            std::thread::sleep(Duration::from_secs(15));
            assert_eq!(
                list_tree(&case),
                at_report,
                "{label}: the case changed after Kill now was reported (attempt {attempt})"
            );
            let note = hard.stop_note.clone().unwrap_or_default();
            if note.contains("Kill now") {
                note_seen = true;
                report.push_str(&format!(
                    "{label}: Kill now during a parallel run -> Stopped in {kill_now_secs:.1} s, \
                     no process left, the case unchanged in the 15 s after ({} files)\n",
                    at_report.len()
                ));
                break;
            }
        }
        assert!(
            note_seen,
            "{label}: Kill now never landed before the SIGTERM stop"
        );

        let line = format!(
            "{label}: Stop -> Stopped in {stop_secs:.1} s, no process left, nothing written in \
             the 15 s after; a Stop during the resume reconstruct left no half-written time; an \
             immediate Resume continued from {stopped_at} + 1; killed run \
             Stopped in {kill_secs:.1} s with no process left\n"
        );
        eprint!("{line}");
        report.push_str(&line);
        let _ = std::fs::remove_dir_all(&dir);
    }
    eprintln!("{report}");
}

/// The numbers of a field file's `internalField` list (scalars, or the components of vectors),
/// in order; a `uniform` value gives its own numbers.
fn internal_field_numbers(file: &std::path::Path) -> Vec<f64> {
    let text = std::fs::read_to_string(file).unwrap();
    let start = text
        .find("internalField")
        .unwrap_or_else(|| panic!("{} has no internalField", file.display()));
    let rest = &text[start + "internalField".len()..];
    let end = rest.find("boundaryField").unwrap_or(rest.len());
    let body = &rest[..end];
    body.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ';')
        .filter_map(|word| word.parse::<f64>().ok())
        .collect()
}

/// The largest difference between two same-length lists of numbers, relative to the largest
/// magnitude in the first list (a cell where the field crosses zero must not count a tiny
/// absolute difference as a large relative one).
fn max_difference_relative_to_peak(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len(), "the lists differ in length");
    let peak = a.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    assert!(peak > 0.0, "an all-zero field says nothing");
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs() / peak)
        .fold(0.0, f64::max)
}

/// Removes the `functions { … }` block (the tutorial's streamlines) from `system/controlDict`,
/// so every iteration costs only the solve.
fn remove_functions(case: &std::path::Path) {
    let path = case.join("system/controlDict");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut out = String::new();
    let mut skipping = false;
    for line in text.split_inclusive('\n') {
        if !skipping && line.trim() == "functions" {
            skipping = true;
        }
        if skipping {
            if line.trim() == "}" {
                skipping = false;
            }
            continue;
        }
        out.push_str(line);
    }
    std::fs::write(&path, out).unwrap();
}

/// REL-15 on OpenFOAM v2406 and OpenFOAM 11: each version's steady pitzDaily is stopped with
/// the app's own Stop (final write) at about iteration 30 and resumed from the latest time for
/// 100 more iterations. A second case that is never stopped is solved straight to the same end
/// time. The resumed run
/// - continues the iteration numbers (no gap, none repeated) in its residual samples, and
/// - ends with the same fields as the run that was not stopped: p and U within 0.1 percent
///   of their peak in every cell, the turbulence fields within 1 percent.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_rel_15_real_stopped_and_resumed_run_matches_an_uninterrupted_run_on_both_versions() {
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
        let label = installation.version.label();
        let make_case = |name: &str, end_time: &str| {
            let (dir, case) = prepared_60_case(&installation, tutorial, &format!("{name}-{label}"));
            remove_functions(&case);
            let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
            let control = run_control::sweep::set_top_level_entry(&control, "endTime", end_time)
                .expect("endTime set");
            std::fs::write(case.join("system/controlDict"), control).unwrap();
            (dir, case)
        };
        let start = |case: &std::path::Path| {
            RunSession::start(
                &installation,
                case,
                Box::new(Wsl2Bridge::for_installation(&installation)),
                1,
            )
            .expect("the solver starts")
        };

        // Stopped with a final write at about iteration 30. OpenFOAM notices the edited
        // controlDict a few seconds later, so the end time is far enough away not to be reached.
        let (dir, case) = make_case("rel15-stop", "100000");
        let started = Instant::now();
        let mut first = start(&case);
        poll_until_samples(&mut first, label, 30);
        // OpenFOAM does not notice a controlDict edit in its first seconds (an edit 2 to 3 s
        // after the start was still ignored after 120 s): the session writes the request again.
        first.stop_with_final_write().expect("the stop is sent");
        poll_until_done(&mut first, label, Duration::from_secs(300));
        assert_eq!(first.status, RunStatus::Stopped, "{label}");
        assert_eq!(first.stop_note, None, "{label}: a clean stop");
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{label}: the final write took {:?}",
            started.elapsed()
        );
        let latest = time_dirs(&case).pop().expect("a time written");
        let stopped_at = latest.parse::<f64>().unwrap() as u32;
        assert!(stopped_at >= 30, "{label}: stopped at {latest}");
        let end_time = (stopped_at + 100).to_string();

        // The run that is never stopped, to the same end time.
        let (reference_dir, reference) = make_case("rel15-ref", &end_time);
        let mut straight = start(&reference);
        poll_until_done(&mut straight, label, Duration::from_secs(1200));
        assert_ne!(straight.status, RunStatus::Failed, "{label}");
        assert_eq!(
            straight.samples().last().map(|s| s.iteration),
            Some(stopped_at + 100),
            "{label}: runs to its end time"
        );

        // Resume the stopped case from its latest time (what the Resume button does).
        let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let control = run_control::sweep::set_top_level_entry(&control, "endTime", &end_time)
            .expect("endTime set");
        std::fs::write(case.join("system/controlDict"), control).unwrap();
        let plan = run_control::restart::apply_restart(
            &case,
            &run_control::restart::RestartPoint::Latest,
            false,
        )
        .expect("restart from the latest time");
        assert_eq!(plan.start_time, latest, "{label}");
        let mut second = start(&case);
        poll_until_done(&mut second, label, Duration::from_secs(1200));
        assert_ne!(second.status, RunStatus::Failed, "{label}");
        let numbers: Vec<u32> = second.samples().iter().map(|s| s.iteration).collect();
        assert_eq!(
            numbers.first().copied(),
            Some(stopped_at + 1),
            "{label}: continues from time {latest}"
        );
        assert_eq!(
            numbers.last().copied(),
            Some(stopped_at + 100),
            "{label}: the resumed run reaches the end time"
        );
        assert!(
            numbers.windows(2).all(|w| w[1] == w[0] + 1),
            "{label}: no gap and none repeated in {numbers:?}"
        );

        // The same fields.
        let mut report = String::new();
        for field in ["p", "U", "k", "epsilon", "omega", "nut"] {
            let a = reference.join(&end_time).join(field);
            let b = case.join(&end_time).join(field);
            if !a.is_file() {
                continue;
            }
            assert!(b.is_file(), "{label}: the resumed run wrote {field}");
            let diff = max_difference_relative_to_peak(
                &internal_field_numbers(&a),
                &internal_field_numbers(&b),
            );
            report.push_str(&format!(" {field}: {diff:.2e}"));
            // p and U are the solution; the turbulence fields are written with the tutorial's
            // six significant digits and are stiff near the wall, so they get a looser bound.
            let limit = if matches!(field, "p" | "U") {
                1e-3
            } else {
                1e-2
            };
            assert!(diff < limit, "{label}: {field} differs by {diff:.3e}");
        }
        eprintln!(
            "{label}: stopped at {stopped_at}, resumed to {end_time}; max difference relative to each field's peak{report}"
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&reference_dir);
    }
}

// ---------------------------------------------------------------------------------------------
// REL-11 and REL-17 on the real solver: a run that outlives the app, reconnects with its whole
// residual history, and the three ways the app can be closed during a solve.
// ---------------------------------------------------------------------------------------------

/// The installations to check. `ORION_REAL_ONLY=2406` (or `11`) limits a run to one version, for
/// a machine that has only that version installed.
fn real_installations() -> Vec<(OpenFoamInstallation, &'static str)> {
    let only = std::env::var("ORION_REAL_ONLY").unwrap_or_default();
    [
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
    ]
    .into_iter()
    .filter(|(i, _)| only.is_empty() || i.version.label().contains(&only))
    .collect()
}

/// A meshed steady pitzDaily with no `residualControl` and no function objects, ending at
/// `end_time` and writing every `write_interval` iterations.
fn closing_case(
    installation: &OpenFoamInstallation,
    tutorial: &str,
    name: &str,
    end_time: u32,
    write_interval: u32,
) -> (PathBuf, PathBuf) {
    let dir = case_dir(name);
    prepare(installation, tutorial, &dir);
    let case = dir.join("case");
    remove_residual_control(&case);
    remove_functions(&case);
    set_end_and_write(&case, end_time, write_interval);
    (dir, case)
}

fn set_end_and_write(case: &std::path::Path, end_time: u32, write_interval: u32) {
    let control = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
    let control =
        run_control::sweep::set_top_level_entry(&control, "endTime", &end_time.to_string())
            .and_then(|c| {
                run_control::sweep::set_top_level_entry(
                    &c,
                    "writeInterval",
                    &write_interval.to_string(),
                )
            })
            .expect("endTime and writeInterval set");
    std::fs::write(case.join("system/controlDict"), control).unwrap();
}

/// The solver's log file in the case (`log.<solver>`, where a detached run writes it).
fn solver_log(case: &std::path::Path) -> String {
    let log = std::fs::read_dir(case)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("log.") && !n.ends_with(".bak"))
        })
        .expect("a detached run writes log.<solver> in the case");
    std::fs::read_to_string(log).unwrap_or_default()
}

/// The iteration numbers in the solver log's `Time = N` lines.
fn logged_iterations(log: &str) -> Vec<u32> {
    log.lines()
        .filter_map(|l| l.strip_prefix("Time = "))
        .filter_map(|t| t.trim().trim_end_matches('s').parse().ok())
        .collect()
}

/// Simulates the app dying while its solver runs: the app side of the connection (the wrapper
/// that streams the log and waits for the exit code, `wsl.exe` on Windows) is killed at once,
/// with no chance to clean up. The solver, in its own session, is not touched.
fn kill_the_app_side(case_arg: &str) {
    for pattern in [
        format!("__sf_log.*{case_arg}"),
        format!("tail .*{case_arg}"),
    ] {
        let _ = std::process::Command::new("pkill")
            .args(["-KILL", "-f", "--", &pattern])
            .status();
    }
}

/// Whether a process named `program` is running with `case_arg` in its command line or as its
/// working folder's case.
fn solver_alive(case_arg: &str, program: &str) -> bool {
    std::process::Command::new("pgrep")
        .args(["-f", "--", &format!("^{program}.*{case_arg}|^{program}$")])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// REL-11 on the real solver: a run started detached keeps solving after the app side of the
/// connection is killed, `RunSession::reattach` shows live residuals again in under 5 seconds,
/// and the rebuilt residual history has exactly the iterations the solver logged (no gap).
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_rel_11_real_solver_survives_the_app_and_reattach_has_no_gap() {
    for (installation, tutorial) in real_installations() {
        let label = installation.version.label();
        let (_dir, case) =
            closing_case(&installation, tutorial, &format!("rel11-{label}"), 700, 100);
        let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();

        let mut session = RunSession::start_with(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            1,
            true,
        )
        .expect("the detached run starts");
        poll_until_samples(&mut session, label, 40);
        let process = session
            .solver_process()
            .expect("a detached run reports its process");
        let before = logged_iterations(&solver_log(&case)).len();

        // The app stops: nothing of it is left to clean up.
        drop(session);
        kill_the_app_side(&case_arg);
        std::thread::sleep(Duration::from_secs(2));
        let after = logged_iterations(&solver_log(&case)).len();
        assert!(
            after > before || solver_log(&case).contains("\nEnd\n"),
            "{label}: the solver did not carry on after the app stopped ({before} then {after})"
        );

        // The next start of the app connects again.
        let asked = Instant::now();
        let mut session = RunSession::reattach(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            1,
            &process,
        )
        .expect("reconnects to the solver");
        let deadline = Instant::now() + Duration::from_secs(60);
        while session.samples().is_empty() {
            let _ = session.poll();
            assert!(
                Instant::now() < deadline,
                "{label}: no residuals after reattach"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let reconnect_secs = asked.elapsed().as_secs_f64();
        eprintln!("REL-11 {label}: live residuals again after {reconnect_secs:.2} s");
        assert!(reconnect_secs < 5.0, "{label}: took {reconnect_secs} s");

        poll_until_done(&mut session, label, Duration::from_secs(300));
        assert!(
            matches!(session.status, RunStatus::Finished | RunStatus::Converged),
            "{label}: {:?}",
            session.status
        );
        let logged = logged_iterations(&solver_log(&case));
        let missing = logged.len().saturating_sub(session.samples().len());
        eprintln!(
            "REL-11 {label}: {} iterations in the solver log, {} residual points, {missing} missing",
            logged.len(),
            session.samples().len()
        );
        assert!(logged.len() >= 700, "{label}: ran to endTime");
        assert_eq!(missing, 0, "{label}: the history has a gap");
    }
}

/// What a close choice left behind and whether the case then restarts and runs on.
fn assert_restartable(
    installation: &OpenFoamInstallation,
    case: &std::path::Path,
    label: &str,
    what: &str,
) -> u32 {
    let latest: u32 = time_dirs(case)
        .last()
        .expect("a time was written")
        .parse()
        .unwrap();
    assert!(latest > 0, "{label} {what}: no time beyond 0 written");
    // OpenFOAM writes a time only on a multiple of writeInterval, so end on one.
    let end = latest.next_multiple_of(10) + 10;
    set_end_and_write(case, end, 10);
    // The Resume click: restart from the latest written time.
    run_control::restart::apply_restart(case, &run_control::restart::RestartPoint::Latest, false)
        .unwrap_or_else(|e| panic!("{label} {what}: {e}"));
    let mut resumed = RunSession::start(
        installation,
        case,
        Box::new(Wsl2Bridge::for_installation(installation)),
        1,
    )
    .unwrap_or_else(|e| panic!("{label} {what}: the case does not restart: {e:?}"));
    poll_until_done(&mut resumed, label, Duration::from_secs(300));
    assert!(
        matches!(resumed.status, RunStatus::Finished | RunStatus::Converged),
        "{label} {what}: {:?}\n{}",
        resumed.status,
        resumed.log_text()
    );
    assert_eq!(
        time_dirs(case).last().map(String::as_str),
        Some(end.to_string().as_str()),
        "{label} {what}: the restarted run did not reach {end}\n{}",
        resumed
            .log_text()
            .lines()
            .rev()
            .take(25)
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(
        resumed.samples().len() as u32,
        end - latest,
        "{label} {what}: restarted from {latest}"
    );
    latest
}

/// REL-17 on the real solver, each of the three choices the close dialog offers while a solve
/// is running. Each case then restarts and carries on from where it was left.
/// - Keep the solver running: the solver outlives the app and a later start of the app
///   reconnects to it, still running.
/// - Stop with a final write: the solver writes the time it had reached (the last `Time =` of
///   its log is a time directory) and ends.
/// - Stop immediately: the solver ends with no final write, so the newest time is the last
///   regular write.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_rel_17_real_each_close_choice_leaves_a_restartable_case() {
    for (installation, tutorial) in real_installations() {
        let label = installation.version.label();
        let start = |case: &std::path::Path| {
            RunSession::start_with(
                &installation,
                case,
                Box::new(Wsl2Bridge::for_installation(&installation)),
                1,
                true,
            )
            .expect("the detached run starts")
        };

        // Keep the solver running.
        let (_d, case) = closing_case(
            &installation,
            tutorial,
            &format!("rel17-keep-{label}"),
            100000,
            50,
        );
        let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        let mut session = start(&case);
        poll_until_samples(&mut session, label, 60);
        let process = session.solver_process().expect("a detached process");
        drop(session);
        kill_the_app_side(&case_arg);
        std::thread::sleep(Duration::from_secs(3));
        assert!(
            solver_alive(&case_arg, &process.program),
            "{label}: the solver did not keep running"
        );
        let mut session = RunSession::reattach(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            1,
            &process,
        )
        .expect("reconnects");
        poll_until_samples(&mut session, label, 100);
        assert_eq!(session.status, RunStatus::Running, "{label}: still running");
        // Close again, this time with a final write, so the case can be restarted below.
        session.stop_with_final_write().unwrap();
        poll_until_done(&mut session, label, Duration::from_secs(120));
        assert_eq!(session.status, RunStatus::Stopped, "{label}");
        let from = assert_restartable(&installation, &case, label, "keep running");
        eprintln!(
            "REL-17 {label}: keep running -> reconnected, later stopped at {from}, restarted"
        );

        // Stop with a final write.
        let (_d, case) = closing_case(
            &installation,
            tutorial,
            &format!("rel17-final-{label}"),
            100000,
            50,
        );
        let mut session = start(&case);
        poll_until_samples(&mut session, label, 70);
        session.stop_with_final_write().unwrap();
        poll_until_done(&mut session, label, Duration::from_secs(120));
        assert_eq!(session.status, RunStatus::Stopped, "{label}");
        let newest: u32 = time_dirs(&case).last().unwrap().parse().unwrap();
        let reached = *logged_iterations(&solver_log(&case)).last().unwrap();
        assert_eq!(
            newest, reached,
            "{label}: the final write is the time reached"
        );
        assert_ne!(
            newest % 50,
            0,
            "{label}: {newest} is a regular write, not a final write"
        );
        let from = assert_restartable(&installation, &case, label, "final write");
        eprintln!("REL-17 {label}: final write -> time {from}, restarted");

        // Stop immediately.
        let (_d, case) = closing_case(
            &installation,
            tutorial,
            &format!("rel17-now-{label}"),
            100000,
            50,
        );
        let mut session = start(&case);
        poll_until_samples(&mut session, label, 70);
        session.cancel().unwrap();
        poll_until_done(&mut session, label, Duration::from_secs(120));
        assert_eq!(session.status, RunStatus::Stopped, "{label}");
        let newest: u32 = time_dirs(&case).last().unwrap().parse().unwrap();
        assert_eq!(
            newest % 50,
            0,
            "{label}: stop now wrote only regular times, newest {newest}"
        );
        let from = assert_restartable(&installation, &case, label, "stop now");
        eprintln!("REL-17 {label}: stop now -> last regular write {from}, restarted");
    }
}

/// REL-06, the solving half, on the real solver: the machine goes down while a detached solve
/// runs (everything of it killed at once, the solver included, as when Windows ends the
/// session and the WSL2 virtual machine stops). At the next start the run is reported as ended
/// without anyone watching — not as finished, not as still running — and the case restarts
/// from the last time it wrote and runs on.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_rel_06_real_solve_cut_off_by_the_machine_ending_leaves_a_resumable_case() {
    for (installation, tutorial) in real_installations() {
        let label = installation.version.label();
        let (_d, case) = closing_case(
            &installation,
            tutorial,
            &format!("rel06-{label}"),
            100000,
            50,
        );
        let case_arg = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        let mut session = RunSession::start_with(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            1,
            true,
        )
        .expect("the detached run starts");
        poll_until_samples(&mut session, label, 120);
        let process = session.solver_process().expect("a detached process");

        // The machine ends: the app side and the solver's whole session at once.
        drop(session);
        kill_the_app_side(&case_arg);
        let _ = std::process::Command::new("pkill")
            .args(["-KILL", "-s", &process.pid.to_string()])
            .status();
        std::thread::sleep(Duration::from_secs(1));
        assert!(
            !solver_alive(&case_arg, &process.program),
            "{label}: the solver survived"
        );

        // The next login: the app reconnects and says what happened.
        let mut session = RunSession::reattach(
            &installation,
            &case,
            Box::new(Wsl2Bridge::for_installation(&installation)),
            1,
            &process,
        )
        .expect("reconnecting to a process that is gone is not an error of its own");
        let deadline = Instant::now() + Duration::from_secs(30);
        while session.status == RunStatus::Running {
            let _ = session.poll();
            assert!(Instant::now() < deadline, "{label}: still waiting");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(session.status, RunStatus::Failed, "{label}");
        assert!(
            session.samples().len() >= 120,
            "{label}: the history up to the cut is shown ({} points)",
            session.samples().len()
        );
        let from = assert_restartable(&installation, &case, label, "machine ended");
        assert!(
            from >= 100,
            "{label}: restarts from a time written before the cut ({from})"
        );
        eprintln!(
            "REL-06 {label}: cut off at about {} iterations, restarted from {from}",
            session.samples().len()
        );
    }
}

/// UIX-41.3 on the real solver: the reference case (steady pitzDaily) in a folder whose name has
/// 10 or more non-ASCII characters (accents, CJK, Greek) and, in a second run, a space too. The
/// case is meshed, solved to its end time and restarted from its latest time, with no failure.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_uix_41_real_run_in_a_folder_with_non_ascii_characters() {
    for (installation, tutorial) in real_installations() {
        let label = installation.version.label();
        for folder in ["ÄÖÜäöüéèçñ日本語Ω", "ÄÖÜäöüéèçñ 日本語Ω"] {
            let name = format!("uix41-{folder}-{label}");
            assert!(
                folder.chars().filter(|c| !c.is_ascii()).count() >= 10,
                "10 non-ASCII characters"
            );
            let (_d, case) = closing_case(&installation, tutorial, &name, 30, 10);
            assert!(case.to_string_lossy().contains("日本語Ω"));
            let mut session = RunSession::start(
                &installation,
                &case,
                Box::new(Wsl2Bridge::for_installation(&installation)),
                1,
            )
            .unwrap_or_else(|e| panic!("{label} {folder:?}: the run does not start: {e:?}"));
            poll_until_done(&mut session, label, Duration::from_secs(300));
            assert!(
                matches!(session.status, RunStatus::Finished | RunStatus::Converged),
                "{label} {folder:?}: {:?}\n{}",
                session.status,
                session.log_text()
            );
            assert_eq!(session.samples().len(), 30, "{label} {folder:?}");
            assert_eq!(
                time_dirs(&case).last().map(String::as_str),
                Some("30"),
                "{label} {folder:?}: results written"
            );
            // And a restart from the latest time in the same folder.
            let from = assert_restartable(&installation, &case, label, "non-ASCII folder");
            eprintln!("UIX-41.3 {label} {folder:?}: ran to 30, restarted from {from}");
        }
    }
}
