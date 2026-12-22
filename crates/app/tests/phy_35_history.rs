//! PHY-35: after 200 scripted edits of the geometry, the mesh and the case setup, the change
//! history lists all 200 edits, in order, each with its field, the old value and the new value
//! the script set.
//!
//! The script edits a real `ProjectState` the way the app does (each edit is turned into
//! history entries by `state_history::changes` and appended to the project's history file; a
//! Case Setup field edit is the entry the Case Setup screen writes). The expected list is
//! worked out by the script alone, from the values it sets, and compared with what a fresh
//! read of the history file gives back.

use app::project_state::ProjectState;
use app::state_history;
use change_history::{append_entries, ChangeEntry, ChangeLog};
use study::sampling::Rng;

/// What the script knows about one edit.
struct Expected {
    field: String,
    old: String,
    new: String,
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_string()
}

fn timestamp(k: usize) -> String {
    format!("2026-01-01T{:02}:{:02}:00Z", k / 60, k % 60)
}

#[test]
fn test_phy_35_two_hundred_scripted_edits_are_all_in_the_history_with_old_and_new_values() {
    let dir = std::env::temp_dir().join(format!("orion-phy35-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let name = "script";

    let mut state = ProjectState::default();
    state.mesh.mesh_settings.base_cell_size = Some(0.5);
    state.mesh.mesh_settings.base_cell_size_derived = false;
    let mut inlet_velocity = 10.0f64;
    let mut rng = Rng::new(35);
    let mut script: Vec<Expected> = Vec::new();

    for k in 0..200 {
        let before = state.clone();
        // The value set is always different from the current one (it grows with `k`), so every
        // edit is a change.
        let value = 1.0 + (rng.next_u64() % 9000) as f64 / 100.0 + k as f64 * 100.0;
        let ts = timestamp(k);
        let (field, old, new) = match rng.next_u64() % 9 {
            0 => {
                let old = state.geometry.domain.upstream_chords;
                state.geometry.domain.upstream_chords = value;
                (
                    "Domain upstream (chords)",
                    format!("{old}"),
                    format!("{value}"),
                )
            }
            1 => {
                let old = state.geometry.domain.downstream_chords;
                state.geometry.domain.downstream_chords = value;
                (
                    "Domain downstream (chords)",
                    format!("{old}"),
                    format!("{value}"),
                )
            }
            2 => {
                let old = state.mesh.mesh_settings.base_cell_size.unwrap();
                state.mesh.mesh_settings.base_cell_size = Some(value / 100.0);
                (
                    "Base cell size",
                    format!("{old}"),
                    format!("{}", value / 100.0),
                )
            }
            3 => {
                let old = state.mesh.mesh_settings.stages.castellated;
                state.mesh.mesh_settings.stages.castellated = !old;
                ("Castellated mesh", on_off(old), on_off(!old))
            }
            4 => {
                let old = state.mesh.mesh_settings.stages.snap;
                state.mesh.mesh_settings.stages.snap = !old;
                ("Snap to surface", on_off(old), on_off(!old))
            }
            5 => {
                let old = state.mesh.mesh_settings.stages.add_layers;
                state.mesh.mesh_settings.stages.add_layers = !old;
                ("Add boundary layers", on_off(old), on_off(!old))
            }
            6 => {
                let old = state.mesh.mesh_settings.polyhedral;
                state.mesh.mesh_settings.polyhedral = !old;
                ("Polyhedral cells", on_off(old), on_off(!old))
            }
            7 => {
                let old = state.geometry.material_point;
                let new = [value as f32, old[1] + 1.0, -old[2] - 0.5];
                state.geometry.material_point = new;
                (
                    "Material point",
                    format!("({}, {}, {})", old[0], old[1], old[2]),
                    format!("({}, {}, {})", new[0], new[1], new[2]),
                )
            }
            _ => {
                // A Case Setup field: the entry the Case Setup screen writes itself.
                let old = inlet_velocity;
                inlet_velocity = value;
                let mut entry = ChangeEntry::field_edit(
                    "Inlet velocity (m/s)",
                    format!("{old}"),
                    format!("{value}"),
                );
                entry.timestamp = ts;
                append_entries(&dir, name, &[entry]).unwrap();
                script.push(Expected {
                    field: "Inlet velocity (m/s)".into(),
                    old: format!("{old}"),
                    new: format!("{value}"),
                });
                continue;
            }
        };
        let recorded = state_history::changes(&before, &state, &ts);
        assert_eq!(recorded.len(), 1, "edit {k} ({field}): {recorded:?}");
        append_entries(&dir, name, &recorded).unwrap();
        script.push(Expected {
            field: field.to_string(),
            old,
            new,
        });
    }
    assert_eq!(script.len(), 200);
    let fields: std::collections::BTreeSet<&str> =
        script.iter().map(|e| e.field.as_str()).collect();
    assert!(fields.len() >= 9, "the script touches only {fields:?}");

    // A fresh read of the history file, as after a restart.
    let log = ChangeLog::load(&dir, name).unwrap();
    assert_eq!(log.len(), 200, "edits missing from the history");
    let mut wrong = 0;
    for (k, (entry, want)) in log.entries().iter().zip(&script).enumerate() {
        if entry.field.as_deref() != Some(want.field.as_str())
            || entry.old_value.as_deref() != Some(want.old.as_str())
            || entry.new_value.as_deref() != Some(want.new.as_str())
            || entry.timestamp != timestamp(k)
        {
            eprintln!(
                "edit {k}: history {entry:?}, script {} {} -> {}",
                want.field, want.old, want.new
            );
            wrong += 1;
        }
    }
    assert_eq!(wrong, 0, "old, new values, fields or times that are wrong");
    let _ = std::fs::remove_dir_all(&dir);
}
