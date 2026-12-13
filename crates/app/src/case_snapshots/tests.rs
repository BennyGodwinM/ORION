use super::*;
use change_history::ChangeLog;
use geometry::domain::RefinementBox;

fn dir(label: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "orion-casesnap-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn case_snapshots_number(log: &ChangeLog, id: u64) -> u64 {
    snapshot_number(log.entry(id).unwrap().snapshot.as_deref().unwrap()).unwrap()
}

fn mesh(n: usize) -> Arc<TriangleMesh> {
    Arc::new(TriangleMesh {
        vertices: (0..n * 3).map(|i| [i as f32, 0.5, 0.25]).collect(),
        triangles: (0..n as u32)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect(),
    })
}

/// Records `edit` as one change the way the app does and returns the entry's ordinal.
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
    log.record(entries.remove(0))
}

#[test]
fn test_the_surface_round_trips_through_its_stored_bytes() {
    let m = mesh(5);
    assert_eq!(decode_mesh(&encode_mesh(&m)).unwrap(), *m);
    assert!(decode_mesh(b"nope").is_err());
    let mut bytes = encode_mesh(&m);
    bytes.pop();
    assert!(decode_mesh(&bytes).is_err());
}

#[test]
fn test_diff_ops_name_parts_and_replace_lists_of_another_length_whole() {
    let a = json!({"d": {"x": 1, "y": 2}, "l": [1, 2], "m": [1]});
    let b = json!({"d": {"x": 1, "y": 3}, "l": [1, 5], "m": [1, 2]});
    let mut ops = Vec::new();
    diff_ops("", &a, &b, &mut ops);
    let paths: Vec<&str> = ops.iter().map(|o| o.path.as_str()).collect();
    assert_eq!(paths, vec!["d.y", "l.1", "m.*"]);
    let mut c = a.clone();
    for op in &ops {
        set_path(&mut c, &op.path, op.new.clone()).unwrap();
    }
    assert_eq!(c, b);
    for op in &ops {
        set_path(&mut c, &op.path, op.old.clone()).unwrap();
    }
    assert_eq!(c, a);
}

#[test]
fn test_tor_06_xnpqnir_every_change_has_a_plain_text_snapshot_with_no_absolute_path() {
    let project = dir("plain");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let mut state = ProjectState::default();
    for n in 1..=10 {
        record(&mut snap, &mut log, &mut state, |s| {
            s.geometry.domain.upstream_chords = 5.0 + f64::from(n)
        });
    }
    assert_eq!(snap.store().entry_count().unwrap(), 10);
    for n in 1..=10u64 {
        let path = snap
            .store()
            .root()
            .join("entries")
            .join(format!("{n}.json"));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(
            serde_json::from_str::<Value>(&text).is_ok(),
            "plain JSON text"
        );
        let project_text = project.to_string_lossy();
        assert!(!text.contains(project_text.as_ref()));
        assert!(
            !text.contains(":\\") && !text.contains("/home") && !text.contains("/tmp"),
            "{text}"
        );
    }
}

#[test]
fn test_tor_06_rqstdkm_the_surface_is_stored_once_for_ten_snapshots() {
    let project = dir("once");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let mut state = ProjectState::default();
    state.geometry.imported_mesh = Some(mesh(20_000));
    state.geometry.imported_file_name = Some("wing.stl".into());
    let mut sizes = Vec::new();
    for n in 1..=10 {
        record(&mut snap, &mut log, &mut state, |s| {
            s.geometry.domain.upstream_chords = 5.0 + f64::from(n)
        });
        sizes.push(snap.store().size_bytes().unwrap());
    }
    let objects = std::fs::read_dir(snap.store().root().join("objects"))
        .unwrap()
        .count();
    assert_eq!(objects, 1, "one copy of the surface, named by its hash");
    assert_eq!(snap.store().entry_count().unwrap(), 10);
    assert!(sizes[0] > 600_000, "the surface itself is stored");
    for pair in sizes.windows(2) {
        assert!(pair[1] - pair[0] < 1_000_000);
    }
}

#[test]
fn test_tor_06_emazp5m_a_snapshot_applies_and_the_comparison_finds_no_difference() {
    let project = dir("apply");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let mut state = ProjectState::default();
    state.geometry.imported_mesh = Some(mesh(30));
    state.geometry.imported_file_name = Some("wing.stl".into());
    let mut after = Vec::new();
    for n in 1..=10u32 {
        record(&mut snap, &mut log, &mut state, |s| {
            s.geometry.domain.upstream_chords = 5.0 + f64::from(n)
        });
        after.push(state.clone());
    }
    let sid = case_snapshots_number(&log, 4);
    // A fresh process reads the store from disk.
    let mut reopened = Snapshotter::open(&project, "wing").unwrap();
    let inputs = reopened.load(sid).unwrap().state;
    let rolled = reopened.apply_inputs(&inputs, &state).unwrap();
    assert!(reopened.differences(&rolled, &after[3]).unwrap().is_empty());
    assert_eq!(rolled.geometry.domain.upstream_chords, 9.0);
    assert_eq!(rolled.geometry.imported_mesh, state.geometry.imported_mesh);
    assert!(!reopened.differences(&rolled, &after[9]).unwrap().is_empty());
    assert!(reopened
        .differences_from_snapshot(&rolled, sid)
        .unwrap()
        .is_empty());
}

