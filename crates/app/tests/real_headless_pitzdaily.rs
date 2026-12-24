//! TOR-04-3mOGcaL against the real solvers (WSL2 "Ubuntu" with OpenFOAM v2406 at
//! /usr/lib/openfoam/openfoam2406 and OpenFOAM 11 at /opt/openfoam11 —
//! docs/implementation-plan.md §7.1 nightly validation). Run with
//! `cargo test -p app --test real_headless_pitzdaily -- --ignored --nocapture`.
//!
//! Debug builds only: the test points the run at its own empty app state with `--app-state`,
//! a debug-only flag (a release build has no test switches). In a release build this file
//! compiles to nothing, so `cargo test --release -- --ignored` skips it rather than failing.
#![cfg(debug_assertions)]

use std::path::{Path, PathBuf};
use wsl2_bridge::{OpenFoamInstallation, OpenFoamVersion};

/// Runs `script` in Ubuntu with `args` as positional parameters (never interpolated).
fn wsl_script(script: &str, args: &[&str]) -> std::process::Output {
    let mut cmd = std::process::Command::new("wsl.exe");
    cmd.args(["-d", "Ubuntu", "--exec", "bash", "-c", script, "sf-test"]);
    cmd.args(args);
    cmd.output().expect("wsl.exe runs")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// (latest time name, p, U flattened) of a case.
fn latest_p_u(case: &Path) -> (String, Vec<f64>, Vec<f64>) {
    let time = post_processing::field_reader::find_latest_time_dir(case).expect("a time dir");
    let cells = std::fs::read_to_string(case.join("constant/polyMesh/owner"))
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.split("nCells:").nth(1))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|n| n.trim_matches('"').parse::<usize>().ok())
        })
        .expect("cell count in the owner header");
    let fields = post_processing::field_reader::read_result_fields(&time).expect("fields");
    let p = fields.scalar_values("p", cells).expect("p");
    let u = fields
        .vector_values("U", cells)
        .expect("U")
        .into_iter()
        .flatten()
        .collect();
    (
        time.file_name().unwrap().to_string_lossy().into_owned(),
        p,
        u,
    )
}

fn relative_l2(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let diff: f64 = a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum();
    let norm: f64 = b.iter().map(|y| y * y).sum();
    (diff / norm).sqrt()
}

/// TOR-04-3mOGcaL — Given a base case "pitzDaily" holding that version's own pitzDaily tutorial
/// ("incompressible/simpleFoam/pitzDaily" for OpenFOAM v2406, "incompressibleFluid/pitzDailySteady"
/// for OpenFOAM 11) meshed by hand with that version's own blockMesh (the run meshes nothing),
/// And a sweep script "sweep.toml" with exactly one combination row that sets no parameter, When the Tool is Run with 'run-script sweep.toml --headless --openfoam
/// Ubuntu:v2406' on the v2406 tutorial and again with '--openfoam Ubuntu:11' on the 11
/// tutorial, Then each run exits 0 and prints "case-0001: completed", each case's solver log ends
/// with "End", And each run's p and U differ from the same tutorial run by hand with that
/// version's own solver at the same iteration by at most 1e-6 relative L2.
/// RUN-04: pitzDaily runs to the end on both lines.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_tor_04_3mogcal_real_headless_pitzdaily_on_both_versions() {
    pitzdaily_on_both_versions(true);
}

/// Issue #94 — the same comparison, but the base case is the tutorial exactly as it ships, with
/// no `constant/polyMesh` and nothing copied in (OpenFOAM 11's pitzDailySteady ships its own
/// `system/blockMeshDict`, a marked copy of the resource its Allrun names). The headless run meshes it
/// with blockMesh and checkMesh (`mesh.log`, no snappyHexMesh) before solving, and the result
/// matches the tutorial meshed and run by hand.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_issue_94_real_headless_meshes_an_unmeshed_pitzdaily_on_both_versions() {
    pitzdaily_on_both_versions(false);
}

