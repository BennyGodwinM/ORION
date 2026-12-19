//! MSH-27, opt-in (`ORION_REAL_MSH27=1`, Linux with OpenFOAM v2406 at
//! `/usr/lib/openfoam/openfoam2406`, ~30 s): the MRF fan tutorial (`simpleFoam/mixerVessel2D`,
//! a stirred vessel whose rotor turns at 1000 rpm) run to convergence with ORION's own rotor
//! zone.
//!
//! The tutorial is meshed as it ships (`m4` + `blockMesh`). Then ORION's `RotorZone` replaces
//! the tutorial's MRF set-up: its `topoSetDict` makes the zone `orionRotor` from the cells inside
//! the rotor's cylinder (radius 0.06 m, the rotor block's outer edge; the mesh is scaled by 0.1)
//! and its `MRFProperties` spins that zone at 1000 rpm about z. `topoSet` runs, then `simpleFoam`
//! through ORION's own `RunSession` (the `wsl.exe` route, with a shim on Linux), with residual
//! targets in `residualControl` so the solver stops when they are met.
//!
//! - MSH-27.1: `MRFProperties` read back as OpenFOAM text has the origin, the unit axis and
//!   omega = 1000 rpm in rad/s; the zone has the same cells as the tutorial's own `rotor` zone.
//! - MSH-27.2: the run ends Converged (OpenFOAM printed `SIMPLE solution converged`) before its
//!   end time.
//!
//! Run with `ORION_REAL_MSH27=1 cargo test -p run-control --test real_msh27_mixer_mrf --
//! --nocapture`.

use meshing::rotor_zone::{cell_zone_size, Rotation, RotorZone};
use run_control::session::{RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion, Wsl2Bridge};

const OPENFOAM: &str = "/usr/lib/openfoam/openfoam2406";

/// `C:/tmp/<leaf>`, made to resolve on Linux: the runner only takes a Windows drive path and
/// hands it to WSL2 as `/mnt/c/...`; `/mnt/c` and `/C:` link to `/` and the working directory is
/// `/`, so both names are `/tmp/<leaf>`.
fn case_root(leaf: &str) -> PathBuf {
    #[cfg(unix)]
    {
        for link in ["/mnt/c", "/C:"] {
            if std::fs::symlink_metadata(link).is_err() {
                std::os::unix::fs::symlink("/", link).unwrap();
            }
        }
        std::env::set_current_dir("/").unwrap();
        PathBuf::from(format!("C:/tmp/{leaf}"))
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join(leaf)
    }
}

/// A `wsl.exe` on PATH that runs its command directly (Linux only).
fn install_wsl_shim() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("orion-wsl-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("wsl.exe");
        std::fs::write(
            &shim,
            "#!/bin/bash\nwhile [ $# -gt 0 ]; do case \"$1\" in -d) shift 2;; --exec|-e) shift; \
             break;; *) break;; esac; done\nexec \"$@\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![dir];
        paths.extend(std::env::split_paths(&path));
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
    }
}

fn openfoam(case: &Path, script: &str) {
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!(". {OPENFOAM}/etc/bashrc && cd \"$1\" && {script}"))
        .arg("bash")
        .arg(case)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{script} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A top-level `key value;` of an OpenFOAM dictionary text, value as written.
fn entry<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix(key)?;
        rest.starts_with(char::is_whitespace)
            .then(|| rest.trim().trim_end_matches(';').trim())
    })
}

fn vector(text: &str) -> Vec<f64> {
    text.trim_matches(|c| c == '(' || c == ')')
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect()
}

