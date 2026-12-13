//! The project file's name, `<dir>/<name>.orion.json`, and the move from the name it had
//! before the ORION rename (`<name>.stokesfoam.json`). A project saved by StokesFOAM still
//! opens: the first time it is opened, its file (and its lock file, so an unclean shutdown is
//! still noticed) is renamed to the ORION name. Nothing is renamed while another window holds
//! the old file's lock, and an ORION file of the same name is never replaced.

use std::io;
use std::path::{Path, PathBuf};

/// The suffix of every project file ORION writes.
pub const PROJECT_FILE_SUFFIX: &str = ".orion.json";

/// The suffix project files had before the rename to ORION (StokesFOAM). Read, never written.
pub const LEGACY_PROJECT_FILE_SUFFIX: &str = ".stokesfoam.json";

/// `<dir>/<name>.orion.json`.
pub fn project_file_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{PROJECT_FILE_SUFFIX}"))
}

/// `<dir>/<name>.stokesfoam.json`: where StokesFOAM saved the same project.
pub fn legacy_project_file_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{LEGACY_PROJECT_FILE_SUFFIX}"))
}

/// The project name in a project file's name, under either suffix; `None` for any other file
/// (or an empty name).
pub fn project_name_from_file_name(file_name: &str) -> Option<&str> {
    file_name
        .strip_suffix(PROJECT_FILE_SUFFIX)
        .or_else(|| file_name.strip_suffix(LEGACY_PROJECT_FILE_SUFFIX))
        .filter(|n| !n.is_empty())
}

/// Whether a project of this name is in `dir`, saved under either name.
pub fn project_exists(dir: &Path, name: &str) -> bool {
    project_file_path(dir, name).exists() || legacy_project_file_path(dir, name).exists()
}

/// Renames a StokesFOAM project file (and its lock file) in `dir` to the ORION name, when
/// there is no ORION file of that name yet. Returns whether it renamed one. A legacy file
/// whose lock another live process holds (an old build still has it open) is left alone.
pub fn migrate_legacy_project_file(dir: &Path, name: &str) -> io::Result<bool> {
    let new = project_file_path(dir, name);
    let old = legacy_project_file_path(dir, name);
    if new.exists() || !old.is_file() {
        return Ok(false);
    }
    if crate::lock::is_held(&old)? {
        return Ok(false);
    }
    std::fs::rename(&old, &new)?;
    let (old_lock, new_lock) = (crate::lock::lock_path(&old), crate::lock::lock_path(&new));
    if old_lock.exists() && !new_lock.exists() {
        // Best effort: without it, only the unclean-shutdown prompt for this one launch is lost.
        let _ = std::fs::rename(&old_lock, &new_lock);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "orion-project-file-{label}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn names_are_read_under_either_suffix() {
        assert_eq!(project_name_from_file_name("Wing.orion.json"), Some("Wing"));
        assert_eq!(
            project_name_from_file_name("Wing.stokesfoam.json"),
            Some("Wing")
        );
        assert_eq!(project_name_from_file_name(".orion.json"), None);
        assert_eq!(project_name_from_file_name("Wing.json"), None);
    }

    #[test]
    fn a_stokesfoam_project_and_its_lock_are_renamed_once() {
        let dir = unique_dir("migrate");
        std::fs::write(legacy_project_file_path(&dir, "Wing"), "{\"a\":1}").unwrap();
        std::fs::write(
            crate::lock::lock_path(&legacy_project_file_path(&dir, "Wing")),
            "",
        )
        .unwrap();
        assert!(project_exists(&dir, "Wing"));
        assert!(migrate_legacy_project_file(&dir, "Wing").unwrap());
        assert_eq!(
            std::fs::read_to_string(project_file_path(&dir, "Wing")).unwrap(),
            "{\"a\":1}"
        );
        assert!(!legacy_project_file_path(&dir, "Wing").exists());
        assert!(crate::lock::lock_path(&project_file_path(&dir, "Wing")).exists());
        assert!(!migrate_legacy_project_file(&dir, "Wing").unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_orion_file_is_never_replaced_by_a_legacy_one() {
        let dir = unique_dir("keep");
        std::fs::write(project_file_path(&dir, "Wing"), "new").unwrap();
        std::fs::write(legacy_project_file_path(&dir, "Wing"), "old").unwrap();
        assert!(!migrate_legacy_project_file(&dir, "Wing").unwrap());
        assert_eq!(
            std::fs::read_to_string(project_file_path(&dir, "Wing")).unwrap(),
            "new"
        );
        assert!(legacy_project_file_path(&dir, "Wing").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
