//! INT-18 against the real solver (OpenFOAM v2406 `icoFoam`, the cavity tutorial on a 100 x 100
//! mesh): the case's time folders are compressed with ORION's `run_control::compression`, the
//! case then uses less disk than the plain one, `icoFoam` restarts from a compressed time (it
//! reads the `.gz` ORION wrote) and writes the same velocity as the plain run, and expanding the
//! case gives back every byte. Nothing is removed by the plan alone.
//!
//! Opt-in (`#[ignore]`): `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo
//! test -p app --test real_int_18_compression -- --ignored --nocapture`.

mod real_common;

use real_common::{copy_dir, foam, foam_logged, scratch, tail};
use run_control::compression;
use std::path::Path;

fn bytes_of(dir: &Path) -> u64 {
    let mut total = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        total += if p.is_dir() {
            bytes_of(&p)
        } else {
            e.metadata().unwrap().len()
        };
    }
    total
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
fn real_int_18_compressed_case_is_smaller_and_icofoam_restarts_from_it() {
    let work = scratch("int18");
    let tutorial = Path::new(&real_common::bashrc())
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("tutorials/incompressible/icoFoam/cavity/cavity");
    let a = work.join("plain");
    copy_dir(&tutorial, &a);
    let bm = std::fs::read_to_string(a.join("system/blockMeshDict")).unwrap();
    assert!(bm.contains("(20 20 1)"), "the tutorial's mesh changed");
    std::fs::write(
        a.join("system/blockMeshDict"),
        bm.replace("(20 20 1)", "(100 100 1)"),
    )
    .unwrap();
    let cd = std::fs::read_to_string(a.join("system/controlDict")).unwrap();
    let cd = set(
        &set(&set(&cd, "deltaT", "0.0002"), "endTime", "0.1"),
        "writeInterval",
        "100",
    );
    std::fs::write(a.join("system/controlDict"), cd).unwrap();
    foam_logged(&a, "blockMesh");
    foam_logged(&a, "icoFoam");

    // Times written: 0, 0.02, 0.04, 0.06, 0.08, 0.1.
    let plain_bytes = bytes_of(&a);
    let reference = work.join("reference");
    copy_dir(&a, &reference);
    let before_plan = bytes_of(&a);
    let plan = compression::plan(&a);
    assert_eq!(bytes_of(&a), before_plan, "a plan changes nothing");
    assert_eq!(plan.times, vec!["0.02", "0.04", "0.06", "0.08"]);

    let out = compression::compress(&a, &plan).unwrap();
    let compressed_bytes = bytes_of(&a);
    println!(
        "plain case {plain_bytes} bytes, compressed case {compressed_bytes} bytes; {} files {} -> {}",
        out.files, out.bytes_before, out.bytes_after
    );
    assert!(
        compressed_bytes < plain_bytes,
        "{compressed_bytes} {plain_bytes}"
    );
    assert!(a.join("0.04/U.gz").exists() && !a.join("0.04/U").exists());

    // icoFoam restarts from the compressed 0.04 and from the plain 0.04 of the reference copy:
    // the two restarts write the same 0.06 byte for byte (an ASCII restart is not the
    // continuous run: the fields were rounded to 6 digits when written).
    let restart = |from: &Path, label: &str| {
        let case = work.join(label);
        copy_dir(from, &case);
        for t in ["0.06", "0.08", "0.1"] {
            let _ = std::fs::remove_dir_all(case.join(t));
        }
        let cd = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
        let cd = set(&set(&cd, "startTime", "0.04"), "endTime", "0.06");
        std::fs::write(case.join("system/controlDict"), cd).unwrap();
        let (code, text) = foam(&case, "icoFoam", &[]);
        assert_eq!(
            code,
            0,
            "icoFoam failed to restart ({label}):\n{}",
            tail(&text)
        );
        assert!(text.contains("Time = 0.0402"), "{}", tail(&text));
        case
    };
    let from_gz = restart(&a, "restart-gz");
    assert!(
        from_gz.join("0.04/U.gz").exists(),
        "the restart read the .gz copy"
    );
    let from_plain = restart(&reference, "restart-plain");
    for field in ["U", "p", "phi"] {
        let new = std::fs::read(from_gz.join("0.06").join(field)).unwrap();
        let old = std::fs::read(from_plain.join("0.06").join(field)).unwrap();
        assert!(
            new == old,
            "{field} at 0.06 differs: restart from .gz vs from plain"
        );
    }

    // Expanding gives every byte of the plain case back.
    compression::restore(&a).unwrap();
    assert_eq!(bytes_of(&a), plain_bytes);
    for t in ["0.02", "0.04", "0.06", "0.08"] {
        for field in ["U", "p", "phi"] {
            assert!(
                std::fs::read(a.join(t).join(field)).unwrap()
                    == std::fs::read(reference.join(t).join(field)).unwrap(),
                "{t}/{field}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&work);
}
