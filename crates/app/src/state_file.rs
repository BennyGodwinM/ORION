//! The app's own crash-safe state file (TOR-01-vMMxqON, TOR-08-9pSr1Ek): the window placement,
//! the active tab, and the last project — the record that lets a relaunch after a crash offer
//! to recover that project.
//!
//! Every save goes through `project_store::atomic_write` (temp file, flush to disk, rename), so
//! a force-stop or power cut at any instant leaves the previous or the new file whole, never a
//! partial one. A second copy (`.bak`, written the same way) is read if the main file is ever
//! unreadable anyway — for example, damaged on disk. Saving runs on its own thread, so a frame
//! never waits on the disk; a burst of changes (a window drag) collapses to its latest state.
//!
//! Log lines never include the file's path, which contains the user name (Security Baseline).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;

/// The state file's name inside the per-user app-data folder.
pub const STATE_FILE_NAME: &str = "app-state.json";

/// The app-data folder name before the rename to ORION; its state file is copied over once.
pub const LEGACY_APP_DIR_NAME: &str = "StokesFOAM";

/// A state file and its backup copy.
#[derive(Clone, Debug)]
pub struct StateFile {
    path: PathBuf,
}

impl StateFile {
    /// `%APPDATA%\ORION\app-state.json`. `None` (with a warning) if Windows reports no
    /// per-user app-data folder — then nothing is saved or restored.
    ///
    /// VER-08: this folder is outside the installation folder, so the uninstaller, which only
    /// removes what it installed, leaves the saved state and the user's projects alone.
    pub fn in_app_data() -> Option<Self> {
        match dirs::config_dir() {
            Some(dir) => {
                let state = Self::at(dir.join("ORION").join(STATE_FILE_NAME));
                state.copy_legacy_from(&dir.join(LEGACY_APP_DIR_NAME).join(STATE_FILE_NAME));
                Some(state)
            }
            None => {
                tracing::warn!(
                    "no per-user app-data folder; window state and the last project will not \
                     be remembered"
                );
                None
            }
        }
    }

    /// First launch after the rename to ORION: copies the state StokesFOAM saved
    /// (`%APPDATA%\StokesFOAM\app-state.json` and its backup) to this file's place, so window
    /// layout, recent projects and the last project carry over. Copies, never moves, so an
    /// older build still finds its own file. Does nothing once this file or its backup exists.
    pub fn copy_legacy_from(&self, legacy: &Path) {
        if self.path.exists() || self.backup_path().exists() {
            return;
        }
        let legacy = Self::at(legacy);
        let pairs = [
            (legacy.path.clone(), self.path.clone()),
            (legacy.backup_path(), self.backup_path()),
        ];
        if !pairs.iter().any(|(from, _)| from.is_file()) {
            return;
        }
        if let Some(parent) = self.path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                tracing::warn!("the app-data folder could not be created: {e}");
                return;
            }
        }
        for (from, to) in pairs.iter().filter(|(from, _)| from.is_file()) {
            match std::fs::copy(from, to) {
                Ok(_) => tracing::info!("carried over the app state saved by StokesFOAM"),
                Err(e) => {
                    tracing::warn!("the app state saved by StokesFOAM could not be copied: {e}")
                }
            }
        }
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn backup_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(".bak");
        PathBuf::from(name)
    }

    /// The saved state: the main file, else the backup, else `None` (first launch, or both
    /// unreadable — logged, then the app starts with defaults).
    pub fn load<T: serde::de::DeserializeOwned>(&self) -> Option<T> {
        match project_store::atomic_write::load_json(&self.path) {
            Ok(value) => return Some(value),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                tracing::warn!("the saved app state is unreadable ({err}); trying its backup")
            }
        }
        match project_store::atomic_write::load_json(&self.backup_path()) {
            Ok(value) => Some(value),
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => {
                tracing::warn!("the backup app state is unreadable too ({err}); starting fresh");
                None
            }
        }
    }

    /// Writes `bytes` (one JSON document) atomically to the backup, then to the main file — so
    /// at every instant both are whole, and each holds this state or the one before it.
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        project_store::atomic_write::atomic_write(&self.backup_path(), bytes)?;
        project_store::atomic_write::atomic_write(&self.path, bytes)
    }
}

/// Saves state on a background thread, keeping only the latest of any queued states.
pub struct StateSaver {
    sender: Option<mpsc::Sender<Vec<u8>>>,
    worker: Option<JoinHandle<()>>,
}

