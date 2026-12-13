//! Issue #57: stamps of the case files a project state depends on, so Undo/Redo can tell
//! whether the files on disk still match the state being restored.
//!
//! Undo and Redo restore in-memory project state (`ProjectState`), but meshing and Case Setup
//! also write files into the case directory. A state records the stamp of those files as they
//! were when it was made (`MeshState::disk_stamp`, `CaseSetupState::written_stamp`). Before a
//! state is restored, `gui.rs` compares those stamps with the disk. The Case Setup files are
//! written again from the restored values when they differ, unless one of them was edited
//! outside ORION (`SetupFileStamps`): that is never overwritten silently. The rewrite is
//! all-or-nothing (`SetupBackup`). A mesh that differs is refused with a named reason, because
//! undo cannot bring back an earlier mesh.
//!
//! The stamp is FNV-1a 64 (stable across Rust releases, unlike `DefaultHasher`), because it is
//! saved in the project file with the rest of the state.
//!
//! What the mesh stamp reads (no mesh file in full, so an undo stays inside the 200 ms
//! acknowledgement budget on a multi-million-cell mesh): the `boundary` file in full, the size
//! of every mesh file, the `owner` header (its `note` names the point, cell and face counts),
//! and three 4 KB samples of `points` (its start, middle and end). Two meshes with the same
//! topology whose point coordinates differ only outside those samples would read as the same
//! mesh; a different snappyHexMesh run moves points throughout the mesh, so in practice it
//! differs in the samples.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The `constant/polyMesh` files that define a mesh.
const MESH_FILES: [&str; 5] = ["boundary", "points", "faces", "owner", "neighbour"];

/// How much of `owner` to hash: its header, whose `note` names the counts.
const HEADER_BYTES: u64 = 2048;

/// The size of each `points` sample (start, middle, end).
const POINTS_SAMPLE_BYTES: u64 = 4096;

/// Every file Case Setup's Solve writes (`case_writer::dict_writer::write_case`), including the
/// `controlDict` it completes.
pub const SETUP_FILES: [&str; 14] = [
    "system/controlDict",
    "system/fvSchemes",
    "system/fvSolution",
    "constant/transportProperties",
    "constant/physicalProperties",
    "constant/turbulenceProperties",
    "constant/momentumTransport",
    "0/U",
    "0/p",
    "0/k",
    "0/nut",
    "0/epsilon",
    "0/omega",
    "0/nuTilda",
];

struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
    /// A name, then a length, so two different file lists never hash alike by concatenation.
    fn field(&mut self, name: &str, bytes: &[u8]) {
        self.write(name.as_bytes());
        self.write(&(bytes.len() as u64).to_le_bytes());
        self.write(bytes);
    }
}

/// Up to `len` bytes of `path` from `offset`; never more than that is read.
fn read_range(path: &Path, offset: u64, len: u64) -> Vec<u8> {
    let mut out = Vec::new();
    if let Ok(mut file) = std::fs::File::open(path) {
        if file.seek(SeekFrom::Start(offset)).is_ok() {
            let _ = file.take(len).read_to_end(&mut out);
        }
    }
    out
}

/// The stamp of the mesh at the case root (the module documentation says what it reads).
pub fn mesh_stamp(case_dir: &Path) -> u64 {
    mesh_stamp_counting(case_dir).0
}

/// The file reads of the mesh stamp, all of them counted (issue #175). `mesh_stamp_counting` reads
/// file content only through this, so what it reports is every byte it read — and a read of any
/// file, however it is added, is bounded by the same test (there is also a test that the function
/// holds no read of its own).
#[derive(Default)]
struct MeteredReads {
    bytes: u64,
}

impl MeteredReads {
    /// All of `path` (only for a file known to be small: the boundary text).
    fn whole(&mut self, path: &Path) -> Vec<u8> {
        let content = std::fs::read(path).unwrap_or_default();
        self.bytes += content.len() as u64;
        content
    }

    /// Up to `len` bytes of `path` from `offset`.
    fn range(&mut self, path: &Path, offset: u64, len: u64) -> Vec<u8> {
        let content = read_range(path, offset, len);
        self.bytes += content.len() as u64;
        content
    }
}

/// `mesh_stamp`, and how many bytes of file content it read (sizes come from metadata and are
/// not counted). Issue #144: a test bounds the work done, which does not depend on how busy the
/// machine is, where a time bound does.
fn mesh_stamp_counting(case_dir: &Path) -> (u64, u64) {
    let mut h = Fnv::new();
    let mut reads = MeteredReads::default();
    let dir = case_dir.join("constant").join("polyMesh");
    for name in MESH_FILES {
        let path = dir.join(name);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {
                let size = meta.len();
                h.field(name, &size.to_le_bytes());
                match name {
                    "boundary" => {
                        let text = reads.whole(&path);
                        h.field("boundary-text", &text);
                    }
                    "owner" => {
                        let header = reads.range(&path, 0, HEADER_BYTES);
                        h.field("owner-header", &header);
                    }
                    "points" => {
                        let middle = (size / 2).saturating_sub(POINTS_SAMPLE_BYTES / 2);
                        let end = size.saturating_sub(POINTS_SAMPLE_BYTES);
                        for (label, from) in [
                            ("points-start", 0),
                            ("points-middle", middle),
                            ("points-end", end),
                        ] {
                            let sample = reads.range(&path, from, POINTS_SAMPLE_BYTES);
                            h.field(label, &sample);
                        }
                    }
                    _ => {}
                }
            }
            _ => h.field(name, b"absent"),
        }
    }
    (h.0, reads.bytes)
}

