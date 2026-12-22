//! INT-07: the link from the imported geometry to its CAD file. The link keeps the file's place
//! and a stamp (size, modification time, SHA-256), so the Geometry screen can tell when the file
//! was changed on disk and offer to read it again. The link is saved beside the project file
//! (`<name>.cad-link.json`), not in the project state, so it never changes the saved project
//! format or the change history.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// What the CAD file looked like when it was read.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stamp {
    pub len: u64,
    /// Nanoseconds since 1970 (0 when the file system gives no time).
    pub modified_ns: u64,
    pub sha256: String,
}

fn modified_ns(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64)
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The stamp of the file now.
pub fn stamp(path: &Path) -> std::io::Result<Stamp> {
    let meta = std::fs::metadata(path)?;
    Ok(Stamp {
        len: meta.len(),
        modified_ns: modified_ns(&meta),
        sha256: hash_file(path)?,
    })
}

/// What a look at the linked file found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    Unchanged,
    /// The content differs from what was read.
    Changed,
    /// The file cannot be read now (moved, renamed or deleted).
    Missing,
}

/// The linked CAD file.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CadLink {
    pub path: PathBuf,
    pub stamp: Stamp,
    /// How many times the geometry was updated from the file after the first import.
    #[serde(default)]
    pub updates: u32,
    /// INT-08: the values of a parametric model's dimensions the geometry was built with.
    #[serde(default)]
    pub dimensions: std::collections::BTreeMap<String, f64>,
}

impl CadLink {
    pub fn new(path: PathBuf, stamp: Stamp) -> CadLink {
        CadLink {
            path,
            stamp,
            updates: 0,
            dimensions: Default::default(),
        }
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Looks at the file. The size and time are read first; the content is hashed only when one
    /// of them differs, so a `touch` is not a change, and the look costs one `stat` otherwise.
    /// A touched file takes its new time into the stamp.
    pub fn check(&mut self) -> Check {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return Check::Missing;
        };
        if meta.len() == self.stamp.len && modified_ns(&meta) == self.stamp.modified_ns {
            return Check::Unchanged;
        }
        match hash_file(&self.path) {
            Err(_) => Check::Missing,
            Ok(hash) if hash == self.stamp.sha256 => {
                self.stamp.len = meta.len();
                self.stamp.modified_ns = modified_ns(&meta);
                Check::Unchanged
            }
            Ok(_) => Check::Changed,
        }
    }

    /// Takes the file as it is now as the reference (the user chose to keep the geometry).
    pub fn accept_current(&mut self) {
        if let Ok(s) = stamp(&self.path) {
            self.stamp = s;
        }
    }
}

/// `<dir>/<name>.cad-link.json`.
pub fn link_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.cad-link.json"))
}

pub fn save(dir: &Path, name: &str, link: &CadLink) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(link).map_err(std::io::Error::other)?;
    project_store::atomic_write::atomic_write(&link_path(dir, name), text.as_bytes())
}

/// The saved link, if there is a readable one.
pub fn load(dir: &Path, name: &str) -> Option<CadLink> {
    let text = std::fs::read_to_string(link_path(dir, name)).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orion-cadlink-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn test_int_07_a_changed_file_is_found_and_a_touched_one_is_not() {
        let d = dir("check");
        let f = d.join("wing.step");
        std::fs::write(&f, "DATA;\nA\n").unwrap();
        let mut link = CadLink::new(f.clone(), stamp(&f).unwrap());
        assert_eq!(link.check(), Check::Unchanged);
        // Same size, different content, same second: the content decides.
        std::fs::write(&f, "DATA;\nB\n").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&f).unwrap();
        file.set_modified(later).unwrap();
        assert_eq!(link.check(), Check::Changed);
        link.accept_current();
        assert_eq!(link.check(), Check::Unchanged);
        // Only the time changes: not a change.
        let file = std::fs::File::options().write(true).open(&f).unwrap();
        file.set_modified(later + std::time::Duration::from_secs(60))
            .unwrap();
        assert_eq!(link.check(), Check::Unchanged);
        std::fs::remove_file(&f).unwrap();
        assert_eq!(link.check(), Check::Missing);
    }

    #[test]
    fn test_int_07_the_link_is_saved_beside_the_project_and_read_back() {
        let d = dir("save");
        let f = d.join("wing.stl");
        std::fs::write(&f, "solid x\nendsolid x\n").unwrap();
        let mut link = CadLink::new(f.clone(), stamp(&f).unwrap());
        link.updates = 2;
        save(&d, "wing", &link).unwrap();
        assert!(d.join("wing.cad-link.json").is_file());
        assert_eq!(load(&d, "wing"), Some(link));
        assert_eq!(load(&d, "other"), None);
    }
}
