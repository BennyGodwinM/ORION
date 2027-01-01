//! A project's lock file: it marks the project as open, and tells a crash from a clean exit.
//! TOR-08-9pSr1Ek.
//!
//! The file `<project>.lock` is held with an exclusive **operating-system file lock** for as long
//! as the process has the project open (issue #149):
//! - the OS releases the lock when the process ends *however* it ends, so a lock file that no
//!   live process holds is stale — the previous run never reached a clean exit
//!   (`was_unclean_shutdown`: a force-kill, a crash, a power cut);
//! - a lock file another live process holds is a project open in another window
//!   (`is_held`, and `acquire_lock` refusing with `LockError::HeldElsewhere`);
//! - a clean exit calls `ProjectLock::release`, which removes the file.
//!
//! Dropping a `ProjectLock` without `release` leaves the file behind with its lock gone — exactly
//! what the end of a killed process looks like.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The lock file of the project file at `project_path`.
pub fn lock_path(project_path: &Path) -> PathBuf {
    let mut name = project_path.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

/// Why a project's lock could not be taken.
#[derive(Debug)]
pub enum LockError {
    /// Another live process holds it: the project is open in another window. `holder` is that
    /// process's id when it could be read.
    HeldElsewhere { holder: Option<u32> },
    /// The lock file could not be created or locked (a read-only folder, a file system without
    /// file locking).
    Io(io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LockError::HeldElsewhere {
                holder: Some(pid), ..
            } => write!(
                f,
                "{}",
                ui_text::tr!("project_store.lock.it_is_open_in_another_orion", pid = pid)
            ),
            LockError::HeldElsewhere { holder: None } => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!("project_store.lock.it_is_open_in_another_orion_2")
                )
            }
            LockError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// A project's lock, held until `release` (or until the process ends).
#[derive(Debug)]
pub struct ProjectLock {
    file: File,
    path: PathBuf,
    project: PathBuf,
}

impl ProjectLock {
    /// The project file this lock is for.
    pub fn project_path(&self) -> PathBuf {
        self.project.clone()
    }

    /// Whether this lock is for the project file at `path`, however `path` is spelled (a
    /// relative path, another case on Windows, a `..` segment): both are resolved before they are
    /// compared. A path that cannot be resolved (the file is gone) is compared as written.
    pub fn is_for(&self, path: &Path) -> bool {
        let resolve = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        resolve(&self.project) == resolve(path)
    }

    /// A clean exit or a switch to another project: removes the lock file, then unlocks it.
    /// In that order, so no other process can take the lock in between and then lose its lock
    /// file to this removal (leaving a third free to create a new one and also "hold" it).
    pub fn release(self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = self.file.unlock();
        drop(self.file);
    }
}

/// The process id a lock file's holder wrote into it, if it can be read (a lock another process
/// holds may not allow reading on every platform).
fn read_holder(file: &mut File) -> Option<u32> {
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    text.trim().parse().ok()
}

/// Takes the project's lock: creates the lock file if there is none, or takes over one no live
/// process holds (a crashed run's), and locks it exclusively. `HeldElsewhere` when another live
/// process holds it.
pub fn acquire_lock(project_path: &Path) -> Result<ProjectLock, LockError> {
    let path = lock_path(project_path);
    // A lock file opened just before its holder released it (or `clear_stale_lock` removed it)
    // can be locked after it is gone from the folder; such a lock guards nothing, so try again
    // on the file now at the path.
    for _ in 0..3 {
        let lock = try_acquire_at(project_path, &path)?;
        if path.exists() {
            return Ok(lock);
        }
    }
    Err(LockError::Io(io::Error::other(ui_text::tr!(
        "project_store.lock.the_project_s_lock_file_kept"
    ))))
}

fn try_acquire_at(project_path: &Path, path: &Path) -> Result<ProjectLock, LockError> {
    // Opened without truncating: a live holder's id must not be wiped before we know we hold it.
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(LockError::Io)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(LockError::HeldElsewhere {
                holder: read_holder(&mut file),
            })
        }
        Err(TryLockError::Error(e)) => return Err(LockError::Io(e)),
    }
    // Held now: record who holds it, for the message a second window gets.
    file.set_len(0).map_err(LockError::Io)?;
    write!(file, "{}", std::process::id()).map_err(LockError::Io)?;
    let _ = file.flush();
    Ok(ProjectLock {
        file,
        path: path.to_path_buf(),
        project: project_path.to_path_buf(),
    })
}