/// A Case Setup file's content as the stamps compare it. The `startFrom` entry of
/// `controlDict` is left out: Resume sets it (`startFrom latestTime;`) after a stopped run,
/// which is the run's state, not a change to the case setup, and a rewrite keeps the
/// `startFrom` on disk (`write_case` completes the `controlDict` it finds).
fn compared(relative: &str, bytes: &[u8]) -> Vec<u8> {
    if relative != "system/controlDict" {
        return bytes.to_vec();
    }
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|l| !l.trim_start().starts_with("startFrom"))
        .collect::<Vec<_>>()
        .join("\n")
        .into_bytes()
}

fn setup_file_stamp(case_dir: &Path, relative: &str) -> u64 {
    let mut h = Fnv::new();
    match std::fs::read(case_dir.join(relative)) {
        Ok(bytes) => h.field(relative, &compared(relative, &bytes)),
        Err(_) => h.field(relative, b"absent"),
    }
    h.0
}

/// The stamp of the files Case Setup writes, by content (`startFrom` aside).
pub fn setup_stamp(case_dir: &Path) -> u64 {
    let mut h = Fnv::new();
    for relative in SETUP_FILES {
        h.write(&setup_file_stamp(case_dir, relative).to_le_bytes());
    }
    h.0
}

/// Each Case Setup file's stamp as ORION last left it, so that a file changed since by
/// someone else (a hand edit in a text editor) is told apart from one ORION wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetupFileStamps(BTreeMap<&'static str, u64>);

impl SetupFileStamps {
    pub fn read(case_dir: &Path) -> Self {
        Self(
            SETUP_FILES
                .iter()
                .map(|f| (*f, setup_file_stamp(case_dir, f)))
                .collect(),
        )
    }

    /// The files on disk now that differ from these stamps, in `SETUP_FILES` order.
    pub fn changed_on_disk(&self, case_dir: &Path) -> Vec<&'static str> {
        let now = Self::read(case_dir);
        SETUP_FILES
            .iter()
            .copied()
            .filter(|f| self.0.get(f) != now.0.get(f))
            .collect()
    }
}

/// The Case Setup files as they were before a rewrite, so that a rewrite failing part-way puts
/// every file back (all-or-nothing); a file that did not exist is removed again.
pub struct SetupBackup(Vec<(PathBuf, Option<Vec<u8>>)>);

impl SetupBackup {
    pub fn take(case_dir: &Path) -> Self {
        Self(
            SETUP_FILES
                .iter()
                .map(|f| {
                    let path = case_dir.join(f);
                    let bytes = std::fs::read(&path).ok();
                    (path, bytes)
                })
                .collect(),
        )
    }

