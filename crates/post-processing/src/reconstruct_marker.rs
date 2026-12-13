//! Issues #84 / #134: the marker a parallel run's `reconstructPar` leaves in the case folder
//! while it is writing the final time at the case root, and the check that tells a complete root
//! time from a half-written one.
//!
//! `reconstructPar -latestTime -newTimes` skips a time that already exists at the root, so a
//! reconstruct that was stopped or crashed part-way must never leave its half-written time to be
//! read as a result (Post-Processing) or skipped (the next reconstruct). The marker names that
//! time while it is incomplete; `run-control` writes and clears it.

use std::path::{Path, PathBuf};

/// The file in the case folder that names the final time a running reconstruct is writing at
/// the case root. It exists only between the start of `reconstructPar` and its successful end.
pub const MARKER: &str = ".orion-reconstructing";

/// `MARKER` as builds from before the rename to ORION (StokesFOAM) wrote it. Read here; a run
/// start renames it to `MARKER` (`wsl2_bridge::migrate_legacy_case_markers`).
pub const LEGACY_MARKER: &str = ".stokesfoam-reconstructing";

/// The times the marker names (one per line; issue #79's resume reconstruct and a normal one
/// both write it): plain numbers, nothing else — a line is never used as a path unless it parses
/// as a finite number.
pub fn marked_times(case_dir: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(case_dir.join(MARKER))
        .or_else(|_| std::fs::read_to_string(case_dir.join(LEGACY_MARKER)))
    else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| l.parse::<f64>().is_ok_and(f64::is_finite))
        .map(str::to_string)
        .collect()
}

/// Every file under `dir`, as `/`-separated paths relative to it.
fn files_under(dir: &Path) -> Vec<(String, PathBuf)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if let Ok(rel) = path.strip_prefix(root) {
                let name = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((name, path));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

/// Whether the file ends with OpenFOAM's closing comment line (`// ***…`), which a file that
/// was cut off while being written does not have.
fn has_footer(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(len) = file.metadata().map(|m| m.len()) else {
        return false;
    };
    let start = len.saturating_sub(256);
    let mut tail = Vec::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_to_end(&mut tail).is_err() {
        return false;
    }
    String::from_utf8_lossy(&tail).contains("// ****")
}

/// What `check_time_folder` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeCheck {
    /// The root time is a whole copy of `processor0/<time>`.
    Complete,
    /// The root time is absent, or lacks a file (or a file's footer) the processor copy has.
    Incomplete,
    /// The root time exists but there is no `processor0/<time>` to compare it with (the
    /// processor folders were removed or archived): nothing says it is wrong, and it cannot be
    /// rebuilt if it is deleted — so it is never treated as incomplete.
    NoProcessorCopy,
}

/// Compares `case_dir/<time>` with `processor0/<time>`: every file of the processor copy
/// (subfolders such as `uniform/` included) must exist in it, and every field file that ends
/// with OpenFOAM's footer in the processor copy must do so here too.
pub fn check_time_folder(case_dir: &Path, time: &str) -> TimeCheck {
    let root = case_dir.join(time);
    let processor = case_dir.join("processor0").join(time);
    if !root.is_dir() {
        return TimeCheck::Incomplete;
    }
    if !processor.is_dir() {
        return TimeCheck::NoProcessorCopy;
    }
    let wanted = files_under(&processor);
    if wanted.is_empty() {
        return TimeCheck::Incomplete;
    }
    let whole = wanted.iter().all(|(name, processor_file)| {
        let at_root = root.join(name);
        at_root.is_file() && (!has_footer(processor_file) || has_footer(&at_root))
    });
    if whole {
        TimeCheck::Complete
    } else {
        TimeCheck::Incomplete
    }
}

/// Whether `case_dir/<time>` is verifiably a whole reconstruction of `processor0/<time>`
/// (`check_time_folder` is `Complete`).
pub fn time_folder_is_complete(case_dir: &Path, time: &str) -> bool {
    check_time_folder(case_dir, time) == TimeCheck::Complete
}

