//! Crash-atomic file writes: write to a temp file in the same directory, flush it to stable
//! storage (`File::sync_all`), then rename over the destination — `rename` within one
//! filesystem is atomic, so a crash before it leaves the original untouched and a crash after
//! leaves the new file fully intact. There is no instant where the destination holds a partial
//! write. TOR-08-4IgNFBl.
//!
//! Directory sync: on Unix the containing directory is also `fsync`ed after the rename so the
//! rename itself survives a power cut. On Windows there is no portable equivalent through
//! `std` (a directory cannot be opened as a `File` without `FILE_FLAG_BACKUP_SEMANTICS`); NTFS
//! journals the rename's metadata change itself, so this step is a documented no-op there.

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::{self, Write};
use std::path::Path;

/// Where a simulated power cut stops a save — used only by the fault-injection suite
/// (`atomic_write_with_cut`), never by a real save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutPoint {
    /// Power is lost before the temp file is even created.
    BeforeTempWrite,
    /// Power is lost after this many bytes of the temp file were written (a torn write).
    MidTempWrite(usize),
    /// The temp file was fully written but never flushed to disk.
    BeforeSync,
    /// The temp file was flushed but the rename never happened.
    BeforeRename,
    /// The rename completed; power is lost immediately afterward.
    AfterRename,
}

fn power_cut() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        ui_text::tr!("project_store.atomic_write.simulated_power_cut"),
    )
}

/// (REL-03: write a temporary file, flush it to disk, then rename it.)
pub fn atomic_write(path: &Path, contents: &[u8]) -> io::Result<()> {
    atomic_write_with_cut(path, contents, None)
}

/// `atomic_write`, with an optional simulated power cut at `cut` — the save stops dead there
/// (returning `Interrupted`) exactly as a lost process would, leaving whatever partial temp file
/// it had written behind. `None` is the real, complete save.
pub fn atomic_write_with_cut(
    path: &Path,
    contents: &[u8],
    cut: Option<CutPoint>,
) -> io::Result<()> {
    if cut == Some(CutPoint::BeforeTempWrite) {
        return Err(power_cut());
    }
    let tmp_path = tmp_path_for(path);
    let result = write_temp_then_rename(path, &tmp_path, contents, cut);
    // A real failure (disk full, access denied) removes its own temp file; a simulated power
    // cut leaves it, exactly as a lost process would.
    if result
        .as_ref()
        .is_err_and(|e| e.kind() != io::ErrorKind::Interrupted || cut.is_none())
    {
        let _ = std::fs::remove_file(&tmp_path);
    }
    result
}

fn write_temp_then_rename(
    path: &Path,
    tmp_path: &Path,
    contents: &[u8],
    cut: Option<CutPoint>,
) -> io::Result<()> {
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(tmp_path)?;
        if let Some(CutPoint::MidTempWrite(n)) = cut {
            file.write_all(&contents[..n.min(contents.len())])?;
            return Err(power_cut());
        }
        file.write_all(contents)?;
        if cut == Some(CutPoint::BeforeSync) {
            return Err(power_cut());
        }
        file.sync_all()?;
    }
    if cut == Some(CutPoint::BeforeRename) {
        return Err(power_cut());
    }
    std::fs::rename(tmp_path, path)?;
    sync_parent_dir(path);
    if cut == Some(CutPoint::AfterRename) {
        return Err(power_cut());
    }
    Ok(())
}

#[cfg(unix)]
fn sync_parent_dir(path: &Path) {
    if let Some(dir) = path.parent() {
        if let Ok(dir) = std::fs::File::open(dir) {
            let _ = dir.sync_all();
        }
    }
}

/// See the module docs: NTFS journals the rename; `std` offers no directory handle to sync.
#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) {}

/// A fresh temp-file path for one save of `path`: `<file>.<pid>-<n>.tmp` beside it. Unique per
/// process and per call, so two saves of the same file at once (the GUI and a headless sweep
/// both saving `runs.json`) never write into one temp file and rename a mix of the two.
pub fn tmp_path_for(path: &Path) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}-{n}.tmp", std::process::id()));
    std::path::PathBuf::from(name)
}

/// Every temp file a save of `path` has left beside it (`<file>.<pid>-<n>.tmp`) — what a cut
/// save leaves behind, for tests and the fault-injection suite to inspect and clean up.
pub fn leftover_tmp_files(path: &Path) -> Vec<std::path::PathBuf> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Vec::new();
    };
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_prefix(name))
                .and_then(|rest| rest.strip_prefix('.'))
                .and_then(|rest| rest.strip_suffix(".tmp"))
                .and_then(|id| id.split_once('-'))
                .is_some_and(|(pid, n)| {
                    !pid.is_empty()
                        && !n.is_empty()
                        && pid.bytes().chain(n.bytes()).all(|b| b.is_ascii_digit())
                })
        })
        .collect();
    found.sort();
    found
}

/// Serializes `value` to JSON and writes it atomically.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let json = serde_json::to_vec_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(path, &json)
}

