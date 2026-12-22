use super::*;
use crate::project_state::ProjectState;
use change_history::ChangeLog;
use geometry::domain::RefinementBox;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn dir(label: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "orion-phy40-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Records `edit` as one change the way the app does; returns the entry's snapshot number.
fn record(
    snap: &mut Snapshotter,
    log: &mut ChangeLog,
    state: &mut ProjectState,
    edit: impl FnOnce(&mut ProjectState),
) -> u64 {
    let before = state.clone();
    edit(state);
    let mut entries = crate::state_history::changes(&before, state, "2026-01-01T00:00:00Z");
    assert_eq!(entries.len(), 1, "{entries:?}");
    let first = log.len() as u64 + 1;
    snap.assign_project_edits(first, &before, state, &mut entries)
        .unwrap();
    let id = log.record(entries.remove(0));
    crate::case_snapshots::snapshot_number(log.entry(id).unwrap().snapshot.as_deref().unwrap())
        .unwrap()
}

/// Every leaf of a JSON document by dotted path (a list item by its index; an empty list or
/// group is a leaf of its own), found without the application's own comparison.
fn leaves(prefix: &str, v: &Value, out: &mut BTreeMap<String, Value>) {
    let join = |k: &str| {
        if prefix.is_empty() {
            k.to_string()
        } else {
            format!("{prefix}.{k}")
        }
    };
    match v {
        Value::Object(m) if !m.is_empty() => {
            for (k, x) in m {
                leaves(&join(k), x, out);
            }
        }
        Value::Array(a) if !a.is_empty() => {
            for (i, x) in a.iter().enumerate() {
                leaves(&join(&i.to_string()), x, out);
            }
        }
        other => {
            out.insert(prefix.to_string(), other.clone());
        }
    }
}

/// The file-level comparison: the two stored snapshot FILES (`entries/<n>.json`) read as text,
/// and every leaf of their case inputs whose value is not the same in both.
fn changed_leaves_by_file(store_root: &Path, a: u64, b: u64) -> Vec<String> {
    let read = |n: u64| -> BTreeMap<String, Value> {
        let text =
            std::fs::read_to_string(store_root.join("entries").join(format!("{n}.json"))).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        let mut out = BTreeMap::new();
        leaves("", &doc["state"], &mut out);
        out
    };
    let (x, y) = (read(a), read(b));
    let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| x.get(*k) != y.get(*k))
        .cloned()
        .collect()
}

fn covers(row: &str, leaf: &str) -> bool {
    match row.strip_suffix(".*") {
        Some(prefix) => leaf == prefix || leaf.starts_with(&format!("{prefix}.")),
        None => leaf == row,
    }
}

fn ten_changes(snap: &mut Snapshotter, log: &mut ChangeLog) -> Vec<u64> {
    let mut state = ProjectState::default();
    let mut n = Vec::new();
    n.push(record(snap, log, &mut state, |s| {
        s.mesh.mesh_settings.layers.n_surface_layers = 4
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.geometry.domain.upstream_chords = 6.0
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.geometry.material_point = [1.0, 2.0, 3.0]
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.mesh.mesh_settings.base_cell_size = Some(0.4)
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.geometry.domain.downstream_chords = 33.0
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.mesh.mesh_settings.layers.expansion_ratio = 1.4
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.geometry.domain.upstream_chords = 9.0
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.geometry.refinement_boxes.push(RefinementBox {
            center: [0.0; 3],
            half_extents: [1.0; 3],
        })
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.mesh.mesh_settings.layers.min_thickness = 0.2
    }));
    n.push(record(snap, log, &mut state, |s| {
        s.geometry.material_point = [4.0, 5.0, 6.0]
    }));
    n
}

/// PHY-40.1: between any two history states, the settings the comparison lists are exactly the
/// ones a comparison of the two stored snapshot files finds changed.
#[test]
fn test_phy_40_state_comparison_lists_exactly_the_fields_a_file_comparison_finds() {
    let project = dir("states");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let n = ten_changes(&mut snap, &mut log);
    let root = snap.store().root().to_path_buf();
    let mut compared = 0;
    for (i, &a) in n.iter().enumerate() {
        for &b in &n[i..] {
            let rows = compare_snapshots(&snap, a, b).unwrap();
            let by_file = changed_leaves_by_file(&root, a, b);
            // Every changed field is listed, by exactly one row ...
            for leaf in &by_file {
                let hits = rows.iter().filter(|r| covers(&r.path, leaf)).count();
                assert_eq!(hits, 1, "{leaf} between {a} and {b}: {rows:?}");
            }
            // ... and no row lists a field that did not change.
            for row in &rows {
                assert!(
                    by_file.iter().any(|l| covers(&row.path, l)),
                    "{} listed between {a} and {b} but the files agree",
                    row.path
                );
            }
            assert_eq!(rows.is_empty(), by_file.is_empty());
            compared += 1;
        }
    }
    assert_eq!(compared, 55);
}

