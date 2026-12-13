//! Issue #97 against the real solvers (WSL2 "Ubuntu", OpenFOAM v2406 and OpenFOAM 11 —
//! docs/implementation-plan.md §7.1). Each version's own steady pitzDaily tutorial is cloned and
//! meshed with `blockMesh`; its `controlDict` is replaced by the one the app's mesher writes plus a
//! hand-added `prec 6;` and `writePrecision $prec;` with a two-line `/* … */` comment. Then, through ORION's own
//! `case_writer::dict_writer::write_case` and the real `RunSession`:
//!
//! 1. Monitoring on, Wall patches `upperWall` and `lowerWall`: the solver runs with the raised,
//!    marked `writePrecision` line (`foamDictionary` reads 12; the open comment still closes) and
//!    writes both patches' forces.
//! 2. The mesh's `lowerWall` patch is renamed `bottomWall` (the patch leaves the mesh) and the
//!    case is written with monitoring off: the `lowerWall_forces` entry ORION wrote is
//!    removed with the others, the solver runs, OpenFOAM's own `foamDictionary` reads
//!    `writePrecision` back as `$prec` = 6, the user's comment is intact, and Post-Processing
//!    reports monitoring off.
//!
//! Run with
//! `cargo test -p app --test real_force_monitoring_off -- --ignored --test-threads=1 --nocapture`.

use case_writer::units::LengthUnit;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
use run_control::session::{RunEvent, RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

/// The user's own precision entries: a macro value (not an integer) and a `/* … */` comment
/// spanning two lines (PR #105 review).
const USER_LINE: &str =
    "prec            6;\nwritePrecision $prec; /* field output digits,\n   set above */";

/// `writePrecision` as OpenFOAM's own `foamDictionary` reads it, macros expanded.
fn openfoam_write_precision(installation: &OpenFoamInstallation, wsl_case: &str) -> String {
    let label = installation.version.label();
    let (code, value) = run(
        installation,
        "foamDictionary",
        &[
            "-expand".to_string(),
            format!("{wsl_case}/system/controlDict"),
        ],
    );
    assert_eq!(code, 0, "{label}: foamDictionary failed\n{value}");
    // `-expand` prints the whole dictionary as OpenFOAM parsed it (comments gone, macros
    // expanded); the top-level entry is the unindented `writePrecision` line.
    value
        .lines()
        .find_map(|l| l.strip_prefix("writePrecision"))
        .and_then(|rest| rest.trim().strip_suffix(';'))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| panic!("{label}: no top-level writePrecision\n{value}"))
}