/// Reads and deserializes JSON from `path`.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let bytes = std::fs::read(path)?;
    serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn unique_path(label: &str) -> std::path::PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-atomic-write-{label}-{}-{n}.json",
            std::process::id()
        ))
    }

    /// A small deterministic PRNG (xorshift64*) — the trial offsets vary pseudo-randomly but
    /// reproducibly, so a failure always replays the same trial.
    struct XorShift(u64);
    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
    }

    /// TOR-08-4IgNFBl — Given 1,000 simulated power cuts triggered during a save, one per trial,
    /// When each trial is inspected afterward, Then no trial leaves a half-written project file.
    ///
    /// Every trial is a save that loses power: before the temp file is created, at a pseudo-
    /// random byte offset part-way through writing it, after writing but before `sync_all`,
    /// after `sync_all` but before the rename, or just after the rename. Each payload is a
    /// complete JSON document of a different length, so a torn file can never pass for a whole
    /// one. After every trial the destination must parse and equal either the complete old
    /// file or the complete new one — exactly the one the cut point implies.
    /// REL-03: 1000 simulated power cuts leave no half-written file.
    #[test]
    fn test_tor_08_4ignfbl_1000_power_cuts_during_save_never_leave_half_written_file() {
        let path = unique_path("power-cut");
        let initial = serde_json::to_vec(&serde_json::json!({"trial": -1, "pad": ""})).unwrap();
        atomic_write(&path, &initial).unwrap();
        let mut current = initial;
        let mut rng = XorShift(0x5EED_1234_ABCD_0001);
        let mut cuts_by_kind = [0u32; 5];

        for trial in 0..1000u32 {
            let pad = "x".repeat((rng.next() % 4096) as usize);
            let payload =
                serde_json::to_vec(&serde_json::json!({"trial": trial, "pad": pad})).unwrap();
            let kind = (rng.next() % 5) as usize;
            let cut = match kind {
                0 => CutPoint::BeforeTempWrite,
                1 => CutPoint::MidTempWrite((rng.next() as usize) % payload.len()),
                2 => CutPoint::BeforeSync,
                3 => CutPoint::BeforeRename,
                _ => CutPoint::AfterRename,
            };
            cuts_by_kind[kind] += 1;

            let result = atomic_write_with_cut(&path, &payload, Some(cut));
            assert_eq!(
                result.unwrap_err().kind(),
                io::ErrorKind::Interrupted,
                "trial {trial}: every trial must lose power during the save"
            );

            let on_disk = std::fs::read(&path).expect("destination must still exist");
            let expected = if cut == CutPoint::AfterRename {
                payload.clone()
            } else {
                current.clone()
            };
            assert!(
                serde_json::from_slice::<serde_json::Value>(&on_disk).is_ok(),
                "trial {trial} ({cut:?}): destination is not a complete JSON document"
            );
            assert!(
                on_disk == current || on_disk == payload,
                "trial {trial} ({cut:?}): destination is neither the complete old nor new file"
            );
            assert_eq!(on_disk, expected, "trial {trial} ({cut:?})");
            current = expected;
        }

        assert!(
            cuts_by_kind.iter().all(|&n| n > 100),
            "every cut point must be exercised many times: {cuts_by_kind:?}"
        );
        let _ = std::fs::remove_file(&path);
        for tmp in leftover_tmp_files(&path) {
            let _ = std::fs::remove_file(tmp);
        }
    }

    /// A save that is not cut leaves no temp file behind and replaces the destination whole.
    #[test]
    fn test_complete_atomic_write_replaces_destination_and_removes_temp() {
        let path = unique_path("complete");
        atomic_write(&path, b"old").unwrap();
        atomic_write(&path, b"new contents").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new contents");
        assert!(leftover_tmp_files(&path).is_empty());
        let _ = std::fs::remove_file(&path);
    }

    /// Two saves of one file never share a temp file, and a cut save's temp file is found.
    #[test]
    fn test_each_save_gets_its_own_temp_file() {
        let path = unique_path("unique-temp");
        assert_ne!(tmp_path_for(&path), tmp_path_for(&path));
        let _ = atomic_write_with_cut(&path, b"a", Some(CutPoint::BeforeRename));
        let _ = atomic_write_with_cut(&path, b"b", Some(CutPoint::BeforeRename));
        let left = leftover_tmp_files(&path);
        assert_eq!(left.len(), 2, "{left:?}");
        atomic_write(&path, b"c").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"c");
        assert_eq!(
            leftover_tmp_files(&path),
            left,
            "a complete save leaves none of its own"
        );
        for tmp in left {
            std::fs::remove_file(tmp).unwrap();
        }
        let _ = std::fs::remove_file(&path);
    }

    /// A save that fails for a real reason removes its temp file.
    #[test]
    fn test_failed_save_removes_its_temp_file() {
        let path = unique_path("failed-save");
        std::fs::create_dir_all(&path).unwrap(); // renaming a file over a directory fails
        assert!(atomic_write(&path, b"x").is_err());
        assert!(leftover_tmp_files(&path).is_empty());
        std::fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn test_save_json_then_load_json_round_trips() {
        #[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
        struct Demo {
            n: u32,
            s: String,
        }
        let path = unique_path("round-trip");
        let value = Demo {
            n: 42,
            s: "hello".to_string(),
        };
        save_json(&path, &value).unwrap();
        let loaded: Demo = load_json(&path).unwrap();
        assert_eq!(loaded, value);
        let _ = std::fs::remove_file(&path);
    }
}
