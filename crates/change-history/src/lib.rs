//! The rich, UI-backed change-history store for Epic notBBDU (Change History & Rollback):
//! an ordered log of every edit to a case (field, old value, new value, timestamp), a
//! suppress-and-replay engine, and dependency-graph detection between changes.
//!
//! `crates/app/src/change_log.rs` (pre-notBBDU) wrote one JSON line per entry to
//! `<project_dir>/<project_name>.history.jsonl`, matching `CLAUDE.md`'s stated Storage
//! convention ("a JSON/TOML change-history log", PHY-35/PRJ-01). This crate is the canonical
//! home for that format now — [`ChangeEntry`] is a strict superset (every new field is
//! `#[serde(default)]`) so entries already on disk from before this epic still parse.
//!
//! The log is **append-only**: suppressing a change, restoring it, or resolving a dependency
//! conflict never rewrites an earlier entry. Each is recorded as a new entry (`kind:
//! "suppression"` / `"restoration"` / `"dependency_resolution"`) that *marks* an earlier change
//! rather than editing it — so the on-disk log is always a true, tamper-evident append log,
//! and "is this change currently suppressed" / "what does this change currently reference" are
//! derived by replaying the log, not stored as mutable flags.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;

/// Entry kinds that record an action on the log itself rather than a value edit — never
/// replayed into the case, never themselves suppressible.
pub const META_KINDS: [&str; 3] = ["suppression", "dependency_resolution", "restoration"];

/// The kind every field-level edit carries — the only kind that can be suppressed (a legacy
/// `mesh_quality_override` entry, for one, has no field value to replay).
pub const FIELD_EDIT_KIND: &str = "field_edit";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ChangeEntry {
    pub timestamp: String,
    pub kind: String,
    pub description: String,
    #[serde(default)]
    pub justification: Option<String>,
    /// The field this entry edits (e.g. "Inlet velocity (m/s)", "Patch role (inlet)"). `None`
    /// for an entry that isn't a field-level edit (e.g. the walking-skeleton's
    /// `mesh_quality_override`).
    #[serde(default)]
    pub field: Option<String>,
    #[serde(default)]
    pub old_value: Option<String>,
    #[serde(default)]
    pub new_value: Option<String>,
    /// Set when this edit defines a named patch's boundary-condition kind (a patch-role
    /// assignment) — lets a later entry declare a dependency on it via `patch_referenced`.
    #[serde(default)]
    pub patch_created: Option<String>,
    /// Set when this edit's validity depends on a patch an earlier entry defined (e.g. an
    /// inflow value applied to the patch whose role is Inlet/Freestream).
    #[serde(default)]
    pub patch_referenced: Option<String>,
    /// Set only on a `"suppression"` entry: the 1-based ordinal of the change it suppresses.
    #[serde(default)]
    pub suppresses: Option<u64>,
    /// Set only on a `"dependency_resolution"` entry: the 1-based ordinal of the dependent
    /// change whose effective `patch_referenced` this entry replaces (with this entry's own
    /// `patch_referenced`, which is `None` when the resolution clears the reference).
    #[serde(default)]
    pub resolves: Option<u64>,
    /// Set only on a `"restoration"` entry: the 1-based ordinal of the previously suppressed
    /// change it brings back (the undo of a suppression, itself an appended entry).
    #[serde(default)]
    pub restores: Option<u64>,
}

impl ChangeEntry {
    /// A plain field-level edit — the common case ("50 scripted edits").
    pub fn field_edit(
        field: impl Into<String>,
        old_value: impl Into<String>,
        new_value: impl Into<String>,
    ) -> Self {
        let field = field.into();
        Self {
            timestamp: now_rfc3339(),
            kind: FIELD_EDIT_KIND.to_string(),
            description: format!("{field} edited"),
            field: Some(field),
            old_value: Some(old_value.into()),
            new_value: Some(new_value.into()),
            ..Default::default()
        }
    }

    /// A field-level edit that also defines a named patch, so a later entry can depend on it.
    pub fn field_edit_creating_patch(
        field: impl Into<String>,
        old_value: impl Into<String>,
        new_value: impl Into<String>,
        patch_created: impl Into<String>,
    ) -> Self {
        Self {
            patch_created: Some(patch_created.into()),
            ..Self::field_edit(field, old_value, new_value)
        }
    }

    /// A field-level edit that references a patch an earlier entry defined.
    pub fn field_edit_referencing_patch(
        field: impl Into<String>,
        old_value: impl Into<String>,
        new_value: impl Into<String>,
        patch_referenced: impl Into<String>,
    ) -> Self {
        Self {
            patch_referenced: Some(patch_referenced.into()),
            ..Self::field_edit(field, old_value, new_value)
        }
    }

    /// `true` for an entry that records an action on the log (suppression, restoration,
    /// dependency resolution) rather than a value edit.
    pub fn is_meta(&self) -> bool {
        META_KINDS.contains(&self.kind.as_str())
    }

    /// `true` for an entry that replaying can leave out: a field-level edit with a value.
    pub fn is_suppressible(&self) -> bool {
        self.kind == FIELD_EDIT_KIND && self.field.is_some() && self.new_value.is_some()
    }
}

/// The kind of the entry `note_unsaved_edits` appends (issue #149). Like the meta kinds it
/// records something about the log itself: never replayed, never suppressible.
pub const RECOVERY_NOTE_KIND: &str = "recovery_note";

