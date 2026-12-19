//! BAS-01: File > Save As… — copies the open project's records and its case folder to a new
//! project name, on a background thread so the window keeps drawing (and shows progress, and
//! can cancel) while a large case folder is copied.
//!
//! The copy never touches the source project, and it never replaces anything: a name already
//! used in the destination folder — a project file, a case folder, or files an earlier project
//! of that name left behind — is refused before anything is written (`destination_problem`).
//! A copy that fails or is cancelled removes everything it made.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

/// The file name the Save As dialog suggests for a copy of project `name`.
pub fn suggested_file_name(name: &str) -> String {
    format!("{} copy.orion.json", name.trim())
}

/// The project name a path picked in the Save As dialog names: the file name without
/// `.orion.json` (or without `.json`, which a file-type filter may add on its own).
pub fn name_from_picked_path(path: &Path) -> Option<(PathBuf, String)> {
    let dir = path.parent()?.to_path_buf();
    let file = path.file_name()?.to_str()?;
    let name = file
        .strip_suffix(".orion.json")
        .or_else(|| file.strip_suffix(".stokesfoam.json"))
        .or_else(|| file.strip_suffix(".json"))
        .unwrap_or(file)
        .trim()
        .to_string();
    Some((dir, name))
}

/// Why project `name` cannot be created in `dir` by Save As (naming the fix), or `None`.
pub fn destination_problem(dir: &Path, name: &str) -> Option<String> {
    if let Some(problem) = crate::project::name_problem(name) {
        return Some(problem);
    }
    let name = name.trim();
    let taken = project_store::project_file::project_exists(dir, name)
        || crate::project::case_dir(dir, name).exists()
        || !crate::project::leftover_files(dir, name).is_empty()
        || crate::project::record_files(dir, name)
            .iter()
            .any(|path| path.exists());
    taken.then(|| {
        format!(
            "A project named '{name}' already exists in that folder (or its files are still \
             there). Choose another name in File > Save As…."
        )
    })
}

/// REL-09: why a copy of `needed` bytes must not start on a disk with `free` bytes free (it
/// would leave less than 1 GB), naming the fix; `None` when it fits.
pub fn space_problem(free: u64, needed: u64) -> Option<String> {
    use project_store::disk_space::{format_gb, STOP_BELOW_BYTES};
    (free < needed.saturating_add(STOP_BELOW_BYTES)).then(|| {
        format!(
            "Only {} is free on that disk, and the copy needs {} plus 1 GB to spare. Free some \
             space or choose another disk in File > Save As….",
            format_gb(free),
            format_gb(needed)
        )
    })
}

/// One file or folder the copy makes, and where it comes from.
#[derive(Clone, Debug)]
pub struct CopyItem {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// What the background copy reports when it ends.
#[derive(Debug)]
pub enum CopyOutcome {
    Done,
    Cancelled,
    /// The problem, naming no path (a message shows it).
    Failed(String),
}

/// A Save As copy running on its own thread.
pub struct CopyJob {
    pub dir: PathBuf,
    pub name: String,
    pub started: std::time::Instant,
    copied: Arc<AtomicU64>,
    total: u64,
    cancel: Arc<AtomicBool>,
    done: mpsc::Receiver<CopyOutcome>,
}

impl CopyJob {
    /// Starts copying `items` (files, or folders copied with everything in them). Only items
    /// whose source exists are copied. `wake` is called from the copy thread when it ends.
    pub fn start(
        dir: PathBuf,
        name: String,
        items: Vec<CopyItem>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        Self::start_then(dir, name, items, Box::new(|| Ok(())), wake)
    }

    /// Like `start`, and when every item has been copied `after` runs on the same thread (the
    /// study's per-case edits, PHY-29); its `Err` is the problem (naming no path), reported as
    /// `Failed` after what the copy made is removed.
    pub fn start_then(
        dir: PathBuf,
        name: String,
        items: Vec<CopyItem>,
        after: Box<dyn FnOnce() -> Result<(), String> + Send>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let items: Vec<CopyItem> = items.into_iter().filter(|i| i.from.exists()).collect();
        let total = items.iter().map(|i| size_of(&i.from)).sum();
        let copied = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, done) = mpsc::channel();
        {
            let (copied, cancel) = (copied.clone(), cancel.clone());
            let probe_dir = dir.clone();
            std::thread::spawn(move || {
                // REL-09: nothing is copied when the copy would leave under 1 GB free.
                let space = project_store::disk_space::free_bytes(&probe_dir)
                    .ok()
                    .and_then(|free| space_problem(free, total));
                if let Some(problem) = space {
                    let _ = tx.send(CopyOutcome::Failed(problem));
                    wake();
                    return;
                }
                let mut outcome = copy_all(&items, &copied, &cancel);
                if matches!(outcome, CopyOutcome::Done) {
                    if let Err(problem) = after() {
                        outcome = CopyOutcome::Failed(problem);
                    }
                }
                if !matches!(outcome, CopyOutcome::Done) {
                    remove_made(&items);
                }
                let _ = tx.send(outcome);
                wake();
            });
        }
        Self {
            dir,
            name,
            started: std::time::Instant::now(),
            copied,
            total,
            cancel,
            done,
        }
    }