#[test]
fn real_msh27_mixer_vessel_mrf_runs_to_convergence() {
    if std::env::var("ORION_REAL_MSH27").as_deref() != Ok("1") {
        eprintln!("skipped: set ORION_REAL_MSH27=1 (needs OpenFOAM v2406)");
        return;
    }
    let root = case_root(&format!("orion-real-msh27-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    install_wsl_shim();
    let case = root.join("mixerVessel2D");
    let tutorial = format!("{OPENFOAM}/tutorials/incompressible/simpleFoam/mixerVessel2D");
    assert!(Command::new("cp")
        .arg("-r")
        .arg(&tutorial)
        .arg(&case)
        .status()
        .unwrap()
        .success());
    openfoam(
        &case,
        "cp -r 0.orig 0 && m4 system/blockMeshDict.m4 > system/blockMeshDict && blockMesh",
    );

    // ORION's rotor zone in place of the tutorial's MRF set-up.
    let zone = RotorZone {
        name: "orionRotor".into(),
        origin: [0.0, 0.0, 0.0],
        axis: [0.0, 0.0, 2.0],
        radius: 0.06,
        extent: 10.0,
        rotation: Rotation::Rpm(1000.0),
        non_rotating_patches: Vec::new(),
    };
    zone.write_files(&case).unwrap();
    openfoam(&case, "topoSet");

    // MSH-27.1: the file says what was asked, read as OpenFOAM text.
    let mrf = std::fs::read_to_string(case.join("constant/MRFProperties")).unwrap();
    println!("{mrf}");
    assert_eq!(entry(&mrf, "cellZone"), Some("orionRotor"));
    assert_eq!(vector(entry(&mrf, "origin").unwrap()), vec![0.0, 0.0, 0.0]);
    assert_eq!(vector(entry(&mrf, "axis").unwrap()), vec![0.0, 0.0, 1.0]);
    let omega: f64 = entry(&mrf, "omega").unwrap().parse().unwrap();
    let expected = 1000.0 * 2.0 * std::f64::consts::PI / 60.0;
    assert!(
        (omega - expected).abs() < 1e-9,
        "omega {omega}, expected {expected}"
    );
    let ours = cell_zone_size(&case, "orionRotor").unwrap();
    let tutorials = cell_zone_size(&case, "rotor").unwrap();
    println!("orionRotor {ours} cells, tutorial rotor zone {tutorials} cells");
    assert_eq!(
        ours, tutorials,
        "the rotor zone should be the rotor block's cells"
    );

    // Residual targets, a long end time: the run must stop on them.
    let solution = case.join("system/fvSolution");
    let text = std::fs::read_to_string(&solution).unwrap();
    let text = text.replacen(
        "SIMPLE\n{",
        "SIMPLE\n{\n    residualControl\n    {\n        p               1e-5;\n        U          \
              1e-6;\n        \"(k|epsilon)\"   1e-6;\n    }\n",
        1,
    );
    assert!(text.contains("residualControl"), "{text}");
    std::fs::write(&solution, text).unwrap();
    let control = case.join("system/controlDict");
    let text = std::fs::read_to_string(&control).unwrap();
    let text: String = text
        .lines()
        .map(|l| match l.split_whitespace().next() {
            Some("endTime") => "endTime         5000;".to_string(),
            Some("writeInterval") => "writeInterval   5000;".to_string(),
            _ => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&control, text).unwrap();

    // MSH-27.2: ORION's own run.
    let installation = OpenFoamInstallation::new("Ubuntu", OPENFOAM, OpenFoamVersion::V2406);
    let mut session = RunSession::start(
        &installation,
        &case,
        Box::new(Wsl2Bridge::for_installation(&installation)),
        1,
    )
    .expect("simpleFoam starts");
    let deadline = Instant::now() + Duration::from_secs(600);
    while session.status == RunStatus::Running {
        assert!(Instant::now() < deadline, "the run took too long");
        session.poll();
        std::thread::sleep(Duration::from_millis(50));
    }
    let log = session.log_text().to_string();
    let last_time = log
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("Time = "))
        .unwrap_or("none");
    println!("status {:?}, last iteration {last_time}", session.status);
    assert!(
        log.contains("SIMPLE solution converged in"),
        "the solver did not report convergence:\n{}",
        &log[log.len().saturating_sub(3000)..]
    );
    assert_eq!(session.status, RunStatus::Converged);
    let iterations: u32 = last_time.trim().parse().unwrap();
    assert!(
        iterations < 5000,
        "stopped at the end time, not by convergence"
    );
    let _ = std::fs::remove_dir_all(&root);
}