/// Issue #149 (#128 review): a history entry is written *before* the project file that holds its
/// edit is saved, so a crash between the two leaves the log one edit ahead of the project it
/// belongs to. When a project is opened or recovered, `saved_at_unix_ns` is when the project it
/// got was saved: every entry of `kind` recorded in a later second than that — and after the last
/// recovery note, so one crash is noted once — was never saved, and one `RECOVERY_NOTE_KIND`
/// entry saying so, with what each edit was, is appended. Earlier entries are left as they are
/// (suppressions refer to entries by their position, so none is ever removed). Entries made in
/// the very second of the save are taken as saved. Returns how many unsaved entries were noted.
pub fn note_unsaved_edits(
    project_dir: &Path,
    project_name: &str,
    saved_at_unix_ns: u64,
    kind: &str,
) -> io::Result<usize> {
    let log = ChangeLog::load(project_dir, project_name)?;
    let saved_second = rfc3339_from_system_time(
        std::time::UNIX_EPOCH + std::time::Duration::from_nanos(saved_at_unix_ns),
    );
    let since_last_note = log
        .entries()
        .iter()
        .rposition(|e| e.kind == RECOVERY_NOTE_KIND)
        .map_or(0, |at| at + 1);
    let unsaved: Vec<&ChangeEntry> = log.entries()[since_last_note..]
        .iter()
        .filter(|e| e.kind == kind && e.timestamp.as_str() > saved_second.as_str())
        .collect();
    if unsaved.is_empty() {
        return Ok(0);
    }
    const LISTED: usize = 5;
    let mut listed: Vec<String> = unsaved
        .iter()
        .take(LISTED)
        .map(|e| e.description.clone())
        .collect();
    if unsaved.len() > LISTED {
        listed.push(format!("and {} more", unsaved.len() - LISTED));
    }
    let note = ChangeEntry {
        timestamp: now_rfc3339(),
        kind: RECOVERY_NOTE_KIND.to_string(),
        description: format!(
            "{} recorded after the project was last saved ({saved_second}) {} not in the project \
             as it was opened, because it stopped before saving {}: {}",
            count_text(unsaved.len(), "edit", "edits"),
            if unsaved.len() == 1 { "is" } else { "are" },
            if unsaved.len() == 1 { "it" } else { "them" },
            listed.join("; ")
        ),
        ..ChangeEntry::default()
    };
    append_entries(project_dir, project_name, &[note])?;
    Ok(unsaved.len())
}

/// Issue #149 (review): the file that says a project was saved *ahead of* its change history —
/// the history could not be written (a read-only or full folder), and the edits were saved in the
/// project anyway rather than lost. It holds the entries the history is missing, so the next open
/// writes them and says so. Named by the project, in its folder.
pub fn behind_marker_path(project_dir: &Path, project_name: &str) -> std::path::PathBuf {
    project_dir.join(format!("{project_name}.history-behind.json"))
}

/// Adds `entries` to the marker naming what the history is missing, without dropping what an
/// earlier marker already named (a session that could not apply it, then ended with the history
/// still unwritable, must not lose its edits): the marker written holds the earlier entries and
/// then the new ones, each once. A marker that cannot be read is kept aside under the same name
/// with `.unreadable` added (`.unreadable.2`, `.unreadable.3`, … when one is already there: an
/// earlier aside is never replaced), never overwritten; the path it was set aside under is
/// returned so the user can be told. Written through a temporary file and renamed, so a crash
/// leaves the old marker or the new one.
pub fn write_behind_marker(
    project_dir: &Path,
    project_name: &str,
    entries: &[ChangeEntry],
) -> io::Result<Option<std::path::PathBuf>> {
    let mut set_aside = None;
    let path = behind_marker_path(project_dir, project_name);
    let mut all = match read_behind_marker(project_dir, project_name) {
        Ok(earlier) => earlier.unwrap_or_default(),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            let named = |n: u32| {
                let mut aside = path.clone().into_os_string();
                aside.push(if n == 1 {
                    ".unreadable".to_string()
                } else {
                    format!(".unreadable.{n}")
                });
                std::path::PathBuf::from(aside)
            };
            let aside = (1..)
                .map(named)
                .find(|candidate| !candidate.exists())
                .expect("an unused name");
            std::fs::rename(&path, &aside)?;
            set_aside = Some(aside);
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    for entry in entries {
        if !all.contains(entry) {
            all.push(entry.clone());
        }
    }
    let json = serde_json::to_vec_pretty(&all)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut temp = path.clone().into_os_string();
    temp.push(".tmp");
    let temp = std::path::PathBuf::from(temp);
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(&json)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temp, &path)?;
    Ok(set_aside)
}

