//! An autosave at the set interval (60 seconds by default, REL-01) writing the full project
//! state to one of two rotating recovery-segment files on a background writer thread, and the
//! recovery read that picks the newest readable candidate (either segment, or the project file
//! itself), naming what could not be recovered when a newer candidate was damaged.
//! TOR-08-EV9wIAO / TOR-08-jXiRL4l / TOR-08-LkkHBWw.
//!
//! Every file this module writes is a [`Stamped`] document: the state plus the instant it was
//! written (`saved_at_unix_ns`, strictly increasing per writer). Recovery orders candidates by
//! that stamp rather than by file modification time, whose resolution is too coarse to order
//! writes made in quick succession.

use crate::atomic_write::{atomic_write, load_json};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// REL-01: the default autosave interval is 60 seconds.
pub const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(60);

/// `true` once `AUTOSAVE_INTERVAL` has elapsed since `last`. A pure function so it is cheap to
/// call every frame.
pub fn should_autosave(last: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last) >= AUTOSAVE_INTERVAL
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    A,
    B,
}

impl Generation {
    pub fn next(self) -> Generation {
        match self {
            Generation::A => Generation::B,
            Generation::B => Generation::A,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Generation::A => "recovery-a",
            Generation::B => "recovery-b",
        }
    }
}

/// REL-02: the folder beside the project file that autosave writes to. Autosave never writes
/// the project file itself; only File > Save does.
pub const RECOVERY_FOLDER: &str = "recovery";

/// Where autosave writes `generation`'s recovery segment: in the [`RECOVERY_FOLDER`].
pub fn segment_path(dir: &Path, name: &str, generation: Generation) -> PathBuf {
    dir.join(RECOVERY_FOLDER)
        .join(format!("{name}.{}.json", generation.suffix()))
}

/// Where versions before REL-02's separate folder wrote the segment: beside the project file.
/// Still read (and removed) so a crash before an update stays recoverable.
pub fn legacy_segment_path(dir: &Path, name: &str, generation: Generation) -> PathBuf {
    dir.join(format!("{name}.{}.json", generation.suffix()))
}

/// Every recovery segment a project can have: both generations in the recovery folder, then
/// both at the legacy place.
pub fn all_segment_paths(dir: &Path, name: &str) -> [PathBuf; 4] {
    [
        segment_path(dir, name, Generation::A),
        segment_path(dir, name, Generation::B),
        legacy_segment_path(dir, name, Generation::A),
        legacy_segment_path(dir, name, Generation::B),
    ]
}

/// A saved state plus when it was written.
#[derive(Debug, Serialize, Deserialize)]
pub struct Stamped<T> {
    pub saved_at_unix_ns: u64,
    pub state: T,
}

/// REL-10: the key of the checksum a [`Stamped`] document carries: the SHA-256 (hex) of the
/// document's compact JSON without this key, with object keys in sorted order.
pub const CHECKSUM_KEY: &str = "sha256";

/// REL-10: a project or recovery file whose checksum does not match its contents (a changed or
/// damaged file). Carried inside the `io::Error` that `load_stamped` returns.
#[derive(Debug)]
pub struct ChecksumMismatch;

impl std::fmt::Display for ChecksumMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(ui_text::tr!(
            "project_store.autosave.the_file_is_damaged_its_checksum"
        ))
    }
}

impl std::error::Error for ChecksumMismatch {}

/// VER-18 / ARC-08: a project or recovery file written by a newer ORION, in a format version
/// above [`crate::format_backup::CURRENT_FORMAT_VERSION`]. This build does not know every key
/// such a file may hold, and a save would drop the ones it does not know, so the file is not
/// read at all. Carried inside the `io::Error` that `load_stamped` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewerFormat {
    /// The format version the file says it is.
    pub found: u64,
}

impl std::fmt::Display for NewerFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            ui_text::tr!(
                "project_store.autosave.the_file_was_saved_by_a",
                found = self.found,
                format_backup = crate::format_backup::CURRENT_FORMAT_VERSION
            )
        )
    }
}

impl std::error::Error for NewerFormat {}

/// The newer format version `error` names, when it is a [`NewerFormat`] error.
pub fn newer_format(error: &io::Error) -> Option<u64> {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<NewerFormat>())
        .map(|newer| newer.found)
}

/// REL-10: whether `error` is a checksum mismatch.
pub fn is_checksum_mismatch(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.downcast_ref::<ChecksumMismatch>().is_some())
}

fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, ChecksumMismatch)
}

fn checksum_of(doc: &serde_json::Value) -> io::Result<String> {
    let bytes =
        serde_json::to_vec(doc).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(crate::snapshots::sha256_hex(&bytes))
}

/// Writes `state` atomically as a [`Stamped`] document carrying its checksum (REL-10).
pub fn save_stamped<T: Serialize>(path: &Path, state: &T, saved_at_unix_ns: u64) -> io::Result<()> {
    atomic_write(path, &stamped_bytes(state, saved_at_unix_ns)?)
}

