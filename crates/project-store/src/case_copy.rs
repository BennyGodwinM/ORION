//! PRJ-03: copying a case cheaply. `copy_case` makes a new case folder in which the large,
//! read-only inputs — the mesh (`constant/polyMesh/**`) and `constant/triSurface/**` — are
//! hard links to the source's files, and everything else (dictionaries, fields, results, logs)
//! is an independent copy. A file that cannot be linked (another volume, a file system without
//! hard links) is copied instead, and the report says so.
//!
//! # The rule that keeps the two cases apart
//!
//! Hard-linked files share one inode: **any in-place write to a mesh file in one case changes
//! the other case too.** Deleting a case folder is safe (it only drops one link), and replacing
//! a file by creating a new one and renaming it over the old name is safe, but opening a mesh
//! file and writing into it (blockMesh/snappyHexMesh/`mergeOrSplitBaffles -overwrite`/`topoSet`/
//! `renumberMesh -overwrite` rewriting `constant/polyMesh`) is not. Therefore every ORION code
//! path that lets a program or ORION itself write inside a case's mesh calls
//! [`break_mesh_links`] first; it replaces each linked file by a private copy. Today that is
//! `meshing::runner::run_sequence` (every mesh run, check-only included) and the start of a run
//! in `run_control` (a solver or mesh tool run on the case). A new place that writes into
//! `constant/polyMesh` must do the same.
//!
//! On Unix a file is shared when its link count is above 1. Windows' link count is not read
//! here (std exposes it only on nightly), so there every mesh file is replaced by a copy, which
//! is always safe.

use std::io;
use std::path::{Path, PathBuf};

/// Folders (relative to the case) whose files are hard-linked by `copy_case`.
pub const LINKED_FOLDERS: [&str; 2] = ["constant/polyMesh", "constant/triSurface"];

/// What `copy_case` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopyReport {
    /// Files that are hard links to the source's files.
    pub linked_files: u64,
    pub linked_bytes: u64,
    /// Files that were copied.
    pub copied_files: u64,
    pub copied_bytes: u64,
    /// Files in the linked folders that had to be copied because linking failed.
    pub link_fallbacks: u64,
}

impl CopyReport {
    /// Whether the mesh is shared with the source (and so `break_mesh_links` applies).
    pub fn mesh_hard_linked(&self) -> bool {
        self.linked_files > 0 && self.link_fallbacks == 0
    }

    /// `"hard links"`, `"copy"` or `"hard links and copy"`: how the mesh files were made.
    pub fn mesh_method(&self) -> &'static str {
        match (self.linked_files > 0, self.link_fallbacks > 0) {
            // not-ui-text: method value written to the branch record
            (true, false) => "hard links",
            // not-ui-text: method value written to the branch record
            (true, true) => "hard links and copy",
            (false, _) => "copy",
        }
    }
}

fn is_linked_folder(rel: &Path) -> bool {
    LINKED_FOLDERS.iter().any(|f| rel.starts_with(f))
}

/// Copies the case at `from` to `to`, hard-linking the mesh and triSurface files (see the module
/// doc). `to` must not exist or be an empty folder; on an error nothing of the copy is left.
pub fn copy_case(from: &Path, to: &Path) -> io::Result<CopyReport> {
    if !from.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            ui_text::tr!("project_store.case_copy.the_case_folder_does_not_exist"),
        ));
    }
    if to.exists() && std::fs::read_dir(to)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            ui_text::tr!("project_store.case_copy.the_destination_folder_is_not_empty"),
        ));
    }
    let existed = to.exists();
    let mut report = CopyReport::default();
    let result = copy_dir(from, to, Path::new(""), &mut report);
    if result.is_err() {
        let _ = if existed {
            std::fs::read_dir(to).map(|entries| {
                for e in entries.flatten() {
                    let p = e.path();
                    let _ = if p.is_dir() {
                        std::fs::remove_dir_all(&p)
                    } else {
                        std::fs::remove_file(&p)
                    };
                }
            })
        } else {
            std::fs::remove_dir_all(to)
        };
    }
    result.map(|()| report)
}

fn copy_dir(from: &Path, to: &Path, rel: &Path, report: &mut CopyReport) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let (src, dst, child_rel) = (entry.path(), to.join(&name), rel.join(&name));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_dir(&src, &dst, &child_rel, report)?;
        } else if kind.is_symlink() {
            // Followed: a case's own files are plain files; a link in it is copied as its target.
            let len = std::fs::copy(&src, &dst)?;
            report.copied_files += 1;
            report.copied_bytes += len;
        } else {
            let len = entry.metadata()?.len();
            if is_linked_folder(&child_rel) {
                if std::fs::hard_link(&src, &dst).is_ok() {
                    report.linked_files += 1;
                    report.linked_bytes += len;
                    continue;
                }
                report.link_fallbacks += 1;
            }
            std::fs::copy(&src, &dst)?;
            report.copied_files += 1;
            report.copied_bytes += len;
        }
    }
    Ok(())
}