/// The entries the marker says the history is missing; `None` when there is no marker.
pub fn read_behind_marker(
    project_dir: &Path,
    project_name: &str,
) -> io::Result<Option<Vec<ChangeEntry>>> {
    match std::fs::read(behind_marker_path(project_dir, project_name)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Removes the marker (the history has caught up). Not an error when there is none.
pub fn clear_behind_marker(project_dir: &Path, project_name: &str) -> io::Result<()> {
    match std::fs::remove_file(behind_marker_path(project_dir, project_name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Issue #149 (review): catches the history up with what a marker names. Appends the marker's
/// entries to the log, then one recovery note saying they were saved in the project while the
/// history could not be written, and removes the marker. Returns the descriptions of the entries
/// written (empty when there was no marker). On any failure the marker stays, so the next open
/// tries again; entries already in the log (a previous try that failed after appending) are not
/// written twice.
pub fn reconcile_behind_marker(project_dir: &Path, project_name: &str) -> io::Result<Vec<String>> {
    let Some(missing) = read_behind_marker(project_dir, project_name)? else {
        return Ok(Vec::new());
    };
    let log = ChangeLog::load(project_dir, project_name)?;
    let already: Vec<&ChangeEntry> = log.entries().iter().collect();
    let to_write: Vec<ChangeEntry> = missing
        .iter()
        .filter(|entry| !already.contains(entry))
        .cloned()
        .collect();
    let mut with_note = to_write.clone();
    if !to_write.is_empty() {
        with_note.push(ChangeEntry {
            timestamp: now_rfc3339(),
            kind: RECOVERY_NOTE_KIND.to_string(),
            description: format!(
                "{} above {} saved in the project while the change history could not be \
                 written; they are added here when the project was opened again",
                count_text(to_write.len(), "edit", "edits"),
                if to_write.len() == 1 { "was" } else { "were" },
            ),
            ..ChangeEntry::default()
        });
        append_entries(project_dir, project_name, &with_note)?;
    }
    clear_behind_marker(project_dir, project_name)?;
    Ok(missing.iter().map(|e| e.description.clone()).collect())
}

fn count_text(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// An RFC 3339 (UTC) timestamp. Hand-rolled (no new dependency for one timestamp): converts
/// seconds since the Unix epoch to a proleptic-Gregorian year/month/day via the standard
/// civil-from-days algorithm (Howard Hinnant's `chrono`-style `civil_from_days`), which is
/// correct for any date this application will ever log.
pub fn now_rfc3339() -> String {
    rfc3339_from_system_time(std::time::SystemTime::now())
}

/// `time` as an RFC 3339 (UTC) timestamp, in the same format as `now_rfc3339`.
pub fn rfc3339_from_system_time(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let time_of_day = secs % 86_400;
    let (hour, minute, second) = (
        time_of_day / 3600,
        (time_of_day / 60) % 60,
        time_of_day % 60,
    );
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Days since the Unix epoch (1970-01-01) to a (year, month, day) triple, proleptic Gregorian.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day)
}

/// Appends one entry to `<project_dir>/<project_name>.history.jsonl` (true append — never an
/// overwrite).
pub fn append_entry(project_dir: &Path, project_name: &str, entry: &ChangeEntry) -> io::Result<()> {
    append_entries(project_dir, project_name, std::slice::from_ref(entry))
}

/// Appends `entries` to `<project_dir>/<project_name>.history.jsonl` all-or-nothing: every
/// line is serialized first, then written with one `write_all` and flushed to disk; if that
/// fails part-way, the file is truncated back to its previous length, so the log on disk never
/// holds half of a multi-entry action (e.g. a dependency resolution without its suppression).
pub fn append_entries(
    project_dir: &Path,
    project_name: &str,
    entries: &[ChangeEntry],
) -> io::Result<()> {
    use std::io::{Seek, SeekFrom};
    if entries.is_empty() {
        return Ok(());
    }
    let mut buffer = String::new();
    for entry in entries {
        let json = serde_json::to_string(entry)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        buffer.push_str(&json);
        buffer.push('\n');
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(history_path(project_dir, project_name))?;
    let original_len = file.seek(SeekFrom::End(0))?;
    let written = file
        .write_all(buffer.as_bytes())
        .and_then(|()| file.sync_data());
    if let Err(e) = written {
        // Roll back whatever part of the batch reached the file. The original write failure is
        // what the caller reports either way.
        let _ = file.set_len(original_len);
        return Err(e);
    }
    Ok(())
}

pub fn history_path(project_dir: &Path, project_name: &str) -> std::path::PathBuf {
    project_dir.join(format!("{project_name}.history.jsonl"))
}

/// A name-the-dependency conflict, returned by [`ChangeLog::suppress`] when another live
/// change depends on the one being suppressed (TOR-06-XJQfbcf).
#[derive(Clone, Debug, PartialEq)]
pub struct DependencyConflict {
    pub suppressed_id: u64,
    /// 1-based ordinals of every live change that depends on `suppressed_id`.
    pub dependent_ids: Vec<u64>,
}

/// One field whose value in the rebuilt case differs from before: `None` means the field has
/// no value at all on that side (no recorded edit sets it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldChange {
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// The result of a successful suppression (or restoration): which fields changed in the
/// rebuilt case as a result, with their before/after values (TOR-06-iTPXv3J's diff).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SuppressOutcome {
    pub suppressed_id: u64,
    /// The changed field names, sorted.
    pub changed_fields: Vec<String>,
    /// The same fields, in the same order, with their values before and after.
    pub changes: Vec<FieldChange>,
}

/// The ordered change log — an in-memory view over the entries in a project's
/// `.history.jsonl` file. "Change #N" names the entry at 1-based position `N`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangeLog {
    entries: Vec<ChangeEntry>,
}

impl ChangeLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads every line of `<project_dir>/<project_name>.history.jsonl`. A missing file is an
    /// empty log, not an error (TOR-06-4WlJ8AX: "a case with zero recorded changes"). A line
    /// that does not parse is an `InvalidData` error naming the line number (never a path).
    pub fn load(project_dir: &Path, project_name: &str) -> io::Result<Self> {
        let path = history_path(project_dir, project_name);
        let contents = match std::fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut entries = Vec::new();
        for (index, line) in contents.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let entry: ChangeEntry = serde_json::from_str(line).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("line {} is not a valid change entry ({e})", index + 1),
                )
            })?;
            entries.push(entry);
        }
        Ok(Self { entries })
    }

    pub fn entries(&self) -> &[ChangeEntry] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Drops every entry from `len` onward — used to roll back an in-memory `suppress`/
    /// `resolve_and_suppress`/`restore` when persisting its new entries to disk fails, so the
    /// screen's log never shows an effect that was never actually saved.
    pub fn truncate(&mut self, len: usize) {
        self.entries.truncate(len);
    }

    /// Appends a field-level edit and returns its 1-based ordinal ("change #N").
    pub fn record(&mut self, entry: ChangeEntry) -> u64 {
        self.entries.push(entry);
        self.entries.len() as u64
    }

    /// Change `id` (1-based), if it exists.
    pub fn entry(&self, id: u64) -> Option<&ChangeEntry> {
        id.checked_sub(1).and_then(|i| self.entries.get(i as usize))
    }

    /// Whether change `id` exists and is an edit that can be suppressed.
    pub fn is_suppressible(&self, id: u64) -> bool {
        self.entry(id).is_some_and(ChangeEntry::is_suppressible)
    }

    /// Whether change `id` is currently suppressed — derived from the latest `"suppression"`
    /// or `"restoration"` entry naming it, never a stored flag.
    pub fn is_suppressed(&self, id: u64) -> bool {
        self.entries
            .iter()
            .rev()
            .find_map(|e| match e.kind.as_str() {
                "suppression" if e.suppresses == Some(id) => Some(true),
                "restoration" if e.restores == Some(id) => Some(false),
                _ => None,
            })
            .unwrap_or(false)
    }

    /// The patch `id` currently references — the latest `"dependency_resolution"` entry for it
    /// if one exists, else the entry's own `patch_referenced`.
    pub fn effective_patch_referenced(&self, id: u64) -> Option<String> {
        if let Some(resolution) = self
            .entries
            .iter()
            .rfind(|e| e.kind == "dependency_resolution" && e.resolves == Some(id))
        {
            return resolution.patch_referenced.clone();
        }
        self.entry(id).and_then(|e| e.patch_referenced.clone())
    }

    /// Every live (non-suppressed) change whose effective reference points at the patch `id`
    /// defined (TOR-06-XJQfbcf).
    pub fn dependents_of(&self, id: u64) -> Vec<u64> {
        let Some(created) = self.entry(id).and_then(|e| e.patch_created.clone()) else {
            return Vec::new();
        };
        (1..=self.entries.len() as u64)
            .filter(|&other| other != id && !self.is_suppressed(other))
            .filter(|&other| {
                self.effective_patch_referenced(other).as_deref() == Some(created.as_str())
            })
            .collect()
    }

    /// The case's current field values: every field starts from the value it had before its
    /// first recorded edit (that edit's `old_value`), then every live (non-suppressed,
    /// non-meta) edit is replayed in order, last-writer-wins. Suppressing a change therefore
    /// rebuilds the case exactly as if that change had never been made — including returning a
    /// field to its original value when the suppressed change was its only edit.
    pub fn rebuild_full(&self) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for entry in self.entries.iter().filter(|e| e.is_suppressible()) {
            if let (Some(field), Some(old_value)) = (&entry.field, &entry.old_value) {
                map.entry(field.clone())
                    .or_insert_with(|| old_value.clone());
            }
        }
        for (idx, entry) in self.entries.iter().enumerate() {
            let id = idx as u64 + 1;
            if !entry.is_suppressible() || self.is_suppressed(id) {
                continue;
            }
            if let (Some(field), Some(new_value)) = (&entry.field, &entry.new_value) {
                map.insert(field.clone(), new_value.clone());
            }
        }
        map
    }

    /// Suppresses change `id` — rebuilding the case as if it had never been made — unless
    /// another live change depends on it, in which case this names the dependency and leaves
    /// the log untouched (TOR-06-iTPXv3J / TOR-06-XJQfbcf).
    pub fn suppress(&mut self, id: u64) -> Result<SuppressOutcome, DependencyConflict> {
        let dependents = self.dependents_of(id);
        if !dependents.is_empty() {
            return Err(DependencyConflict {
                suppressed_id: id,
                dependent_ids: dependents,
            });
        }
        let before = self.rebuild_full();
        Ok(self.push_suppression_entry(id, &before))
    }

    /// Applies a suppression after the user has resolved the named dependency conflict:
    /// every dependent's effective reference is cleared (consistent with #`id` going away),
    /// then `id` is suppressed (TOR-06-yOALijI).
    pub fn resolve_and_suppress(&mut self, id: u64) -> SuppressOutcome {
        let before = self.rebuild_full();
        for dependent in self.dependents_of(id) {
            self.entries.push(ChangeEntry {
                timestamp: now_rfc3339(),
                kind: "dependency_resolution".to_string(),
                description: format!(
                    "Change #{dependent} updated to resolve its dependency on change #{id}"
                ),
                resolves: Some(dependent),
                patch_referenced: None,
                ..Default::default()
            });
        }
        self.push_suppression_entry(id, &before)
    }

    /// Appends the suppression entry itself — a new change-history entry recording the
    /// suppression (TOR-06-gIrS165) — then computes the diff against the state before it.
    fn push_suppression_entry(
        &mut self,
        id: u64,
        before: &BTreeMap<String, String>,
    ) -> SuppressOutcome {
        let original_field = self
            .entry(id)
            .and_then(|e| e.field.clone())
            .unwrap_or_else(|| format!("change #{id}"));
        self.entries.push(ChangeEntry {
            timestamp: now_rfc3339(),
            kind: "suppression".to_string(),
            description: format!("Suppression of change #{id}"),
            suppresses: Some(id),
            field: Some(format!("change #{id}")),
            old_value: Some(original_field),
            new_value: Some("suppressed".to_string()),
            ..Default::default()
        });
        outcome(id, before, &self.rebuild_full())
    }

    /// Brings a suppressed change back (the undo of a suppression): appends a `"restoration"`
    /// entry naming it and returns the diff of the rebuilt case. `None` when `id` is not
    /// currently suppressed — nothing is appended then.
    pub fn restore(&mut self, id: u64) -> Option<SuppressOutcome> {
        if !self.is_suppressed(id) {
            return None;
        }
        let before = self.rebuild_full();
        let original_field = self
            .entry(id)
            .and_then(|e| e.field.clone())
            .unwrap_or_else(|| format!("change #{id}"));
        self.entries.push(ChangeEntry {
            timestamp: now_rfc3339(),
            kind: "restoration".to_string(),
            description: format!("Restoration of change #{id}"),
            restores: Some(id),
            field: Some(format!("change #{id}")),
            old_value: Some(original_field),
            new_value: Some("restored".to_string()),
            ..Default::default()
        });
        Some(outcome(id, &before, &self.rebuild_full()))
    }

    /// Appends every entry from index `start` onward to disk all-or-nothing (see
    /// [`append_entries`]) — used after `suppress`/`resolve_and_suppress`/`restore` push new
    /// entries that must be persisted.
    pub fn persist_from(
        &self,
        project_dir: &Path,
        project_name: &str,
        start: usize,
    ) -> io::Result<()> {
        append_entries(project_dir, project_name, &self.entries[start..])
    }
}

