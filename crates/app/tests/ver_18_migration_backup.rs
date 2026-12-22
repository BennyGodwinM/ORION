//! VER-18: a project is backed up byte for byte before it is migrated; a project already in the
//! current format is not; and no migration happens when the backup cannot be written.

use app::project_state::ProjectState;
use project_store::format_backup::{backup_before_migration, CURRENT_FORMAT_VERSION};
use project_store::project_file::{
    legacy_project_file_path, migrate_legacy_project_file, project_file_path,
};
use std::path::{Path, PathBuf};

fn golden(commit: &str, name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(commit)
        .join(format!("{name}.stokesfoam.json"))
}

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-ver18-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Copies a golden project into a fresh folder under its legacy name.
fn copy_golden(commit: &str, name: &str, label: &str) -> PathBuf {
    let dir = scratch(label);
    std::fs::copy(golden(commit, name), legacy_project_file_path(&dir, name)).unwrap();
    dir
}

fn backups(dir: &Path) -> Vec<PathBuf> {
    match std::fs::read_dir(dir.join("backups")) {
        Ok(entries) => entries.map(|e| e.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

fn check_golden(commit: &str, name: &str, label: &str) {
    let dir = copy_golden(commit, name, label);
    let original = std::fs::read(golden(commit, name)).unwrap();
    let backup = backup_before_migration(&dir, name)
        .unwrap()
        .expect("an old project is backed up");
    // The backup exists, and is identical, while the project file has not been migrated yet.
    assert!(legacy_project_file_path(&dir, name).is_file());
    assert!(!project_file_path(&dir, name).exists());
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    let file_name = backup.file_name().unwrap().to_str().unwrap().to_string();
    assert!(
        file_name.starts_with(&format!("{name}.stokesfoam.json.v0-"))
            && file_name.ends_with(".bak"),
        "{file_name}"
    );
    assert!(migrate_legacy_project_file(&dir, name).unwrap());
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    // The migrated project still opens.
    let (_, _) =
        project_store::autosave::load_stamped::<ProjectState>(&project_file_path(&dir, name))
            .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_ver_18_first_format_project_is_backed_up_before_migration() {
    check_golden("7c0afdb", "Wing Study", "first");
}

#[test]
fn test_ver_18_stamped_project_is_backed_up_before_migration() {
    check_golden("e6505f1", "Wing Study", "stamped");
}

#[test]
fn test_ver_18_an_orion_file_without_a_format_version_is_backed_up() {
    let dir = scratch("v0-orion");
    std::fs::copy(
        golden("e6505f1", "Wing Study"),
        project_file_path(&dir, "Wing Study"),
    )
    .unwrap();
    let backup = backup_before_migration(&dir, "Wing Study")
        .unwrap()
        .unwrap();
    assert_eq!(
        std::fs::read(backup).unwrap(),
        std::fs::read(project_file_path(&dir, "Wing Study")).unwrap()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_ver_18_a_current_format_project_creates_no_backup() {
    let dir = scratch("current");
    let file = project_file_path(&dir, "Wing");
    project_store::autosave::save_stamped(&file, &ProjectState::default(), 1).unwrap();
    assert_eq!(
        project_store::format_backup::file_format_version(&file).unwrap(),
        CURRENT_FORMAT_VERSION
    );
    assert_eq!(backup_before_migration(&dir, "Wing").unwrap(), None);
    assert!(backups(&dir).is_empty());
    project_store::autosave::load_stamped::<ProjectState>(&file).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_ver_18_an_existing_backup_is_never_overwritten() {
    let dir = copy_golden("e6505f1", "Wing Study", "twice");
    let first = backup_before_migration(&dir, "Wing Study")
        .unwrap()
        .unwrap();
    let second = backup_before_migration(&dir, "Wing Study")
        .unwrap()
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(backups(&dir).len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_ver_18_a_failed_backup_blocks_migration() {
    let dir = copy_golden("e6505f1", "Wing Study", "blocked");
    // A file where the backups folder must go: the backup cannot be written.
    std::fs::write(dir.join("backups"), "in the way").unwrap();
    assert!(backup_before_migration(&dir, "Wing Study").is_err());
    // The caller migrates only after a successful backup; nothing here was migrated.
    assert!(legacy_project_file_path(&dir, "Wing Study").is_file());
    assert!(!project_file_path(&dir, "Wing Study").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
