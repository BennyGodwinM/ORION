//! Issue #92 against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 at
//! /usr/lib/openfoam/openfoam2406 and OpenFOAM 11 at /opt/openfoam11): a headless case that
//! runs too long is stopped at the sweep's `case_timeout_minutes` (meshing or solving), Ctrl+C
//! stops a running sweep, each stopped case fails naming why, its OpenFOAM process is gone
//! afterwards, the sweep moves on, and it exits 1. Nothing is mocked. Run with:
//!
//! ```text
//! cargo test -p app --test real_headless_stop -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! Debug builds only (the runs use the debug-only `--app-state` switch). At most 4 cores.
#![cfg(debug_assertions)]

use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, Instant};
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion};

fn installations() -> [(OpenFoamInstallation, &'static str, &'static str); 2] {
    [
        (
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
            "incompressible/simpleFoam/pitzDaily",
            "",
        ),
        (
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            "incompressibleFluid/pitzDailySteady",
            "resources/blockMesh/pitzDaily",
        ),
    ]
}

/// Runs `script` in Ubuntu with `args` as positional parameters (never interpolated).
fn wsl_script(script: &str, args: &[&str]) -> Output {
    let mut cmd = std::process::Command::new("wsl.exe");
    cmd.args(["-d", "Ubuntu", "--exec", "bash", "-c", script, "sf-test"]);
    cmd.args(args);
    cmd.output().expect("wsl.exe runs")
}

