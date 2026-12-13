//! Epic czhzI0d: carries a [`HistoryRequest`] out against the whole project — suppress a change
//! of any kind (with or without the changes that depend on it), restore it, roll the case back to
//! any recorded change, undo a roll-back — and returns what the History & Trust screen shows.
//!
//! Every function here works on plain values (the project state, the change log, the
//! [`Snapshotter`], the project folder and name), so it is tested with real files and no window
//! (`history_actions/tests.rs`). `gui.rs` runs [`carry_out`] on a background thread and applies
//! the result to the live screens.
//!
//! # Every action is all-or-nothing and crash-safe (TOR-06-1nZkFiD)
//!
//! The new case is worked out in memory first and checked against its target by a state
//! comparison (zero differences from the snapshot rolled back to; only the parts the change wrote
//! differing for a suppression); a mismatch is an error and nothing has been written. Then
//! `project_store::rollback_journal::apply_atomically` writes the journal (the project file's
//! bytes from before, the history's length, the highest snapshot entry), the snapshot entry, the
//! history entries and the project file, and removes the journal last. A journal found when a
//! project is opened ([`recover_interrupted`]) means the process stopped part-way: everything is
//! put back to how it was — never a half-applied roll-back. A failure part-way is undone the same
//! way before the error is returned.

use crate::case_snapshots::{set_path, snapshot_number, Difference, Snapshotter};
use crate::history_requests::{stop_instruction, HistoryOutcome, HistoryRequest};
use crate::project_state::ProjectState;
use crate::widgets::error_banner::ErrorBanner;
use change_history::{
    ordinals_text, ChangeEntry, ChangeLog, FieldChange, FIELD_EDIT_KIND, PROJECT_EDIT_KIND,
};
use project_store::rollback_journal::{self, Apply, Recovery};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The case's mesh was built from inputs this action has changed: handed to the mesh-status code
/// (`note_case_changed_by_history`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshChange {
    /// The change that was suppressed, restored or rolled back to (for "undo a roll-back": the
    /// roll-back that was undone).
    pub change_id: u64,
    pub description: String,
}

/// An action that was carried out.
#[derive(Clone, Debug)]
pub struct Applied {
    /// The case now: apply it to the live screens.
    pub state: ProjectState,
    pub outcome: HistoryOutcome,
    /// `Some` when the action changed anything the mesh is built from (the geometry or the mesh
    /// settings).
    pub mesh_change: Option<MeshChange>,
    /// The change that was suppressed, restored or rolled back to (for "undo a roll-back": the
    /// roll-back that was undone): what the mesh-currency check is told about, always.
    pub change_id: u64,
}

/// `<project_dir>/<project_name>.orion.json` — the project file.
pub fn project_file_path(dir: &Path, name: &str) -> PathBuf {
    project_store::project_file::project_file_path(dir, name)
}

/// Whether [`carry_out`] performs `request`. A Case Setup field edit is suppressed and restored
/// by the History & Trust screen itself (it rebuilds the wizard from the replayed values); every
/// other request, and every request about a change of any other kind, is carried out here.
pub fn handles(log: &ChangeLog, request: &HistoryRequest) -> bool {
    match request {
        HistoryRequest::Suppress { id }
        | HistoryRequest::SuppressWithDependents { id }
        | HistoryRequest::Restore { id } => !log
            .entry(*id)
            .is_some_and(|entry| entry.kind == FIELD_EDIT_KIND),
        HistoryRequest::RollBack { .. } | HistoryRequest::UndoRollback { .. } => true,
    }
}

fn verb(request: &HistoryRequest) -> String {
    match request {
        HistoryRequest::Suppress { id } | HistoryRequest::SuppressWithDependents { id } => {
            format!("suppress change #{id}")
        }
        HistoryRequest::Restore { id } => format!("restore change #{id}"),
        HistoryRequest::RollBack { id } => format!("roll back to change #{id}"),
        HistoryRequest::UndoRollback { .. } => "undo the roll-back".to_string(),
    }
}

