//! INT-04: the actions made in the GUI as a script, and a replay of that script.
//!
//! Every change the GUI makes is already recorded in the project's change history with a
//! snapshot of the case inputs after it (`case_snapshots`). An action script is that record as
//! one plain-text JSON file: for each action, the history entry and the writes it made to the
//! case inputs, and a checksum of the case inputs after it. Replaying the script into a new
//! project applies the writes in order, checks each checksum, records the same history entries
//! with snapshots of their own, saves the project, and can write Case Setup's files into a
//! case folder, so the files equal those the recorded session wrote.
//!
//! An imported surface is stored once by content hash, outside the JSON: the script names it and
//! `<script>.objects/<hash>` holds the bytes.

use crate::case_snapshots::{diff_ops, set_path, snapshot_number, Op, Snapshotter};
use crate::project_state::{HistoryFiles, ProjectState};
use change_history::{ChangeEntry, ChangeLog, FIELD_EDIT_KIND, PROJECT_EDIT_KIND};
use project_store::snapshots::sha256_hex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The format version this build writes and reads.
pub const FORMAT_VERSION: u32 = 1;

/// One recorded action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Action {
    /// The change-history entry the action made, as it was recorded.
    pub entry: ChangeEntry,
    /// The writes the action made to the case inputs, by dotted path.
    pub writes: Vec<Write>,
    /// The SHA-256 of the case inputs after the action; a replay that reaches another value
    /// stops there.
    pub result: String,
}

/// One write to the case inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Write {
    pub path: String,
    pub value: Value,
}

/// A recorded session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionScript {
    pub orion_action_script: u32,
    /// The project the session was recorded in.
    pub project: String,
    /// The project's length unit, so a replay writes the same Case Setup files.
    pub units: crate::project::Units,
    pub actions: Vec<Action>,
    /// The hashes of the stored surfaces the actions name.
    #[serde(default)]
    pub objects: Vec<String>,
}

/// A stored surface: its hash and its bytes.
pub type Object = (String, Vec<u8>);

/// The folder next to `script` that holds the surfaces it names.
pub fn objects_folder(script: &Path) -> PathBuf {
    let mut name = script.as_os_str().to_os_string();
    name.push(".objects");
    PathBuf::from(name)
}

fn digest(inputs: &Value) -> Result<String, String> {
    serde_json::to_vec(inputs)
        .map(|bytes| sha256_hex(&bytes))
        .map_err(|e| ui_text::tr!("action_script.the_case_inputs_could_not_be", e = e))
}

/// The state every new project starts from: the project itself and its history file names.
fn base_state(name: &str, units: crate::project::Units) -> ProjectState {
    ProjectState {
        project: Some(crate::project::Project {
            name: name.to_string(),
            units,
        }),
        history_files: Some(HistoryFiles::for_project(name)),
        ..ProjectState::default()
    }
}

/// Entries that record something about the log, not a change to the case: they have no snapshot
/// of their own and leave the case inputs as they were.
fn leaves_case_alone(entry: &ChangeEntry) -> bool {
    entry.snapshot.is_none() && !is_case_edit(entry)
}

fn is_case_edit(entry: &ChangeEntry) -> bool {
    entry.kind == FIELD_EDIT_KIND
        || entry.kind == PROJECT_EDIT_KIND
        || matches!(
            entry.kind.as_str(),
            "suppression" | "restoration" | "rollback" | "rollback_undo" | "dependency_resolution"
        )
}