fn suppress_equals_hand_built(
    first: impl Fn(&mut ProjectState),
    second: impl Fn(&mut ProjectState),
    third: impl Fn(&mut ProjectState),
) {
    let project = dir("suppress");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let mut state = ProjectState::default();
    state.geometry.imported_mesh = Some(mesh(30));
    state.geometry.imported_file_name = Some("wing.stl".into());
    // Changes 1 and 2 first, change 3 the one suppressed, then 4 onward are made after it.
    record(&mut snap, &mut log, &mut state, |s| {
        s.geometry.material_point = [1.0, 1.0, 1.0]
    });
    record(&mut snap, &mut log, &mut state, |s| {
        s.geometry.domain.downstream_chords = 33.0
    });
    record(&mut snap, &mut log, &mut state, &first);
    record(&mut snap, &mut log, &mut state, &second);
    record(&mut snap, &mut log, &mut state, &third);
    // The case built by hand from the other changes.
    let mut by_hand = ProjectState::default();
    by_hand.geometry.imported_mesh = state.geometry.imported_mesh.clone();
    by_hand.geometry.imported_file_name = Some("wing.stl".into());
    by_hand.geometry.material_point = [1.0, 1.0, 1.0];
    by_hand.geometry.domain.downstream_chords = 33.0;
    second(&mut by_hand);
    third(&mut by_hand);
    assert!(
        log.suppressibility(3, None).is_suppressible(),
        "{}",
        log.suppressibility(3, None).text()
    );
    let rebuilt = snap.without_change(&log, 3, &state).unwrap();
    assert_eq!(snap.differences(&rebuilt, &by_hand).unwrap(), vec![]);
}

#[test]
fn test_tor_06_itoksqt_suppressing_a_domain_change_equals_the_case_built_without_it() {
    suppress_equals_hand_built(
        |s| s.geometry.domain.upstream_chords = 12.0,
        |s| s.geometry.material_point = [2.0, 2.0, 2.0],
        |s| {
            s.geometry.refinement_boxes.push(RefinementBox {
                center: [0.0; 3],
                half_extents: [1.0; 3],
            })
        },
    );
}

#[test]
fn test_tor_06_feyod4z_suppressing_a_mesh_setting_equals_the_case_built_without_it() {
    suppress_equals_hand_built(
        |s| s.mesh.mesh_settings.base_cell_size = Some(0.4),
        |s| s.geometry.domain.upstream_chords = 9.0,
        |s| s.mesh.mesh_settings.layers.n_surface_layers = 4,
    );
}

#[test]
fn test_tor_06_tmerj3f_suppressing_a_patch_creation_equals_the_case_built_without_it() {
    suppress_equals_hand_built(
        |s| {
            s.geometry.patches.name_patch(&[0, 1], "wing");
        },
        |s| s.geometry.domain.upstream_chords = 9.0,
        |s| s.mesh.mesh_settings.layers.n_surface_layers = 4,
    );
}

#[test]
fn test_a_later_write_of_the_same_part_stands_when_an_earlier_change_is_suppressed() {
    let project = dir("override");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let mut state = ProjectState::default();
    record(&mut snap, &mut log, &mut state, |s| {
        s.geometry.domain.upstream_chords = 12.0
    });
    record(&mut snap, &mut log, &mut state, |s| {
        s.geometry.domain.upstream_chords = 15.0
    });
    let rebuilt = snap.without_change(&log, 1, &state).unwrap();
    assert_eq!(rebuilt.geometry.domain.upstream_chords, 15.0);
}

#[test]
fn test_the_entries_name_the_parts_they_wrote_and_the_patch_they_made() {
    let project = dir("touches");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let mut log = ChangeLog::new();
    let mut state = ProjectState::default();
    state.geometry.imported_mesh = Some(mesh(30));
    record(&mut snap, &mut log, &mut state, |s| {
        s.geometry.domain.upstream_chords = 12.0
    });
    record(&mut snap, &mut log, &mut state, |s| {
        s.geometry.patches.name_patch(&[0], "wing");
    });
    let domain = log.entry(1).unwrap();
    assert_eq!(domain.category.as_deref(), Some("domain"));
    assert_eq!(domain.touches, vec!["geometry.domain.upstream_chords"]);
    let patch = log.entry(2).unwrap();
    assert_eq!(patch.category.as_deref(), Some("patch"));
    assert_eq!(patch.patch_created.as_deref(), Some("wing"));
    assert_eq!(patch.touches, vec!["geometry.patches.patches.*"]);
}

#[test]
fn test_a_damaged_snapshot_is_refused_not_applied() {
    let project = dir("damaged");
    let mut snap = Snapshotter::open(&project, "wing").unwrap();
    let state = ProjectState::default();
    snap.snapshot_of(1, &state).unwrap();
    std::fs::write(
        snap.store().root().join("entries").join("1.json"),
        "{ not json",
    )
    .unwrap();
    assert!(snap.load(1).is_err());
    let mut inputs = snap.inputs(&state).unwrap();
    inputs["geometry"]["domain"] = json!("garbage");
    assert!(snap.apply_inputs(&inputs, &state).is_err());
}