/// A scratch folder holding `pitzDaily`: that version's tutorial as it ships, unmeshed
/// (OpenFOAM 11's shared blockMeshDict copied to system/blockMeshDict), plus a project folder.
fn pitzdaily_folder(
    test: &str,
    installation: &OpenFoamInstallation,
    tutorial: &str,
    dict: &str,
) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/real-solver")
        .join(installation.version.label())
        .join(test);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("project")).unwrap();
    let folder = folder.canonicalize().unwrap();
    let folder = PathBuf::from(folder.to_string_lossy().trim_start_matches(r"\\?\"));
    let base = folder.join("pitzDaily");
    let base_wsl = wsl2_bridge::windows_to_wsl_path(&base).unwrap();
    let setup = wsl_script(
        r#"env_file="$1"; tut="$2"; case="$3"; dict="$4"; set --; . "$env_file" >/dev/null 2>&1 && cp -r "$FOAM_TUTORIALS/$tut" "$case" && if [ -n "$dict" ]; then cp "$FOAM_TUTORIALS/$dict" "$case/system/blockMeshDict"; fi"#,
        &[&installation.bashrc(), tutorial, &base_wsl, dict],
    );
    assert!(setup.status.success(), "{setup:?}");
    folder
}

fn write_sweep(
    folder: &Path,
    base: &str,
    concurrency: usize,
    timeout: Option<&str>,
    rows: &[&str],
) {
    let mut text = format!(
        "project = \"project/Study.orion.json\"\nbase_case = \"{base}\"\n\
         concurrency = {concurrency}\n"
    );
    if let Some(minutes) = timeout {
        text.push_str(&format!("case_timeout_minutes = {minutes}\n"));
    }
    for row in rows {
        text.push_str(&format!("\n[[combinations]]\n{row}\n"));
    }
    std::fs::write(folder.join("sweep.toml"), text).unwrap();
    std::fs::write(folder.join("app-state.json"), "{}").unwrap();
}

fn headless(folder: &Path, installation: &OpenFoamInstallation) -> std::process::Command {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_orion"));
    cmd.current_dir(folder)
        .args(["run-script", "sweep.toml", "--headless", "--openfoam"])
        .arg(installation.key())
        .arg("--app-state")
        .arg(folder.join("app-state.json"));
    cmd
}

/// The OpenFOAM processes still running in Ubuntu whose command line names `case` — waiting up
/// to 10 s for a stopped one to go.
fn processes_left_for(case: &Path) -> String {
    let case_wsl = wsl2_bridge::windows_to_wsl_path(case).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let out = wsl_script(
            r#"ps -eo pid,args | grep -F -- "$1" | grep -v -e grep -e 'sf-test' || true"#,
            &[&case_wsl],
        );
        let left = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if left.is_empty() || Instant::now() > deadline {
            return left;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn stdout_lines(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

/// Issue #92 — a solve still running at `case_timeout_minutes` is stopped: the case fails
/// naming the timeout, its solver process is gone, and the sweep moves on to the next case,
/// which completes. The sweep exits 1.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11"]
fn real_headless_solve_times_out_and_the_sweep_moves_on() {
    for (installation, tutorial, dict) in installations() {
        let label = installation.version.label();
        let folder = pitzdaily_folder("headless-timeout-solve", &installation, tutorial, dict);
        // With no residualControl, case 1 would solve all 20000 iterations (well past the
        // minute even on a fast machine, where 2000 took under 30 s) — it
        // cannot converge early and finish inside the minute; case 2 solves 5 (seconds). The
        // base is meshed here, by hand, so the minute is all solving: checkMesh -allGeometry on
        // /mnt/c alone can take most of a minute on a busy machine (stopping while meshing is
        // real_headless_mesh_times_out's job).
        let base_wsl = wsl2_bridge::windows_to_wsl_path(&folder.join("pitzDaily")).unwrap();
        let edit = wsl_script(
            r#"env_file="$1"; case="$2"; set --; . "$env_file" >/dev/null 2>&1 && foamDictionary "$case/system/fvSolution" -entry SIMPLE/residualControl -remove > /dev/null && blockMesh -case "$case" > "$case/log.blockMesh" 2>&1"#,
            &[&installation.bashrc(), &base_wsl],
        );
        assert!(edit.status.success(), "{label}: {edit:?}");
        write_sweep(
            &folder,
            "pitzDaily",
            1,
            Some("1"),
            &["end_time = 20000", "end_time = 5"],
        );
        let started = Instant::now();
        let out = headless(&folder, &installation).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        eprintln!("{label} ({:?}): {stderr}", started.elapsed());
        assert_eq!(out.status.code(), Some(1), "{label}: {stderr}");
        assert_eq!(
            stdout_lines(&out),
            ["case-0001: failed", "case-0002: completed"],
            "{label}"
        );
        assert!(
            stderr.contains(
                "case-0001: failed (timed out after 1 minute while solving (see run.log) and \
                 was stopped; "
            ),
            "{label}: {stderr}"
        );
        assert!(
            stderr.contains("Error: the sweep did not run every case to completion: 1 timed out."),
            "{label}: {stderr}"
        );
        let case1 = folder.join("sweep-variants/case-0001");
        assert!(
            !case1.join("mesh.log").exists(),
            "{label}: the meshed base is not re-meshed"
        );
        let run_log = std::fs::read_to_string(case1.join("run.log")).expect("run.log kept");
        assert!(
            run_log.contains("Time = "),
            "{label}: the solve had started"
        );
        assert!(
            !run_log.trim_end().ends_with("End"),
            "{label}: stopped before it finished"
        );
        assert_eq!(
            processes_left_for(&case1),
            "",
            "{label}: solver process left"
        );
        let case2 = folder.join("sweep-variants/case-0002");
        let log2 = std::fs::read_to_string(case2.join("run.log")).expect("case 2 solved");
        assert!(log2.trim_end().ends_with("End"), "{label}");
    }
}

/// Issue #92 — meshing still running at `case_timeout_minutes` is stopped: every case fails as
/// timed out while meshing, its mesh log kept, no snappyHexMesh process is left, no solver
/// starts, and the sweep exits 1. Four wing-box cases at concurrency 4 mesh on 1 core each
/// (issue #93) — 4 cores in all.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11"]
fn real_headless_mesh_times_out() {
    let default = wsl2_bridge::detected_default_core_count().expect("cores");
    assert!(
        app::cli::mesh_cores_per_case(default, 4) * 4 <= 4,
        "at most 4 cores"
    );
    for (installation, _, _) in installations() {
        let label = installation.version.label();
        let folder = wing_folder(&installation);
        // 15 s: on a fast machine each 1-core wing mesh (about 340k cells) ends in under 40 s.
        write_sweep(&folder, "wing", 4, Some("0.25"), &["end_time = 1"; 4]);
        let out = headless(&folder, &installation).output().unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        eprintln!("{label}: {stderr}");
        assert_eq!(out.status.code(), Some(1), "{label}: {stderr}");
        assert_eq!(
            stdout_lines(&out),
            (1..=4)
                .map(|n| format!("case-{n:04}: failed"))
                .collect::<Vec<_>>(),
            "{label}"
        );
        for n in 1..=4 {
            let case = folder.join(format!("sweep-variants/case-{n:04}"));
            let log = std::fs::read_to_string(case.join("mesh.log")).expect("mesh.log kept");
            // The failure names the stage the case was in: the last stage marker of its log.
            let stage = log
                .lines()
                .rev()
                .find_map(|l| l.strip_prefix("=== ")?.strip_suffix(" ==="))
                .unwrap_or_else(|| panic!("{label} case {n}: no stage marker in mesh.log"));
            assert!(
                ["blockMesh", "snappyHexMesh", "checkMesh"].contains(&stage),
                "{label} case {n}: {stage}"
            );
            assert!(
                stderr.contains(&format!(
                    "case-{n:04}: failed (timed out after 0.25 minutes while meshing with {stage} \
                     (see mesh.log) and was stopped; "
                )),
                "{label} case {n}: {stderr}"
            );
            assert!(
                !case.join("run.log").exists(),
                "{label} case {n}: no solver"
            );
            assert_eq!(processes_left_for(&case), "", "{label} case {n}");
        }
        assert!(
            stderr.contains("Error: the sweep did not run every case to completion: 4 timed out."),
            "{label}: {stderr}"
        );
    }
}

/// The wing box written by the app (`write_case`), resolved enough that snappyHexMesh runs
/// for minutes: base 1000 mm (a quick blockMesh), wing level 8.
fn wing_folder(installation: &OpenFoamInstallation) -> PathBuf {
    use geometry::domain::DomainBox;
    use geometry::mesh::TriangleMesh;
    use geometry::patch::{Patch, PatchSet};
    use meshing::case_writer::{write_case, LengthUnit, MeshSettings, PatchLevels};
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/real-solver")
        .join(installation.version.label())
        .join("headless-timeout-mesh");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("project")).unwrap();
    std::fs::create_dir_all(folder.join("wing")).unwrap();
    let folder = folder.canonicalize().unwrap();
    let folder = PathBuf::from(folder.to_string_lossy().trim_start_matches(r"\\?\"));
    let (x, y, z) = (1000.0f32, 100.0f32, 200.0f32);
    let mesh = TriangleMesh {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [x, 0.0, 0.0],
            [x, y, 0.0],
            [0.0, y, 0.0],
            [0.0, 0.0, z],
            [x, 0.0, z],
            [x, y, z],
            [0.0, y, z],
        ],
        triangles: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ],
    };
    let patches = PatchSet {
        patches: vec![Patch {
            name: "wing".to_string(),
            face_indices: (0..12).collect(),
            kind: Default::default(),
        }],
    };
    let domain = DomainBox {
        upstream_chords: 10.0,
        downstream_chords: 20.0,
        ..Default::default()
    };
    let settings = MeshSettings {
        base_cell_size: Some(1000.0),
        surface_levels: vec![PatchLevels {
            patch: "wing".to_string(),
            min: 8,
            max: 8,
            derived: false,
        }],
        ..MeshSettings::default()
    };
    write_case(
        &folder.join("wing"),
        &mesh,
        LengthUnit::Millimetre,
        &domain,
        &[],
        &patches,
        [-5000.0, 50.0, 100.0],
        &settings,
    )
    .expect("write_case");
    folder
}

/// Issue #92 — Ctrl+C (sent as the console's Ctrl+Break, which reaches a separate process
/// group) stops the case that is solving, names it cancelled, starts no other case, leaves no
/// solver process behind, and exits 1 after printing every case's result line.
#[cfg(windows)]
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11, and a console"]
fn real_headless_ctrl_c_stops_the_sweep() {
    use std::io::{BufRead, BufReader};
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Console::{GenerateConsoleCtrlEvent, CTRL_BREAK_EVENT};
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    for (installation, tutorial, dict) in installations() {
        let label = installation.version.label();
        let folder = pitzdaily_folder("headless-ctrl-c", &installation, tutorial, dict);
        write_sweep(
            &folder,
            "pitzDaily",
            1,
            None,
            &["end_time = 2000", "end_time = 5", "end_time = 5"],
        );
        let mut child = headless(&folder, &installation)
            .creation_flags(CREATE_NEW_PROCESS_GROUP)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut all = String::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = tx.send(line.clone());
                all.push_str(&line);
                all.push('\n');
            }
            all
        });
        // Wait for case 1 to mesh and solve for a few seconds.
        let case1 = folder.join("sweep-variants/case-0001");
        let deadline = Instant::now() + Duration::from_secs(120);
        while !case1.join("mesh.log").is_file() {
            assert!(Instant::now() < deadline, "{label}: case 1 never meshed");
            std::thread::sleep(Duration::from_millis(200));
        }
        std::thread::sleep(Duration::from_secs(8));
        // SAFETY: plain Win32 call with a process-group id we own.
        let sent = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id()) };
        assert_ne!(
            sent, 0,
            "{label}: this test needs a console to send Ctrl+Break"
        );
        let sent_at = Instant::now();
        let status = child.wait().unwrap();
        let stopped_in = sent_at.elapsed();
        let mut stdout = String::new();
        std::io::Read::read_to_string(&mut child.stdout.take().unwrap(), &mut stdout).unwrap();
        let stderr = reader.join().unwrap();
        drop(rx);
        eprintln!("{label} (stopped in {stopped_in:?}): {stderr}");
        assert_eq!(status.code(), Some(1), "{label}: {stderr}");
        assert!(
            stopped_in < Duration::from_secs(20),
            "{label}: {stopped_in:?}"
        );
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            [
                "case-0001: failed",
                "case-0002: failed",
                "case-0003: failed"
            ],
            "{label}"
        );
        assert!(
            stderr.contains("Ctrl+C: stopping the running cases; no further case will start."),
            "{label}"
        );
        assert!(
            stderr.contains(
                "case-0001: failed (cancelled by Ctrl+C while solving (see run.log) and was \
                 stopped; run the sweep again to finish it)"
            ),
            "{label}: {stderr}"
        );
        for n in [2, 3] {
            assert!(
                stderr.contains(&format!(
                    "case-{n:04}: failed (not started: the sweep was cancelled by Ctrl+C; run \
                     the sweep again to finish it)"
                )),
                "{label}: {stderr}"
            );
            assert!(
                !stderr.contains(&format!("case-{n:04}: started")),
                "{label}: {stderr}"
            );
        }
        assert!(
            stderr.contains(
                "Error: the sweep did not run every case to completion: 1 cancelled by Ctrl+C, 2 not started."
            ),
            "{label}: {stderr}"
        );
        assert_eq!(
            processes_left_for(&case1),
            "",
            "{label}: solver process left"
        );
        // The never-started cases are not in the Run History; the cancelled one is.
        let history =
            std::fs::read_to_string(folder.join("project/Study.runs.json")).expect("history");
        assert!(history.contains("case-0001"), "{label}");
        assert!(!history.contains("case-0002"), "{label}");
    }
}