/// The bytes [`save_stamped`] writes: the [`Stamped`] document with the format version
/// (VER-18, ARC-08) and its checksum (REL-10). Every writer of a project file uses this, so no
/// path writes a file that later reads as an older format or carries no checksum.
pub fn stamped_bytes<T: Serialize>(state: &T, saved_at_unix_ns: u64) -> io::Result<Vec<u8>> {
    let doc = Stamped {
        saved_at_unix_ns,
        state,
    };
    let mut value =
        serde_json::to_value(&doc).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if let Some(object) = value.as_object_mut() {
        // VER-18: the format version is part of the checksummed document.
        object.insert(
            crate::format_backup::FORMAT_VERSION_KEY.to_string(),
            serde_json::Value::from(crate::format_backup::CURRENT_FORMAT_VERSION),
        );
    }
    let checksum = checksum_of(&value)?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            CHECKSUM_KEY.to_string(),
            serde_json::Value::String(checksum),
        );
    }
    serde_json::to_vec(&value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Reads a project/segment file: a [`Stamped`] document, or (for files written before stamps
/// existed) a bare state, whose time is then its file modification time. REL-10: a stamped
/// document's checksum is checked; one that does not match (or a stamped document with a
/// missing or extra key, as a damaged key name leaves) fails with [`ChecksumMismatch`].
/// Documents written before checksums existed (exactly the two stamped keys) still load.
/// VER-18 / ARC-08: a document whose `format_version` is above the current one fails with
/// [`NewerFormat`] (see [`newer_format`]), so nothing reads, and then saves over, a file whose
/// newer keys this build would drop.
pub fn load_stamped<T: DeserializeOwned>(path: &Path) -> io::Result<(T, u64)> {
    let bytes = std::fs::read(path)?;
    let parsed: Option<serde_json::Value> = serde_json::from_slice(&bytes).ok();
    if let Some(serde_json::Value::Object(mut object)) = parsed {
        let stamped_keys = object.contains_key("saved_at_unix_ns") || object.contains_key("state");
        if stamped_keys || object.contains_key(CHECKSUM_KEY) {
            match object.remove(CHECKSUM_KEY) {
                Some(serde_json::Value::String(expected)) => {
                    let value = serde_json::Value::Object(object);
                    if checksum_of(&value)? != expected {
                        return Err(damaged());
                    }
                    object = match value {
                        serde_json::Value::Object(object) => object,
                        _ => unreachable!("built from an object"),
                    };
                }
                Some(_) => return Err(damaged()),
                // Written before checksums: only the two stamped keys.
                None if object.len() == 2 => {}
                None => return Err(damaged()),
            }
            // VER-18 / ARC-08: checked after the checksum, so a damaged version number reads
            // as damage, not as a newer format. A file with no version is version 0.
            match object.get(crate::format_backup::FORMAT_VERSION_KEY) {
                None => {}
                Some(version) => match version.as_u64() {
                    Some(found)
                        if found > u64::from(crate::format_backup::CURRENT_FORMAT_VERSION) =>
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            NewerFormat { found },
                        ));
                    }
                    Some(_) => {}
                    None => return Err(damaged()),
                },
            }
            let doc: Stamped<T> = serde_json::from_value(serde_json::Value::Object(object))
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            return Ok((doc.state, doc.saved_at_unix_ns));
        }
    }
    let state: T = load_json(path)?;
    let mtime = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(unix_ns)
        .unwrap_or(0);
    Ok((state, mtime))
}

/// REL-10: the newest backup of a project that reads back whole (checksum checked): its kept
/// versions (REL-07) and its two recovery segments, newest first. `None` when none does.
pub fn newest_backup<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<(PathBuf, u64)> {
    let mut candidates: Vec<PathBuf> = crate::versions::list(dir, name)
        .unwrap_or_default()
        .into_iter()
        .map(|v| v.path)
        .collect();
    candidates.extend(all_segment_paths(dir, name));
    candidates
        .into_iter()
        .filter_map(|path| {
            let (_, stamp) = load_stamped::<T>(&path).ok()?;
            Some((path, stamp))
        })
        .max_by_key(|(_, stamp)| *stamp)
}

fn unix_ns(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// `HH:MM:SS UTC` for a stamp — what the recovery banner names.
pub fn format_time_of_day_utc(unix_ns: u64) -> String {
    let secs = unix_ns / 1_000_000_000;
    let t = secs % 86_400;
    ui_text::tr!(
        "project_store.autosave.utc",
        t = format!("{:02}", t / 3600),
        t2 = format!("{:02}", (t / 60) % 60),
        t3 = format!("{:02}", t % 60)
    )
}

/// What a background write was for — so the UI can say which save failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteTarget {
    ProjectFile,
    RecoverySegment,
}

/// The outcome of one background write. `error` never contains a file path (only the OS's
/// own description of what went wrong), so it is safe to log and to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteReport {
    pub target: WriteTarget,
    pub error: Option<String>,
    /// REL-09: set when the write went ahead with less than 5 GB free — a sentence naming the
    /// free space, never a path.
    pub low_disk: Option<String>,
}

/// REL-09: how the background writer asks for the free space of the volume a write goes to.
pub type DiskProbe = fn(&Path) -> io::Result<u64>;

