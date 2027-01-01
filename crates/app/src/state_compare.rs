//! PHY-40: compare any two history states or any two runs, side by side.
//!
//! Two history states are compared through the case inputs the project's snapshot store keeps
//! for each change (`entries/<n>.json`): every setting that differs is one row with the dotted
//! name of the setting and its value in each state. Two runs are compared through the input
//! files each run stored when it started (PHY-39): every file that was added, removed or
//! changed is one row, and a changed text file lists its changed lines side by side.
//!
//! The rows are built from the stored files only, so the same two states give the same rows
//! whichever way the project was reached.

use crate::case_snapshots::{diff_ops, Snapshotter};
use project_store::snapshots::SnapshotStore;
use run_control::run_inputs::{self, RunInputs};
use serde_json::Value;
use std::io;

/// The most rows of lines listed for one changed file.
pub const MAX_LINE_ROWS: usize = 400;
/// A file longer than this many lines is reported as changed without a line comparison.
const MAX_COMPARED_LINES: usize = 3000;

/// One setting that two states hold differently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SideBySide {
    /// The dotted name of the setting; a name ending `.*` is a list or group replaced as a
    /// whole.
    pub path: String,
    pub left: String,
    pub right: String,
}

/// The settings two case-input documents hold differently.
pub fn compare_states(left: &Value, right: &Value) -> Vec<SideBySide> {
    let mut ops = Vec::new();
    diff_ops("", left, right, &mut ops);
    ops.into_iter()
        .map(|op| SideBySide {
            path: op.path,
            left: show(&op.old),
            right: show(&op.new),
        })
        .collect()
}

/// The settings that differ between the cases stored after change `a` and after change `b`
/// (the snapshot numbers the history entries name).
pub fn compare_snapshots(snap: &Snapshotter, a: u64, b: u64) -> io::Result<Vec<SideBySide>> {
    Ok(compare_states(&snap.state_of(a)?, &snap.state_of(b)?))
}

fn show(v: &Value) -> String {
    match v {
        Value::Null => ui_text::tr!("state_compare.not_set").to_string(),
        Value::String(s) => truncate(s),
        other => truncate(&other.to_string()),
    }
}

fn truncate(s: &str) -> String {
    const MAX: usize = 80;
    if s.chars().count() > MAX {
        let cut: String = s.chars().take(MAX).collect();
        format!("{cut}…")
    } else {
        s.to_string()
    }
}

/// How an input file differs between two runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileChange {
    /// Only the second run has the file.
    Added,
    /// Only the first run has the file.
    Removed,
    Changed,
}

impl FileChange {
    pub fn label(self) -> &'static str {
        match self {
            FileChange::Added => ui_text::tr!("state_compare.only_in_the_second_run"),
            FileChange::Removed => ui_text::tr!("state_compare.only_in_the_first_run"),
            FileChange::Changed => ui_text::tr!("state_compare.differs"),
        }
    }
}

/// One pair of lines of a changed file (`None`: the line is not in that run's file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineRow {
    pub left: Option<String>,
    pub right: Option<String>,
}

/// One input file two runs hold differently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub path: String,
    pub change: FileChange,
    /// The changed lines side by side; empty for a file that is not text or too long to compare.
    pub lines: Vec<LineRow>,
    /// Set when `lines` was cut at [`MAX_LINE_ROWS`] or the file was not compared by line.
    pub note: Option<String>,
}

/// The input files two runs hold differently, with the changed lines of each text file.
pub fn compare_runs(
    store: &SnapshotStore,
    a: &RunInputs,
    b: &RunInputs,
) -> Result<Vec<FileRow>, String> {
    let differences = run_inputs::compare(store, a, b)?;
    let mut rows = Vec::new();
    for d in differences {
        let change = match (&d.left, &d.right) {
            (Some(_), Some(_)) => FileChange::Changed,
            (None, _) => FileChange::Added,
            (_, None) => FileChange::Removed,
        };
        let read = |hash: &Option<String>| -> Result<Option<Vec<u8>>, String> {
            match hash {
                None => Ok(None),
                Some(h) => store.get_object(h).map(Some).map_err(|e| {
                    ui_text::tr!(
                        "state_compare.could_not_be_read_from_the",
                        path = d.path,
                        e = e
                    )
                }),
            }
        };
        let (left, right) = (read(&d.left)?, read(&d.right)?);
        let text = |bytes: &Option<Vec<u8>>| -> Option<Option<String>> {
            match bytes {
                None => Some(None),
                Some(b) => String::from_utf8(b.clone()).ok().map(Some),
            }
        };
        let (lines, note) = match (text(&left), text(&right)) {
            (Some(l), Some(r)) => {
                let (l, r) = (l.unwrap_or_default(), r.unwrap_or_default());
                match line_rows(&l, &r) {
                    Some(mut rows) => {
                        let note = (rows.len() > MAX_LINE_ROWS).then(|| {
                            ui_text::tr!(
                                "state_compare.only_the_first_of_changed_lines",
                                MAX_LINE_ROWS = MAX_LINE_ROWS,
                                rows = rows.len()
                            )
                        });
                        rows.truncate(MAX_LINE_ROWS);
                        (rows, note)
                    }
                    None => (
                        Vec::new(),
                        Some(ui_text::tr!("state_compare.the_file_is_too_long_to").to_string()),
                    ),
                }
            }
            _ => (
                Vec::new(),
                Some(ui_text::tr!("state_compare.the_file_is_not_text_so").to_string()),
            ),
        };
        rows.push(FileRow {
            path: d.path,
            change,
            lines,
            note,
        });
    }
    Ok(rows)
}

/// The lines two texts hold differently, side by side: lines both have are left out, a line
/// changed in place shows both versions on one row, a line only one text has shows an empty
/// side. `None` when a text is too long to compare.
pub fn line_rows(left: &str, right: &str) -> Option<Vec<LineRow>> {
    let a: Vec<&str> = left.lines().collect();
    let b: Vec<&str> = right.lines().collect();
    if a.len() > MAX_COMPARED_LINES || b.len() > MAX_COMPARED_LINES {
        return None;
    }
    // Longest common subsequence of lines.
    let (n, m) = (a.len(), b.len());
    let mut table = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[at(i, j)] = if a[i] == b[j] {
                table[at(i + 1, j + 1)] + 1
            } else {
                table[at(i + 1, j)].max(table[at(i, j + 1)])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut removed: Vec<&str> = Vec::new();
    let mut added: Vec<&str> = Vec::new();
    let mut rows = Vec::new();
    let flush = |removed: &mut Vec<&str>, added: &mut Vec<&str>, rows: &mut Vec<LineRow>| {
        for k in 0..removed.len().max(added.len()) {
            rows.push(LineRow {
                left: removed.get(k).map(|s| s.to_string()),
                right: added.get(k).map(|s| s.to_string()),
            });
        }
        removed.clear();
        added.clear();
    };
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            flush(&mut removed, &mut added, &mut rows);
            i += 1;
            j += 1;
        } else if j >= m || (i < n && table[at(i + 1, j)] >= table[at(i, j + 1)]) {
            removed.push(a[i]);
            i += 1;
        } else {
            added.push(b[j]);
            j += 1;
        }
    }
    flush(&mut removed, &mut added, &mut rows);
    Some(rows)
}

#[cfg(test)]
mod tests;
