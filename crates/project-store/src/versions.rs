//! REL-07: earlier versions of a project kept beside it: the last 10 autosaves and the last 5
//! explicit saves, each an exact copy of the file as it was written, in `<name>.versions/`.
//! Restoring one reads it back with [`crate::autosave::load_stamped`], so it gives that version
//! exactly.

use std::io;
use std::path::{Path, PathBuf};

/// How many autosave versions are kept.
pub const AUTOSAVES_KEPT: usize = 10;
/// How many explicit-save versions are kept.
pub const SAVES_KEPT: usize = 5;

/// Which kind of write a version came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VersionKind {
    Autosave,
    Save,
}

impl VersionKind {
    fn prefix(self) -> &'static str {
        match self {
            VersionKind::Autosave => "autosave",
            VersionKind::Save => "save",
        }
    }

    fn kept(self) -> usize {
        match self {
            VersionKind::Autosave => AUTOSAVES_KEPT,
            VersionKind::Save => SAVES_KEPT,
        }
    }

    /// As the version list names it.
    pub fn label(self) -> &'static str {
        match self {
            VersionKind::Autosave => ui_text::tr!("project_store.versions.autosave"),
            VersionKind::Save => ui_text::tr!("project_store.versions.saved"),
        }
    }
}

/// One kept version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub kind: VersionKind,
    /// The save stamp of the write it copies (nanoseconds since the Unix epoch).
    pub saved_at_unix_ns: u64,
    pub path: PathBuf,
}

/// The folder a project's versions are kept in.
pub fn versions_dir(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{}.versions", name.trim()))
}

/// Copies `written` (a file just written with stamp `saved_at_unix_ns`) into the project's
/// versions as a `kind` version, then removes the oldest of that kind past the number kept.
pub fn keep(
    dir: &Path,
    name: &str,
    kind: VersionKind,
    written: &Path,
    saved_at_unix_ns: u64,
) -> io::Result<()> {
    let folder = versions_dir(dir, name);
    std::fs::create_dir_all(&folder)?;
    let bytes = std::fs::read(written)?;
    let target = folder.join(format!("{}-{saved_at_unix_ns:020}.json", kind.prefix()));
    crate::atomic_write::atomic_write(&target, &bytes)?;
    let mut same: Vec<Version> = list(dir, name)?
        .into_iter()
        .filter(|v| v.kind == kind)
        .collect();
    // `list` is newest first: everything past the number kept goes.
    for old in same.drain(kind.kept().min(same.len())..) {
        std::fs::remove_file(&old.path)?;
    }
    Ok(())
}

/// Every kept version, newest first. No versions folder means none.
pub fn list(dir: &Path, name: &str) -> io::Result<Vec<Version>> {
    let folder = versions_dir(dir, name);
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut versions = Vec::new();
    for entry in entries {
        let entry = entry?;
        let file = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = file.strip_suffix(".json") else {
            continue;
        };
        let parsed = [VersionKind::Autosave, VersionKind::Save]
            .into_iter()
            .find_map(|kind| {
                let stamp = stem.strip_prefix(kind.prefix())?.strip_prefix('-')?;
                Some((kind, stamp.parse::<u64>().ok()?))
            });
        if let Some((kind, saved_at_unix_ns)) = parsed {
            versions.push(Version {
                kind,
                saved_at_unix_ns,
                path: entry.path(),
            });
        }
    }
    versions.sort_by_key(|v| std::cmp::Reverse(v.saved_at_unix_ns));
    Ok(versions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autosave::{load_stamped, BackgroundWriter, WriteTarget};
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct State {
        step: u32,
        text: String,
        values: Vec<f64>,
    }

    fn state(step: u32) -> State {
        State {
            step,
            text: format!("edit {step}"),
            values: vec![step as f64 * 0.1, 1.0 / (step as f64 + 3.0)],
        }
    }

    fn temp(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-versions-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// REL-07: after 16 autosaves and 8 explicit saves, the last 10 autosaves and the last 5
    /// saves are kept, and restoring each of them gives that version exactly.
    #[test]
    fn test_rel_07_last_10_autosaves_and_5_saves_restore_exactly() {
        let dir = temp("keep");
        let writer = BackgroundWriter::new().unwrap();
        let mut autosaved = Vec::new();
        let mut saved = Vec::new();
        for step in 0..24u32 {
            let s = state(step);
            if step % 3 == 2 && saved.len() < 8 {
                writer.save_keeping_version(
                    WriteTarget::ProjectFile,
                    dir.join("P.orion.json"),
                    s.clone(),
                    (dir.clone(), "P".to_string(), VersionKind::Save),
                );
                saved.push(s);
            } else {
                writer.write_recovery_segment(&dir, "P", s.clone(), crate::autosave::Generation::A);
                autosaved.push(s);
            }
        }
        writer.flush();
        assert!(writer.drain_reports().iter().all(|r| r.error.is_none()));
        assert_eq!((autosaved.len(), saved.len()), (16, 8));

        let versions = list(&dir, "P").unwrap();
        let of = |kind| -> Vec<State> {
            let mut states: Vec<State> = versions
                .iter()
                .filter(|v| v.kind == kind)
                .map(|v| load_stamped::<State>(&v.path).unwrap().0)
                .collect();
            states.reverse();
            states
        };
        assert_eq!(of(VersionKind::Autosave), autosaved[6..].to_vec());
        assert_eq!(of(VersionKind::Save), saved[3..].to_vec());
        // Newest first, and each version's stamp is the one its file carries.
        for pair in versions.windows(2) {
            assert!(pair[0].saved_at_unix_ns > pair[1].saved_at_unix_ns);
        }
        for v in &versions {
            assert_eq!(
                load_stamped::<State>(&v.path).unwrap().1,
                v.saved_at_unix_ns
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_rel_07_no_versions_folder_lists_none() {
        let dir = temp("none");
        assert!(list(&dir, "P").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
