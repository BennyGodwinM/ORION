//! TOR-04-dOtQK8Z against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 at
//! /usr/lib/openfoam/openfoam2406 and OpenFOAM 11 at /opt/openfoam11): one headless sweep with a
//! case that fails and a case that completes exits 1, and stderr names the failed case and what
//! to do next. Nothing is mocked. Run with:
//!
//! ```text
//! cargo test -p app --test real_headless_exit_codes -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! Debug builds only (the runs use the debug-only `--app-state` switch). Each case runs its
//! solver on 1 core and the sweep runs one case at a time, so at most 1 core.
#![cfg(debug_assertions)]

use std::path::{Path, PathBuf};
use std::process::Output;
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion};

fn installations() -> [(OpenFoamInstallation, &'static str); 2] {
    [
        (
            OpenFoamInstallation::new(
                "Ubuntu",
                "/usr/lib/openfoam/openfoam2406",
                OpenFoamVersion::V2406,
            ),
            "incompressible/simpleFoam/pitzDaily",
        ),
        (
            OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            "incompressibleFluid/pitzDailySteady",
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

/// A scratch folder holding `pitzDaily`: that version's tutorial, meshed by hand with its own
/// blockMesh (so the sweep's cases are about the solve), plus a project folder.
fn pitzdaily_folder(installation: &OpenFoamInstallation, tutorial: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/real-solver")
        .join(installation.version.label())
        .join("headless-exit-codes");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("project")).unwrap();
    let folder = folder.canonicalize().unwrap();
    let folder = PathBuf::from(folder.to_string_lossy().trim_start_matches(r"\\?\"));
    let base = folder.join("pitzDaily");
    let base_wsl = wsl2_bridge::windows_to_wsl_path(&base).unwrap();
    let setup = wsl_script(
        r#"env_file="$1"; tut="$2"; case="$3"; set --; . "$env_file" >/dev/null 2>&1 && cp -r "$FOAM_TUTORIALS/$tut" "$case" && if [ ! -f "$case/system/blockMeshDict" ]; then cp "$FOAM_TUTORIALS/resources/blockMesh/pitzDaily" "$case/system/blockMeshDict"; fi && blockMesh -case "$case" > "$case/log.blockMesh" 2>&1"#,
        &[&installation.bashrc(), tutorial, &base_wsl],
    );
    assert!(setup.status.success(), "{setup:?}");
    folder
}

/// TOR-04-dOtQK8Z — Given a sweep of two cases, one whose solver cannot run and one that runs to
/// completion, When the Tool is Run with 'run-script sweep.toml --headless --openfoam <version>',
/// Then the exit code is 1, stdout has one line per case, and stderr names the failed case and
/// its cause, how many failed, and the next action. The failing case sets
/// `kinematic_viscosity = 1e300`, with which the solver diverges and crashes (a floating-point exception).
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11"]
fn real_headless_a_failed_case_makes_the_sweep_exit_1() {
    for (installation, tutorial) in installations() {
        let label = installation.version.label();
        let folder = pitzdaily_folder(&installation, tutorial);
        std::fs::write(
            folder.join("sweep.toml"),
            "project = \"project/Study.orion.json\"\nbase_case = \"pitzDaily\"\n\
             concurrency = 1\n\n[[combinations]]\nend_time = 5\n\n[[combinations]]\n\
             end_time = 5\nkinematic_viscosity = 1e300\n",
        )
        .unwrap();
        std::fs::write(folder.join("app-state.json"), "{}").unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_orion"))
            .current_dir(&folder)
            .args(["run-script", "sweep.toml", "--headless", "--openfoam"])
            .arg(installation.key())
            .arg("--app-state")
            .arg(folder.join("app-state.json"))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        eprintln!("{label}: stdout {stdout}\n{label}: stderr {stderr}");
        assert_eq!(out.status.code(), Some(1), "{label}: {stderr}");
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            ["case-0001: completed", "case-0002: failed"],
            "{label}"
        );
        assert!(
            stderr.contains("case-0002: failed ("),
            "{label}: the failure is named: {stderr}"
        );
        assert!(
            stderr.contains(
                "Error: the sweep did not run every case to completion: 1 failed. Each one's \
                 line above names the cause; fix the failed cases"
            ),
            "{label}: {stderr}"
        );
        let log1 = std::fs::read_to_string(folder.join("sweep-variants/case-0001/run.log"))
            .expect("case 1 ran");
        assert!(log1.trim_end().ends_with("End"), "{label}");
    }
}