    /// Puts every file back as it was. Returns the files that could not be put back.
    pub fn restore(&self) -> Vec<PathBuf> {
        let mut failed = Vec::new();
        for (path, bytes) in &self.0 {
            let ok = match bytes {
                Some(bytes) => {
                    std::fs::read(path).ok().as_deref() == Some(bytes.as_slice())
                        || std::fs::write(path, bytes).is_ok()
                }
                None => !path.exists() || std::fs::remove_file(path).is_ok(),
            };
            if !ok {
                failed.push(path.clone());
            }
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_case(label: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-case-files-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        dir
    }

    #[test]
    fn test_mesh_stamp_follows_the_mesh_and_ignores_other_files() {
        let dir = temp_case("mesh");
        let empty = mesh_stamp(&dir);
        std::fs::write(dir.join("constant/polyMesh/boundary"), "2\n(wing\ndomain)").unwrap();
        std::fs::write(dir.join("constant/polyMesh/owner"), "note \"nCells:8\"").unwrap();
        std::fs::write(dir.join("constant/polyMesh/points"), "8 points").unwrap();
        let first = mesh_stamp(&dir);
        assert_ne!(first, empty);
        assert_eq!(mesh_stamp(&dir), first, "stable");
        std::fs::write(dir.join("system/fvSchemes"), "anything").unwrap();
        assert_eq!(mesh_stamp(&dir), first, "Case Setup files are not the mesh");
        std::fs::write(dir.join("constant/polyMesh/owner"), "note \"nCells:64\"").unwrap();
        assert_ne!(mesh_stamp(&dir), first, "a different cell count");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_setup_stamp_follows_the_solver_dictionaries() {
        let dir = temp_case("setup");
        std::fs::write(dir.join("system/fvSchemes"), "divSchemes { default none; }").unwrap();
        let meshing = setup_stamp(&dir);
        std::fs::write(
            dir.join("system/fvSchemes"),
            "divSchemes { div(phi,U) bounded; }",
        )
        .unwrap();
        let solving = setup_stamp(&dir);
        assert_ne!(meshing, solving);
        std::fs::write(dir.join("constant/polyMesh/points"), "a new mesh").unwrap();
        assert_eq!(
            setup_stamp(&dir),
            solving,
            "the mesh is not a Case Setup file"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue #57 review: Resume's `startFrom latestTime;` is not a change to the case setup.
    #[test]
    fn test_start_from_is_left_out_of_the_setup_stamps() {
        let dir = temp_case("start-from");
        let control = "application simpleFoam;\nstartFrom startTime;\nendTime 100;\n";
        std::fs::write(dir.join("system/controlDict"), control).unwrap();
        let written = SetupFileStamps::read(&dir);
        let stamp = setup_stamp(&dir);
        std::fs::write(
            dir.join("system/controlDict"),
            control.replace("startTime;", "latestTime;"),
        )
        .unwrap();
        assert_eq!(setup_stamp(&dir), stamp);
        assert!(written.changed_on_disk(&dir).is_empty());
        std::fs::write(
            dir.join("system/controlDict"),
            control.replace("100", "200"),
        )
        .unwrap();
        assert_eq!(written.changed_on_disk(&dir), vec!["system/controlDict"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue #57 review: a change in the middle of `points` (same size, same header) is a
    /// different mesh.
    #[test]
    fn test_mesh_stamp_samples_the_points() {
        let dir = temp_case("points");
        let points = dir.join("constant/polyMesh/points");
        let mut body = vec![b'0'; 64 * 1024];
        std::fs::write(&points, &body).unwrap();
        let first = mesh_stamp(&dir);
        body[32 * 1024] = b'1';
        std::fs::write(&points, &body).unwrap();
        assert_ne!(mesh_stamp(&dir), first);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue #57 review: the stamp of a large mesh (here 300 MB of `points`/`faces`/`owner`/
    /// `neighbour`) never reads those files in full, so an undo is acknowledged well inside 200 ms.
    #[test]
    fn test_mesh_stamp_of_a_large_mesh_is_quick() {
        let dir = temp_case("large");
        for name in ["points", "faces", "owner", "neighbour"] {
            let file = std::fs::File::create(dir.join("constant/polyMesh").join(name)).unwrap();
            file.set_len(75 * 1024 * 1024).unwrap();
        }
        std::fs::write(dir.join("constant/polyMesh/boundary"), "2\n(wing\ndomain)").unwrap();
        // Issue #144: bound the work done (bytes read), not the time taken, which failed whenever
        // the machine was busy. A full read of this mesh would be 300 MB; the stamp reads a few
        // samples, so this fails if a full read comes back and holds under any load.
        let (_stamp, bytes_read) = mesh_stamp_counting(&dir);
        let allowed = 3 * POINTS_SAMPLE_BYTES + HEADER_BYTES + 1024;
        assert!(
            bytes_read > 0 && bytes_read <= allowed,
            "{bytes_read} bytes read for a 300 MB mesh (1 to {allowed} expected)"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Issue #175: the byte count means something only if `mesh_stamp_counting` reads file content
    /// nowhere but through `MeteredReads`. This fails if a read of its own (`std::fs::read`,
    /// `File::open`, `read_range`, `read_to_string`) is added to it.
    #[test]
    fn test_mesh_stamp_counting_reads_only_through_the_meter() {
        // A Windows checkout (core.autocrlf) has CRLF line ends: normalise them first.
        let source = include_str!("case_files.rs").replace("\r\n", "\n");
        let start = source
            .find("fn mesh_stamp_counting(")
            .expect("the function is in this file");
        let body = &source[start..];
        let end = body.find("\n}\n").expect("the function ends");
        let body = &body[..end];
        for forbidden in [
            "std::fs::read",
            "File::open",
            "read_range",
            "read_to_string",
            "fs::File",
        ] {
            assert!(
                !body.contains(forbidden),
                "mesh_stamp_counting holds a read of its own ({forbidden}); route it through \
                 MeteredReads so the byte bound sees it"
            );
        }
        assert!(body.contains("reads.range(") && body.contains("reads.whole("));
    }

    /// Issue #57 review: a backup puts back changed files and removes ones that were absent.
    #[test]
    fn test_backup_restores_every_setup_file() {
        let dir = temp_case("backup");
        std::fs::write(dir.join("system/fvSchemes"), "before").unwrap();
        let backup = SetupBackup::take(&dir);
        std::fs::write(dir.join("system/fvSchemes"), "after").unwrap();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::write(dir.join("0/U"), "new").unwrap();
        assert!(backup.restore().is_empty());
        assert_eq!(
            std::fs::read_to_string(dir.join("system/fvSchemes")).unwrap(),
            "before"
        );
        assert!(!dir.join("0/U").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
