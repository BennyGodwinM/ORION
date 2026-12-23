//! INT-21: the OpenFOAM installation each project uses. Settings > OpenFOAM chooses it while a
//! project is open; the choice is saved beside the project file (`<name>.openfoam.json`), not
//! in the project state, so it never changes the saved project format, the undo stack or the
//! change history. Opening a project makes its installation the one meshing, runs and studies
//! use; a project without the file (made before it existed) is given the current choice.

use std::path::{Path, PathBuf};
use wsl2_bridge::OpenFoamInstallation;

/// `<name>.openfoam.json` in the project folder.
pub fn choice_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.openfoam.json"))
}

pub fn save(dir: &Path, name: &str, installation: &OpenFoamInstallation) -> std::io::Result<()> {
    project_store::atomic_write::save_json(&choice_path(dir, name), installation)
}

/// The project's saved installation, if there is a readable one.
pub fn load(dir: &Path, name: &str) -> Option<OpenFoamInstallation> {
    project_store::atomic_write::load_json(&choice_path(dir, name)).ok()
}

/// The line Settings > OpenFOAM shows while a project is open.
pub fn settings_note(project: &str) -> String {
    format!(
        "The installation you save here is kept with project '{project}'. Other projects keep \
         their own."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// INT-21: the saved installation reads back; a missing or damaged file reads as none.
    #[test]
    fn test_int_21_choice_round_trip() {
        let dir = std::env::temp_dir().join(format!("orion-int21-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(load(&dir, "wing"), None);
        let v11 = OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            wsl2_bridge::OpenFoamVersion::V11,
        );
        save(&dir, "wing", &v11).unwrap();
        assert_eq!(load(&dir, "wing"), Some(v11));
        std::fs::write(choice_path(&dir, "wing"), "{ not json").unwrap();
        assert_eq!(load(&dir, "wing"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