/// REL-09: the free-space check made before each background write. Below 1 GB the write is not
/// made at all (the file on disk stays as it was) and an error says why; below 5 GB it is made
/// and a warning comes back. A disk that cannot be asked never blocks a save.
fn check_free_space(probe: DiskProbe, path: &Path) -> Result<Option<String>, io::Error> {
    use crate::disk_space::{format_gb, level, DiskLevel};
    let Ok(free) = probe(path) else {
        return Ok(None);
    };
    match level(free) {
        DiskLevel::Ok => Ok(None),
        DiskLevel::Low => Ok(Some(ui_text::tr!(
            "project_store.autosave.only_is_free_on_the_disk",
            free = format_gb(free)
        ))),
        DiskLevel::Critical => Err(io::Error::new(
            io::ErrorKind::StorageFull,
            ui_text::tr!(
                "project_store.autosave.only_is_free_on_the_disk_2",
                free = format_gb(free)
            ),
        )),
    }
}

enum Job {
    Write {
        target: WriteTarget,
        path: PathBuf,
        write: Box<dyn FnOnce(u64) -> io::Result<()> + Send>,
    },
    Flush(mpsc::Sender<()>),
    Hold(mpsc::Receiver<()>),
    OnFailure(Box<dyn Fn() + Send>),
    DiskProbe(DiskProbe),
}

/// TOR-08-EV9wIAO: the one background thread every project save and autosave goes through.
/// The UI thread only hands over an already-captured snapshot; serializing and writing happen
/// here, one job at a time and in submission order, so two writes never race and a frame never
/// waits on the disk. Dropping the writer finishes every queued write first.
/// (REL-04: autosave runs off the UI thread.)
pub struct BackgroundWriter {
    tx: Option<mpsc::Sender<Job>>,
    reports: mpsc::Receiver<WriteReport>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl BackgroundWriter {
    pub fn new() -> io::Result<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        let (report_tx, reports) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("orion-autosave".to_string())
            .spawn(move || {
                let mut last_stamp = 0u64;
                let mut on_failure: Option<Box<dyn Fn() + Send>> = None;
                let mut probe: DiskProbe = crate::disk_space::free_bytes;
                for job in rx {
                    match job {
                        Job::Write {
                            target,
                            path,
                            write,
                        } => {
                            // Strictly increasing, so recovery can always order two writes.
                            let stamp = unix_ns(SystemTime::now()).max(last_stamp + 1);
                            last_stamp = stamp;
                            let (error, low_disk) = match check_free_space(probe, &path) {
                                Ok(low_disk) => {
                                    (write(stamp).err().map(|e| e.to_string()), low_disk)
                                }
                                Err(e) => (Some(e.to_string()), None),
                            };
                            let failed = error.is_some();
                            let _ = report_tx.send(WriteReport {
                                target,
                                error,
                                low_disk,
                            });
                            if failed {
                                if let Some(wake) = &on_failure {
                                    wake();
                                }
                            }
                        }
                        Job::OnFailure(wake) => on_failure = Some(wake),
                        Job::DiskProbe(new_probe) => probe = new_probe,
                        Job::Flush(done) => {
                            let _ = done.send(());
                        }
                        Job::Hold(release) => {
                            let _ = release.recv();
                        }
                    }
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            reports,
            handle: Some(handle),
        })
    }

    fn submit(&self, job: Job) {
        if let Some(tx) = &self.tx {
            // The worker only exits once `tx` is dropped (in `Drop`), so this cannot fail while
            // `self` is alive.
            let _ = tx.send(job);
        }
    }

    /// Queues a stamped atomic write of `state` to `path`.
    pub fn save<T: Serialize + Send + 'static>(
        &self,
        target: WriteTarget,
        path: PathBuf,
        state: T,
    ) {
        self.submit(Job::Write {
            target,
            path: path.clone(),
            write: Box::new(move |stamp| save_stamped(&path, &state, stamp)),
        });
    }