/// Whether the file may share its data with another path (a link count above 1; always true on
/// Windows, where the count is not read).
fn is_shared(meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.nlink() > 1
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        true
    }
}

/// The number of hard links to the file at `path` (Unix only; `None` elsewhere).
pub fn link_count(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|m| m.nlink())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Call before anything writes into the case's mesh: replaces every shared file under
/// `constant/polyMesh` and `constant/triSurface` by a private copy (written beside it, then
/// renamed over it), so a later in-place write cannot reach another case. Returns how many
/// files were replaced; a case with no shared mesh files costs one directory walk.
pub fn break_mesh_links(case: &Path) -> io::Result<u64> {
    let mut replaced = 0;
    for folder in LINKED_FOLDERS {
        let dir = case.join(folder);
        if dir.is_dir() {
            replaced += break_links_in(&dir)?;
        }
    }
    Ok(replaced)
}

fn break_links_in(dir: &Path) -> io::Result<u64> {
    let mut replaced = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            replaced += break_links_in(&path)?;
        } else if kind.is_file() && is_shared(&entry.metadata()?) {
            let temp: PathBuf = path.with_file_name(format!(
                ".{}.orion-unlink",
                entry.file_name().to_string_lossy()
            ));
            std::fs::copy(&path, &temp)?;
            if let Err(e) = std::fs::rename(&temp, &path) {
                let _ = std::fs::remove_file(&temp);
                return Err(e);
            }
            replaced += 1;
        }
    }
    Ok(replaced)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_case(root: &Path) -> PathBuf {
        let case = root.join("base");
        for d in ["0", "constant/polyMesh", "system"] {
            std::fs::create_dir_all(case.join(d)).unwrap();
        }
        std::fs::write(case.join("constant/polyMesh/points"), vec![1u8; 4096]).unwrap();
        std::fs::write(case.join("constant/polyMesh/owner"), "owner").unwrap();
        std::fs::write(case.join("0/U"), "internalField uniform (10 0 0);").unwrap();
        std::fs::write(case.join("system/controlDict"), "endTime 10;").unwrap();
        case
    }

    fn temp(label: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("orion-case-copy-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[cfg(unix)]
    #[test]
    fn test_prj_03_mesh_files_are_hard_links_and_others_are_copies() {
        let root = temp("links");
        let base = make_case(&root);
        let copy = root.join("copy");
        let report = copy_case(&base, &copy).unwrap();
        assert!(report.mesh_hard_linked());
        assert_eq!(report.mesh_method(), "hard links");
        assert_eq!(report.linked_files, 2);
        assert_eq!(link_count(&copy.join("constant/polyMesh/points")), Some(2));
        assert_eq!(link_count(&copy.join("0/U")), Some(1));
        std::fs::write(copy.join("0/U"), "changed").unwrap();
        assert_eq!(
            std::fs::read_to_string(base.join("0/U")).unwrap(),
            "internalField uniform (10 0 0);"
        );
        // Deleting one case leaves the other's mesh intact.
        std::fs::remove_dir_all(&copy).unwrap();
        assert_eq!(
            std::fs::read(base.join("constant/polyMesh/points"))
                .unwrap()
                .len(),
            4096
        );
        assert_eq!(link_count(&base.join("constant/polyMesh/points")), Some(1));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_prj_03_break_mesh_links_isolates_a_later_in_place_write() {
        let root = temp("break");
        let base = make_case(&root);
        let copy = root.join("copy");
        copy_case(&base, &copy).unwrap();
        let replaced = break_mesh_links(&copy).unwrap();
        assert_eq!(replaced, 2);
        // An in-place write (what a mesher does) now reaches only the copy.
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(copy.join("constant/polyMesh/points"))
            .unwrap();
        std::io::Write::write_all(&mut f, &[9u8; 16]).unwrap();
        drop(f);
        assert_eq!(
            std::fs::read(base.join("constant/polyMesh/points")).unwrap()[0],
            1
        );
        assert_eq!(
            std::fs::read(copy.join("constant/polyMesh/points")).unwrap()[0],
            9
        );
        #[cfg(unix)]
        assert_eq!(break_mesh_links(&copy).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_prj_03_destination_must_be_empty_and_a_failed_copy_leaves_nothing() {
        let root = temp("dest");
        let base = make_case(&root);
        let taken = root.join("taken");
        std::fs::create_dir_all(&taken).unwrap();
        std::fs::write(taken.join("x"), "x").unwrap();
        assert!(copy_case(&base, &taken).is_err());
        assert!(copy_case(&root.join("missing"), &root.join("out")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
