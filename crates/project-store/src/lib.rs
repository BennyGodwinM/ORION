//! Generic reliability primitives (Epic l44GpCB): crash-atomic writes, a 30-second-interval
//! autosave with rotating recovery segments, unclean-shutdown detection via a lock file, a
//! snapshot-based undo/redo stack, and a minimal run-locking primitive. Generic over the
//! caller's own serializable project-state type — this crate owns no domain types itself, so
//! `crates/app` (the only crate with a `ProjectState` to persist) can depend on it without a
//! dependency cycle.

pub mod atomic_write;
pub mod autosave;
pub mod disk_space;
pub mod lock;
pub mod project_file;
pub mod run_lock;
pub mod undo;
