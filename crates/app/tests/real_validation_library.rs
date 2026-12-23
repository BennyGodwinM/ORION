//! NUM-13.1 and VER-03.1 on the real solver: `orion validate --all` writes, meshes and solves the
//! five cases of the validation library and every one is within its published tolerance.
//!
//! Opt-in: OpenFOAM v2406 as WSL2 "Ubuntu" (on Linux: v2406 sourced in the shell and a
//! `wsl.exe` shim on PATH that execs its arguments), then
//! `cargo test -p app --test real_validation_library -- --ignored --nocapture` (about 20 minutes
//! on 4 cores).

#[test]
#[ignore = "needs OpenFOAM v2406 (WSL2 'Ubuntu' or a wsl.exe shim); about 20 minutes"]
fn real_ver_03_every_library_case_is_within_its_published_tolerance() {
    let dir = tempfile::tempdir().unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_orion"))
        .args(["validate", "--all", "--openfoam", "Ubuntu:v2406", "--into"])
        .arg(dir.path().join("run"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("{stdout}");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let results: Vec<&str> = stdout
        .lines()
        .skip(1)
        .filter_map(|l| l.split('\t').nth(5))
        .collect();
    assert_eq!(results, ["PASS"; 5]);
}
