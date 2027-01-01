//! Epic czhzI0d (issue #156): an all-or-nothing roll-back.
//!
//! A roll-back changes three things that must change together: the project file, the change
//! history (a new entry) and the snapshot store (a new entry and delta). A crash in the middle
//! must never leave some of them changed. So `apply_atomically` first writes a **journal**: the
//! state before (the project file's bytes kept as a content-addressed object, the history's
//! length, the highest snapshot entry). Only then does it change anything, and it removes the
//! journal last. If the process dies in between, the journal is still there at the next start and
//! `recover` puts everything back: the project file, the history's length, the snapshot entries.
//! A crash before the journal exists changed nothing; a crash after it is removed finished the
//! whole roll-back. There is no state in between that stays.

use crate::atomic_write::atomic_write;
use crate::snapshots::SnapshotStore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The steps of `apply_atomically`; the hook is told `0` before the first and the number of steps
/// finished after each: 1 journal written, 2 snapshot entry and delta written, 3 history entry
/// appended, 4 project file replaced, 5 journal removed (the commit).
pub const STEPS: u32 = 5;

pub fn journal_path(project_dir: &Path, name: &str) -> PathBuf {
    project_dir.join(format!("{name}.rollback-journal.json"))
}
fn project_path(project_dir: &Path, name: &str) -> PathBuf {
    crate::project_file::project_file_path(project_dir, name)
}
fn history_path(project_dir: &Path, name: &str) -> PathBuf {
    project_dir.join(format!("{name}.history.jsonl"))
}

/// What a roll-back (or any multi-file change) is to write.
#[derive(Clone, Debug)]
pub struct Apply {
    pub project_dir: PathBuf,
    pub name: String,
    /// The project file as it is to be afterwards.
    pub new_project_bytes: Vec<u8>,
    /// The history lines (one JSON object each, no newline) to append.
    pub history_lines: Vec<String>,
    /// The snapshot entry to write: its number and document.
    pub new_entry: (u64, Value),
    /// The delta to write with it, when the change has one.
    pub new_delta: Option<(u64, Value)>,
}

#[derive(Serialize, Deserialize)]
struct Journal {
    /// The object holding the project file's bytes from before.
    prior_project_object: String,
    /// Whether this journal stored that object (it was not there already): then it is the
    /// journal's alone, and is removed with it. Absent in a journal written before this field.
    #[serde(default)]
    prior_was_new: bool,
    /// How many lines the history had.
    history_lines: u64,
    /// The highest snapshot entry number there was.
    entries_before: u64,
}

fn history_line_count(path: &Path) -> io::Result<u64> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text.lines().filter(|l| !l.trim().is_empty()).count() as u64),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

/// Applies `plan` all or nothing. `after_step` is called with the number of steps finished (0
/// before the first, then 1 to `STEPS`); production passes a no-op, a test blocks in it to be
/// force-stopped at an exact point.
pub fn apply_atomically(plan: &Apply, after_step: &mut dyn FnMut(u32)) -> io::Result<()> {
    let store = SnapshotStore::open(&plan.project_dir, &plan.name)?;
    let project = project_path(&plan.project_dir, &plan.name);
    let history = history_path(&plan.project_dir, &plan.name);
    after_step(0);

    // 1. The journal: the state before, recorded before anything changes.
    let prior = std::fs::read(&project)?;
    let prior_hash = crate::snapshots::sha256_hex(&prior);
    let prior_was_new = !store.has_object(&prior_hash);
    let journal = Journal {
        prior_project_object: store.put_object(&prior)?,
        prior_was_new,
        history_lines: history_line_count(&history)?,
        entries_before: store.last_entry()?,
    };
    let journal_bytes = serde_json::to_vec_pretty(&journal)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    atomic_write(&journal_path(&plan.project_dir, &plan.name), &journal_bytes)?;
    after_step(1);

    // 2. The snapshot entry and its delta.
    store.write_entry(plan.new_entry.0, &plan.new_entry.1)?;
    if let Some((n, delta)) = &plan.new_delta {
        store.write_delta(*n, delta)?;
    }
    after_step(2);

    // 3. The history entry.
    if !plan.history_lines.is_empty() {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&history)?;
        let mut text = String::new();
        for line in &plan.history_lines {
            text.push_str(line);
            text.push('\n');
        }
        file.write_all(text.as_bytes())?;
        file.sync_data()?;
    }
    after_step(3);

    // 4. The project file, replaced whole.
    atomic_write(&project, &plan.new_project_bytes)?;
    after_step(4);

    // 5. The commit: the journal goes last.
    std::fs::remove_file(journal_path(&plan.project_dir, &plan.name))?;
    // The copy of the old project file was only for undoing this: nothing refers to it now, so
    // it does not pile up (a large surface makes the project file tens of megabytes). A crash
    // between the two lines leaves one stray file, which is harmless.
    if prior_was_new {
        let _ = store.remove_object(&prior_hash);
    }
    after_step(5);
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// There was no interrupted roll-back.
    Nothing,
    /// A roll-back was interrupted; everything is back to the state before it.
    RolledBackToBefore,
}

/// Run when a project is opened, before anything reads it: undoes an interrupted roll-back. A
/// second call finds nothing to do, and a crash during recovery itself is repaired by the next
/// one (the journal is removed last).
pub fn recover(project_dir: &Path, name: &str) -> io::Result<Recovery> {
    let journal = journal_path(project_dir, name);
    let bytes = match std::fs::read(&journal) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Recovery::Nothing),
        Err(e) => return Err(e),
    };
    let journal_data: Journal = serde_json::from_slice(&bytes).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            ui_text::tr!(
                "project_store.rollback_journal.the_roll_back_journal_is_damaged",
                e = e
            ),
        )
    })?;
    let store = SnapshotStore::open(project_dir, name)?;

    // The project file back to what it was.
    let prior = store.get_object(&journal_data.prior_project_object)?;
    atomic_write(&project_path(project_dir, name), &prior)?;

    // The history back to its length.
    let history = history_path(project_dir, name);
    if history.exists() {
        let text = std::fs::read_to_string(&history)?;
        let keep: Vec<&str> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .take(journal_data.history_lines as usize)
            .collect();
        let mut kept = keep.join("\n");
        if !kept.is_empty() {
            kept.push('\n');
        }
        atomic_write(&history, kept.as_bytes())?;
    }

    // The snapshot entries back to those there were.
    store.remove_entries_after(journal_data.entries_before)?;

    // Last: the journal, so a crash above is repaired again by the next call.
    std::fs::remove_file(&journal)?;
    if journal_data.prior_was_new {
        let _ = store.remove_object(&journal_data.prior_project_object);
    }
    Ok(Recovery::RolledBackToBefore)
}
