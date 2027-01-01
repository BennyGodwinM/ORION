//! REL-08: a meshing run leaves a checkpoint in the case folder while it runs, so the next start
//! of the application can tell a run that was cut off (the application closed or crashed,
//! the machine shut down) from one that ended. The checkpoint names the settings the run used
//! and the stage it had reached; the case's own dictionaries (`system/`) are what Re-run uses
//! again, so nothing but this file needs to be kept.
//!
//! The file is plain `key=value` text. The run removes it when it ends, whatever the outcome
//! (finished, failed, or cancelled by the user): only a run that never got to say so leaves it.

use std::io;
use std::path::{Path, PathBuf};

/// The checkpoint's file name in the case folder.
pub const MESH_CHECKPOINT_FILE: &str = "mesh-run.checkpoint";

// not-ui-text: checkpoint file format
const HEADER: &str = "orion-mesh-checkpoint 1";

/// What a running mesh run records about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshCheckpoint {
    /// The cores the run used (the parallel stages), when known.
    pub num_cores: Option<u32>,
    /// MSH-04: the run converts the mesh to polyhedral cells.
    pub polyhedral: bool,
    /// MSH-26: the run makes the rotor's cell zone.
    pub topo_set: bool,
    /// MSH-28: the run makes the rotating zones' AMI patches (a checkpoint written before this
    /// existed reads as off).
    pub create_baffles: bool,
    /// MSH-35: the run ends with `foamToVTK` (a checkpoint written before this existed reads
    /// as off).
    pub export_vtk: bool,
    /// The program of the stage the run had reached (`blockMesh`, `snappyHexMesh`, ...).
    pub stage: Option<String>,
}

pub fn checkpoint_path(case_dir: &Path) -> PathBuf {
    case_dir.join(MESH_CHECKPOINT_FILE)
}

impl MeshCheckpoint {
    fn to_text(&self) -> String {
        let mut text = format!("{HEADER}\n");
        if let Some(cores) = self.num_cores {
            // not-ui-text: checkpoint file format
            text.push_str(&format!("cores={cores}\n"));
        }
        // not-ui-text: checkpoint file format
        text.push_str(&format!("polyhedral={}\n", self.polyhedral));
        // not-ui-text: checkpoint file format
        text.push_str(&format!("topo_set={}\n", self.topo_set));
        // not-ui-text: checkpoint file format
        text.push_str(&format!("create_baffles={}\n", self.create_baffles));
        // not-ui-text: checkpoint file format
        text.push_str(&format!("export_vtk={}\n", self.export_vtk));
        if let Some(stage) = &self.stage {
            // not-ui-text: checkpoint file format
            text.push_str(&format!("stage={stage}\n"));
        }
        text
    }

    /// Reads the checkpoint text; a damaged file (cut short by the shutdown that left it) still
    /// reads, with what could not be read left unknown.
    fn from_text(text: &str) -> Self {
        let mut checkpoint = Self {
            num_cores: None,
            polyhedral: false,
            topo_set: false,
            create_baffles: false,
            export_vtk: false,
            stage: None,
        };
        for line in text.lines() {
            match line.split_once('=') {
                Some(("cores", v)) => checkpoint.num_cores = v.trim().parse().ok(),
                Some(("polyhedral", v)) => checkpoint.polyhedral = v.trim() == "true",
                Some(("topo_set", v)) => checkpoint.topo_set = v.trim() == "true",
                Some(("create_baffles", v)) => checkpoint.create_baffles = v.trim() == "true",
                Some(("export_vtk", v)) => checkpoint.export_vtk = v.trim() == "true",
                Some(("stage", v)) if !v.trim().is_empty() => {
                    checkpoint.stage = Some(v.trim().to_string());
                }
                _ => {}
            }
        }
        checkpoint
    }

    /// Writes the checkpoint (a temporary file, then a rename, so a cut-off write never leaves
    /// half a file under the real name).
    pub fn write(&self, case_dir: &Path) -> io::Result<()> {
        let path = checkpoint_path(case_dir);
        let temp = path.with_extension("checkpoint.tmp");
        std::fs::write(&temp, self.to_text())?;
        std::fs::rename(&temp, &path)
    }

    /// The checkpoint a run left in `case_dir`, or `None` when no run was cut off.
    pub fn read(case_dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(checkpoint_path(case_dir)).ok()?;
        Some(Self::from_text(&text))
    }

    /// Removes the checkpoint: the run ended (or the user dismissed the notice).
    pub fn clear(case_dir: &Path) {
        let _ = std::fs::remove_file(checkpoint_path(case_dir));
    }

    /// This checkpoint with the stage the run has reached.
    pub fn at_stage(&self, program: &str) -> Self {
        Self {
            stage: Some(program.to_string()),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-checkpoint-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_a_checkpoint_round_trips_and_clears() {
        let dir = dir("round");
        assert_eq!(MeshCheckpoint::read(&dir), None);
        let checkpoint = MeshCheckpoint {
            num_cores: Some(4),
            polyhedral: true,
            topo_set: false,
            create_baffles: true,
            export_vtk: true,
            stage: None,
        };
        checkpoint.write(&dir).unwrap();
        assert_eq!(MeshCheckpoint::read(&dir), Some(checkpoint.clone()));
        let later = checkpoint.at_stage("snappyHexMesh");
        later.write(&dir).unwrap();
        assert_eq!(MeshCheckpoint::read(&dir), Some(later));
        assert!(!dir.join("mesh-run.checkpoint.tmp").exists());
        MeshCheckpoint::clear(&dir);
        assert_eq!(MeshCheckpoint::read(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_a_damaged_checkpoint_still_says_the_run_was_cut_off() {
        let dir = dir("damaged");
        std::fs::write(checkpoint_path(&dir), "orion-mesh-checkpoint 1\ncores=").unwrap();
        let read =
            MeshCheckpoint::read(&dir).expect("a file that cannot be read in full still counts");
        assert_eq!(read.num_cores, None);
        std::fs::write(checkpoint_path(&dir), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(
            MeshCheckpoint::read(&dir),
            None,
            "not text at all: no claim"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