/// Whether a lock file exists that no live process holds — the previous run never reached a
/// clean exit (a force-kill, a crash, or a power cut). A lock this or another live process holds
/// is not stale.
pub fn was_unclean_shutdown(project_path: &Path) -> io::Result<bool> {
    Ok(lock_state(project_path)? == LockState::Stale)
}

/// What the project's lock file says. Issue #149: a lock that cannot be examined is an error,
/// never taken to mean "free" — a caller that cannot tell must not open the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    /// No lock file.
    Absent,
    /// A lock file no live process holds (a run that never reached a clean exit).
    Stale,
    /// A live process holds it.
    Held,
}

/// Examines the project's lock file. An error when it exists but cannot be opened or tested
/// (permissions, a file system without file locking).
pub fn lock_state(project_path: &Path) -> io::Result<LockState> {
    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path(project_path))
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(LockState::Absent),
        Err(e) => return Err(e),
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            Ok(LockState::Stale)
        }
        Err(TryLockError::WouldBlock) => Ok(LockState::Held),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Whether a live process holds the project's lock — this one or another. A caller that holds
/// the lock itself knows which.
pub fn is_held(project_path: &Path) -> io::Result<bool> {
    Ok(lock_state(project_path)? == LockState::Held)
}

/// Removes a stale lock file (one no live process holds), e.g. after a recovery decision. A
/// lock a live process holds is left alone.
pub fn clear_stale_lock(project_path: &Path) -> io::Result<()> {
    let path = lock_path(project_path);
    let file = match OpenOptions::new().read(true).write(true).open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    // Removed while this call holds the lock, so a process that starts holding it between a
    // "stale?" check and the removal can never lose its live lock file.
    match file.try_lock() {
        Ok(()) => {
            let removed = std::fs::remove_file(&path);
            let _ = file.unlock();
            removed
        }
        Err(TryLockError::WouldBlock) => Ok(()),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn unique_path() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-lock-test-{}-{n}.orion.json",
            std::process::id()
        ))
    }

    /// TOR-08-9pSr1Ek: a lock that is taken and then lost without being released (a force-stop:
    /// its holder is gone, its file remains) is detected as an unclean shutdown; a held lock is
    /// not; releasing it clears the signal.
    #[test]
    fn test_lock_present_at_launch_means_unclean_shutdown() {
        let path = unique_path();
        assert!(!was_unclean_shutdown(&path).unwrap());

        let lock = acquire_lock(&path).unwrap();
        assert!(
            !was_unclean_shutdown(&path).unwrap(),
            "held by a live process: not stale"
        );
        assert!(is_held(&path).unwrap());
        drop(lock); // what the end of a killed process looks like
        assert!(lock_path(&path).exists());
        assert!(
            was_unclean_shutdown(&path).unwrap(),
            "the holder is gone, the file remains"
        );
        assert!(!is_held(&path).unwrap());

        // The next run takes the stale lock over, and releases it cleanly.
        let lock = acquire_lock(&path).unwrap();
        assert!(!was_unclean_shutdown(&path).unwrap());
        lock.release();
        assert!(!lock_path(&path).exists());
        assert!(!was_unclean_shutdown(&path).unwrap());
    }

    /// Issue #149: the lock is exclusive — while one holder has it, taking it again fails with
    /// `HeldElsewhere` (naming the holder's process), nothing is overwritten, and once it is
    /// released it can be taken. A stale lock is cleared without touching a live one.
    #[test]
    fn test_issue_149_the_lock_is_exclusive() {
        let path = unique_path();
        let first = acquire_lock(&path).unwrap();
        for _ in 0..3 {
            match acquire_lock(&path) {
                Err(LockError::HeldElsewhere { .. }) => {}
                other => panic!("a held lock must refuse: {other:?}"),
            }
        }
        clear_stale_lock(&path).unwrap();
        assert!(lock_path(&path).exists(), "a live lock is left alone");
        assert!(is_held(&path).unwrap());
        first.release();
        let second = acquire_lock(&path).unwrap();
        second.release();

        // A stale lock is removable.
        drop(acquire_lock(&path).unwrap());
        assert!(was_unclean_shutdown(&path).unwrap());
        clear_stale_lock(&path).unwrap();
        assert!(!lock_path(&path).exists());
    }

    /// Issue #149, across real processes: a second process refuses a lock this one holds, and a
    /// holder that is force-killed leaves a stale lock that is detected and taken over. The
    /// holder is this test binary run again on `lock_holder_process` (below).
    #[test]
    fn test_issue_149_another_process_holds_the_lock_until_it_is_killed() {
        let path = unique_path();
        let mut holder = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "lock::tests::lock_holder_process",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("ORION_LOCK_HOLDER", &path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // Wait for it to say it holds the lock.
        let mut out = std::io::BufReader::new(holder.stdout.take().unwrap());
        let mut line = String::new();
        loop {
            line.clear();
            use std::io::BufRead;
            assert!(
                out.read_line(&mut line).unwrap() > 0,
                "the holder exited early"
            );
            if line.contains("HOLDING") {
                break;
            }
        }
        assert!(is_held(&path).unwrap());
        assert!(!was_unclean_shutdown(&path).unwrap());
        match acquire_lock(&path) {
            Err(LockError::HeldElsewhere { .. }) => {}
            other => panic!("another process holds it: {other:?}"),
        }

        // It is force-killed: the lock file stays, nobody holds it, and it is taken over.
        holder.kill().unwrap();
        holder.wait().unwrap();
        assert!(lock_path(&path).exists());
        assert!(
            was_unclean_shutdown(&path).unwrap(),
            "the killed holder's lock is stale"
        );
        acquire_lock(&path).unwrap().release();
    }

    /// The holder half of the test above: takes the lock named by `ORION_LOCK_HOLDER`,
    /// says so, and holds it until it is killed. Not a test of its own (ignored).
    #[test]
    #[ignore = "run only as the lock-holding child of another test"]
    fn lock_holder_process() {
        let Some(path) = std::env::var_os("ORION_LOCK_HOLDER") else {
            return;
        };
        let _lock = acquire_lock(Path::new(&path)).expect("the child takes the lock");
        println!("HOLDING");
        let _ = io::stdout().flush();
        std::thread::sleep(std::time::Duration::from_secs(60));
    }

    /// Issue #149 review: the same project file spelled another way (a `.` or `..` segment) is
    /// the same project, so one window never refuses to open the project it already holds.
    #[test]
    fn test_issue_149_a_lock_is_for_its_project_however_the_path_is_spelled() {
        let path = unique_path();
        std::fs::write(&path, "{}").unwrap();
        let lock = acquire_lock(&path).unwrap();
        assert_eq!(lock.project_path(), path);
        let dir = path.parent().unwrap();
        let spelled = dir
            .join("..")
            .join(dir.file_name().unwrap())
            .join(path.file_name().unwrap());
        assert_ne!(spelled, path);
        assert!(lock.is_for(&path));
        assert!(lock.is_for(&spelled), "another spelling of the same file");
        let other = dir.join("some-other-project.orion.json");
        assert!(!lock.is_for(&other));
        lock.release();
        let _ = std::fs::remove_file(&path);
    }

    /// Issue #149 review: a lock file that cannot be examined is an error, never "not held" —
    /// the caller must not open the project on a guess. (A directory in the lock file's place
    /// cannot be opened as a file.)
    #[test]
    fn test_issue_149_an_unexaminable_lock_is_an_error_not_free() {
        let path = unique_path();
        std::fs::create_dir(lock_path(&path)).unwrap();
        assert!(is_held(&path).is_err());
        assert!(was_unclean_shutdown(&path).is_err());
        assert!(clear_stale_lock(&path).is_err());
        assert!(lock_state(&path).is_err());
        std::fs::remove_dir(lock_path(&path)).unwrap();
        assert_eq!(lock_state(&path).unwrap(), LockState::Absent);
    }
}
