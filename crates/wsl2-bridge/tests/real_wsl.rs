//! Epic 5VCJdAl against the real WSL2 backend: the reference machine's "Ubuntu" distribution with
//! OpenFOAM v2406 at /usr/lib/openfoam/openfoam2406 and OpenFOAM 11 at /opt/openfoam11
//! (docs/implementation-plan.md §7.1 — nightly/weekly validation, not the fast suite). Run with
//! `cargo test -p wsl2-bridge --test real_wsl -- --ignored --test-threads=1`.

use std::process::Command;
use std::time::{Duration, Instant};
use wsl2_bridge::installation::{
    detect_all, wsl_unc_to_distro_path, FolderProbe, InstallationProbe, WslProbe,
};
use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const NEEDS_WSL: &str = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11";

/// Runs `script` in Ubuntu with `args` as its positional parameters (never interpolated).
fn wsl_script(script: &str, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-d", "Ubuntu", "--exec", "bash", "-c", script, "sf-test"]);
    cmd.args(args);
    cmd.output().expect("wsl.exe runs")
}

/// Runs `program args…` through the bridge for `installation`, returning (exit code, output).
fn run(installation: &OpenFoamInstallation, program: &str, args: &[&str]) -> (i32, String) {
    let mut bridge = Wsl2Bridge::for_installation(installation);
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    bridge
        .start(&installation.distribution, program, &args)
        .expect("starts");
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut out = String::new();
    loop {
        for line in bridge.poll_output() {
            out.push_str(&line);
            out.push('\n');
        }
        if let Some(code) = bridge.try_wait() {
            std::thread::sleep(Duration::from_millis(200));
            for line in bridge.poll_output() {
                out.push_str(&line);
                out.push('\n');
            }
            return (code.expect("waits"), out);
        }
        assert!(Instant::now() < deadline, "{program} timed out:\n{out}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The `Version:` value in an OpenFOAM log banner (its first word: ESI pads the banner's box).
fn banner_version(log: &str) -> Option<String> {
    log.lines()
        .find_map(|l| l.split("Version:").nth(1))
        .and_then(|v| v.split_whitespace().next())
        .map(str::to_string)
}

/// The banner number each version prints: OpenFOAM 11 prints "11"; ESI's OpenFOAM v2406
/// prints "2406" (its build line says `OPENFOAM=2406 ... version=2406`).
fn banner_number(version: OpenFoamVersion) -> &'static str {
    version.label().trim_start_matches('v')
}

/// TOR-04-pSBKRkN (real WSL2): detection lists "Ubuntu" with OpenFOAM v2406 at
/// /usr/lib/openfoam/openfoam2406 and OpenFOAM 11 at /opt/openfoam11, with no path typed.
/// RUN-03: on a real WSL2 machine with v2406 and 11.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11"]
fn test_tor_04_psbkrkn_real_detection_finds_both_installations() {
    let _ = NEEDS_WSL;
    let detection = detect_all(&WslProbe).expect("WSL2 answers");
    let ubuntu = detection
        .distributions
        .iter()
        .find(|d| d.name == "Ubuntu")
        .expect("Ubuntu listed");
    let installs = ubuntu.installations.as_ref().expect("Ubuntu looked inside");
    assert!(installs.contains(&OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406
    )));
    assert!(installs.contains(&OpenFoamInstallation::new(
        "Ubuntu",
        "/opt/openfoam11",
        OpenFoamVersion::V11
    )));
}

/// TOR-04-jhW5K1V (real WSL2) — Given a folder "/tmp/sf-inj/OF$(id>/tmp/orion-injected)/
/// OpenFOAM-11" containing an etc/bashrc, added with Browse… (its \\wsl.localhost path, as the
/// dialog returns it) and chosen, And /tmp/orion-injected deleted before the test, When
/// meshing a validated case starts with it, Then /tmp/orion-injected does not exist,
/// whether or not meshing succeeds, And it is deleted after the test.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11"]
fn test_tor_04_jhw5k1v_real_shell_characters_in_the_path_never_run() {
    let hostile = "/tmp/sf-inj/OF$(id>/tmp/orion-injected)/OpenFOAM-11";
    let case = "/tmp/sf-inj-case";
    // Arrange: the installation folder (its bashrc loads the real OpenFOAM 11), a validated
    // case (OpenFOAM 11's cavity), and no marker — every path a positional parameter.
    let setup = wsl_script(
        r#"rm -f /tmp/orion-injected; rm -rf /tmp/sf-inj "$2"; mkdir -p "$1/etc" && printf '. /opt/openfoam11/etc/bashrc\n' > "$1/etc/bashrc" && cp -r /opt/openfoam11/tutorials/incompressibleFluid/cavity "$2""#,
        &[hostile, case],
    );
    assert!(setup.status.success(), "{setup:?}");

    // "Browse…": the folder as the native dialog shows it (WSL maps `>` to U+F03E).
    let parent = std::path::Path::new(r"\\wsl.localhost\Ubuntu\tmp\sf-inj");
    let shown = std::fs::read_dir(parent)
        .expect("the share lists the folder")
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains("OF$(id"))
        .expect("the hostile folder is visible on the share");
    let shown = shown
        .join("tmp")
        .join("orion-injected)")
        .join("OpenFOAM-11");
    let (distribution, linux) = wsl_unc_to_distro_path(&shown).expect("inside WSL2");
    assert_eq!((distribution.as_str(), linux.as_str()), ("Ubuntu", hostile));
    let found = match WslProbe
        .probe_folder(&distribution, &linux)
        .expect("checked")
    {
        FolderProbe::Found(found) => found,
        other => panic!("{other:?}"),
    };
    let installation = found.supported("Ubuntu").expect("OpenFOAM 11");
    assert_eq!(installation.path, hostile);
    assert!(!marker_exists(), "the probe ran nothing from the path");

    // Act: start meshing with it.
    let (code, log) = run(&installation, "blockMesh", &["-case", case]);

    // Assert.
    assert!(
        !marker_exists(),
        "shell characters in the path ran as a command"
    );
    assert_eq!(code, 0, "{log}");
    assert_eq!(banner_version(&log).as_deref(), Some("11"), "{log}");

    // Clean up, marker included.
    let cleanup = wsl_script(
        r#"rm -f /tmp/orion-injected; rm -rf /tmp/sf-inj "$1""#,
        &[case],
    );
    assert!(cleanup.status.success());
    assert!(!marker_exists());
}