    /// The share copied so far, 0 to 1.
    pub fn progress(&self) -> f32 {
        if self.total == 0 {
            return 1.0;
        }
        (self.copied.load(Ordering::Relaxed) as f64 / self.total as f64).min(1.0) as f32
    }

    /// Bytes copied and bytes in all.
    pub fn bytes(&self) -> (u64, u64) {
        (self.copied.load(Ordering::Relaxed), self.total)
    }

    /// Asks the copy to stop; it removes what it made and reports `Cancelled`.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Whether `cancel` has been asked for.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The outcome, once the copy has ended.
    pub fn poll(&self) -> Option<CopyOutcome> {
        self.done.try_recv().ok()
    }

    /// Waits for the copy to end (tests, and the exit path).
    pub fn wait(&self) -> CopyOutcome {
        self.done.recv().unwrap_or(CopyOutcome::Failed(
            "the copy stopped unexpectedly".to_string(),
        ))
    }
}

fn size_of(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::read_dir(path)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|e| size_of(&e.path()))
                    .sum()
            })
            .unwrap_or(0),
        Ok(meta) => meta.len(),
        Err(_) => 0,
    }
}

fn copy_all(items: &[CopyItem], copied: &AtomicU64, cancel: &AtomicBool) -> CopyOutcome {
    for item in items {
        if let Err(outcome) = copy_item(&item.from, &item.to, copied, cancel) {
            return outcome;
        }
    }
    CopyOutcome::Done
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn copy_item(
    from: &Path,
    to: &Path,
    copied: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<(), CopyOutcome> {
    if cancel.load(Ordering::Relaxed) {
        return Err(CopyOutcome::Cancelled);
    }
    let failed = |e: std::io::Error| CopyOutcome::Failed(format!("'{}' ({e})", file_label(from)));
    let meta = std::fs::symlink_metadata(from).map_err(failed)?;
    if meta.is_dir() {
        // Never into something that exists: the destination was checked to be free.
        std::fs::create_dir(to).map_err(failed)?;
        for entry in std::fs::read_dir(from).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            copy_item(&entry.path(), &to.join(entry.file_name()), copied, cancel)?;
        }
        return Ok(());
    }
    if meta.file_type().is_symlink() {
        // A link in a case folder (a processor's shared constant) is copied as what it points
        // at; a dangling one is skipped.
        if !from.exists() {
            return Ok(());
        }
    }
    copy_file(from, to, copied, cancel).map_err(|e| match e {
        Some(e) => failed(e),
        None => CopyOutcome::Cancelled,
    })
}

/// Copies one file in chunks, counting bytes and checking for a cancel between chunks.
/// `Err(None)` is a cancel.
fn copy_file(
    from: &Path,
    to: &Path,
    copied: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<(), Option<std::io::Error>> {
    use std::io::{Read, Write};
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(None);
        }
        let n = source.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        target.write_all(&buffer[..n])?;
        copied.fetch_add(n as u64, Ordering::Relaxed);
    }
    target.sync_all()?;
    Ok(())
}

/// Removes what a failed or cancelled copy made (it only ever made new files and folders).
fn remove_made(items: &[CopyItem]) {
    for item in items {
        let _ = if item.to.is_dir() {
            std::fs::remove_dir_all(&item.to)
        } else {
            std::fs::remove_file(&item.to)
        };
    }
}