    /// REL-07: queues a stamped atomic write of `state` to `path`, then keeps a copy of what
    /// was written among the project's versions (`versions::keep`). A version that cannot be
    /// kept is logged; the write itself still counts as done.
    pub fn save_keeping_version<T: Serialize + Send + 'static>(
        &self,
        target: WriteTarget,
        path: PathBuf,
        state: T,
        version: (PathBuf, String, crate::versions::VersionKind),
    ) {
        self.submit(Job::Write {
            target,
            path: path.clone(),
            write: Box::new(move |stamp| {
                // REL-02: the recovery folder is made on the first autosave, inside the project
                // folder only (a missing project folder still fails the write).
                if target == WriteTarget::RecoverySegment {
                    if let Some(folder) = path.parent() {
                        match std::fs::create_dir(folder) {
                            Ok(()) => {}
                            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                            Err(e) => return Err(e),
                        }
                    }
                }
                save_stamped(&path, &state, stamp)?;
                let (dir, name, kind) = version;
                if let Err(e) = crate::versions::keep(&dir, &name, kind, &path, stamp) {
                    tracing::warn!("a version of the project could not be kept: {e}");
                }
                Ok(())
            }),
        });
    }

    /// Queues a write of `state` to `generation`'s recovery segment, kept as an autosave
    /// version too (REL-07).
    pub fn write_recovery_segment<T: Serialize + Send + 'static>(
        &self,
        dir: &Path,
        name: &str,
        state: T,
        generation: Generation,
    ) {
        self.save_keeping_version(
            WriteTarget::RecoverySegment,
            segment_path(dir, name, generation),
            state,
            (
                dir.to_path_buf(),
                name.to_string(),
                crate::versions::VersionKind::Autosave,
            ),
        );
    }

    /// Blocks until every write queued so far has finished.
    pub fn flush(&self) {
        let (done_tx, done_rx) = mpsc::channel();
        self.submit(Job::Flush(done_tx));
        let _ = done_rx.recv();
    }

    /// Test hook: stalls the worker until the returned sender is dropped (or sends), so a test
    /// can prove a save returned to the caller before the disk write happened.
    pub fn hold(&self) -> mpsc::Sender<()> {
        let (release_tx, release_rx) = mpsc::channel();
        self.submit(Job::Hold(release_rx));
        release_tx
    }

    /// Runs `wake` on the writer thread each time a write fails, right after its report is
    /// queued — so a UI that only redraws on demand learns of the failure at once instead of at
    /// its next unrelated redraw. Applies to writes queued after this call; replaces any earlier
    /// callback.
    pub fn on_failure(&self, wake: impl Fn() + Send + 'static) {
        self.submit(Job::OnFailure(Box::new(wake)));
    }

    /// REL-09: replaces how later writes ask for free disk space (tests stand in a full disk).
    pub fn set_disk_probe(&self, probe: DiskProbe) {
        self.submit(Job::DiskProbe(probe));
    }

    /// Every write that has finished since the last call.
    pub fn drain_reports(&self) -> Vec<WriteReport> {
        self.reports.try_iter().collect()
    }
}