/// The refusal while a mesher or solver runs (TOR-06-xudsVCW): names the job and how to stop it.
pub fn refused_while_running(job: &str, request: &HistoryRequest) -> ErrorBanner {
    ErrorBanner::new(
        format!(
            "Could not {}: {job} is running, and the case must not change under it. The case \
             was left unchanged.",
            verb(request)
        ),
        stop_instruction(job),
        "Dismiss",
    )
}

/// A request that cannot be carried out as asked (nothing was tried).
fn refused(request: &HistoryRequest, reason: impl std::fmt::Display) -> ErrorBanner {
    ErrorBanner::new(
        format!(
            "Could not {}: {reason}. The case and its change history were left unchanged.",
            verb(request)
        ),
        "Choose another change in History & Trust (S-06), or reopen the screen so the list is \
         read again.",
        "Dismiss",
    )
}

/// An action that was tried and could not be completed (everything was put back).
fn failed(request: &HistoryRequest, reason: impl std::fmt::Display) -> ErrorBanner {
    ErrorBanner::new(
        format!(
            "Could not {}: {reason}. The case and its change history were left unchanged.",
            verb(request)
        ),
        "Check the project folder is writable and the disk is not full, then try again. If it \
         keeps failing, reopen the project: the case is shown as it was last saved.",
        "Dismiss",
    )
}

/// What a change is called in a sentence: its field, or its description.
fn what(entry: &ChangeEntry) -> String {
    entry
        .field
        .clone()
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| entry.description.clone())
}

/// Whether two dotted names of parts of the case are the same part, or one holds the other.
fn related(a: &str, b: &str) -> bool {
    let (a, b) = (
        a.strip_suffix(".*").unwrap_or(a),
        b.strip_suffix(".*").unwrap_or(b),
    );
    let under = |inner: &str, outer: &str| {
        inner == outer
            || inner
                .strip_prefix(outer)
                .is_some_and(|rest| rest.starts_with('.'))
    };
    under(a, b) || under(b, a)
}

fn is_mesh_input(difference: &Difference) -> bool {
    difference.path.starts_with("geometry.") || difference.path.starts_with("mesh_settings.")
}

/// Which changes a request would suppress, and the reasons it cannot be done, checked before
/// anything is written.
fn check(request: &HistoryRequest, log: &ChangeLog) -> Result<(), ErrorBanner> {
    let refuse = |reason: String| Err(refused(request, reason));
    match request {
        HistoryRequest::Suppress { id } => {
            if let change_history::Suppressibility::Cannot(reason) = log.suppressibility(*id, None)
            {
                let next = if log.dependents_closure(*id).is_empty() {
                    "Choose another change, or reopen History & Trust (S-06) and try again."
                        .to_string()
                } else {
                    format!(
                        "Choose \"Suppress with its dependents\" to suppress change #{id} \
                         together with {}, or suppress those first.",
                        ordinals_text(&log.dependents_closure(*id))
                    )
                };
                return Err(ErrorBanner::new(
                    format!(
                        "Could not suppress change #{id}: {reason}. The case and its change \
                         history were left unchanged."
                    ),
                    next,
                    "Dismiss",
                ));
            }
            Ok(())
        }
        HistoryRequest::SuppressWithDependents { id } => {
            let Some(entry) = log.entry(*id) else {
                return refuse(format!("there is no change #{id}"));
            };
            if entry.kind != PROJECT_EDIT_KIND || entry.category.is_none() {
                return refuse(
                    "it is not an edit that can be suppressed with its dependents".into(),
                );
            }
            if log.is_rolled_back(*id) {
                return refuse("it was rolled back and is kept for audit only".into());
            }
            if log.is_suppressed(*id) {
                return refuse("it is already suppressed".into());
            }
            if entry.snapshot.is_none() {
                return refuse(
                    "no snapshot of the case was kept after this change, so the case cannot be \
                     rebuilt without it"
                        .into(),
                );
            }
            Ok(())
        }
        HistoryRequest::Restore { id } => {
            let Some(entry) = log.entry(*id) else {
                return refuse(format!("there is no change #{id}"));
            };
            if entry.kind != PROJECT_EDIT_KIND {
                return refuse("it is not a change that was suppressed here".into());
            }
            if !log.is_suppressed(*id) {
                return refuse("it is not suppressed".into());
            }
            if let Some(creator) = log.restore_blocker(*id) {
                return refuse(format!(
                    "it uses a patch that suppressed change #{creator} creates; restore change \
                     #{creator} first"
                ));
            }
            Ok(())
        }
        HistoryRequest::RollBack { id } => log
            .can_roll_back_to(*id, None)
            .map_err(|reason| refused(request, reason)),
        HistoryRequest::UndoRollback { rollback_id } => {
            if log.undoable_rollback() == Some(*rollback_id) {
                Ok(())
            } else {
                refuse(
                    "a later edit would be lost, or the roll-back was already undone".to_string(),
                )
            }
        }
    }
}