/// Reads the recorded actions of project `name` in `dir`. The surfaces they name come back as
/// `(hash, bytes)` pairs.
pub fn record(dir: &Path, name: &str) -> Result<(ActionScript, Vec<Object>), String> {
    let log = ChangeLog::load(dir, name).map_err(|e| {
        ui_text::tr!(
            "action_script.the_change_history_of_could_not",
            name = name,
            e = e
        )
    })?;
    if log.is_empty() {
        return Err(ui_text::tr!(
            "action_script.the_project_has_no_recorded_changes",
            name = name
        ));
    }
    let path = project_store::project_file::project_file_path(dir, name);
    let (state, _): (ProjectState, u64) =
        project_store::autosave::load_stamped(&path).map_err(|e| {
            ui_text::tr!(
                "action_script.the_project_could_not_be_read",
                name = name,
                e = e
            )
        })?;
    let units = state.project.as_ref().map(|p| p.units).ok_or_else(|| {
        ui_text::tr!(
            "action_script.the_project_has_no_project_record",
            name = name
        )
    })?;
    let mut snapshotter = Snapshotter::open(dir, name).map_err(|e| {
        ui_text::tr!(
            "action_script.the_snapshots_of_could_not_be",
            name = name,
            e = e
        )
    })?;
    let mut previous = snapshotter
        .inputs(&base_state(name, units))
        .map_err(|e| e.to_string())?;
    let mut actions = Vec::new();
    let mut objects: Vec<Object> = Vec::new();
    for (index, entry) in log.entries().iter().enumerate() {
        let id = index + 1;
        let number = entry.snapshot.as_deref().and_then(snapshot_number);
        let current = match number {
            Some(n) => snapshotter.state_of(n).map_err(|e| {
                ui_text::tr!(
                    "action_script.the_snapshot_after_change_could_not",
                    id = id,
                    e = e
                )
            })?,
            None if leaves_case_alone(entry) => previous.clone(),
            None => {
                return Err(ui_text::tr!(
                    "action_script.change_was_made_before_snapshots_were",
                    id = id
                ))
            }
        };
        let mut ops: Vec<Op> = Vec::new();
        diff_ops("", &previous, &current, &mut ops);
        for op in &ops {
            if let Some(hash) = op.new.get("blob").and_then(Value::as_str) {
                if !objects.iter().any(|(h, _)| h == hash) {
                    let bytes = snapshotter.store().get_object(hash).map_err(|e| {
                        ui_text::tr!(
                            "action_script.the_geometry_file_named_by_change",
                            id = id,
                            e = e
                        )
                    })?;
                    objects.push((hash.to_string(), bytes));
                }
            }
        }
        let mut entry = entry.clone();
        entry.snapshot = None;
        actions.push(Action {
            entry,
            writes: ops
                .into_iter()
                .map(|op| Write {
                    path: op.path,
                    value: op.new,
                })
                .collect(),
            result: digest(&current)?,
        });
        previous = current;
    }
    let script = ActionScript {
        orion_action_script: FORMAT_VERSION,
        project: name.to_string(),
        units,
        actions,
        objects: objects.iter().map(|(h, _)| h.clone()).collect(),
    };
    Ok((script, objects))
}

/// Writes `script` to `file` (which must not exist) with its surfaces in `objects_folder(file)`.
pub fn save(script: &ActionScript, objects: &[Object], file: &Path) -> Result<(), String> {
    if file.exists() {
        return Err(
            ui_text::tr!("action_script.the_script_file_already_exists_choose").to_string(),
        );
    }
    let text = serde_json::to_string_pretty(script)
        .map_err(|e| ui_text::tr!("action_script.the_script_could_not_be_written", e = e))?;
    if !objects.is_empty() {
        let folder = objects_folder(file);
        std::fs::create_dir_all(&folder)
            .map_err(|e| ui_text::tr!("action_script.the_geometry_folder_of_the_script", e = e))?;
        for (hash, bytes) in objects {
            std::fs::write(folder.join(hash), bytes)
                .map_err(|e| ui_text::tr!("action_script.a_geometry_file_of_the_script", e = e))?;
        }
    }
    std::fs::write(file, text + "\n")
        .map_err(|e| ui_text::tr!("action_script.the_script_could_not_be_written_2", e = e))
}

/// Reads a script written by [`save`].
pub fn load(file: &Path) -> Result<ActionScript, String> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| ui_text::tr!("action_script.the_script_could_not_be_read", e = e))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| ui_text::tr!("action_script.it_is_not_a_valid_script", e = e))?;
    match value.get("orion_action_script").and_then(Value::as_u64) {
        Some(v) if v == u64::from(FORMAT_VERSION) => {}
        Some(v) => {
            return Err(ui_text::tr!(
                "action_script.it_is_action_script_format_and",
                v = v,
                FORMAT_VERSION = FORMAT_VERSION
            ))
        }
        None => return Err(ui_text::tr!("action_script.it_is_not_an_orion_action").to_string()),
    }
    serde_json::from_value(value)
        .map_err(|e| ui_text::tr!("action_script.an_action_cannot_be_read", e = e))
}

/// What a replay made.
#[derive(Clone, Debug)]
pub struct Replayed {
    pub actions: usize,
    pub project_file: PathBuf,
    pub state: ProjectState,
}