impl Drop for BackgroundWriter {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct RecoveryOutcome<T> {
    pub state: Option<T>,
    /// When the recovered state was saved.
    pub recovered_at_unix_ns: Option<u64>,
    /// Set when something could not be recovered: a sentence naming what was lost, for the
    /// recovery banner (TOR-08-LkkHBWw). `None` when recovery is complete.
    pub unrecoverable: Option<String>,
}

/// Recovers the newest readable state among both recovery segments and `project_file` (written
/// on every explicit Save), ordered by their save stamps. Any candidate that exists but cannot be read
/// — unless it is clearly older than what was recovered — means edits after the recovered
/// state's time may be lost, and the outcome says so.
pub fn recover<T: DeserializeOwned>(
    dir: &Path,
    name: &str,
    project_file: &Path,
) -> RecoveryOutcome<T> {
    let [a, b, legacy_a, legacy_b] = all_segment_paths(dir, name);
    let candidates = [a, b, legacy_a, legacy_b, project_file.to_path_buf()];
    let mut readable: Vec<(T, u64)> = Vec::new();
    let mut damaged_mtimes: Vec<Option<u64>> = Vec::new();
    for path in candidates.iter().filter(|p| p.exists()) {
        match load_stamped::<T>(path) {
            Ok(found) => readable.push(found),
            Err(_) => damaged_mtimes.push(
                std::fs::metadata(path)
                    .and_then(|m| m.modified())
                    .ok()
                    .map(unix_ns),
            ),
        }
    }
    readable.sort_by_key(|(_, stamp)| *stamp);

    match readable.pop() {
        Some((state, stamp)) => {
            // A damaged file whose modification time is more than a second before the
            // recovered state's stamp held only older edits; anything else may have held newer.
            let lost_newer = damaged_mtimes.iter().any(|mtime| match mtime {
                Some(m) => m.saturating_add(1_000_000_000) >= stamp,
                None => true,
            });
            RecoveryOutcome {
                state: Some(state),
                recovered_at_unix_ns: Some(stamp),
                unrecoverable: lost_newer.then(|| {
                    ui_text::tr!(
                        "project_store.autosave.changes_after_could_not_be_recovered",
                        stamp = format_time_of_day_utc(stamp)
                    )
                }),
            }
        }
        None if !damaged_mtimes.is_empty() => RecoveryOutcome {
            state: None,
            recovered_at_unix_ns: None,
            unrecoverable: Some(
                ui_text::tr!("project_store.autosave.nothing_could_be_recovered_every_autosave")
                    .to_string(),
            ),
        },
        None => RecoveryOutcome {
            state: None,
            recovered_at_unix_ns: None,
            unrecoverable: Some(
                ui_text::tr!("project_store.autosave.nothing_could_be_recovered_no_autosave")
                    .to_string(),
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
    struct DemoState {
        edit_count: u32,
    }

    fn unique_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-autosave-test-{label}-{}-{n}",
            std::process::id()
        ));
        // The recovery folder too, so a test can write a segment directly; the writer makes
        // it itself (test_rel_02_autosave_makes_the_recovery_folder_and_reads_the_old_place).
        std::fs::create_dir_all(dir.join(RECOVERY_FOLDER)).unwrap();
        dir
    }

    /// TOR-08-EV9wIAO / REL-01 (interval half): exactly at (and past) the 60-second mark, not
    /// before.
    #[test]
    fn test_should_autosave_fires_at_60_seconds_not_before() {
        let last = Instant::now();
        assert!(!should_autosave(last, last + Duration::from_secs(59)));
        assert!(should_autosave(last, last + Duration::from_secs(60)));
        assert!(should_autosave(last, last + Duration::from_secs(61)));
    }

    /// The writer returns before the disk write happens (a held worker has written nothing),
    /// then completes it in order.
    #[test]
    fn test_background_writer_does_not_block_caller_and_writes_in_order() {
        let dir = unique_dir("writer");
        let writer = BackgroundWriter::new().unwrap();
        let release = writer.hold();
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 1 }, Generation::A);
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 2 }, Generation::B);
        assert!(!segment_path(&dir, "demo", Generation::A).exists());
        drop(release);
        writer.flush();
        let (a, stamp_a) =
            load_stamped::<DemoState>(&segment_path(&dir, "demo", Generation::A)).unwrap();
        let (b, stamp_b) =
            load_stamped::<DemoState>(&segment_path(&dir, "demo", Generation::B)).unwrap();
        assert_eq!((a.edit_count, b.edit_count), (1, 2));
        assert!(stamp_b > stamp_a, "stamps must be strictly increasing");
        assert_eq!(writer.drain_reports().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-09: the disk fills while the project is open. Under 5 GB free every save still
    /// goes ahead and says the disk is low; under 1 GB no save or autosave writes anything, so
    /// every project file keeps the exact bytes it had (REL-09.3: zero damaged files).
    #[test]
    fn test_rel_09_a_filling_disk_warns_then_stops_writes_and_damages_nothing() {
        use crate::disk_space::GB;
        use std::sync::atomic::{AtomicU64, Ordering};
        static FREE: AtomicU64 = AtomicU64::new(0);
        fn probe(_: &Path) -> io::Result<u64> {
            Ok(FREE.load(Ordering::SeqCst))
        }
        fn checksums(dir: &Path) -> Vec<(PathBuf, String)> {
            let mut files: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.is_file())
                .map(|p| {
                    let sum = crate::snapshots::sha256_hex(&std::fs::read(&p).unwrap());
                    (p, sum)
                })
                .collect();
            files.sort();
            files
        }
        let dir = unique_dir("rel-09");
        let project = dir.join("demo.orion.json");
        let writer = BackgroundWriter::new().unwrap();
        writer.set_disk_probe(probe);

        FREE.store(20 * GB, Ordering::SeqCst);
        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 1 },
        );
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 1 }, Generation::A);
        writer.flush();
        let reports = writer.drain_reports();
        assert!(reports
            .iter()
            .all(|r| r.error.is_none() && r.low_disk.is_none()));

        // REL-09.1: 4.9 GB free warns, and the save is still made.
        FREE.store(5 * GB - 1, Ordering::SeqCst);
        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 2 },
        );
        writer.flush();
        let report = writer.drain_reports().pop().unwrap();
        assert_eq!(report.error, None);
        assert_eq!(
            report.low_disk.as_deref(),
            Some("only 5.0 GB is free on the disk, and ORION stops saving below 1 GB")
        );
        assert_eq!(load_stamped::<DemoState>(&project).unwrap().0.edit_count, 2);

        // REL-09.2: just under 1 GB free, nothing is written at all.
        let before = checksums(&dir);
        FREE.store(GB - 1, Ordering::SeqCst);
        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 3 },
        );
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 3 }, Generation::B);
        writer.flush();
        let reports = writer.drain_reports();
        assert_eq!(reports.len(), 2);
        for report in &reports {
            let error = report.error.as_deref().expect("refused");
            assert_eq!(
                error,
                "only 1.0 GB is free on the disk, so ORION did not write it and the file on \
                 disk is unchanged"
            );
            assert!(
                !error.contains(dir.to_str().unwrap()),
                "no path in the message"
            );
        }
        // REL-09.3: every project file is byte-identical, and no half-written file appeared.
        assert_eq!(checksums(&dir), before);
        assert!(!segment_path(&dir, "demo", Generation::B).exists());

        // The disk recovers: saving works again.
        FREE.store(20 * GB, Ordering::SeqCst);
        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 4 },
        );
        writer.flush();
        assert_eq!(writer.drain_reports().pop().unwrap().error, None);
        assert_eq!(load_stamped::<DemoState>(&project).unwrap().0.edit_count, 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-09 on a real disk that really fills (not a stand-in probe). Needs a small, empty
    /// volume of 1.1 to 5 GB named by `ORION_REL09_DISK`, e.g. on Linux as root:
    /// `mount -t tmpfs -o size=1300M tmpfs /tmp/rel09disk`.
    #[test]
    #[ignore = "needs ORION_REL09_DISK: an empty volume of 1.1 to 5 GB"]
    fn test_rel_09_real_disk_fill_warns_then_stops_and_damages_nothing() {
        use crate::disk_space::{free_bytes, GB, STOP_BELOW_BYTES};
        use std::io::Write;
        let disk = PathBuf::from(std::env::var("ORION_REL09_DISK").expect("ORION_REL09_DISK"));
        let free = free_bytes(&disk).unwrap();
        assert!(
            (GB + GB / 10..5 * GB).contains(&free),
            "volume has {free} bytes free"
        );
        let dir = disk.join(format!("rel09-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(RECOVERY_FOLDER)).unwrap();
        let project = dir.join("demo.orion.json");
        let writer = BackgroundWriter::new().unwrap();

        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 1 },
        );
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 1 }, Generation::A);
        writer.flush();
        let reports = writer.drain_reports();
        assert!(reports
            .iter()
            .all(|r| r.error.is_none() && r.low_disk.is_some()));

        // Fill the disk until under 1 GB is left.
        let ballast = disk.join("ballast.bin");
        {
            let mut file = std::fs::File::create(&ballast).unwrap();
            let chunk = vec![0xA5u8; 1 << 20];
            while free_bytes(&disk).unwrap() >= STOP_BELOW_BYTES - (1 << 20) {
                file.write_all(&chunk).unwrap();
                file.sync_all().unwrap();
            }
        }
        let before: Vec<(PathBuf, Vec<u8>)> =
            [project.clone(), segment_path(&dir, "demo", Generation::A)]
                .into_iter()
                .map(|p| {
                    let bytes = std::fs::read(&p).unwrap();
                    (p, bytes)
                })
                .collect();
        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 2 },
        );
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 2 }, Generation::B);
        writer.flush();
        let reports = writer.drain_reports();
        assert_eq!(reports.len(), 2);
        assert!(reports.iter().all(|r| r
            .error
            .as_deref()
            .is_some_and(|e| e.contains("the file on disk is unchanged"))));
        for (path, bytes) in &before {
            assert_eq!(&std::fs::read(path).unwrap(), bytes, "REL-09.3");
        }
        assert!(!segment_path(&dir, "demo", Generation::B).exists());
        assert_eq!(load_stamped::<DemoState>(&project).unwrap().0.edit_count, 1);

        // Space freed: the next save goes through.
        std::fs::remove_file(&ballast).unwrap();
        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 3 },
        );
        writer.flush();
        assert_eq!(writer.drain_reports().pop().unwrap().error, None);
        assert_eq!(load_stamped::<DemoState>(&project).unwrap().0.edit_count, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A disk that cannot be asked for its free space never blocks a save.
    #[test]
    fn test_rel_09_an_unreadable_free_space_does_not_block_saving() {
        fn probe(_: &Path) -> io::Result<u64> {
            Err(io::Error::other("cannot ask"))
        }
        let dir = unique_dir("rel-09-probe");
        let project = dir.join("demo.orion.json");
        let writer = BackgroundWriter::new().unwrap();
        writer.set_disk_probe(probe);
        writer.save(
            WriteTarget::ProjectFile,
            project.clone(),
            DemoState { edit_count: 1 },
        );
        writer.flush();
        let report = writer.drain_reports().pop().unwrap();
        assert_eq!((report.error, report.low_disk), (None, None));
        assert!(project.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `on_failure` runs on the writer thread for each failed write — after its report is
    /// queued — and never for a successful one.
    #[test]
    fn test_on_failure_runs_for_each_failed_write_only() {
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::sync::Arc;
        let dir = unique_dir("on-failure");
        let writer = BackgroundWriter::new().unwrap();
        let calls = Arc::new(AtomicU32::new(0));
        let counted = calls.clone();
        writer.on_failure(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        writer.write_recovery_segment(&dir, "ok", DemoState { edit_count: 1 }, Generation::A);
        let missing = dir.join("no-such-folder");
        writer.write_recovery_segment(&missing, "bad", DemoState { edit_count: 2 }, Generation::A);
        writer.write_recovery_segment(&missing, "bad", DemoState { edit_count: 3 }, Generation::B);
        writer.flush();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let reports = writer.drain_reports();
        assert_eq!(reports.iter().filter(|r| r.error.is_some()).count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-02: the first autosave makes the recovery folder beside the project file and writes
    /// only there; a segment an older version left beside the project file is still recovered.
    #[test]
    fn test_rel_02_autosave_makes_the_recovery_folder_and_reads_the_old_place() {
        let dir = unique_dir("rel02-folder");
        std::fs::remove_dir(dir.join(RECOVERY_FOLDER)).unwrap();
        let project = dir.join("demo.orion.json");
        save_stamped(&project, &DemoState { edit_count: 1 }, 10).unwrap();
        let saved = std::fs::read(&project).unwrap();
        let writer = BackgroundWriter::new().unwrap();
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 2 }, Generation::A);
        writer.flush();
        assert!(writer.drain_reports().iter().all(|r| r.error.is_none()));
        let segment = segment_path(&dir, "demo", Generation::A);
        assert_eq!(segment.parent(), Some(dir.join(RECOVERY_FOLDER).as_path()));
        assert!(segment.exists());
        assert!(!legacy_segment_path(&dir, "demo", Generation::A).exists());
        assert_eq!(std::fs::read(&project).unwrap(), saved);
        drop(writer);

        // An old version's segment beside the project file, newer than everything else.
        save_stamped(
            &legacy_segment_path(&dir, "demo", Generation::B),
            &DemoState { edit_count: 3 },
            u64::MAX / 2,
        )
        .unwrap();
        let outcome = recover::<DemoState>(&dir, "demo", &project);
        assert_eq!(outcome.state, Some(DemoState { edit_count: 3 }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-02: a recovery file changed by hand to make it bad leaves the saved project
    /// byte-identical, and recovery opens the saved project.
    #[test]
    fn test_rel_02_a_hand_damaged_recovery_file_falls_back_to_the_untouched_project() {
        let dir = unique_dir("rel02-damaged");
        let project = dir.join("demo.orion.json");
        save_stamped(&project, &DemoState { edit_count: 1 }, 10).unwrap();
        let saved = std::fs::read(&project).unwrap();
        let writer = BackgroundWriter::new().unwrap();
        writer.write_recovery_segment(&dir, "demo", DemoState { edit_count: 2 }, Generation::A);
        writer.flush();
        drop(writer);
        let segment = segment_path(&dir, "demo", Generation::A);
        let text = std::fs::read_to_string(&segment).unwrap();
        std::fs::write(
            &segment,
            text.replace("\"edit_count\":2", "\"edit_count\":7"),
        )
        .unwrap();
        let outcome = recover::<DemoState>(&dir, "demo", &project);
        assert_eq!(outcome.state, Some(DemoState { edit_count: 1 }));
        assert!(outcome.unrecoverable.is_some(), "the loss is named");
        assert_eq!(std::fs::read(&project).unwrap(), saved, "byte-identical");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The newest readable candidate wins, ordered by stamp — a project file saved after the
    /// last segment is newer than it.
    #[test]
    fn test_recover_picks_newest_stamp_across_segments_and_project_file() {
        let dir = unique_dir("newest");
        let project = dir.join("demo.orion.json");
        save_stamped(
            &segment_path(&dir, "demo", Generation::A),
            &DemoState { edit_count: 1 },
            10,
        )
        .unwrap();
        save_stamped(
            &segment_path(&dir, "demo", Generation::B),
            &DemoState { edit_count: 2 },
            20,
        )
        .unwrap();
        save_stamped(&project, &DemoState { edit_count: 3 }, 30).unwrap();
        let outcome = recover::<DemoState>(&dir, "demo", &project);
        assert_eq!(outcome.state, Some(DemoState { edit_count: 3 }));
        assert_eq!(outcome.unrecoverable, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With no segments at all, the project file alone is recovered.
    #[test]
    fn test_recover_falls_back_to_project_file_without_segments() {
        let dir = unique_dir("project-only");
        let project = dir.join("demo.orion.json");
        save_stamped(&project, &DemoState { edit_count: 9 }, 5).unwrap();
        let outcome = recover::<DemoState>(&dir, "demo", &project);
        assert_eq!(outcome.state, Some(DemoState { edit_count: 9 }));
        assert_eq!(outcome.unrecoverable, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A damaged newest segment falls back to the next readable candidate and names the loss.
    #[test]
    fn test_damaged_newest_segment_falls_back_and_names_the_loss() {
        let dir = unique_dir("damaged");
        let project = dir.join("demo.orion.json");
        let stamp = unix_ns(SystemTime::now());
        save_stamped(
            &segment_path(&dir, "demo", Generation::A),
            &DemoState { edit_count: 7 },
            stamp,
        )
        .unwrap();
        std::fs::write(
            segment_path(&dir, "demo", Generation::B),
            b"{ not valid json",
        )
        .unwrap();
        let outcome = recover::<DemoState>(&dir, "demo", &project);
        assert_eq!(outcome.state, Some(DemoState { edit_count: 7 }));
        assert_eq!(
            outcome.unrecoverable,
            Some(format!(
                "Changes after {} could not be recovered: the last autosave was damaged.",
                format_time_of_day_utc(stamp)
            ))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_recover_with_nothing_on_disk_reports_nothing_recovered() {
        let dir = unique_dir("empty");
        let outcome = recover::<DemoState>(&dir, "demo", &dir.join("demo.orion.json"));
        assert_eq!(outcome.state, None);
        assert!(outcome.unrecoverable.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_format_time_of_day_utc() {
        // 1970-01-02T01:02:03Z
        let ns = (86_400 + 3600 + 120 + 3) * 1_000_000_000u64;
        assert_eq!(format_time_of_day_utc(ns), "01:02:03 UTC");
    }

    #[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
    struct Project {
        name: String,
        chords: f64,
        patches: Vec<String>,
        cores: u32,
        on: bool,
    }

    fn project() -> Project {
        Project {
            name: "Wing".into(),
            chords: 20.5,
            patches: vec!["inlet".into(), "wall".into()],
            cores: 4,
            on: true,
        }
    }

    fn temp_file(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-rel10-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("P.orion.json")
    }

    /// REL-10: every single flipped bit of a saved project file is found when it is read: the
    /// read fails (a checksum mismatch, or JSON that no longer parses) — except where the flip
    /// leaves JSON with the very same meaning (e.g. `e` to `E` in an exponent), which reads back
    /// as the state that was saved.
    #[test]
    fn test_rel_10_every_flipped_bit_is_found_on_load() {
        let path = temp_file("flips");
        save_stamped(&path, &project(), 1_797_156_943_000_000_000).unwrap();
        let good = std::fs::read(&path).unwrap();
        assert!(String::from_utf8_lossy(&good).contains("\"sha256\":\""));
        let (mut found, mut same) = (0, 0);
        for byte in 0..good.len() {
            for bit in 0..8 {
                let mut bad = good.clone();
                bad[byte] ^= 1 << bit;
                std::fs::write(&path, &bad).unwrap();
                match load_stamped::<Project>(&path) {
                    Err(_) => found += 1,
                    Ok((state, stamp)) => {
                        assert_eq!(
                            (state, stamp),
                            (project(), 1_797_156_943_000_000_000),
                            "byte {byte} bit {bit} changed the state unnoticed"
                        );
                        same += 1;
                    }
                }
            }
        }
        assert!(found > 0 && found + same == good.len() * 8);
        assert!(same <= 8, "only meaning-preserving flips read back: {same}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Rewrites `path` (a stamped file) with `format_version` set to `version` and a key this
    /// build does not know added to the state, with a checksum that matches: what a newer
    /// ORION would write.
    fn rewrite_as_version(path: &Path, version: serde_json::Value) {
        let mut doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let object = doc.as_object_mut().unwrap();
        object.remove(CHECKSUM_KEY);
        object.insert(
            crate::format_backup::FORMAT_VERSION_KEY.to_string(),
            version,
        );
        object["state"]["setting_from_the_future"] = serde_json::Value::from(42);
        let checksum = checksum_of(&doc).unwrap();
        doc[CHECKSUM_KEY] = serde_json::Value::String(checksum);
        std::fs::write(path, serde_json::to_vec(&doc).unwrap()).unwrap();
    }

    /// VER-18 / ARC-08: a whole file (checksum matches) from a newer format is refused with
    /// `NewerFormat`, naming its version, so it is never read and then saved without the keys
    /// this build does not know. The current version still loads, and a version that is not a
    /// whole number reads as damage.
    #[test]
    fn test_ver_18_a_file_from_a_newer_format_is_refused_not_read() {
        let path = temp_file("newer");
        let current = crate::format_backup::CURRENT_FORMAT_VERSION;
        save_stamped(&path, &project(), 10).unwrap();
        let before = std::fs::read(&path).unwrap();

        rewrite_as_version(&path, serde_json::Value::from(current + 1));
        let newer_bytes = std::fs::read(&path).unwrap();
        let error = load_stamped::<Project>(&path).unwrap_err();
        assert_eq!(
            newer_format(&error),
            Some(u64::from(current + 1)),
            "{error}"
        );
        assert!(!is_checksum_mismatch(&error));
        assert!(
            error
                .to_string()
                .contains(&format!("project format {}", current + 1)),
            "{error}"
        );
        // Refusing reads nothing into a state and changes nothing on disk.
        assert_eq!(std::fs::read(&path).unwrap(), newer_bytes);

        // The current version (with the unknown key) still reads.
        rewrite_as_version(&path, serde_json::Value::from(current));
        assert_eq!(load_stamped::<Project>(&path).unwrap(), (project(), 10));

        rewrite_as_version(&path, serde_json::Value::from("2"));
        let error = load_stamped::<Project>(&path).unwrap_err();
        assert!(is_checksum_mismatch(&error), "{error}");
        assert_eq!(newer_format(&error), None);

        std::fs::write(&path, before).unwrap();
        assert_eq!(load_stamped::<Project>(&path).unwrap(), (project(), 10));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// REL-10: a changed value fails as a checksum mismatch (so the app can say the file is
    /// damaged and offer a backup), and the newest backup that reads whole is found.
    #[test]
    fn test_rel_10_changed_value_is_a_checksum_mismatch_and_a_backup_is_offered() {
        let path = temp_file("mismatch");
        let dir = path.parent().unwrap().to_path_buf();
        save_stamped(&path, &project(), 10).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("20.5", "20.4")).unwrap();
        let error = load_stamped::<Project>(&path).unwrap_err();
        assert!(is_checksum_mismatch(&error), "{error}");
        assert!(error.to_string().contains("checksum does not match"));

        assert_eq!(newest_backup::<Project>(&dir, "P"), None);
        std::fs::create_dir_all(dir.join(RECOVERY_FOLDER)).unwrap();
        save_stamped(&segment_path(&dir, "P", Generation::A), &project(), 7).unwrap();
        save_stamped(&segment_path(&dir, "P", Generation::B), &project(), 9).unwrap();
        // The newer segment is itself damaged: the older one is offered.
        let b = segment_path(&dir, "P", Generation::B);
        let text = std::fs::read_to_string(&b).unwrap();
        std::fs::write(&b, text.replace("Wing", "Wind")).unwrap();
        assert_eq!(
            newest_backup::<Project>(&dir, "P"),
            Some((segment_path(&dir, "P", Generation::A), 7))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-10: files written before checksums existed still open.
    #[test]
    fn test_rel_10_files_without_a_checksum_still_load() {
        let path = temp_file("legacy");
        let doc = serde_json::json!({"saved_at_unix_ns": 5, "state": project()});
        std::fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        assert_eq!(load_stamped::<Project>(&path).unwrap(), (project(), 5));
        std::fs::write(&path, serde_json::to_vec(&project()).unwrap()).unwrap();
        assert_eq!(load_stamped::<Project>(&path).unwrap().0, project());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