fn outcome(
    id: u64,
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> SuppressOutcome {
    let changed_fields = diff(before, after);
    let changes = changed_fields
        .iter()
        .map(|field| FieldChange {
            field: field.clone(),
            before: before.get(field).cloned(),
            after: after.get(field).cloned(),
        })
        .collect();
    SuppressOutcome {
        suppressed_id: id,
        changed_fields,
        changes,
    }
}

/// The field names whose values differ between two replayed states, sorted.
pub fn diff(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>) -> Vec<String> {
    let mut changed: Vec<String> = before
        .keys()
        .chain(after.keys())
        .filter(|field| before.get(*field) != after.get(*field))
        .cloned()
        .collect();
    changed.sort();
    changed.dedup();
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_civil_from_days_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
    }

    #[test]
    fn test_now_rfc3339_has_expected_shape() {
        let ts = now_rfc3339();
        assert_eq!(ts.len(), "2024-01-01T00:00:00Z".len());
        assert!(ts.ends_with('Z'));
    }

    fn timed(kind: &str, field: &str, new: &str, timestamp: &str) -> ChangeEntry {
        ChangeEntry {
            timestamp: timestamp.to_string(),
            kind: kind.to_string(),
            description: format!("{field}: → {new}"),
            field: Some(field.to_string()),
            new_value: Some(new.to_string()),
            ..ChangeEntry::default()
        }
    }

    /// The project's save stamp, as nanoseconds since the epoch, for `2026-11-23T10:00:30Z`.
    fn stamp_10_00_30() -> u64 {
        1_795_428_030_000_000_000
    }

    /// Issue #149 (#128 review): a crash between the history append and the project save leaves
    /// the log ahead of the project. Opening it notes exactly the entries of the project-edit
    /// kind recorded after the save — one recovery note, listing them — and leaves every other
    /// entry alone (suppressions refer to entries by position, so none is removed). A repeat open
    /// of the same state notes nothing again; a later crash is noted again.
    #[test]
    fn test_issue_149_note_unsaved_edits_marks_what_the_project_never_got() {
        assert_eq!(
            rfc3339_from_system_time(
                std::time::UNIX_EPOCH + std::time::Duration::from_nanos(stamp_10_00_30())
            ),
            "2026-11-23T10:00:30Z"
        );
        let dir = unique_dir("note-unsaved");
        std::fs::create_dir_all(&dir).unwrap();
        let name = "Crash Study";
        append_entries(
            &dir,
            name,
            &[
                timed(
                    "project_edit",
                    "Domain upstream (chords)",
                    "5",
                    "2026-11-23T10:00:10Z",
                ),
                // Same second as the save: taken as saved.
                timed("project_edit", "Core count", "4", "2026-11-23T10:00:30Z"),
                // After the save, but a Case Setup edit: its history is written after its save.
                timed(
                    FIELD_EDIT_KIND,
                    "Inlet velocity (m/s)",
                    "9",
                    "2026-11-23T10:00:41Z",
                ),
                // The crash: written to the log, never saved.
                timed(
                    "project_edit",
                    "Domain downstream (chords)",
                    "30",
                    "2026-11-23T10:00:40Z",
                ),
                timed(
                    "project_edit",
                    "Material point",
                    "(1, 0, 0)",
                    "2026-11-23T10:00:44Z",
                ),
            ],
        )
        .unwrap();
        let before = ChangeLog::load(&dir, name).unwrap();

        assert_eq!(
            note_unsaved_edits(&dir, name, stamp_10_00_30(), "project_edit").unwrap(),
            2
        );
        let log = ChangeLog::load(&dir, name).unwrap();
        assert_eq!(log.entries().len(), before.entries().len() + 1);
        assert_eq!(&log.entries()[..before.entries().len()], before.entries());
        let note = log.entries().last().unwrap();
        assert_eq!(note.kind, RECOVERY_NOTE_KIND);
        assert!(!note.is_suppressible());
        assert!(
            note.description.starts_with("2 edits recorded after the project was last saved (2026-11-23T10:00:30Z) are not in the project"),
            "{}",
            note.description
        );
        assert!(note.description.contains("Domain downstream (chords)"));
        assert!(note.description.contains("Material point"));
        assert!(
            !note.description.contains("Core count"),
            "saved in its own second"
        );

        // The same state opened again: nothing new to note.
        assert_eq!(
            note_unsaved_edits(&dir, name, stamp_10_00_30(), "project_edit").unwrap(),
            0
        );
        assert_eq!(
            ChangeLog::load(&dir, name).unwrap().entries().len(),
            log.entries().len()
        );

        // Another crash, later: noted once more, and only its own entry.
        append_entries(
            &dir,
            name,
            &[timed(
                "project_edit",
                "Core count",
                "8",
                "2026-11-23T10:05:00Z",
            )],
        )
        .unwrap();
        assert_eq!(
            note_unsaved_edits(
                &dir,
                name,
                stamp_10_00_30() + 60_000_000_000,
                "project_edit"
            )
            .unwrap(),
            1
        );
        let last = ChangeLog::load(&dir, name).unwrap();
        assert!(last
            .entries()
            .last()
            .unwrap()
            .description
            .starts_with("1 edit recorded"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #149: nothing to note for a project with no history, an all-saved one, or more than
    /// the list shows (the note names five and counts the rest).
    #[test]
    fn test_issue_149_note_unsaved_edits_edge_cases() {
        let dir = unique_dir("note-edges");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            note_unsaved_edits(&dir, "None", 1, "project_edit").unwrap(),
            0
        );
        assert!(
            !history_path(&dir, "None").exists(),
            "no log is made for nothing"
        );
        append_entries(
            &dir,
            "Saved",
            &[timed(
                "project_edit",
                "Core count",
                "4",
                "2026-11-23T09:00:00Z",
            )],
        )
        .unwrap();
        assert_eq!(
            note_unsaved_edits(&dir, "Saved", stamp_10_00_30(), "project_edit").unwrap(),
            0
        );
        let many: Vec<ChangeEntry> = (0..8)
            .map(|i| {
                timed(
                    "project_edit",
                    &format!("Field {i}"),
                    "1",
                    "2026-11-23T11:00:00Z",
                )
            })
            .collect();
        append_entries(&dir, "Many", &many).unwrap();
        assert_eq!(
            note_unsaved_edits(&dir, "Many", stamp_10_00_30(), "project_edit").unwrap(),
            8
        );
        let note = ChangeLog::load(&dir, "Many").unwrap();
        let note = note.entries().last().unwrap();
        assert!(note.description.contains("8 edits") && note.description.ends_with("and 3 more"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn unique_dir(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-change-history-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// Appending twice produces exactly two lines, each a round-trippable entry — a true
    /// append, never an overwrite.
    #[test]
    fn test_append_entry_is_additive() {
        let dir = unique_dir("append");
        std::fs::create_dir_all(&dir).unwrap();

        let entry = ChangeEntry {
            timestamp: now_rfc3339(),
            kind: "mesh_quality_override".to_string(),
            description: "test".to_string(),
            justification: Some("first".to_string()),
            ..Default::default()
        };
        append_entry(&dir, "demo", &entry).unwrap();
        let mut second = entry.clone();
        second.justification = Some("second".to_string());
        append_entry(&dir, "demo", &second).unwrap();

        let contents = std::fs::read_to_string(history_path(&dir, "demo")).unwrap();
        let lines: Vec<&str> = contents.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: ChangeEntry = serde_json::from_str(lines[0]).unwrap();
        let second_read: ChangeEntry = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(first.justification, Some("first".to_string()));
        assert_eq!(second_read.justification, Some("second".to_string()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A pre-notBBDU entry (only timestamp/kind/description/justification — no new fields)
    /// still parses: `ChangeEntry` is a strict superset of the old `ChangeLogEntry` schema.
    #[test]
    fn test_legacy_entry_without_new_fields_still_parses() {
        let legacy = r#"{"timestamp":"2026-01-01T00:00:00Z","kind":"mesh_quality_override","description":"Mesh quality gate overridden","justification":"ok"}"#;
        let entry: ChangeEntry = serde_json::from_str(legacy).unwrap();
        assert_eq!(entry.kind, "mesh_quality_override");
        assert_eq!(entry.field, None);
        assert_eq!(entry.suppresses, None);
    }

    /// TOR-06-euXu5ZG: 50 scripted edits are recorded in order, each with field/old/new/timestamp.
    #[test]
    fn test_tor_06_eu_xu5zg_records_fifty_edits_in_order_with_field_old_new_timestamp() {
        let mut log = ChangeLog::new();
        for i in 1..=50 {
            log.record(ChangeEntry::field_edit(
                format!("field_{i}"),
                format!("old_{i}"),
                format!("new_{i}"),
            ));
        }
        assert_eq!(log.len(), 50);
        for (idx, entry) in log.entries().iter().enumerate() {
            let i = idx + 1;
            assert_eq!(entry.field, Some(format!("field_{i}")));
            assert_eq!(entry.old_value, Some(format!("old_{i}")));
            assert_eq!(entry.new_value, Some(format!("new_{i}")));
            assert!(!entry.timestamp.is_empty());
        }
    }

    /// TOR-06-4WlJ8AX: a freshly loaded log for a case with zero recorded changes is empty.
    #[test]
    fn test_tor_06_4wl_j8ax_zero_recorded_changes_is_empty() {
        let dir = unique_dir("empty");
        let log = ChangeLog::load(&dir, "demo").unwrap();
        assert!(log.is_empty());
    }

    fn fifty_entries_no_dependency() -> ChangeLog {
        let mut log = ChangeLog::new();
        for i in 1..=50u32 {
            log.record(ChangeEntry::field_edit(
                format!("field_{i}"),
                format!("old_{i}"),
                format!("new_{i}"),
            ));
        }
        log
    }

    /// TOR-06-iTPXv3J: suppressing change #37 (no dependency) rebuilds the case as if it had
    /// never been made, and the diff lists exactly the fields that changed as a result.
    #[test]
    fn test_tor_06_i_tp_xv3j_suppress_with_no_dependency_rebuilds_and_diffs_exactly() {
        let mut log = fifty_entries_no_dependency();
        let outcome = log.suppress(37).expect("no dependency on #37");
        assert_eq!(outcome.suppressed_id, 37);
        assert_eq!(outcome.changed_fields, vec!["field_37".to_string()]);
        assert!(log.is_suppressed(37));
        assert_eq!(
            outcome.changes,
            vec![FieldChange {
                field: "field_37".to_string(),
                before: Some("new_37".to_string()),
                after: Some("old_37".to_string()),
            }]
        );
        let rebuilt = log.rebuild_full();
        assert_eq!(
            rebuilt.get("field_37").map(String::as_str),
            Some("old_37"),
            "as if #37 never happened: the field keeps its pre-edit value"
        );
    }

    /// A field edited by an earlier and a later change keeps the later value when the earlier
    /// one is suppressed (last-writer-wins replay), and suppressing the later one falls back to
    /// the earlier one's value — never to a default.
    #[test]
    fn test_rebuild_replays_last_writer_wins_around_a_suppressed_change() {
        let mut log = ChangeLog::new();
        log.record(ChangeEntry::field_edit("U", "", "10"));
        log.record(ChangeEntry::field_edit("U", "10", "20"));
        log.record(ChangeEntry::field_edit("U", "20", "30"));
        let outcome = log.suppress(2).unwrap();
        assert!(outcome.changes.is_empty(), "#3 still sets U to 30");
        let outcome = log.suppress(3).unwrap();
        assert_eq!(outcome.changed_fields, vec!["U".to_string()]);
        assert_eq!(log.rebuild_full().get("U").map(String::as_str), Some("10"));
    }

    /// Restoring a suppressed change is itself an appended entry and brings the value back;
    /// a change that is not suppressed cannot be restored.
    #[test]
    fn test_restore_unsuppresses_with_new_entry_and_diff() {
        let mut log = fifty_entries_no_dependency();
        assert_eq!(log.restore(37), None, "nothing to restore yet");
        log.suppress(37).unwrap();
        let len = log.len();
        let outcome = log.restore(37).expect("restorable");
        assert_eq!(log.len(), len + 1);
        assert!(!log.is_suppressed(37));
        assert_eq!(log.entries().last().unwrap().kind, "restoration");
        assert_eq!(log.entries().last().unwrap().restores, Some(37));
        assert_eq!(
            outcome.changes,
            vec![FieldChange {
                field: "field_37".to_string(),
                before: Some("old_37".to_string()),
                after: Some("new_37".to_string()),
            }]
        );
        // Suppressing again after a restore works.
        log.suppress(37).unwrap();
        assert!(log.is_suppressed(37));
    }

    /// Only field edits are suppressible; a legacy mesh-quality override and meta entries are
    /// not.
    #[test]
    fn test_only_field_edits_are_suppressible() {
        let mut log = ChangeLog::new();
        log.record(ChangeEntry {
            timestamp: now_rfc3339(),
            kind: "mesh_quality_override".to_string(),
            description: "Mesh quality gate overridden".to_string(),
            ..Default::default()
        });
        log.record(ChangeEntry::field_edit("U", "1", "2"));
        log.suppress(2).unwrap();
        assert!(!log.is_suppressible(1));
        assert!(log.is_suppressible(2));
        assert!(!log.is_suppressible(3), "the suppression entry itself");
    }

    /// A line that fails to parse is reported with its line number.
    #[test]
    fn test_load_error_names_the_line() {
        let dir = unique_dir("bad-line");
        std::fs::create_dir_all(&dir).unwrap();
        append_entry(&dir, "demo", &ChangeEntry::field_edit("U", "1", "2")).unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(history_path(&dir, "demo"))
            .unwrap()
            .write_all(b"not json\n")
            .unwrap();
        let error = ChangeLog::load(&dir, "demo").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error
            .to_string()
            .starts_with("line 2 is not a valid change entry"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A multi-entry append that cannot be written leaves the file exactly as it was.
    #[test]
    fn test_append_entries_failure_leaves_file_untouched() {
        let dir = unique_dir("append-fail");
        // No directory: the open fails before anything is written.
        let entries = vec![
            ChangeEntry::field_edit("U", "1", "2"),
            ChangeEntry::field_edit("p", "0", "1"),
        ];
        assert!(append_entries(&dir, "demo", &entries).is_err());
        assert!(!history_path(&dir, "demo").exists());

        std::fs::create_dir_all(&dir).unwrap();
        append_entries(&dir, "demo", &entries).unwrap();
        let reloaded = ChangeLog::load(&dir, "demo").unwrap();
        assert_eq!(reloaded.entries(), &entries[..]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-06-XJQfbcf: change #41 references a patch created by change #37 — suppressing #37
    /// is blocked and names #41 as the dependent.
    #[test]
    fn test_tor_06_xj_qfbcf_suppress_blocked_names_dependent_change() {
        let mut log = ChangeLog::new();
        for i in 1..=50u32 {
            if i == 37 {
                log.record(ChangeEntry::field_edit_creating_patch(
                    "Inlet BC (wing)",
                    "15 m/s",
                    "20 m/s",
                    "farfield",
                ));
            } else if i == 41 {
                log.record(ChangeEntry::field_edit_referencing_patch(
                    "Outlet BC (farfield)",
                    "0 Pa",
                    "101325 Pa",
                    "farfield",
                ));
            } else {
                log.record(ChangeEntry::field_edit(
                    format!("field_{i}"),
                    format!("old_{i}"),
                    format!("new_{i}"),
                ));
            }
        }

        let conflict = log.suppress(37).expect_err("#41 depends on #37");
        assert_eq!(conflict.suppressed_id, 37);
        assert_eq!(conflict.dependent_ids, vec![41]);
        assert!(!log.is_suppressed(37), "suppression must not proceed");
    }

    fn fifty_with_dependency_37_41() -> ChangeLog {
        let mut log = ChangeLog::new();
        for i in 1..=50u32 {
            if i == 37 {
                log.record(ChangeEntry::field_edit_creating_patch(
                    "Inlet BC (wing)",
                    "15 m/s",
                    "20 m/s",
                    "farfield",
                ));
            } else if i == 41 {
                log.record(ChangeEntry::field_edit_referencing_patch(
                    "Outlet BC (farfield)",
                    "0 Pa",
                    "101325 Pa",
                    "farfield",
                ));
            } else {
                log.record(ChangeEntry::field_edit(
                    format!("field_{i}"),
                    format!("old_{i}"),
                    format!("new_{i}"),
                ));
            }
        }
        log
    }

    /// TOR-06-yOALijI: resolving the dependency-conflict dialog for change #37 suppresses it
    /// and updates change #41 consistently with the resolution.
    #[test]
    fn test_tor_06_yo_al_ij_i_resolve_and_suppress_updates_dependent_consistently() {
        let mut log = fifty_with_dependency_37_41();
        log.resolve_and_suppress(37);

        assert!(log.is_suppressed(37));
        assert_eq!(
            log.effective_patch_referenced(41),
            None,
            "#41's reference to the now-suppressed #37 must be cleared"
        );
        // Re-checking is now safe: #41 is no longer a dependent of #37.
        assert!(log.dependents_of(37).is_empty());
    }

    /// TOR-06-gIrS165: the suppression itself is recorded as a new change-history entry.
    #[test]
    fn test_tor_06_g_ir_s165_suppression_recorded_as_new_entry() {
        let mut log = fifty_entries_no_dependency();
        let len_before = log.len();
        log.suppress(37).unwrap();

        assert_eq!(log.len(), len_before + 1, "one new entry appended");
        let new_entry = log.entries().last().unwrap();
        assert_eq!(new_entry.kind, "suppression");
        assert_eq!(new_entry.suppresses, Some(37));
        assert!(new_entry.description.contains("#37"));
    }

    #[test]
    fn test_persist_from_appends_only_new_entries() {
        let dir = unique_dir("persist");
        std::fs::create_dir_all(&dir).unwrap();
        let mut log = fifty_entries_no_dependency();
        log.persist_from(&dir, "demo", 0).unwrap();
        let start = log.len();
        log.suppress(37).unwrap();
        log.persist_from(&dir, "demo", start).unwrap();

        let reloaded = ChangeLog::load(&dir, "demo").unwrap();
        assert_eq!(reloaded.len(), 51);
        assert!(reloaded.is_suppressed(37));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #149 review: a project saved ahead of its history leaves a marker naming the entries
    /// the history is missing; the next open writes them, adds a recovery note, and removes the
    /// marker. A marker that could not be applied (an unwritable log) stays for the next try, and
    /// entries a failed earlier try already wrote are not written twice.
    #[test]
    fn test_issue_149_a_behind_marker_catches_the_history_up_once() {
        let dir = unique_dir("behind-marker");
        std::fs::create_dir_all(&dir).unwrap();
        let name = "Behind Study";
        assert!(read_behind_marker(&dir, name).unwrap().is_none());
        assert!(reconcile_behind_marker(&dir, name).unwrap().is_empty());
        clear_behind_marker(&dir, name).unwrap();

        let missing = [
            timed("project_edit", "Core count", "4", "2026-11-23T10:00:10Z"),
            timed(
                "field_edit",
                "Inlet velocity (m/s)",
                "30",
                "2026-11-23T10:00:20Z",
            ),
        ];
        write_behind_marker(&dir, name, &missing).unwrap();
        assert_eq!(read_behind_marker(&dir, name).unwrap().unwrap(), missing);

        // The log cannot be written: the marker stays and the error is reported.
        std::fs::create_dir(history_path(&dir, name)).unwrap();
        assert!(reconcile_behind_marker(&dir, name).is_err());
        assert!(behind_marker_path(&dir, name).exists());
        std::fs::remove_dir(history_path(&dir, name)).unwrap();

        // One of the two got in before an earlier try failed: it is not written again.
        append_entries(&dir, name, &missing[..1]).unwrap();
        let named = reconcile_behind_marker(&dir, name).unwrap();
        assert_eq!(named.len(), 2, "both are named to the user");
        assert!(!behind_marker_path(&dir, name).exists());
        let log = ChangeLog::load(&dir, name).unwrap();
        let kinds: Vec<&str> = log.entries().iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["project_edit", "field_edit", RECOVERY_NOTE_KIND]);
        assert!(log.entries()[2]
            .description
            .contains("1 edit above was saved"));

        // Nothing is left to do the next time.
        assert!(reconcile_behind_marker(&dir, name).unwrap().is_empty());
        assert_eq!(ChangeLog::load(&dir, name).unwrap().len(), 3);

        // A marker that cannot be read is an error, never "nothing missing".
        std::fs::write(behind_marker_path(&dir, name), "not json").unwrap();
        assert!(read_behind_marker(&dir, name).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #149 round 2: writing a marker adds to the one already there (each entry once, the
    /// earlier ones first); a marker that cannot be read is kept aside, never overwritten.
    #[test]
    fn test_issue_149_a_new_behind_marker_keeps_the_earlier_ones_entries() {
        let dir = unique_dir("marker-merge");
        std::fs::create_dir_all(&dir).unwrap();
        let name = "Merge Study";
        let e = |n: &str, at: &str| timed("project_edit", "Core count", n, at);
        let first = [
            e("1", "2026-11-23T10:00:01Z"),
            e("2", "2026-11-23T10:00:02Z"),
        ];
        write_behind_marker(&dir, name, &first).unwrap();
        let second = [
            e("2", "2026-11-23T10:00:02Z"),
            e("3", "2026-11-23T10:00:03Z"),
        ];
        write_behind_marker(&dir, name, &second).unwrap();
        let all = read_behind_marker(&dir, name).unwrap().unwrap();
        let news: Vec<_> = all.iter().filter_map(|x| x.new_value.as_deref()).collect();
        assert_eq!(news, ["1", "2", "3"], "earlier first, each once");

        assert_eq!(
            write_behind_marker(&dir, name, &second).unwrap(),
            None,
            "nothing was set aside"
        );

        // An unreadable marker is kept aside and named — and a second one, later, does not
        // replace the first: it takes the next free name.
        let marker = behind_marker_path(&dir, name);
        let aside_of = |suffix: &str| {
            let mut aside = marker.clone().into_os_string();
            aside.push(suffix);
            std::path::PathBuf::from(aside)
        };
        std::fs::write(&marker, "garbage one").unwrap();
        let first_aside = write_behind_marker(&dir, name, &second).unwrap();
        assert_eq!(first_aside, Some(aside_of(".unreadable")));
        assert_eq!(read_behind_marker(&dir, name).unwrap().unwrap().len(), 2);
        std::fs::write(&marker, "garbage two").unwrap();
        let second_aside = write_behind_marker(&dir, name, &second).unwrap();
        assert_eq!(second_aside, Some(aside_of(".unreadable.2")));
        std::fs::write(&marker, "garbage three").unwrap();
        assert_eq!(
            write_behind_marker(&dir, name, &second).unwrap(),
            Some(aside_of(".unreadable.3"))
        );
        assert_eq!(
            std::fs::read_to_string(aside_of(".unreadable")).unwrap(),
            "garbage one"
        );
        assert_eq!(
            std::fs::read_to_string(aside_of(".unreadable.2")).unwrap(),
            "garbage two"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