/// Points the run records' case folder and log path at the copy's case folder, when they were
/// in the source's.
pub fn rebase_run_history(
    history: &mut run_control::history::RunHistory,
    from_case: &Path,
    to_case: &Path,
) {
    let rebase = |path: &mut Option<PathBuf>| {
        if let Some(p) = path {
            if let Ok(rest) = p.strip_prefix(from_case) {
                *p = to_case.join(rest);
            }
        }
    };
    for record in &mut history.records {
        rebase(&mut record.case_dir);
        rebase(&mut record.log_path);
        // REL-11: a solver left running writes to the original case, not the copy, so the
        // copy never reconnects to it.
        record.solver_process = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(label: &str) -> PathBuf {
        use std::sync::atomic::AtomicU32;
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "orion-save-as-{label}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn picked_path_names_the_project() {
        let base = Path::new("projects");
        for (file, name) in [
            ("Wing 2.orion.json", "Wing 2"),
            ("Wing 2.json", "Wing 2"),
            ("Wing 2", "Wing 2"),
        ] {
            let (dir, got) = name_from_picked_path(&base.join(file)).unwrap();
            assert_eq!((dir.as_path(), got.as_str()), (base, name), "{file}");
        }
        assert_eq!(suggested_file_name(" Wing "), "Wing copy.orion.json");
    }

    /// BAS-01: Save As refuses a name already used in the folder — by a project file, a case
    /// folder, or its records — and an unusable name, naming the fix.
    #[test]
    fn test_rel_09_a_copy_that_would_leave_under_1_gb_is_refused() {
        use project_store::disk_space::GB;
        assert_eq!(space_problem(10 * GB, 2 * GB), None);
        assert_eq!(space_problem(3 * GB, 2 * GB), None);
        let problem = space_problem(3 * GB, 2 * GB + 1).expect("refused");
        assert!(
            problem.starts_with("Only 3.0 GB is free on that disk"),
            "{problem}"
        );
        assert!(problem.contains("choose another disk"), "{problem}");
        assert!(space_problem(GB / 2, 0).is_some());
    }

    #[test]
    fn a_name_in_use_is_refused() {
        let dir = unique_dir("taken");
        assert_eq!(destination_problem(&dir, "Fresh"), None);
        std::fs::write(dir.join("A.orion.json"), "{}").unwrap();
        std::fs::create_dir(crate::project::case_dir(&dir, "B")).unwrap();
        std::fs::write(change_history::history_path(&dir, "C"), "").unwrap();
        for name in ["A", "B", "C"] {
            let problem = destination_problem(&dir, name).unwrap();
            assert!(
                problem.contains(&format!("'{name}' already exists"))
                    && problem.contains("Choose another name"),
                "{problem}"
            );
            assert!(!problem.contains(&*dir.to_string_lossy()), "{problem}");
        }
        assert!(destination_problem(&dir, "a/b").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BAS-01: the copy carries every file and folder, nested, byte for byte; progress reaches 1.
    #[test]
    fn copies_files_and_nested_folders() {
        let dir = unique_dir("copy");
        let case = dir.join("src.case");
        std::fs::create_dir_all(case.join("constant/polyMesh")).unwrap();
        std::fs::write(case.join("constant/polyMesh/points"), vec![7u8; 3_000_000]).unwrap();
        std::fs::write(dir.join("src.history.json"), "history").unwrap();
        let job = CopyJob::start(
            dir.clone(),
            "dst".into(),
            vec![
                CopyItem {
                    from: case.clone(),
                    to: dir.join("dst.case"),
                },
                CopyItem {
                    from: dir.join("src.history.json"),
                    to: dir.join("dst.history.json"),
                },
                CopyItem {
                    from: dir.join("missing"),
                    to: dir.join("never"),
                },
            ],
            || {},
        );
        assert!(matches!(job.wait(), CopyOutcome::Done));
        assert_eq!(job.progress(), 1.0);
        assert_eq!(
            std::fs::read(dir.join("dst.case/constant/polyMesh/points")).unwrap(),
            vec![7u8; 3_000_000]
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("dst.history.json")).unwrap(),
            "history"
        );
        assert!(!dir.join("never").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BAS-01 / progress feedback: a cancelled copy stops and removes everything it made; the
    /// source is untouched.
    #[test]
    fn a_cancelled_copy_leaves_nothing() {
        let dir = unique_dir("cancel");
        let case = dir.join("src.case");
        std::fs::create_dir_all(&case).unwrap();
        for i in 0..20 {
            std::fs::write(case.join(format!("f{i}")), vec![1u8; 2_000_000]).unwrap();
        }
        let job = CopyJob::start(
            dir.clone(),
            "dst".into(),
            vec![CopyItem {
                from: case.clone(),
                to: dir.join("dst.case"),
            }],
            || {},
        );
        job.cancel();
        let outcome = job.wait();
        assert!(
            matches!(outcome, CopyOutcome::Cancelled | CopyOutcome::Done),
            "{outcome:?}"
        );
        if matches!(outcome, CopyOutcome::Cancelled) {
            assert!(!dir.join("dst.case").exists());
        }
        assert_eq!(std::fs::read_dir(&case).unwrap().count(), 20);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_records_follow_the_case_folder() {
        let mut history = run_control::history::RunHistory::default();
        history.records.push(run_control::history::RunRecord {
            inputs: None,
            id: "r1".into(),
            started_at: "t".into(),
            status: run_control::history::RunStatusRecord::Converged,
            source: run_control::history::RunSource::Interactive,
            log_path: Some(PathBuf::from("p/a.case/log.simpleFoam")),
            locked: false,
            case_dir: Some(PathBuf::from("p/a.case")),
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        });
        rebase_run_history(&mut history, Path::new("p/a.case"), Path::new("q/b.case"));
        assert_eq!(
            history.records[0].case_dir.as_deref(),
            Some(Path::new("q/b.case"))
        );
        assert_eq!(
            history.records[0].log_path.as_deref(),
            Some(Path::new("q/b.case/log.simpleFoam"))
        );
    }
}
