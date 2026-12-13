//! Epic czhzI0d: the contract between the History & Trust screen (`screens/history_trust.rs`,
//! which shows the change table and takes the clicks) and the application (`gui.rs` and
//! `history_actions.rs`, which hold the whole project state and carry the action out).
//!
//! The screen never touches the project state: a click on "Suppress this change", "Roll back to
//! here" or "Undo rollback" becomes a [`HistoryRequest`] left in `HistoryTrust::pending_request`;
//! the application takes it the same frame, carries it out all-or-nothing, and hands the result
//! back with `HistoryTrust::finish_request`. What the screen needs to draw a row it is given as a
//! [`HistoryContext`] each frame.

use crate::widgets::error_banner::ErrorBanner;
use change_history::FieldChange;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryRequest {
    /// Suppress change `id` (the user already confirmed; no change depends on it).
    Suppress { id: u64 },
    /// Suppress change `id` together with every change that depends on it (the user confirmed
    /// the dialog that named them).
    SuppressWithDependents { id: u64 },
    /// Bring back change `id`, which was suppressed.
    Restore { id: u64 },
    /// Return the case to the state right after change `id` (TOR-06-emazp5M).
    RollBack { id: u64 },
    /// Undo the roll-back recorded as change `rollback_id` (TOR-06-q2GCtyK).
    UndoRollback { rollback_id: u64 },
}

/// What the application tells the screen after carrying a request out.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryOutcome {
    /// One plain sentence for the status line, e.g. "Rolled back to change #4."
    pub summary: String,
    /// Exactly the fields that changed in the case, with their values before and after
    /// (TOR-06-sbcGu8z "the diff shown should list exactly the fields that changed").
    pub changed: Vec<FieldChange>,
    /// A sentence for every other change the request altered or removed, each naming it
    /// ("Change #5 was suppressed with it") — nothing is dropped without a message
    /// (TOR-06-kfpL0JN).
    pub also: Vec<String>,
}

pub type HistoryResult = Result<HistoryOutcome, ErrorBanner>;

/// What the screen is told each frame so it can draw every row and gate every button.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryContext {
    /// A running mesher or solver, named as the user knows it ("The solver run", "The mesh
    /// run"); `None` when nothing runs. While it is `Some`, every suppression and roll-back is
    /// refused with a message naming it and saying how to stop it (TOR-06-xudsVCW).
    pub running_job: Option<String>,
    /// The number of snapshots in the project's snapshot store and its size in megabytes
    /// (TOR-06-qWNiC3n); `None` when there is no open project.
    pub snapshot_count: Option<usize>,
    pub snapshot_megabytes: Option<f64>,
}

/// How to stop a running job, for the refusal message: the sentence the screen and the
/// application both show.
pub fn stop_instruction(job: &str) -> String {
    format!(
        "{job} is running. Stop it on Run & Monitoring (S-04) — or wait for it to finish — then \
         try again."
    )
}