/// Issue #134 review: the first time the marker names that has a root copy but no
/// `processor0/<time>` to check it against — Post-Processing shows it, with a warning that it may
/// be incomplete.
pub fn unchecked_marked_time(case_dir: &Path) -> Option<String> {
    marked_times(case_dir)
        .into_iter()
        .find(|time| check_time_folder(case_dir, time) == TimeCheck::NoProcessorCopy)
}

/// The first time the marker names whose root copy is incomplete — what Post-Processing must
/// not show as a result. `None` when there is no marker, or every marked time is whole (a stale
/// marker, e.g. after a crash and a by-hand `reconstructPar`) or has no processor copy to judge
/// it by.
pub fn incomplete_marked_time(case_dir: &Path) -> Option<String> {
    marked_times(case_dir)
        .into_iter()
        .find(|time| check_time_folder(case_dir, time) == TimeCheck::Incomplete)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!(
            "orion-marker-test-{label}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    const WHOLE: &str = "FoamFile {}\n\n// ************************************************ //\n";
    #[test]
    fn test_marked_times_are_only_ever_numbers() {
        let d = dir("number");
        assert!(marked_times(&d).is_empty());
        write(&d.join(MARKER), "../system");
        assert!(marked_times(&d).is_empty());
        write(&d.join(MARKER), "0.75\n");
        assert_eq!(marked_times(&d), ["0.75"]);
        write(&d.join(MARKER), "10\n../x\n20\n");
        assert_eq!(marked_times(&d), ["10", "20"], "one per line, numbers only");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Issue #134 review: a root time with no `processor0/<time>` to compare against is never
    /// called incomplete (it could not be rebuilt if it were deleted); a missing root time still
    /// is; and with several marked times the first incomplete one is named.
    #[test]
    fn test_a_root_time_without_a_processor_copy_is_not_incomplete() {
        let d = dir("no-copy");
        write(&d.join(MARKER), "60\n70");
        assert_eq!(check_time_folder(&d, "60"), TimeCheck::Incomplete, "absent");
        write(&d.join("60/U"), WHOLE);
        assert_eq!(check_time_folder(&d, "60"), TimeCheck::NoProcessorCopy);
        assert!(!time_folder_is_complete(&d, "60"));
        assert_eq!(
            unchecked_marked_time(&d).as_deref(),
            Some("60"),
            "S-05 warns"
        );
        assert_eq!(incomplete_marked_time(&d).as_deref(), Some("70"));
        write(&d.join("70/U"), WHOLE);
        assert_eq!(incomplete_marked_time(&d), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Issue #134: a time cut off part-way (a file missing, or a file without its footer) is
    /// incomplete; the same time whole — a by-hand reconstruct after a crash — is not, so a
    /// stale marker neither blocks Post-Processing nor causes a whole time to be discarded.
    #[test]
    fn test_issue_134_complete_and_incomplete_root_times() {
        let d = dir("complete");
        write(&d.join(MARKER), "60");
        for f in ["U", "p", "uniform/time"] {
            write(&d.join("processor0/60").join(f), WHOLE);
            write(&d.join("processor1/60").join(f), WHOLE);
        }
        assert!(!time_folder_is_complete(&d, "60"), "no root time yet");
        write(&d.join("60/U"), WHOLE);
        assert_eq!(
            incomplete_marked_time(&d).as_deref(),
            Some("60"),
            "files missing"
        );
        write(&d.join("60/p"), "FoamFile {}\n(1 2 3");
        write(&d.join("60/uniform/time"), WHOLE);
        assert_eq!(
            incomplete_marked_time(&d).as_deref(),
            Some("60"),
            "p cut off"
        );
        write(&d.join("60/p"), WHOLE);
        assert!(time_folder_is_complete(&d, "60"));
        assert_eq!(
            incomplete_marked_time(&d),
            None,
            "whole: the marker is stale"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