fn case_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-real-97-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs `program args` through the bridge to completion; returns its exit code and output.
fn run(installation: &OpenFoamInstallation, program: &str, args: &[String]) -> (i32, String) {
    let mut bridge = Wsl2Bridge::for_installation(installation);
    bridge
        .start(&installation.distribution, program, args)
        .unwrap_or_else(|e| panic!("{program} could not start: {e:?}"));
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut log = String::new();
    loop {
        for line in bridge.poll_output() {
            log.push_str(&line);
            log.push('\n');
        }
        if let Some(code) = bridge.try_wait() {
            for line in bridge.poll_output() {
                log.push_str(&line);
                log.push('\n');
            }
            return (code.unwrap_or(-1), log);
        }
        assert!(Instant::now() < deadline, "{program} timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The `controlDict` the app's mesher writes (`meshing::case_writer`), with a short `endTime`
/// and the user's own `writePrecision` line.
fn control_dict() -> String {
    "FoamFile\n{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    \
     object      controlDict;\n}\n\nstartFrom       latestTime;\nstopAt          endTime;\n\
     endTime         5;\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   5;\n"
        .to_string()
        + USER_LINE
        + "\n"
}

fn state(walls: &[&str], monitoring: bool) -> WizardState {
    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: "10".to_string(),
        turbulence_intensity_text: "5".to_string(),
        turbulence_length_scale_text: "0.001".to_string(),
        kinematic_viscosity_text: "1e-5".to_string(),
        force_monitoring: monitoring,
        ..WizardState::default()
    };
    if monitoring {
        state.moment_centre_text = ["0".into(), "0".into(), "0".into()];
        state.freestream_density_text = "1.225".to_string();
        state.reference_length_text = "0.1".to_string();
        state.reference_area_text = "0.001".to_string();
        state.drag_direction_text = "(1, 0, 0)".to_string();
        state.lift_direction_text = "(0, 1, 0)".to_string();
        state.reference_lengths_in_project_unit = true;
    }
    let mut patches = vec![
        ("inlet", "patch", Some(PatchRole::Inlet)),
        ("outlet", "patch", Some(PatchRole::Outlet)),
    ];
    patches.extend(walls.iter().map(|w| (*w, "wall", Some(PatchRole::Wall))));
    patches.push(("frontAndBack", "empty", None));
    let mesh: Vec<MeshPatch> = patches
        .iter()
        .map(|(name, t, _)| MeshPatch {
            name: name.to_string(),
            patch_type: Some(t.to_string()),
        })
        .collect();
    state.seed_patch_roles(&mesh);
    for (assignment, (_, _, role)) in state.patch_roles.iter_mut().zip(&patches) {
        assignment.role = *role;
    }
    state
}

fn solve(installation: &OpenFoamInstallation, case: &Path, what: &str) -> String {
    let label = installation.version.label();
    let mut session = RunSession::start(
        installation,
        case,
        Box::new(Wsl2Bridge::for_installation(installation)),
        1,
    )
    .expect("the solver starts");
    let deadline = Instant::now() + Duration::from_secs(600);
    while session.status == RunStatus::Running {
        if let RunEvent::Failed(f) = session.poll() {
            panic!(
                "{label} {what}: the solver failed: {f}\n{}",
                session.log_text()
            );
        }
        assert!(Instant::now() < deadline, "{label} {what}: solve timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
    let log = session.log_text().to_string();
    assert_ne!(session.status, RunStatus::Failed, "{label} {what}: {log}");
    assert!(log.contains("End"), "{label} {what}: ran to its end\n{log}");
    log
}

#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn real_issue_97_monitoring_off_after_a_patch_left_the_mesh_on_both_versions() {
    let evidence = std::env::var_os("ORION_EVIDENCE_DIR")
        .or_else(|| std::env::var_os("STOKESFOAM_EVIDENCE_DIR"))
        .map(PathBuf::from);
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
        let case = dir.join("case");
        let wsl_case = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        for (program, args) in [
            (
                "foamCloneCase",
                vec![tutorial.to_string(), wsl_case.clone()],
            ),
            ("blockMesh", vec!["-case".to_string(), wsl_case.clone()]),
        ] {
            let (code, log) = run(&installation, program, &args);
            assert_eq!(code, 0, "{label}: {program} failed\n{log}");
        }
        let control_path = case.join("system/controlDict");
        std::fs::write(&control_path, control_dict()).unwrap();

        // 1. Monitoring on.
        case_writer::dict_writer::write_case(
            &case,
            &state(&["upperWall", "lowerWall"], true),
            Some(LengthUnit::Metre),
        )
        .expect("the case is written with monitoring on");
        let on = std::fs::read_to_string(&control_path).unwrap();
        assert!(
            on.contains("lowerWall_forces") && on.contains("upperWall_forces"),
            "{on}"
        );
        let raised = on
            .lines()
            .find(|l| l.starts_with("writePrecision"))
            .expect("a writePrecision line");
        assert!(
            raised.starts_with("writePrecision  12; /* field output digits,"),
            "{raised}"
        );
        assert!(on.contains("\n   set above */\n"), "{on}");
        // OpenFOAM reads the raised value: the user's open comment still closes on its line.
        assert_eq!(
            openfoam_write_precision(&installation, &wsl_case),
            "12",
            "{label}\n{on}"
        );
        let on_log = solve(&installation, &case, "monitoring on");
        assert!(
            case.join("postProcessing/lowerWall_forces").is_dir(),
            "{label}: lowerWall forces written"
        );
        // Issue #43: this version's real forces output (v2406 `force.dat`/`moment.dat`, OpenFOAM
        // 11 `forces.dat`) is read by Post-Processing's reader for both wall patches.
        let mut forces_files = Vec::new();
        for patch in ["upperWall", "lowerWall"] {
            let forces = post_processing::forces_reader::read_patch_forces(&case, patch)
                .unwrap_or_else(|e| panic!("{label}: {patch} real forces output not read: {e:?}"));
            assert!(
                forces.force.total().iter().any(|v| *v != 0.0),
                "{label}: {patch}: {forces:?}"
            );
            let time = post_processing::field_reader::find_latest_time_dir(
                &case.join(format!("postProcessing/{patch}_forces")),
            )
            .expect("forces time dir");
            for f in ["forces.dat", "force.dat", "moment.dat"] {
                if let Ok(text) = std::fs::read_to_string(time.join(f)) {
                    forces_files.push((format!("{patch}_{f}"), text));
                }
            }
            eprintln!("{label}: {patch} read: {forces:?}");
        }

        // 2. `lowerWall` leaves the mesh; monitoring off.
        let boundary_path = case.join("constant/polyMesh/boundary");
        let boundary = std::fs::read_to_string(&boundary_path).unwrap();
        std::fs::write(&boundary_path, boundary.replace("lowerWall", "bottomWall")).unwrap();
        std::fs::remove_dir_all(case.join("postProcessing")).unwrap();
        // The renamed mesh starts from 0 again: a solved time directory still names `lowerWall`.
        for entry in std::fs::read_dir(&case).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.parse::<f64>().is_ok_and(|t| t > 0.0) {
                std::fs::remove_dir_all(entry.path()).unwrap();
            }
        }
        let off_state = state(&["upperWall", "bottomWall"], false);
        case_writer::dict_writer::write_case(&case, &off_state, Some(LengthUnit::Metre))
            .expect("the case is written with monitoring off");
        let off = std::fs::read_to_string(&control_path).unwrap();
        assert!(
            !off.contains("_forces"),
            "{label}: no forces entry left\n{off}"
        );
        assert!(!off.contains("forceCoeffs1"), "{label}\n{off}");
        assert!(!off.contains("ORION"), "{label}: no marker left\n{off}");
        assert!(
            off.contains("writePrecision  $prec; /* field output digits,\n   set above */\n"),
            "{label}: the user's macro value and comment restored\n{off}"
        );
        let off_log = solve(&installation, &case, "monitoring off");
        assert!(
            !case
                .join("postProcessing")
                .join("upperWall_forces")
                .exists(),
            "{label}: no forces output with monitoring off"
        );
        assert_eq!(
            openfoam_write_precision(&installation, &wsl_case),
            "6",
            "{label}: OpenFOAM reads writePrecision $prec = 6\n{off}"
        );
        let state = post_processing::forces_reader::read_force_breakdown(
            &case,
            &["upperWall".to_string(), "bottomWall".to_string()],
            post_processing::derived_fields::KINEMATIC_PRESSURE_UNIT,
        );
        assert!(
            matches!(
                state,
                post_processing::forces_reader::ForceBreakdownState::MonitoringOff
            ),
            "{label}: {state:?}"
        );
        eprintln!("{label}: PASS (on → off with lowerWall gone; writePrecision back to 6)");
        if let Some(evidence) = &evidence {
            let out = evidence.join(label);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("controlDict.on"), &on).unwrap();
            std::fs::write(out.join("controlDict.off"), &off).unwrap();
            std::fs::write(out.join("solve-on.log"), &on_log).unwrap();
            std::fs::write(out.join("solve-off.log"), &off_log).unwrap();
            for (name, text) in &forces_files {
                std::fs::write(out.join(name), text).unwrap();
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