/// The parts of the case the action is allowed to change, for the check afterwards: every part
/// the suppressed (or restored) changes wrote.
fn written_parts(snap: &Snapshotter, log: &ChangeLog, ids: &[u64]) -> Result<Vec<String>, String> {
    let mut parts = Vec::new();
    for id in ids {
        let number = log
            .entry(*id)
            .and_then(|e| e.snapshot.as_deref())
            .and_then(snapshot_number)
            .ok_or_else(|| format!("change #{id} has no snapshot"))?;
        for op in snap.load(number).map_err(|e| e.to_string())?.ops {
            parts.push(op.path);
        }
    }
    Ok(parts)
}

/// The case with change `id` brought back: each part it wrote takes the value it gave it, except a
/// part a later live change wrote again, which keeps that later value (the same rule as
/// [`Snapshotter::without_change`], the other way round).
fn with_change(
    snap: &mut Snapshotter,
    log: &ChangeLog,
    id: u64,
    live: &ProjectState,
) -> Result<ProjectState, String> {
    let entry = log
        .entry(id)
        .ok_or_else(|| format!("there is no change #{id}"))?;
    let number = entry
        .snapshot
        .as_deref()
        .and_then(snapshot_number)
        .ok_or("no snapshot of the case was kept after this change")?;
    let file = snap.load(number).map_err(|e| e.to_string())?;
    if file.ops.is_empty() {
        return Err(format!(
            "change #{id} wrote nothing of its own: it was made in one step with a neighbouring change"
        ));
    }
    let mut inputs = snap.inputs(live).map_err(|e| e.to_string())?;
    for op in &file.ops {
        let overridden = ((id + 1)..=log.len() as u64).any(|later| {
            log.is_live(later)
                && log
                    .entry(later)
                    .is_some_and(|e| e.touches.contains(&op.path))
        });
        if !overridden {
            set_path(&mut inputs, &op.path, op.new.clone())?;
        }
    }
    let state = snap
        .apply_inputs(&inputs, live)
        .map_err(|e| e.to_string())?;
    snap.note_applied(&inputs, &state);
    Ok(state)
}

/// What [`perform`] worked out.
struct Performed {
    state: ProjectState,
    summary: String,
    also: Vec<String>,
    /// The change the mesh status is told about.
    anchor: u64,
    /// For a suppression or restoration: every change whose written parts the case may differ in.
    suppressed_or_restored: Vec<u64>,
    /// The snapshot entry of the last new history entry — its number (the entry's own ordinal) and
    /// the case inputs it holds — for a roll-back or its undo; a suppression or restoration gets
    /// its own from the case it produced.
    entry: Option<(u64, Value)>,
}

