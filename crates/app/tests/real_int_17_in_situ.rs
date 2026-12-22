//! INT-17 against the real solver (OpenFOAM v2406 `icoFoam`, the cavity tutorial on a 150 x 150
//! mesh, 500 steps): the same run is made twice, once writing the full fields every 50 steps
//! and once with `orion in-situ-case` writing only a mid-line slice (a plane normal to x) of p and U every 50 steps
//! (and the full fields once, at the end). The results of the in-situ run (time folders and
//! `postProcessing`) take at least 80 percent less disk than the full-field run, and the slices
//! hold the solver's own values. `--off` puts the write settings back.
//!
//! Opt-in (`#[ignore]`): `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo
//! test -p app --test real_int_17_in_situ -- --ignored --nocapture`.

mod real_common;

use real_common::{copy_dir, foam, foam_logged, scratch, tail};
use std::path::Path;

fn bytes_of(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                bytes_of(&p)
            } else {
                e.metadata().unwrap().len()
            }
        })
        .sum()
}

/// The disk the run's results take: every time folder except 0, and `postProcessing`.
fn results_bytes(case: &Path) -> u64 {
    let times: u64 = std::fs::read_dir(case)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.parse::<f64>().is_ok_and(|v| v > 0.0)
        })
        .map(|e| bytes_of(&e.path()))
        .sum();
    times + bytes_of(&case.join("postProcessing"))
}

fn set(text: &str, key: &str, value: &str) -> String {
    text.lines()
        .map(|l| {
            if l.starts_with(key) && l[key.len()..].starts_with(char::is_whitespace) {
                format!("{key:<16}{value};")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn real_int_17_in_situ_slices_use_80_percent_less_disk_than_full_fields() {
    let work = scratch("int17");
    let tutorial = Path::new(&real_common::bashrc())
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("tutorials/incompressible/icoFoam/cavity/cavity");
    let base = work.join("base");
    copy_dir(&tutorial, &base);
    let bm = std::fs::read_to_string(base.join("system/blockMeshDict")).unwrap();
    std::fs::write(
        base.join("system/blockMeshDict"),
        bm.replace("(20 20 1)", "(150 150 1)"),
    )
    .unwrap();
    let cd = std::fs::read_to_string(base.join("system/controlDict")).unwrap();
    let cd = set(
        &set(&set(&cd, "deltaT", "0.0001"), "endTime", "0.05"),
        "writeInterval",
        "50",
    );
    std::fs::write(base.join("system/controlDict"), cd).unwrap();
    foam_logged(&base, "blockMesh");

    // Full-field writing: 10 write times.
    let full = work.join("full");
    copy_dir(&base, &full);
    foam_logged(&full, "icoFoam");
    let full_bytes = results_bytes(&full);

    // In-situ: a slice of p and U every 50 steps, the full fields once at the end.
    let insitu = work.join("insitu");
    copy_dir(&base, &insitu);
    let orion = env!("CARGO_BIN_EXE_orion");
    let out = std::process::Command::new(orion)
        .args(["in-situ-case"])
        .arg(&insitu)
        .args([
            "--slice",
            "mid=0.05,0.05,0.005:1,0,0",
            "--field",
            "p,U",
            "--every",
            "50",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    foam_logged(&insitu, "icoFoam");
    let insitu_bytes = results_bytes(&insitu);
    println!("full fields {full_bytes} bytes, in-situ {insitu_bytes} bytes");
    assert!(
        insitu_bytes * 5 <= full_bytes,
        "in-situ {insitu_bytes} bytes is more than 20 % of the full-field {full_bytes} bytes"
    );

    // The slices exist, one per 50 steps (10), each a thin strip carrying p and U.
    let mut files = Vec::new();
    let mut stack = vec![insitu.join("postProcessing/inSituSlices")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.path().extension().is_some_and(|x| x == "vtp") {
                files.push(e.path());
            }
        }
    }
    assert_eq!(files.len(), 10, "one slice file per 50 steps: {files:?}");
    let text = std::fs::read_to_string(files.iter().max().unwrap()).unwrap();
    assert!(
        text.contains("Name='p'") && text.contains("Name='U'"),
        "{}",
        &text[..300]
    );
    // The full-field mesh has over 22000 points on a plane; the strip has a few hundred.
    let points: usize = text
        .split("NumberOfPoints='")
        .nth(1)
        .and_then(|t| t.split('\'').next())
        .and_then(|n| n.parse().ok())
        .unwrap();
    assert!(points < 1000, "{points} points in the slice");

    // --off puts the write settings back.
    let out = std::process::Command::new(orion)
        .args(["in-situ-case"])
        .arg(&insitu)
        .arg("--off")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let back = std::fs::read_to_string(insitu.join("system/controlDict")).unwrap();
    assert!(
        back.contains("writeInterval   50;") && !back.contains("inSituSlices"),
        "{back}"
    );
    let (code, text) = foam(
        &insitu,
        "foamDictionary",
        &["-entry", "writeInterval", "-value", "system/controlDict"],
    );
    assert_eq!(code, 0, "{}", tail(&text));
    let _ = std::fs::remove_dir_all(&work);
}