impl StateSaver {
    pub fn new(file: StateFile) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Vec<u8>>();
        let worker = std::thread::Builder::new()
            .name("orion-state-saver".into())
            .spawn(move || {
                while let Ok(mut bytes) = receiver.recv() {
                    while let Ok(newer) = receiver.try_recv() {
                        bytes = newer;
                    }
                    if let Err(err) = file.write(&bytes) {
                        tracing::warn!(
                            "could not save the window state and last project ({err}); the next \
                             launch may not restore them"
                        );
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
        })
    }

    /// Queues `bytes` to be written; returns at once.
    pub fn save(&self, bytes: Vec<u8>) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(bytes);
        }
    }

    /// Writes everything queued and stops the thread (a clean exit). Later saves are dropped.
    pub fn flush(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for StateSaver {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use project_store::atomic_write::{atomic_write_with_cut, CutPoint};
    use serde::{Deserialize, Serialize};
    use std::sync::atomic::{AtomicU32, Ordering};

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct State {
        last_project: Option<String>,
    }

    fn state(name: &str) -> State {
        State {
            last_project: Some(name.to_string()),
        }
    }

    fn json(value: &State) -> Vec<u8> {
        serde_json::to_vec(value).unwrap()
    }

    fn temp_file(label: &str) -> StateFile {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "orion-state-{label}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        StateFile::at(dir.join("nested").join(STATE_FILE_NAME))
    }

    fn cleanup(file: &StateFile) {
        let _ = std::fs::remove_dir_all(file.path().parent().unwrap().parent().unwrap());
    }

    /// The rename to ORION: the state StokesFOAM saved is copied over on the first launch, and
    /// never over a state ORION has saved since.
    #[test]
    fn the_stokesfoam_state_is_carried_over_once() {
        let file = temp_file("legacy");
        let root = file
            .path()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let legacy = root.join(LEGACY_APP_DIR_NAME).join(STATE_FILE_NAME);
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, json(&state("Old Wing"))).unwrap();
        file.copy_legacy_from(&legacy);
        assert_eq!(file.load::<State>(), Some(state("Old Wing")));
        assert!(legacy.is_file(), "copied, not moved");
        std::fs::write(file.path(), json(&state("New Wing"))).unwrap();
        file.copy_legacy_from(&legacy);
        assert_eq!(file.load::<State>(), Some(state("New Wing")));
        cleanup(&file);
    }

    /// A save round-trips through the real files on disk (directory created on first save).
    #[test]
    fn test_saves_and_loads_through_disk() {
        let file = temp_file("round-trip");
        assert_eq!(file.load::<State>(), None, "nothing saved yet");
        file.write(&json(&state("A"))).unwrap();
        assert_eq!(file.load::<State>(), Some(state("A")));
        assert!(file.backup_path().exists());
        cleanup(&file);
    }

    /// TOR-08-9pSr1Ek: a force-stop or power cut at any point of a save leaves a readable state
    /// — the one before the save or the new one — never a partial file the next launch would
    /// read as "nothing saved".
    #[test]
    fn test_cut_at_any_point_of_a_save_leaves_a_whole_state() {
        let cuts = [
            CutPoint::BeforeTempWrite,
            CutPoint::MidTempWrite(5),
            CutPoint::BeforeSync,
            CutPoint::BeforeRename,
            CutPoint::AfterRename,
        ];
        for cut in cuts {
            for cut_main_file in [false, true] {
                let file = temp_file("cut");
                file.write(&json(&state("before"))).unwrap();
                let new = json(&state("after"));
                // A save is: backup, then main. Cut the backup write, or complete it and cut
                // the main-file write.
                if cut_main_file {
                    project_store::atomic_write::atomic_write(&file.backup_path(), &new).unwrap();
                    let _ = atomic_write_with_cut(file.path(), &new, Some(cut));
                } else {
                    let _ = atomic_write_with_cut(&file.backup_path(), &new, Some(cut));
                }
                let loaded = file.load::<State>();
                assert!(
                    loaded == Some(state("before")) || loaded == Some(state("after")),
                    "{cut:?} (main file: {cut_main_file}) left {loaded:?}"
                );
                cleanup(&file);
            }
        }
    }

    /// A main file damaged on disk (truncated or garbage) falls back to the backup.
    #[test]
    fn test_damaged_main_file_falls_back_to_backup() {
        for damage in [&b""[..], &b"{\"last_pro"[..], &b"\xff\xfe garbage"[..]] {
            let file = temp_file("damaged");
            file.write(&json(&state("kept"))).unwrap();
            std::fs::write(file.path(), damage).unwrap();
            assert_eq!(file.load::<State>(), Some(state("kept")), "{damage:?}");
            cleanup(&file);
        }
        let file = temp_file("both-damaged");
        file.write(&json(&state("lost"))).unwrap();
        std::fs::write(file.path(), b"x").unwrap();
        std::fs::write(file.backup_path(), b"y").unwrap();
        assert_eq!(file.load::<State>(), None, "both unreadable: defaults");
        cleanup(&file);
    }

    /// The saver writes off the calling thread, keeps the latest of a burst, and `flush`
    /// leaves everything queued on disk.
    #[test]
    fn test_saver_writes_latest_state_and_flushes() {
        let file = temp_file("saver");
        let mut saver = StateSaver::new(file.clone()).unwrap();
        for n in 0..50 {
            saver.save(json(&state(&format!("state {n}"))));
        }
        saver.flush();
        assert_eq!(file.load::<State>(), Some(state("state 49")));
        saver.save(json(&state("after flush")));
        assert_eq!(file.load::<State>(), Some(state("state 49")));
        cleanup(&file);
    }
}