/// The case must equal the snapshot of the latest entry before a roll-back goes back or an undo
/// goes forward: that snapshot is the state the new entry records as the one it left.
fn check_matches_latest_snapshot(
    snap: &mut Snapshotter,
    log: &ChangeLog,
    live: &ProjectState,
) -> Result<(), String> {
    let latest = log
        .latest_snapshot()
        .and_then(|s| snapshot_number(&s))
        .ok_or("no snapshot of the case as it is now exists to go back to")?;
    let differences = snap
        .differences_from_snapshot(live, latest)
        .map_err(|e| e.to_string())?;
    if differences.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the case is not as the last snapshot (after change #{latest}) kept it: {} part(s) differ, \
             so \"Undo rollback\" could not bring it back exactly",
            differences.len()
        ))
    }
}

/// Works the request out in memory: the log gets its new entries, and the new case is returned.
/// Nothing is written to the project here.
fn perform(
    request: &HistoryRequest,
    live: &ProjectState,
    log: &mut ChangeLog,
    snap: &mut Snapshotter,
) -> Result<Performed, String> {
    match request {
        HistoryRequest::RollBack { id } => {
            check_matches_latest_snapshot(snap, log, live)?;
            let target = log
                .entry(*id)
                .and_then(|e| e.snapshot.as_deref())
                .and_then(snapshot_number)
                .ok_or("no snapshot of the case was kept after this change")?;
            let inputs = snap.state_of(target).map_err(|e| e.to_string())?;
            let rolled = log.roll_back(*id)?;
            let state = snap
                .apply_inputs(&inputs, live)
                .map_err(|e| e.to_string())?;
            snap.note_applied(&inputs, &state);
            let differences = snap
                .differences_from_snapshot(&state, target)
                .map_err(|e| e.to_string())?;
            if !differences.is_empty() {
                return Err(format!(
                    "the case did not equal its state after change #{id} once rolled back \
                     ({} parts differ)",
                    differences.len()
                ));
            }
            let also =
                if rolled.rolled_back.is_empty() {
                    Vec::new()
                } else {
                    vec![format!(
                    "{} {} now marked \"Rolled back\": kept in the list for audit, not applied.",
                    capitalised(&ordinals_text(&rolled.rolled_back)),
                    if rolled.rolled_back.len() == 1 { "is" } else { "are" }
                )]
                };
            Ok(Performed {
                state,
                summary: format!("Rolled back to change #{id}."),
                also,
                anchor: *id,
                suppressed_or_restored: Vec::new(),
                entry: Some((rolled.entry_id, inputs)),
            })
        }
        HistoryRequest::UndoRollback { rollback_id } => {
            check_matches_latest_snapshot(snap, log, live)?;
            let was_marked: Vec<u64> = (1..=log.len() as u64)
                .filter(|id| log.rolled_back_by(*id) == Some(*rollback_id))
                .collect();
            let target = log
                .entry(*rollback_id)
                .and_then(|e| e.before_snapshot.as_deref())
                .and_then(snapshot_number)
                .ok_or("the roll-back kept no snapshot of the case before it")?;
            let to = log
                .entry(*rollback_id)
                .and_then(|e| e.rolls_back_to)
                .unwrap_or(0);
            let inputs = snap.state_of(target).map_err(|e| e.to_string())?;
            let undo_id = log.undo_rollback(*rollback_id)?;
            let state = snap
                .apply_inputs(&inputs, live)
                .map_err(|e| e.to_string())?;
            snap.note_applied(&inputs, &state);
            let differences = snap
                .differences_from_snapshot(&state, target)
                .map_err(|e| e.to_string())?;
            if !differences.is_empty() {
                return Err(format!(
                    "the case did not equal its state before the roll-back once it was undone \
                     ({} parts differ)",
                    differences.len()
                ));
            }
            let also = if was_marked.is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "{} {} no longer marked \"Rolled back\".",
                    capitalised(&ordinals_text(&was_marked)),
                    if was_marked.len() == 1 { "is" } else { "are" }
                )]
            };
            Ok(Performed {
                state,
                summary: format!("Undid the roll-back to change #{to}."),
                also,
                anchor: *rollback_id,
                suppressed_or_restored: Vec::new(),
                entry: Some((undo_id, inputs)),
            })
        }
        HistoryRequest::Suppress { id } => {
            log.suppress(*id).map_err(|conflict| {
                format!("{} depend on it", ordinals_text(&conflict.dependent_ids))
            })?;
            let state = snap.without_change(log, *id, live)?;
            Ok(Performed {
                state,
                summary: format!("Suppressed change #{id}."),
                also: Vec::new(),
                anchor: *id,
                suppressed_or_restored: vec![*id],
                entry: None,
            })
        }
        HistoryRequest::SuppressWithDependents { id } => {
            let closure = log.dependents_closure(*id);
            let is_project_edit =
                |log: &ChangeLog, n: u64| log.entry(n).is_some_and(|e| e.kind == PROJECT_EDIT_KIND);
            let mut also = Vec::new();
            log.resolve_and_suppress(*id);
            // A Case Setup edit that depends on a patch a suppressed change made keeps its value,
            // but its reference to the patch is cleared — recorded, and named below.
            for &dependent in &closure {
                let referenced = log
                    .entry(dependent)
                    .is_some_and(|e| e.kind == FIELD_EDIT_KIND)
                    && log.effective_patch_referenced(dependent).is_some();
                if referenced {
                    log.record(ChangeEntry {
                        timestamp: change_history::now_rfc3339(),
                        kind: "dependency_resolution".to_string(),
                        description: format!(
                            "Change #{dependent} updated to resolve its dependency on change #{id}"
                        ),
                        resolves: Some(dependent),
                        ..Default::default()
                    });
                }
            }
            let mut suppressed: Vec<u64> = closure
                .iter()
                .copied()
                .filter(|n| is_project_edit(log, *n))
                .collect();
            suppressed.push(*id);
            suppressed.sort_unstable();
            // Newest first: each change is taken out from the case the later ones left.
            let mut state = live.clone();
            for &n in suppressed.iter().rev() {
                state = snap.without_change(log, n, &state)?;
            }
            for &dependent in &closure {
                let entry = log.entry(dependent).cloned().unwrap_or_default();
                if entry.kind == PROJECT_EDIT_KIND {
                    also.push(format!(
                        "Change #{dependent} ({}) was suppressed with it, because it depends on \
                         change #{id}.",
                        what(&entry)
                    ));
                } else {
                    also.push(format!(
                        "Change #{dependent} ({}) was kept, but its dependency on change #{id} \
                         was cleared: the patch it refers to is no longer in the case.",
                        what(&entry)
                    ));
                }
            }
            let summary = if closure.is_empty() {
                format!("Suppressed change #{id}.")
            } else {
                format!(
                    "Suppressed change #{id} together with {}.",
                    ordinals_text(&closure)
                )
            };
            Ok(Performed {
                state,
                summary,
                also,
                anchor: *id,
                suppressed_or_restored: suppressed,
                entry: None,
            })
        }
        HistoryRequest::Restore { id } => {
            log.restore(*id)
                .ok_or_else(|| format!("change #{id} is not suppressed"))?;
            let state = with_change(snap, log, *id, live)?;
            Ok(Performed {
                state,
                summary: format!("Restored change #{id}."),
                also: Vec::new(),
                anchor: *id,
                suppressed_or_restored: vec![*id],
                entry: None,
            })
        }
    }
}

