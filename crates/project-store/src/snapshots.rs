//! Epic czhzI0d (issue #156): the snapshot store behind roll-back and suppression.
//!
//! A project folder gets `<name>.snapshots/` beside its project file and change history:
//!
//! - `objects/<sha256>`: content-addressed blobs. A large file (the imported geometry) is stored
//!   once however many snapshots refer to it; the file's name is the SHA-256 of its bytes, so a
//!   read verifies what it returns.
//! - `entries/<n>.json`: the case after change *n* (a JSON document the caller builds; large parts
//!   are references to objects). Plain text, no absolute path of its own.
//! - `deltas/<n>.json`: the structured, typed change that entry *n* made, which the
//!   human-readable history label (#49) cannot carry; used to replay later changes on top of an
//!   earlier state.
//!
//! The store is generic over the caller's JSON documents: like the rest of this crate it owns no
//! domain types. Every write is crash-atomic (`atomic_write`); a half-written file is never
//! visible under its final name.

use crate::atomic_write::atomic_write;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};

/// The snapshot folder of project `name` in `project_dir`: `<name>.snapshots`.
pub fn store_root(project_dir: &Path, name: &str) -> PathBuf {
    project_dir.join(format!("{name}.snapshots"))
}

/// The SHA-256 of `bytes`, as 64 lowercase hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[derive(Clone, Debug)]
pub struct SnapshotStore {
    root: PathBuf,
}

impl SnapshotStore {
    /// Opens (creating it if need be) the store of project `name` in `project_dir`.
    pub fn open(project_dir: &Path, name: &str) -> io::Result<Self> {
        let root = store_root(project_dir, name);
        for sub in ["objects", "entries", "deltas"] {
            std::fs::create_dir_all(root.join(sub))?;
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn object_path(&self, hash: &str) -> PathBuf {
        self.root.join("objects").join(hash)
    }
    fn entry_path(&self, n: u64) -> PathBuf {
        self.root.join("entries").join(format!("{n}.json"))
    }
    fn delta_path(&self, n: u64) -> PathBuf {
        self.root.join("deltas").join(format!("{n}.json"))
    }

    /// Stores `bytes` under their SHA-256 and returns it. Storing the same bytes again writes
    /// nothing: that is what keeps repeated snapshots from copying a large file again.
    pub fn put_object(&self, bytes: &[u8]) -> io::Result<String> {
        let hash = sha256_hex(bytes);
        let path = self.object_path(&hash);
        if !path.is_file() {
            atomic_write(&path, bytes)?;
        }
        Ok(hash)
    }

    /// Whether an object is stored under `hash` (not read back: use `get_object` to verify).
    pub fn has_object(&self, hash: &str) -> bool {
        hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && self.object_path(hash).is_file()
    }

    /// Removes the object stored under `hash`, if there is one (nothing else is touched). Only
    /// for an object nothing refers to any longer: the roll-back journal's copy of the project
    /// file once the roll-back has finished.
    pub fn remove_object(&self, hash: &str) -> io::Result<()> {
        if !self.has_object(hash) {
            return Ok(());
        }
        std::fs::remove_file(self.object_path(hash))
    }

    /// The bytes stored under `hash`, verified against it.
    pub fn get_object(&self, hash: &str) -> io::Result<Vec<u8>> {
        let bytes = std::fs::read(self.object_path(hash))?;
        if sha256_hex(&bytes) != hash {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                ui_text::tr!(
                    "project_store.snapshots.the_stored_object_does_not_match",
                    hash = hash
                ),
            ));
        }
        Ok(bytes)
    }

    pub fn write_entry(&self, n: u64, value: &Value) -> io::Result<()> {
        atomic_write(&self.entry_path(n), &to_text(value)?)
    }

    pub fn read_entry(&self, n: u64) -> io::Result<Value> {
        read_json(&self.entry_path(n))
    }

    pub fn write_delta(&self, n: u64, value: &Value) -> io::Result<()> {
        atomic_write(&self.delta_path(n), &to_text(value)?)
    }

    pub fn read_delta(&self, n: u64) -> io::Result<Value> {
        read_json(&self.delta_path(n))
    }

    /// How many snapshot entries the store holds.
    pub fn entry_count(&self) -> io::Result<usize> {
        let mut count = 0;
        for entry in std::fs::read_dir(self.root.join("entries"))? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                count += 1;
            }
        }
        Ok(count)
    }

    /// The highest entry number present (0 when there is none).
    pub fn last_entry(&self) -> io::Result<u64> {
        let mut last = 0;
        for entry in std::fs::read_dir(self.root.join("entries"))? {
            let path = entry?.path();
            if let Some(n) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<u64>().ok())
            {
                last = last.max(n);
            }
        }
        Ok(last)
    }

    /// The size of the whole store, in bytes: every file under the snapshot folder.
    pub fn size_bytes(&self) -> io::Result<u64> {
        fn walk(dir: &Path) -> io::Result<u64> {
            let mut total = 0;
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                let meta = entry.metadata()?;
                total += if meta.is_dir() {
                    walk(&entry.path())?
                } else {
                    meta.len()
                };
            }
            Ok(total)
        }
        walk(&self.root)
    }

    /// Removes every entry and delta numbered above `n` (recovery of an interrupted roll-back).
    pub fn remove_entries_after(&self, n: u64) -> io::Result<()> {
        for sub in ["entries", "deltas"] {
            for entry in std::fs::read_dir(self.root.join(sub))? {
                let path = entry?.path();
                let number = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.parse::<u64>().ok());
                match number {
                    Some(k) if k > n => std::fs::remove_file(&path)?,
                    // A leftover temporary from a write that never finished.
                    None => {
                        let _ = std::fs::remove_file(&path);
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

fn to_text(value: &Value) -> io::Result<Vec<u8>> {
    serde_json::to_vec_pretty(value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn read_json(path: &Path) -> io::Result<Value> {
    let bytes = std::fs::read(path)?;
    serde_json::from_slice(&bytes).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            ui_text::tr!(
                "project_store.snapshots.is_not_valid_json",
                into_owned = path.file_name().map_or_else(
                    || ui_text::tr!("project_store.snapshots.a_snapshot_file").to_string(),
                    |n| n.to_string_lossy().into_owned()
                ),
                e = e
            ),
        )
    })
}