/// Replays `script` into a new project `name` in `dir` (the project must not exist). `objects`
/// is the folder that holds the surfaces the script names (`objects_folder` of its file).
/// Nothing but the new project's own files is written; on an error the files already written
/// for it are removed again.
pub fn replay(
    script: &ActionScript,
    objects: &Path,
    dir: &Path,
    name: &str,
) -> Result<Replayed, String> {
    let project_file = crate::project::create(dir, name, script.units).map_err(|e| {
        ui_text::tr!(
            "action_script.the_project_could_not_be_made",
            name = name,
            e = e
        )
    })?;
    match replay_into(script, objects, dir, name, &project_file) {
        Ok(done) => Ok(done),
        Err(why) => {
            let _ = std::fs::remove_file(&project_file);
            let _ = crate::project::clear_leftovers(dir, name);
            Err(why)
        }
    }
}

fn replay_into(
    script: &ActionScript,
    objects: &Path,
    dir: &Path,
    name: &str,
    project_file: &Path,
) -> Result<Replayed, String> {
    let mut snapshotter = Snapshotter::open(dir, name).map_err(|e| e.to_string())?;
    for hash in &script.objects {
        let bytes = std::fs::read(objects.join(hash)).map_err(|_| {
            ui_text::tr!(
                "action_script.the_geometry_file_of_the_script",
                hash = &hash[..12.min(hash.len())]
            )
        })?;
        let stored = snapshotter
            .store()
            .put_object(&bytes)
            .map_err(|e| e.to_string())?;
        if &stored != hash {
            return Err(ui_text::tr!(
                "action_script.the_geometry_file_of_the_script_2",
                hash = &hash[..12.min(hash.len())]
            ));
        }
    }
    let base = base_state(name, script.units);
    let mut inputs = snapshotter.inputs(&base).map_err(|e| e.to_string())?;
    let mut entries = Vec::with_capacity(script.actions.len());
    for (index, action) in script.actions.iter().enumerate() {
        let id = index + 1;
        let before = inputs.clone();
        for write in &action.writes {
            set_path(&mut inputs, &write.path, write.value.clone()).map_err(|e| {
                ui_text::tr!(
                    "action_script.action_cannot_be_applied_the_script",
                    id = id,
                    e = e
                )
            })?;
        }
        if digest(&inputs)? != action.result {
            return Err(ui_text::tr!(
                "action_script.action_gave_a_case_that_differs",
                id = id,
                description = action.entry.description
            ));
        }
        let mut ops = Vec::new();
        diff_ops("", &before, &inputs, &mut ops);
        let mut entry = action.entry.clone();
        entry.timestamp = change_history::now_rfc3339();
        if !leaves_case_alone(&entry) {
            snapshotter
                .write_replayed(id as u64, &inputs, &ops)
                .map_err(|e| {
                    ui_text::tr!(
                        "action_script.the_snapshot_after_action_could_not",
                        id = id,
                        e = e
                    )
                })?;
            entry.snapshot = Some(id.to_string());
        }
        entries.push(entry);
    }
    let state = snapshotter
        .apply_inputs(&inputs, &base)
        .map_err(|e| e.to_string())?;
    change_history::append_entries(dir, name, &entries)
        .map_err(|e| ui_text::tr!("action_script.the_change_history_could_not_be", e = e))?;
    project_store::autosave::save_stamped(project_file, &state, now_ns())
        .map_err(|e| ui_text::tr!("action_script.the_project_could_not_be_saved", e = e))?;
    Ok(Replayed {
        actions: script.actions.len(),
        project_file: project_file.to_path_buf(),
        state,
    })
}

fn now_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Writes Case Setup's files of `state` into `case_dir` (which needs the `system/controlDict`
/// meshing wrote), as the Solve button does. The error names what is wrong and the fix.
pub fn write_case_files(state: &ProjectState, case_dir: &Path) -> Result<(), String> {
    let unit = state
        .project
        .as_ref()
        .map(|p| meshing::case_writer::LengthUnit::from(p.units));
    case_writer::dict_writer::write_case(case_dir, &state.case_setup.wizard, unit).map_err(
        |errors| {
            errors
                .into_iter()
                .map(|e| e.message)
                .collect::<Vec<_>>()
                .join("; ")
        },
    )
}

#[cfg(test)]
mod tests;