#[test]
fn test_phy_40_a_row_shows_the_value_in_each_state() {
    let project = dir("values");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let n = ten_changes(&mut snap, &mut log);
    // Change 2 set upstream to 6, change 7 to 9; change 5 set downstream (in neither).
    let rows = compare_snapshots(&snap, n[1], n[6]).unwrap();
    let upstream = rows
        .iter()
        .find(|r| r.path == "geometry.domain.upstream_chords")
        .unwrap();
    assert_eq!(
        (upstream.left.as_str(), upstream.right.as_str()),
        ("6.0", "9.0")
    );
    // The order of the two states only swaps the sides.
    let back = compare_snapshots(&snap, n[6], n[1]).unwrap();
    let swapped: Vec<SideBySide> = rows
        .iter()
        .map(|r| SideBySide {
            path: r.path.clone(),
            left: r.right.clone(),
            right: r.left.clone(),
        })
        .collect();
    assert_eq!(back, swapped);
    // A state compared with itself differs in nothing.
    assert!(compare_snapshots(&snap, n[3], n[3]).unwrap().is_empty());
    // A missing snapshot is an error, not an empty comparison.
    assert!(compare_snapshots(&snap, n[0], 999).is_err());
}

#[test]
fn test_phy_40_line_rows_pair_changed_lines_and_leave_equal_lines_out() {
    let rows = line_rows("a\nb\nc\nd\n", "a\nB\nc\nd\ne\n").unwrap();
    assert_eq!(
        rows,
        vec![
            LineRow {
                left: Some("b".into()),
                right: Some("B".into())
            },
            LineRow {
                left: None,
                right: Some("e".into())
            },
        ]
    );
    assert!(line_rows("same\n", "same\n").unwrap().is_empty());
    let removed = line_rows("x\ny\n", "x\n").unwrap();
    assert_eq!(
        removed,
        vec![LineRow {
            left: Some("y".into()),
            right: None
        }]
    );
    let long = "line\n".repeat(MAX_COMPARED_LINES + 1);
    assert!(line_rows(&long, "x").is_none());
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// PHY-40: two runs' differences are the input files that differ, with their changed lines.
#[test]
fn test_phy_40_run_comparison_lists_the_files_and_lines_that_differ() {
    let project = dir("runs");
    let case = project.join("wing.case");
    write(
        &case.join("system/controlDict"),
        b"endTime 100;\nwriteInterval 10;\n",
    );
    write(&case.join("system/fvSchemes"), b"div upwind;\n");
    write(
        &case.join("constant/polyMesh/points"),
        &[0u8, 159, 146, 150],
    );
    write(&case.join("0/U"), b"internalField uniform (40 0 0);\n");
    let store = SnapshotStore::open(&project, "wing").unwrap();
    let first = run_inputs::capture(&store, &case, Some(1)).unwrap();

    write(
        &case.join("system/controlDict"),
        b"endTime 200;\nwriteInterval 10;\n",
    );
    write(
        &case.join("constant/polyMesh/points"),
        &[0u8, 159, 146, 151],
    );
    std::fs::remove_file(case.join("system/fvSchemes")).unwrap();
    write(&case.join("system/fvModels"), b"momentumSource;\n");
    let second = run_inputs::capture(&store, &case, Some(2)).unwrap();

    let rows = compare_runs(&store, &first, &second).unwrap();
    let listed: Vec<(&str, FileChange)> =
        rows.iter().map(|r| (r.path.as_str(), r.change)).collect();
    assert_eq!(
        listed,
        vec![
            ("constant/polyMesh/points", FileChange::Changed),
            ("system/controlDict", FileChange::Changed),
            ("system/fvModels", FileChange::Added),
            ("system/fvSchemes", FileChange::Removed),
        ]
    );
    // The mesh file is not text: listed, not compared line by line.
    assert!(rows[0].lines.is_empty() && rows[0].note.is_some());
    // The control dictionary shows the one changed line in both runs.
    assert_eq!(
        rows[1].lines,
        vec![LineRow {
            left: Some("endTime 100;".into()),
            right: Some("endTime 200;".into())
        }]
    );
    assert_eq!(rows[2].lines[0].left, None);
    assert_eq!(rows[3].lines[0].right, None);
    // The same run compared with itself differs in nothing.
    assert!(compare_runs(&store, &second, &second).unwrap().is_empty());
}

#[test]
fn test_phy_40_compare_states_names_whole_list_changes() {
    let rows = compare_states(
        &json!({"l": [1, 2], "x": null}),
        &json!({"l": [1], "x": "v"}),
    );
    assert_eq!(
        rows,
        vec![
            SideBySide {
                path: "l.*".into(),
                left: "[1,2]".into(),
                right: "[1]".into()
            },
            SideBySide {
                path: "x".into(),
                left: "(not set)".into(),
                right: "v".into()
            },
        ]
    );
}
