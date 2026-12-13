//! MON-14, opt-in: on a real solved OpenFOAM case, the fields Post-Processing offers are
//! exactly the cell scalar and vector fields the solver wrote into the latest time directory
//! (none missing, none extra), and every other OpenFOAM file there is named as not listed.
//!
//! Make the case first (OpenFOAM v2406 or 11), e.g. the simpleFoam pitzDaily tutorial run to any
//! time, then run with `ORION_REAL_FIELDS_CASE=<case folder> cargo test -p post-processing
//! --test real_written_fields -- --ignored`.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

/// The `class` entry of a file's header, by a plain line scan (independent of ORION's reader).
fn class_of(path: &std::path::Path) -> Option<String> {
    let text = String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned();
    if !text.contains("FoamFile") {
        return None;
    }
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("class")?;
        Some(rest.trim().trim_end_matches(';').trim().to_string())
    })
}

#[test]
#[ignore = "needs a solved OpenFOAM case (ORION_REAL_FIELDS_CASE)"]
fn real_mon_14_offered_fields_equal_the_fields_the_solver_wrote() {
    let case = std::path::PathBuf::from(
        std::env::var("ORION_REAL_FIELDS_CASE").expect("set ORION_REAL_FIELDS_CASE"),
    );
    let loaded = post_processing::case_loader::load_case(&case, &AtomicBool::new(false))
        .expect("the case loads");
    let time_dir = case.join(&loaded.time_name);
    let (mut written, mut others) = (BTreeSet::new(), BTreeSet::new());
    for entry in std::fs::read_dir(&time_dir).unwrap().flatten() {
        if !entry.file_type().unwrap().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        match class_of(&entry.path()).as_deref() {
            Some("volScalarField") | Some("volVectorField") => {
                written.insert(name);
            }
            Some(_) => {
                others.insert(name);
            }
            None => {}
        }
    }
    let offered: BTreeSet<String> = loaded.fields.fields.keys().cloned().collect();
    let skipped: BTreeSet<String> = loaded.fields.skipped.keys().cloned().collect();
    assert_eq!(
        offered, written,
        "offered fields equal the written cell fields"
    );
    assert_eq!(
        skipped, others,
        "every other OpenFOAM file is named as not listed"
    );
    eprintln!("offered {offered:?}; named as not listed {skipped:?}");
}