/// OpenFOAM drops whitespace from file names, so a case in "C:\Users\John Smith\..."
/// or a launch from "...\git projects" must still work, and the results must land in the real
/// case folder. Changes this process's working folder: run with `--test-threads=1`.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11"]
fn real_spaces_in_the_launch_folder_and_case_path_work_on_both_versions() {
    let root = std::env::temp_dir().join(format!("sf spaces {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let launch = root.join("launch from here");
    std::fs::create_dir_all(&launch).unwrap();
    let before = std::env::current_dir().unwrap();
    std::env::set_current_dir(&launch).unwrap();

    for (installation, tutorial) in [
        (
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            "incompressibleFluid/cavity",
        ),
        (
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
            "incompressible/icoFoam/cavity/cavity",
        ),
    ] {
        let label = installation.version.label();
        let case = root.join(format!("John Smith {label}")).join("my case");
        std::fs::create_dir_all(case.parent().unwrap()).unwrap();
        let case_wsl = wsl2_bridge::windows_to_wsl_path(&case).unwrap();
        let source = format!("{}/tutorials/{tutorial}", installation.path);
        let setup = wsl_script(r#"cp -r "$1" "$2""#, &[&source, &case_wsl]);
        assert!(setup.status.success(), "{label}: {setup:?}");

        for program in ["blockMesh", "checkMesh"] {
            let (code, log) = run(&installation, program, &["-case", &case_wsl]);
            assert_eq!(code, 0, "{label} {program}:\n{log}");
        }
        assert!(
            case.join("constant/polyMesh/points").is_file(),
            "{label}: the mesh is not in the case folder"
        );
    }

    std::env::set_current_dir(before).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

fn marker_exists() -> bool {
    wsl_script(r#"test -e "$1""#, &["/tmp/orion-injected"])
        .status
        .success()
}

/// TOR-04-YpbpMsh / TOR-04-FYjFDY2 (real WSL2): each installation's own solver runs in its own
/// environment — `foamRun -solver incompressibleFluid` under OpenFOAM 11 (banner "11"), and
/// `simpleFoam` under v2406 (banner "v2406").
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11"]
fn test_tor_04_ypbpmsh_real_each_version_runs_its_own_solver() {
    let setup = wsl_script(
        r#"rm -rf "$1" "$2"; cp -r /opt/openfoam11/tutorials/incompressibleFluid/cavity "$1" && cp -r /usr/lib/openfoam/openfoam2406/tutorials/incompressible/icoFoam/cavity/cavity "$2""#,
        &["/tmp/sf-dialect-11", "/tmp/sf-dialect-2406"],
    );
    assert!(setup.status.success(), "{setup:?}");
    for (installation, case) in [
        (
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            "/tmp/sf-dialect-11",
        ),
        (
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
            "/tmp/sf-dialect-2406",
        ),
    ] {
        let (code, log) = run(&installation, "blockMesh", &["-case", case]);
        assert_eq!(code, 0, "{log}");
        assert_eq!(
            banner_version(&log).as_deref(),
            Some(banner_number(installation.version)),
            "{log}"
        );
        let solver = installation.version.solver_command();
        let mut args: Vec<&str> = solver.args.iter().map(String::as_str).collect();
        args.extend(["-case", case, "-help"]);
        let (code, log) = run(&installation, solver.program, &args);
        assert_eq!(code, 0, "{} -help: {log}", solver.program);
    }
    let _ = wsl_script(
        r#"rm -rf "$1" "$2""#,
        &["/tmp/sf-dialect-11", "/tmp/sf-dialect-2406"],
    );
}
