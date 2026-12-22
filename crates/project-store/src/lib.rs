//! Generic reliability primitives (Epic l44GpCB): crash-atomic writes, a 30-second-interval
//! autosave with rotating recovery segments, unclean-shutdown detection via a lock file, a
//! snapshot-based undo/redo stack, and a minimal run-locking primitive. Generic over the
//! caller's own serializable project-state type — this crate owns no domain types itself, so
//! `crates/app` (the only crate with a `ProjectState` to persist) can depend on it without a
//! dependency cycle.
//!
//! Epic czhzI0d (#156) adds `snapshots` (a content-addressed snapshot store) and
//! `rollback_journal` (an all-or-nothing, crash-recoverable roll-back).

pub mod annotations;
pub mod atomic_write;
pub mod autosave;
pub mod case_copy;
pub mod disk_space;
pub mod format_backup;
pub mod lock;
pub mod marking;
pub mod project_file;
pub mod rollback_journal;
pub mod run_lock;
pub mod snapshots;
pub mod undo;
pub mod versions;