/// Why change `id` cannot be restored yet, and what to do: the Restore button's hover text.
pub fn restore_blocked_text(id: u64, creator: u64) -> String {
    format!(
        "Change #{id} uses a patch that suppressed change #{creator} creates. \
         Restore change #{creator} first, then restore #{id}."
    )
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// The fields that differ between two cases, as the History & Trust diff lists them: the fields
/// of the edits outside Case Setup (the same text the change history records for an edit), and
/// Case Setup's replayed field values.
fn changed_fields(
    before: &ProjectState,
    after: &ProjectState,
    values_before: &std::collections::BTreeMap<String, String>,
    values_after: &std::collections::BTreeMap<String, String>,
) -> Vec<FieldChange> {
    let mut out: Vec<FieldChange> =
        crate::state_history::changes(before, after, &change_history::now_rfc3339())
            .into_iter()
            .filter_map(|e| {
                Some(FieldChange {
                    field: e.field?,
                    before: e.old_value,
                    after: e.new_value,
                })
            })
            .collect();
    for field in change_history::diff(values_before, values_after) {
        out.push(FieldChange {
            before: values_before.get(&field).cloned(),
            after: values_after.get(&field).cloned(),
            field,
        });
    }
    out
}

fn now_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Carries `request` out against the project: `live` is the case as the screens hold it, `log`
/// the change history as read from `dir`/`name`'s history file (a clean copy: it is changed here
/// to the log the file now holds, or left as it was on error). `running_job` names a running
/// mesher or solver, which refuses the request (TOR-06-xudsVCW).
///
/// All-or-nothing (see the module comment): on `Err` the project file, the history file, the
/// snapshot store, `log` and the case are exactly as they were; on `Ok` the history entries are
/// written and the project file holds the returned case.
pub fn carry_out(
    request: &HistoryRequest,
    live: &ProjectState,
    log: &mut ChangeLog,
    snap: &mut Snapshotter,
    dir: &Path,
    name: &str,
    running_job: Option<&str>,
) -> Result<Applied, ErrorBanner> {
    carry_out_with(
        request,
        live,
        log,
        snap,
        dir,
        name,
        running_job,
        &mut |_| {},
    )
}

/// [`carry_out`] with a hook told how many of the journal's steps have finished (a test stops the
/// process at an exact one).
#[allow(clippy::too_many_arguments)]
pub fn carry_out_with(
    request: &HistoryRequest,
    live: &ProjectState,
    log: &mut ChangeLog,
    snap: &mut Snapshotter,
    dir: &Path,
    name: &str,
    running_job: Option<&str>,
    after_step: &mut dyn FnMut(u32),
) -> Result<Applied, ErrorBanner> {
    if let Some(job) = running_job {
        return Err(refused_while_running(job, request));
    }
    check(request, log)?;
    let start = log.len();
    let values_before = log.rebuild_full();

    // The new case, in memory, and its check: nothing is written until it passes.
    let mut performed = match perform(request, live, log, snap) {
        Ok(p) => p,
        Err(reason) => {
            log.truncate(start);
            return Err(failed(request, reason));
        }
    };
    let abandon = |log: &mut ChangeLog, reason: String| {
        log.truncate(start);
        failed(request, reason)
    };
    let differences = match snap.differences(live, &performed.state) {
        Ok(d) => d,
        Err(e) => {
            return Err(abandon(
                log,
                format!("the new case could not be checked ({e})"),
            ));
        }
    };
    if !performed.suppressed_or_restored.is_empty() {
        // Only what the change wrote may differ — and nothing else of the case.
        let allowed = match written_parts(snap, log, &performed.suppressed_or_restored) {
            Ok(a) => a,
            Err(reason) => return Err(abandon(log, reason)),
        };
        let stray: Vec<&Difference> = differences
            .iter()
            .filter(|d| !allowed.iter().any(|a| related(&d.path, a)))
            .collect();
        if !stray.is_empty() {
            let reason = format!(
                "the case differed from the rebuilt one in {} part(s) the change did not write \
                 ({})",
                stray.len(),
                stray
                    .iter()
                    .take(3)
                    .map(|d| d.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            return Err(abandon(log, reason));
        }
        // The case after a suppression or restoration is itself a state to roll back to: the last
        // new entry's snapshot, numbered like the entry.
        let inputs = match snap.inputs(&performed.state) {
            Ok(i) => i,
            Err(e) => {
                return Err(abandon(
                    log,
                    format!("the new case could not be saved as a snapshot ({e})"),
                ))
            }
        };
        let number = log.len() as u64;
        log.set_snapshot(number, number.to_string());
        performed.entry = Some((number, inputs));
    }
    let Some((number, inputs)) = performed.entry.take() else {
        return Err(abandon(log, "nothing was worked out to record".to_string()));
    };

    // Journal, snapshot entry, history, project file; the journal goes last.
    let mut history_lines = Vec::new();
    for entry in &log.entries()[start..] {
        match change_history::entry_line(entry) {
            Ok(line) => history_lines.push(line),
            Err(e) => return Err(abandon(log, format!("an entry could not be written ({e})"))),
        }
    }
    let new_project_bytes = match serde_json::to_vec(&project_store::autosave::Stamped {
        saved_at_unix_ns: now_ns(),
        state: &performed.state,
    }) {
        Ok(bytes) => bytes,
        Err(e) => {
            return Err(abandon(
                log,
                format!("the project could not be written ({e})"),
            ))
        }
    };
    let plan = Apply {
        project_dir: dir.to_path_buf(),
        name: name.to_string(),
        new_project_bytes,
        history_lines,
        new_entry: (number, Snapshotter::entry_document(&inputs)),
        new_delta: None,
    };
    if let Err(e) = rollback_journal::apply_atomically(&plan, after_step) {
        // Whatever part was written is put back from the journal.
        let undone = rollback_journal::recover(dir, name);
        let reason = match undone {
            Ok(_) => format!("it could not be written ({e})"),
            Err(r) => format!(
                "it could not be written ({e}), and putting back what was written failed too \
                 ({r}); reopen the project to finish putting it back"
            ),
        };
        return Err(abandon(log, reason));
    }

    let values_after = log.rebuild_full();
    let changed = changed_fields(live, &performed.state, &values_before, &values_after);
    let mut also = performed.also;
    also.dedup();
    let mesh_change = differences.iter().any(is_mesh_input).then(|| MeshChange {
        change_id: performed.anchor,
        description: performed.summary.clone(),
    });
    Ok(Applied {
        change_id: performed.anchor,
        state: performed.state,
        outcome: HistoryOutcome {
            summary: performed.summary,
            changed,
            also,
        },
        mesh_change,
    })
}

/// The notice shown when a project that was interrupted in the middle of a roll-back or
/// suppression is opened (TOR-06-1nZkFiD).
pub fn interrupted_banner() -> ErrorBanner {
    ErrorBanner::new(
        "The last session stopped in the middle of a roll-back or suppression. The project, its \
         change history and its snapshots were put back to how they were before it began, and no \
         part of it was applied.",
        "Open History & Trust (S-06) and do it again if you still want it.",
        "Dismiss",
    )
}

/// TOR-06-1nZkFiD: when a project is opened — before its file is read — finishes what a crash
/// cut short. A journal means an action stopped before it finished: the project file, the change
/// history's length and the snapshot entries are put back (`rollback_journal::recover`). `true`
/// when an interrupted action was undone, which the caller reports with [`interrupted_banner`].
pub fn recover_interrupted(dir: &Path, name: &str) -> Result<bool, ErrorBanner> {
    match rollback_journal::recover(dir, name) {
        Ok(Recovery::Nothing) => Ok(false),
        Ok(Recovery::RolledBackToBefore) => {
            tracing::warn!("an interrupted roll-back or suppression was undone");
            Ok(true)
        }
        Err(e) => Err(ErrorBanner::new(
            format!(
                "A roll-back or suppression was interrupted, and putting the project back as it \
                 was failed ({e}). The project was not opened."
            ),
            "Check the project folder is writable and the disk is not full, then open the \
             project again: the journal is kept, so nothing is lost.",
            "Dismiss",
        )),
    }
}

#[cfg(test)]
mod tests;