/// `blockMesh -case <case>` (with `-dict $FOAM_TUTORIALS/<dict>` when `dict` is not empty) with
/// the installation's own environment.
fn block_mesh(installation: &OpenFoamInstallation, case: &Path, dict: &str) {
    let case_wsl = wsl2_bridge::windows_to_wsl_path(case).unwrap();
    let out = wsl_script(
        r#"env_file="$1"; case="$2"; dict="$3"; set --; . "$env_file" >/dev/null 2>&1 && if [ -n "$dict" ]; then blockMesh -case "$case" -dict "$FOAM_TUTORIALS/$dict"; else blockMesh -case "$case"; fi > "$case/log.blockMesh" 2>&1"#,
        &[&installation.bashrc(), &case_wsl, dict],
    );
    assert!(out.status.success(), "blockMesh by hand: {out:?}");
}

/// PR #106 review — the cases headless meshing refuses rather than guess or destroy, on the
/// real solvers: (a) OpenFOAM 11's `incompressibleFluid/pitzDaily` as it ships has no mesh and
/// no system/blockMeshDict (its Allrun meshes from `$FOAM_TUTORIALS/resources/blockMesh/
/// pitzDaily`), and (b) on both versions, pitzDaily meshed by hand and decomposed with
/// `decomposePar`, its root `constant/polyMesh` then removed, leaving only the decomposed mesh.
/// Each case fails with the named fix, nothing is meshed, and the processor folders survive.
#[test]
#[ignore = "needs WSL2 'Ubuntu' with OpenFOAM v2406 and OpenFOAM 11 (nightly validation)"]
fn test_pr_106_real_headless_refuses_unmeshable_and_decomposed_cases() {
    let root = std::env::temp_dir().join(format!(
        "orion-real-headless-refusals-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let v2406 = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let v11 = OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11);
    let cases = [
        (&v11, "incompressibleFluid/pitzDaily", false),
        (&v2406, "incompressible/simpleFoam/pitzDaily", true),
        (&v11, "incompressibleFluid/pitzDailySteady", true),
    ];
    for (installation, tutorial, decompose) in cases {
        let label = installation.version.label();
        let dir = root.join(format!(
            "{label}-{}",
            if decompose { "decomposed" } else { "raw" }
        ));
        let base = dir.join("pitzDaily");
        std::fs::create_dir_all(dir.join("project")).unwrap();
        let base_wsl = wsl2_bridge::windows_to_wsl_path(&base).unwrap();
        let setup = wsl_script(
            r#"env_file="$1"; tut="$2"; case="$3"; decompose="$4"; set --; . "$env_file" >/dev/null 2>&1 && cp -r "$FOAM_TUTORIALS/$tut" "$case" || exit 1; if [ "$decompose" = yes ]; then printf 'FoamFile { format ascii; class dictionary; object decomposeParDict; }\nnumberOfSubdomains 2;\nmethod scotch;\n' > "$case/system/decomposeParDict" && blockMesh -case "$case" > "$case/log.blockMesh" 2>&1 && decomposePar -case "$case" > "$case/log.decomposePar" 2>&1 && mv "$case/constant/polyMesh" "$case/polyMesh.moved"; fi"#,
            &[
                &installation.bashrc(),
                tutorial,
                &base_wsl,
                if decompose { "yes" } else { "no" },
            ],
        );
        assert!(setup.status.success(), "{label} {tutorial}: {setup:?}");
        if decompose {
            assert!(base.join("processor1/constant/polyMesh/faces").is_file());
        } else {
            assert!(!base.join("system/blockMeshDict").exists(), "{tutorial}");
        }
        std::fs::write(
            dir.join("sweep.toml"),
            "project = \"project/P.orion.json\"\nbase_case = \"pitzDaily\"\n\
             concurrency = 1\n\n[[combinations]]\n",
        )
        .unwrap();
        let state = dir.join("app-state.json");
        std::fs::write(&state, "{}").unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_orion"))
            .current_dir(&dir)
            .args(["run-script", "sweep.toml", "--headless", "--openfoam"])
            .arg(format!("Ubuntu:{label}"))
            .arg("--app-state")
            .arg(&state)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        eprintln!("{label} {tutorial}: {stderr}");
        // The sweep ran; the case failed with its cause (no case was stopped), so the sweep
        // exits 1 like any sweep with a failed case (#92 review, TOR-04-dOtQK8Z).
        assert_eq!(out.status.code(), Some(1), "{label}: {stderr}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "case-0001: failed"
        );
        let variant = dir.join("sweep-variants/case-0001");
        assert!(
            !variant.join("mesh.log").exists(),
            "{label}: nothing meshed"
        );
        assert!(!variant.join("run.log").exists(), "{label}: no solver");
        if decompose {
            assert!(
                stderr.contains(
                    "case-0001: failed (the case has no mesh in constant/polyMesh but a \
                     decomposed one in processor0, and meshing it would delete the processor \
                     folders"
                ),
                "{label}: {stderr}"
            );
            for n in 0..2 {
                assert!(
                    variant
                        .join(format!("processor{n}/constant/polyMesh/faces"))
                        .is_file(),
                    "{label}: processor{n} kept"
                );
            }
        } else {
            assert!(
                stderr.contains(
                    "case-0001: failed (the case has no mesh and no system/blockMeshDict to make \
                     one; put the case's blockMeshDict in system/blockMeshDict"
                ),
                "{label}: {stderr}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

fn pitzdaily_on_both_versions(meshed_by_hand: bool) {
    let root = std::env::temp_dir().join(format!(
        "orion-real-headless-pitzdaily-{}-{}",
        if meshed_by_hand { "meshed" } else { "unmeshed" },
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    for (installation, tutorial, block_mesh_dict) in [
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
            // OpenFOAM 11's own Allrun meshes it from the shared resources dictionary.
            "resources/blockMesh/pitzDaily",
        ),
    ] {
        let label = installation.version.label();
        let dir = root.join(label);
        let base = dir.join("pitzDaily");
        std::fs::create_dir_all(&dir).unwrap();
        // The tutorial, meshed with its own blockMesh step (as its Allrun does).
        let base_wsl = wsl2_bridge::windows_to_wsl_path(&base).unwrap();
        let bashrc = installation.bashrc();
        let setup = if meshed_by_hand {
            wsl_script(
                r#"env_file="$1"; tut="$2"; case="$3"; dict="$4"; set --; . "$env_file" >/dev/null 2>&1 && cp -r "$FOAM_TUTORIALS/$tut" "$case" && if [ -n "$dict" ]; then blockMesh -case "$case" -dict "$FOAM_TUTORIALS/$dict"; else blockMesh -case "$case"; fi > "$case/log.blockMesh" 2>&1"#,
                &[&bashrc, tutorial, &base_wsl, block_mesh_dict],
            )
        } else {
            // Issue #94: the tutorial exactly as it ships — no constant/polyMesh, nothing
            // copied in (OpenFOAM 11's pitzDailySteady ships system/blockMeshDict, a marked
            // copy of the shared resource its Allrun names).
            wsl_script(
                r#"env_file="$1"; tut="$2"; case="$3"; set --; . "$env_file" >/dev/null 2>&1 && cp -r "$FOAM_TUTORIALS/$tut" "$case" && test -f "$case/system/blockMeshDict" && test ! -e "$case/constant/polyMesh""#,
                &[&bashrc, tutorial, &base_wsl],
            )
        };
        assert!(setup.status.success(), "{label}: {setup:?}");

        // The same tutorial, run by hand with this version's own solver — meshed as its own
        // Allrun does (OpenFOAM 11: `-dict $FOAM_TUTORIALS/resources/blockMesh/pitzDaily`).
        let hand = dir.join("hand");
        copy_dir(&base, &hand);
        if !meshed_by_hand {
            block_mesh(&installation, &hand, block_mesh_dict);
        }
        let hand_wsl = wsl2_bridge::windows_to_wsl_path(&hand).unwrap();
        let solver = installation.version.solver_command();
        let mut argv = vec![bashrc.clone(), solver.program.to_string()];
        argv.extend(solver.args.iter().cloned());
        argv.extend(["-case".to_string(), hand_wsl]);
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        let by_hand = wsl_script(
            r#"env_file="$1"; shift; argv=("$@"); set --; . "$env_file" >/dev/null 2>&1; "${argv[@]}" > "${argv[-1]}/log.hand" 2>&1"#,
            &argv,
        );
        assert!(by_hand.status.success(), "{label}: hand run {by_hand:?}");

        // `run-script sweep.toml --headless --openfoam Ubuntu:<version>`.
        std::fs::create_dir_all(dir.join("project")).unwrap();
        let sweep = dir.join("sweep.toml");
        std::fs::write(
            &sweep,
            // Pinned: exactly one combination row that sets no parameter — the variant is the
            // tutorial unchanged.
            "project = \"project/PitzDaily.orion.json\"\nbase_case = \"pitzDaily\"\n\
             concurrency = 1\n\n[[combinations]]\n",
        )
        .unwrap();
        // No saved choice: the installation is the one `--openfoam` names.
        let state = dir.join("app-state.json");
        std::fs::write(&state, "{}").unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_orion"))
            .current_dir(&dir)
            .args(["run-script", "sweep.toml", "--headless", "--openfoam"])
            .arg(format!("Ubuntu:{label}"))
            .arg("--app-state")
            .arg(&state)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{label}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(stdout.trim(), "case-0001: completed", "{label}: stdout");
        let variant: PathBuf = dir.join("sweep-variants/case-0001");
        let history = std::fs::read_to_string(dir.join("project/PitzDaily.runs.json"))
            .expect("run history written");
        assert!(!history.contains("\"Failed\""), "{label}: {history}");
        let log = std::fs::read_to_string(variant.join("run.log")).expect("solver log");
        assert_eq!(
            log.lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .map(str::trim),
            Some("End"),
            "{label}: the solver log ends with End"
        );
        assert!(log.contains(solver.program), "{label}");
        let mesh_log = variant.join("mesh.log");
        if meshed_by_hand {
            assert!(
                !mesh_log.exists(),
                "{label}: a meshed case is not re-meshed"
            );
        } else {
            // Issue #94: meshed by blockMesh, checked by checkMesh, no snappyHexMesh.
            let text = std::fs::read_to_string(&mesh_log).expect("mesh.log");
            let stages: Vec<&str> = text.lines().filter(|l| l.starts_with("=== ")).collect();
            assert_eq!(
                stages,
                ["=== blockMesh ===", "=== checkMesh ==="],
                "{label}"
            );
            assert!(text.contains("Mesh OK."), "{label}: {text}");
            assert!(variant.join("constant/polyMesh/faces").is_file(), "{label}");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(!stderr.contains("snappyHexMesh"), "{label}: {stderr}");
        }

        let (app_time, app_p, app_u) = latest_p_u(&variant);
        let (hand_time, hand_p, hand_u) = latest_p_u(&hand);
        assert_eq!(app_time, hand_time, "{label}: the same iteration");
        let (p_err, u_err) = (relative_l2(&app_p, &hand_p), relative_l2(&app_u, &hand_u));
        eprintln!(
            "{label}: {tutorial}, {} cells, iteration {app_time}, relL2(p) {p_err:e}, relL2(U) \
             {u_err:e}",
            app_p.len()
        );
        assert!(p_err <= 1e-6, "{label}: p {p_err:e}");
        assert!(u_err <= 1e-6, "{label}: U {u_err:e}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
