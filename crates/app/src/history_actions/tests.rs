use super::*;
use crate::history_requests::HistoryRequest;
use geometry::domain::RefinementBox;
use geometry::mesh::TriangleMesh;
use meshing::refinement_shells::ShellSettings;
use std::sync::Arc;

type Edit = Box<dyn Fn(&mut ProjectState)>;

fn edit(f: impl Fn(&mut ProjectState) + 'static) -> Edit {
    Box::new(f)
}

fn dir(label: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "orion-history-actions-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn mesh(n: usize) -> Arc<TriangleMesh> {
    Arc::new(TriangleMesh {
        vertices: (0..n * 3).map(|i| [i as f32, 0.5, 0.25]).collect(),
        triangles: (0..n as u32)
            .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
            .collect(),
    })
}

fn with_mesh(n: usize) -> ProjectState {
    let mut state = ProjectState::default();
    state.geometry.imported_mesh = Some(mesh(n));
    state.geometry.imported_file_name = Some("wing.stl".into());
    state
}

/// A project on disk, driven the way the app drives it: every edit is recorded with
/// `state_history::changes`, given its snapshot, appended to the history file, and the project
/// file saved.
struct Project {
    dir: PathBuf,
    name: &'static str,
    snap: Snapshotter,
    log: ChangeLog,
    base: ProjectState,
    state: ProjectState,
    edits: Vec<Edit>,
    /// The case right after change `n` (index `n - 1`), by the screens' own values.
    after: Vec<ProjectState>,
}

impl Project {
    fn new(label: &str, base: ProjectState) -> Self {
        let dir = dir(label);
        Self {
            snap: Snapshotter::open(&dir, "wing").unwrap(),
            dir,
            name: "wing",
            log: ChangeLog::new(),
            state: base.clone(),
            base,
            edits: Vec::new(),
            after: Vec::new(),
        }
    }

    fn save(&self) {
        project_store::autosave::save_stamped(
            &project_file_path(&self.dir, self.name),
            &self.state,
            now_ns(),
        )
        .unwrap();
    }

    /// Records one change; returns its ordinal.
    fn edit(&mut self, edit: Edit) -> u64 {
        let before = self.state.clone();
        edit(&mut self.state);
        let mut entries =
            crate::state_history::changes(&before, &self.state, "2026-01-01T00:00:00Z");
        assert_eq!(entries.len(), 1, "{entries:?}");
        self.snap
            .assign_project_edits(
                self.log.len() as u64 + 1,
                &before,
                &self.state,
                &mut entries,
            )
            .unwrap();
        change_history::append_entries(&self.dir, self.name, &entries).unwrap();
        let id = self.log.record(entries.remove(0));
        self.edits.push(edit);
        self.after.push(self.state.clone());
        self.save();
        id
    }

    /// Records a Case Setup field edit that references patch `patch` (the app records these with
    /// the case as it is).
    fn case_setup_edit(&mut self, field: &str, patch: &str) -> u64 {
        let mut entries = vec![ChangeEntry::field_edit_referencing_patch(
            field, "0", "5", patch,
        )];
        self.snap
            .assign_current(self.log.len() as u64 + 1, &self.state, &mut entries)
            .unwrap();
        change_history::append_entries(&self.dir, self.name, &entries).unwrap();
        let id = self.log.record(entries.remove(0));
        self.edits.push(edit(|_| {}));
        self.after.push(self.state.clone());
        id
    }

    /// The case built by hand from every recorded change but those in `skip` (1-based).
    fn by_hand(&self, skip: &[usize]) -> ProjectState {
        let mut state = self.base.clone();
        for (n, edit) in self.edits.iter().enumerate() {
            if !skip.contains(&(n + 1)) {
                edit(&mut state);
            }
        }
        state
    }

    fn run(&mut self, request: HistoryRequest) -> Result<Applied, ErrorBanner> {
        let state = self.state.clone();
        carry_out(
            &request,
            &state,
            &mut self.log,
            &mut self.snap,
            &self.dir,
            self.name,
            None,
        )
    }

    fn differences(&mut self, a: &ProjectState, b: &ProjectState) -> Vec<String> {
        self.snap
            .differences(a, b)
            .unwrap()
            .into_iter()
            .map(|d| d.path)
            .collect()
    }

    fn history_on_disk(&self) -> ChangeLog {
        ChangeLog::load(&self.dir, self.name).unwrap()
    }

    fn project_on_disk(&self) -> ProjectState {
        project_store::autosave::load_stamped::<ProjectState>(&project_file_path(
            &self.dir, self.name,
        ))
        .unwrap()
        .0
    }

    fn journal_present(&self) -> bool {
        rollback_journal::journal_path(&self.dir, self.name).exists()
    }
}

/// Ten changes of many kinds that touch distinct parts of the case.
fn ten_changes(project: &mut Project) {
    project.edit(edit(|s| s.mesh.mesh_settings.layers.n_surface_layers = 4)); // 1
    project.edit(edit(|s| s.geometry.domain.upstream_chords = 6.0)); // 2
    project.edit(edit(|s| s.geometry.material_point = [1.0, 2.0, 3.0])); // 3
    project.edit(edit(|s| s.mesh.mesh_settings.base_cell_size = Some(0.4))); // 4
    project.edit(edit(|s| s.geometry.domain.downstream_chords = 33.0)); // 5
    project.edit(edit(|s| s.mesh.mesh_settings.layers.expansion_ratio = 1.4)); // 6
    project.edit(edit(|s| s.geometry.domain.upstream_chords = 9.0)); // 7
    project.edit(edit(|s| {
        s.geometry.refinement_boxes.push(RefinementBox {
            center: [0.0; 3],
            half_extents: [1.0; 3],
        })
    })); // 8
    project.edit(edit(|s| s.mesh.mesh_settings.layers.min_thickness = 0.2)); // 9
    project.edit(edit(|s| s.geometry.material_point = [4.0, 5.0, 6.0])); // 10
}

fn field_names(applied: &Applied) -> Vec<String> {
    let mut names: Vec<String> = applied
        .outcome
        .changed
        .iter()
        .map(|c| c.field.clone())
        .collect();
    names.sort();
    names
}

// ---- TOR-06-emazp5M / nwapp4B / 9hxOvqI / q2GCtyK -----------------------------------------

/// PHY-36: roll back to any point.
/// UIX-11: the panel's roll-back request gives the PHY-36 result.
#[test]
fn test_tor_06_emazp5m_rolling_back_to_change_4_of_10_equals_the_state_after_it() {
    let mut p = Project::new("rollback", with_mesh(30));
    ten_changes(&mut p);
    let applied = p.run(HistoryRequest::RollBack { id: 4 }).unwrap();

    // The case equals the state it had right after change #4 — a state comparison finds nothing.
    let after4 = p.after[3].clone();
    assert_eq!(p.differences(&applied.state, &after4), Vec::<String>::new());
    let number = snapshot_number(p.log.entry(4).unwrap().snapshot.as_deref().unwrap()).unwrap();
    assert!(p
        .snap
        .differences_from_snapshot(&applied.state, number)
        .unwrap()
        .is_empty());
    // And it equals the case built by hand from changes 1 to 4.
    let by_hand = {
        let mut s = p.base.clone();
        for e in &p.edits[..4] {
            e(&mut s);
        }
        s
    };
    assert_eq!(
        p.differences(&applied.state, &by_hand),
        Vec::<String>::new()
    );

    // Changes #5 to #10 stay listed, each marked "Rolled back"; #1 to #4 are not.
    let on_disk = p.history_on_disk();
    assert_eq!(on_disk.len(), 11);
    for id in 5..=10 {
        assert!(on_disk.is_rolled_back(id), "change #{id}");
        assert_eq!(on_disk.entry(id).unwrap(), p.log.entry(id).unwrap());
    }
    for id in 1..=4 {
        assert!(!on_disk.is_rolled_back(id), "change #{id}");
    }
    // The project file holds the rolled-back case, and no journal is left.
    assert_eq!(p.project_on_disk(), applied.state);
    assert!(!p.journal_present());
    assert_eq!(
        applied.outcome.summary,
        "Rolled back to change #4.".to_string()
    );
    assert!(
        applied.outcome.also[0].contains("#5") && applied.outcome.also[0].contains("#10"),
        "{:?}",
        applied.outcome.also
    );
}

#[test]
fn test_tor_06_sbcgu8z_the_rollback_diff_lists_exactly_the_fields_that_changed() {
    let mut p = Project::new("rollback-diff", with_mesh(30));
    ten_changes(&mut p);
    let applied = p.run(HistoryRequest::RollBack { id: 4 }).unwrap();
    // After #4 versus after #10: upstream (9 → 6 is not the default: #2 set 6), downstream,
    // expansion ratio, the box, min thickness, material point. The base cell size (#4) and the
    // layers (#1) are as they were.
    assert_eq!(
        field_names(&applied),
        vec![
            "Domain downstream (chords)",
            "Domain upstream (chords)",
            "Layer expansion ratio",
            "Material point",
            "Minimum layer thickness",
            "Refinement box 1",
        ]
    );
    let upstream = applied
        .outcome
        .changed
        .iter()
        .find(|c| c.field == "Domain upstream (chords)")
        .unwrap();
    assert_eq!(upstream.before.as_deref(), Some("9"));
    assert_eq!(upstream.after.as_deref(), Some("6"));
    let boxes = applied
        .outcome
        .changed
        .iter()
        .find(|c| c.field == "Refinement box 1")
        .unwrap();
    assert_eq!(boxes.after.as_deref(), Some("—"));
}

/// PHY-38: each roll-back is recorded in the history.
#[test]
fn test_tor_06_nwapp4b_the_rollback_is_its_own_entry_with_a_time() {
    let mut p = Project::new("rollback-entry", with_mesh(30));
    ten_changes(&mut p);
    p.run(HistoryRequest::RollBack { id: 4 }).unwrap();
    let reopened = p.history_on_disk();
    let entry = reopened.entry(11).unwrap();
    assert_eq!(entry.kind, "rollback");
    assert_eq!(entry.description, "Rolled back to change #4");
    assert!(entry.timestamp.ends_with('Z') && entry.timestamp.len() == 20);
    assert_eq!(entry.rolls_back_to, Some(4));
}

/// PHY-38: undoing a roll-back gives the exact state from before it.
#[test]
fn test_tor_06_q2gctyk_undoing_the_rollback_restores_the_exact_state_before_it() {
    let mut p = Project::new("undo", with_mesh(30));
    ten_changes(&mut p);
    let before = p.state.clone();
    let rolled = p.run(HistoryRequest::RollBack { id: 4 }).unwrap();
    p.state = rolled.state.clone();
    assert!(p.log.undoable_rollback() == Some(11));

    let undone = p
        .run(HistoryRequest::UndoRollback { rollback_id: 11 })
        .unwrap();
    assert_eq!(
        p.differences(&undone.state, &before),
        Vec::<String>::new(),
        "zero differences from the state immediately before the rollback"
    );
    assert_eq!(
        undone.state.geometry.imported_mesh,
        before.geometry.imported_mesh
    );
    let on_disk = p.history_on_disk();
    for id in 5..=10 {
        assert!(!on_disk.is_rolled_back(id), "change #{id}");
    }
    let last = on_disk.entries().last().unwrap();
    assert_eq!(last.kind, "rollback_undo");
    assert_eq!(on_disk.len(), 12);
    assert_eq!(p.project_on_disk(), undone.state);
    // The same fields that the rollback changed are changed back.
    assert_eq!(field_names(&undone), field_names(&rolled));
    assert!(undone.outcome.also[0].contains("no longer marked"));
    assert!(on_disk.undoable_rollback().is_none());
}

#[test]
fn test_tor_06_9hxovqi_a_new_edit_after_a_rollback_follows_the_rollback_entry() {
    let mut p = Project::new("after-rollback", with_mesh(30));
    ten_changes(&mut p);
    let rolled = p.run(HistoryRequest::RollBack { id: 4 }).unwrap();
    p.state = rolled.state;
    // The app now records a new edit; its snapshot is made from the rolled-back case.
    let id = p.edit(edit(|s| s.geometry.domain.downstream_chords = 41.0));
    assert_eq!(id, 12, "recorded after the rollback entry");
    let reopened = p.history_on_disk();
    assert_eq!(reopened.entry(11).unwrap().kind, "rollback");
    for n in 5..=10 {
        assert!(reopened.is_rolled_back(n));
        assert!(!reopened.suppressibility(n, None).is_suppressible());
    }
    // A rolled-back change cannot be applied by itself: no suppression, no roll-back to it.
    let err = p.run(HistoryRequest::RollBack { id: 7 }).unwrap_err();
    assert!(err.problem.contains("rolled back"), "{}", err.problem);
    // The new edit ended the chance to undo the roll-back (it would be lost).
    let err = p
        .run(HistoryRequest::UndoRollback { rollback_id: 11 })
        .unwrap_err();
    assert!(err.problem.contains("later edit"), "{}", err.problem);
    assert_eq!(p.history_on_disk().len(), 12);
}

// ---- suppression of every kind (sbcGu8z, tMERj3f, iTokSQT, feyOd4Z) ---------------------

/// Ten changes of which #3 is `third`, #1 is `first`, and the rest touch other parts.
fn ten_with(label: &str, base: ProjectState, first: Edit, third: Edit) -> Project {
    let mut p = Project::new(label, base);
    p.edit(first); // 1
    p.edit(edit(|s| s.mesh.mesh_settings.layers.n_surface_layers = 4)); // 2
    p.edit(third); // 3
    p.edit(edit(|s| s.mesh.mesh_settings.layers.expansion_ratio = 1.3)); // 4
    p.edit(edit(|s| {
        s.mesh.mesh_settings.layers.final_layer_thickness = 0.4
    })); // 5
    p.edit(edit(|s| s.mesh.mesh_settings.layers.min_thickness = 0.2)); // 6
    p.edit(edit(|s| {
        s.mesh.mesh_settings.shells = Some(ShellSettings {
            inner_distance: 0.5,
            growth_ratio: 1.5,
            count: 3,
        })
    })); // 7
    p.edit(edit(|s| s.mesh.mesh_settings.layers.n_surface_layers = 5)); // 8
    p.edit(edit(|s| s.mesh.mesh_settings.layers.expansion_ratio = 1.4)); // 9
    p.edit(edit(|s| {
        s.mesh.mesh_settings.layers.final_layer_thickness = 0.5
    })); // 10
    p
}

fn downstream() -> Edit {
    edit(|s| s.geometry.domain.downstream_chords = 33.0)
}

/// PHY-36: the result equals the case built by hand without the change.
#[test]
fn test_tor_06_suppressing_each_kind_of_change_equals_the_case_built_by_hand() {
    struct Kind {
        label: &'static str,
        base: ProjectState,
        first: Edit,
        third: Edit,
        fields: &'static [&'static str],
    }
    let kinds = vec![
        Kind {
            // TOR-06-sbcGu8z: an import ...
            label: "geometry-import",
            base: ProjectState::default(),
            first: downstream(),
            third: edit(|s| {
                s.geometry.imported_mesh = Some(mesh(30));
                s.geometry.imported_file_name = Some("wing.stl".into());
            }),
            fields: &["Geometry"],
        },
        Kind {
            // ... and a replacement.
            label: "geometry-replacement",
            base: with_mesh(30),
            first: downstream(),
            third: edit(|s| {
                s.geometry.imported_mesh = Some(mesh(40));
                s.geometry.imported_file_name = Some("wing2.stl".into());
            }),
            fields: &["Geometry"],
        },
        Kind {
            // TOR-06-tMERj3f: a patch creation, a rename and a deletion.
            label: "patch-create",
            base: with_mesh(30),
            first: downstream(),
            third: edit(|s| {
                s.geometry.patches.name_patch(&[0, 1], "wing");
            }),
            fields: &["Patch 'wing'"],
        },
        Kind {
            label: "patch-rename",
            base: with_mesh(30),
            first: edit(|s| {
                s.geometry.patches.name_patch(&[0, 1], "wing");
            }),
            third: edit(|s| s.geometry.patches.patches[0].name = "fuselage".into()),
            fields: &["Patch name"],
        },
        Kind {
            label: "patch-delete",
            base: with_mesh(30),
            first: edit(|s| {
                s.geometry.patches.name_patch(&[0, 1], "wing");
            }),
            third: edit(|s| s.geometry.patches.patches.clear()),
            fields: &["Patch 'wing'"],
        },
        Kind {
            // TOR-06-iTokSQT: the domain, a refinement box, the material point.
            label: "domain",
            base: with_mesh(30),
            first: downstream(),
            third: edit(|s| s.geometry.domain.upstream_chords = 12.0),
            fields: &["Domain upstream (chords)"],
        },
        Kind {
            label: "refinement-box",
            base: with_mesh(30),
            first: downstream(),
            third: edit(|s| {
                s.geometry.refinement_boxes.push(RefinementBox {
                    center: [1.0, 0.0, 0.0],
                    half_extents: [2.0; 3],
                })
            }),
            fields: &["Refinement box 1"],
        },
        Kind {
            label: "material-point",
            base: with_mesh(30),
            first: downstream(),
            third: edit(|s| s.geometry.material_point = [2.0, 2.0, 2.0]),
            fields: &["Material point"],
        },
        Kind {
            // TOR-06-feyOd4Z: a mesh setting.
            label: "mesh-setting",
            base: with_mesh(30),
            first: downstream(),
            third: edit(|s| s.mesh.mesh_settings.base_cell_size = Some(0.4)),
            fields: &["Base cell size"],
        },
    ];
    for kind in kinds {
        let mut p = ten_with(kind.label, kind.base, kind.first, kind.third);
        let before = p.state.clone();
        let suppressibility = p.log.suppressibility(3, None);
        assert!(
            suppressibility.is_suppressible(),
            "{}: {}",
            kind.label,
            suppressibility.text()
        );
        let applied = p.run(HistoryRequest::Suppress { id: 3 }).unwrap();

        // The case equals a case built by hand from the other 9 changes: 0 differences.
        let by_hand = p.by_hand(&[3]);
        assert_eq!(
            p.differences(&applied.state, &by_hand),
            Vec::<String>::new(),
            "{}",
            kind.label
        );
        // The diff lists exactly the fields that changed.
        assert_eq!(field_names(&applied), kind.fields, "{}", kind.label);
        let mut moved: Vec<String> = crate::state_history::changes(&before, &applied.state, "t")
            .into_iter()
            .filter_map(|e| e.field)
            .collect();
        moved.sort();
        assert_eq!(moved, kind.fields, "{}", kind.label);
        // It is recorded as a new entry, and the project file holds the case.
        let on_disk = p.history_on_disk();
        assert_eq!(on_disk.len(), 11, "{}", kind.label);
        assert_eq!(on_disk.entry(11).unwrap().suppresses, Some(3));
        assert!(on_disk.is_suppressed(3), "{}", kind.label);
        assert_eq!(p.project_on_disk(), applied.state, "{}", kind.label);
        assert!(!p.journal_present(), "{}", kind.label);

        // Restoring it brings the case back, with zero differences from before.
        p.state = applied.state.clone();
        let restored = p.run(HistoryRequest::Restore { id: 3 }).unwrap();
        assert_eq!(
            p.differences(&restored.state, &before),
            Vec::<String>::new(),
            "{} restored",
            kind.label
        );
        assert_eq!(field_names(&restored), kind.fields, "{}", kind.label);
        assert!(!p.history_on_disk().is_suppressed(3));
    }
}

#[test]
fn test_suppressing_a_change_leaves_a_later_write_of_the_same_part_standing() {
    let mut p = Project::new("override", with_mesh(30));
    p.edit(edit(|s| s.geometry.domain.upstream_chords = 12.0));
    p.edit(edit(|s| s.geometry.domain.upstream_chords = 15.0));
    let applied = p.run(HistoryRequest::Suppress { id: 1 }).unwrap();
    assert_eq!(applied.state.geometry.domain.upstream_chords, 15.0);
    assert_eq!(
        p.differences(&applied.state, &p.by_hand(&[1])),
        Vec::<String>::new()
    );
}

// ---- dependencies (kfpL0JN / saEGFwr) ------------------------------------------------------

fn geometry_patch_condition() -> Project {
    // #3 imports the geometry, #5 creates a patch on it, #8 sets a boundary condition on it.
    let mut p = Project::new("dependents", ProjectState::default());
    p.edit(downstream()); // 1
    p.edit(edit(|s| s.mesh.mesh_settings.layers.n_surface_layers = 4)); // 2
    p.edit(edit(|s| {
        s.geometry.imported_mesh = Some(mesh(30));
        s.geometry.imported_file_name = Some("wing.stl".into());
    })); // 3
    p.edit(edit(|s| s.mesh.mesh_settings.layers.expansion_ratio = 1.3)); // 4
    p.edit(edit(|s| {
        s.geometry.patches.name_patch(&[0, 1], "wing");
    })); // 5
    p.edit(edit(|s| s.mesh.mesh_settings.layers.min_thickness = 0.2)); // 6
    p.edit(edit(|s| s.geometry.material_point = [1.0, 1.0, 1.0])); // 7
    p.case_setup_edit("Inlet velocity (m/s)", "wing"); // 8
    p
}

/// PHY-37: later changes that depend on a suppressed change are named; nothing is dropped.
#[test]
fn test_tor_06_kfpl0jn_a_geometry_import_with_dependents_names_them_and_changes_nothing() {
    let mut p = geometry_patch_condition();
    assert_eq!(p.log.dependents_closure(3), vec![5, 8]);
    let history_before = std::fs::read(change_history::history_path(&p.dir, p.name)).unwrap();
    let project_before = p.project_on_disk();
    let live = p.state.clone();
    let log_before = p.log.clone();

    let err = p.run(HistoryRequest::Suppress { id: 3 }).unwrap_err();
    assert!(
        err.problem.contains("#5") && err.problem.contains("#8"),
        "{}",
        err.problem
    );
    assert!(err.next_action.contains("Suppress with its dependents"));
    // Nothing was removed or altered.
    assert_eq!(p.log, log_before);
    assert_eq!(
        std::fs::read(change_history::history_path(&p.dir, p.name)).unwrap(),
        history_before
    );
    assert_eq!(p.project_on_disk(), project_before);
    assert_eq!(p.state, live);
    assert!(!p.journal_present());
    assert!(!p.log.suppressibility(3, None).is_suppressible());
}

/// Code-health finding: a patch suppressed together with the geometry it was named on cannot
/// come back on its own; the refusal names the geometry change to restore first, and nothing
/// is written. Restoring the geometry first lets the patch follow.
#[test]
fn test_restoring_a_patch_whose_geometry_is_suppressed_is_refused_and_names_it() {
    let mut p = geometry_patch_condition();
    p.state = p
        .run(HistoryRequest::SuppressWithDependents { id: 3 })
        .unwrap()
        .state;
    assert_eq!(p.log.restore_blocker(5), Some(3));
    let log_before = p.log.clone();
    let project_before = p.project_on_disk();

    let err = p.run(HistoryRequest::Restore { id: 5 }).unwrap_err();
    assert!(
        err.problem.contains("restore change #3 first"),
        "{}",
        err.problem
    );
    assert_eq!(p.log, log_before);
    assert_eq!(p.project_on_disk(), project_before);
    assert!(!p.journal_present());

    p.state = p.run(HistoryRequest::Restore { id: 3 }).unwrap().state;
    p.run(HistoryRequest::Restore { id: 5 }).unwrap();
    let on_disk = p.history_on_disk();
    assert!(on_disk.is_live(3) && on_disk.is_live(5));
}

#[test]
fn test_tor_06_kfpl0jn_suppressing_with_dependents_names_every_other_change_it_altered() {
    let mut p = geometry_patch_condition();
    let applied = p
        .run(HistoryRequest::SuppressWithDependents { id: 3 })
        .unwrap();
    let all = applied.outcome.also.join("\n");
    assert!(
        all.contains("Change #5") && all.contains("suppressed with it"),
        "{all}"
    );
    assert!(
        all.contains("Change #8") && all.contains("dependency"),
        "{all}"
    );
    assert_eq!(applied.outcome.also.len(), 2, "{all}");

    // The geometry and the patch are out; everything else is as made by hand.
    let by_hand = p.by_hand(&[3, 5]);
    assert_eq!(
        p.differences(&applied.state, &by_hand),
        Vec::<String>::new()
    );
    assert!(applied.state.geometry.imported_mesh.is_none());
    assert!(applied.state.geometry.patches.patches.is_empty());
    assert_eq!(
        field_names(&applied),
        vec!["Geometry", "Patch 'wing'"],
        "exactly the fields that changed"
    );
    let on_disk = p.history_on_disk();
    assert!(on_disk.is_suppressed(3) && on_disk.is_suppressed(5));
    // The Case Setup edit keeps its value; its reference to the vanished patch is cleared.
    assert!(!on_disk.is_suppressed(8));
    assert_eq!(on_disk.effective_patch_referenced(8), None);
    assert!(on_disk
        .entries()
        .iter()
        .any(|e| e.kind == "dependency_resolution" && e.resolves == Some(8)));
    assert_eq!(p.project_on_disk(), applied.state);
    assert!(applied.mesh_change.is_some());
}

/// PHY-37: a dependent mesh setting is named before anything changes.
#[test]
fn test_tor_06_saegfwr_a_refinement_box_with_a_level_change_names_it() {
    let mut p = Project::new("box-level", with_mesh(30));
    p.edit(downstream()); // 1
    p.edit(edit(|s| s.mesh.mesh_settings.layers.n_surface_layers = 4)); // 2
    p.edit(edit(|s| s.geometry.domain.upstream_chords = 7.0)); // 3
    p.edit(edit(|s| {
        s.geometry.refinement_boxes.push(RefinementBox {
            center: [0.0; 3],
            half_extents: [1.0; 3],
        });
        s.mesh.mesh_settings.geometry_box_levels = vec![None];
    })); // 4: the box ... (the level slot follows its box, which is not an edit)
    p.edit(edit(|s| s.geometry.material_point = [1.0, 1.0, 1.0])); // 5
    p.edit(edit(|s| {
        s.mesh.mesh_settings.geometry_box_levels = vec![Some(5)]
    })); // 6
    assert_eq!(p.log.dependents_closure(4), vec![6]);
    let err = p.run(HistoryRequest::Suppress { id: 4 }).unwrap_err();
    assert!(err.problem.contains("#6"), "{}", err.problem);
    assert_eq!(p.history_on_disk().len(), 6, "nothing proceeded");
    // With its dependents: both go, and the outcome names change 6.
    let applied = p
        .run(HistoryRequest::SuppressWithDependents { id: 4 })
        .unwrap();
    assert!(applied.outcome.also.iter().any(|l| l.contains("Change #6")));
    assert!(applied.state.geometry.refinement_boxes.is_empty());
    assert_eq!(
        p.differences(&applied.state, &p.by_hand(&[4, 6])),
        Vec::<String>::new()
    );
}

// ---- TOR-06-xudsVCW ---------------------------------------------------------------------

#[test]
fn test_tor_06_xudsvcw_every_action_is_refused_while_a_job_runs_and_nothing_changes() {
    let mut p = Project::new("running", with_mesh(30));
    ten_changes(&mut p);
    let rolled = p.run(HistoryRequest::RollBack { id: 8 }).unwrap();
    p.state = rolled.state;
    let history_before = std::fs::read(change_history::history_path(&p.dir, p.name)).unwrap();
    let project_before = std::fs::read(project_file_path(&p.dir, p.name)).unwrap();
    let store_before = (
        p.snap.store().entry_count().unwrap(),
        p.snap.store().size_bytes().unwrap(),
    );
    let live = p.state.clone();
    let log_before = p.log.clone();

    for (job, request) in [
        ("The solver run", HistoryRequest::RollBack { id: 4 }),
        ("The mesh run", HistoryRequest::Suppress { id: 3 }),
        (
            "The solver run",
            HistoryRequest::SuppressWithDependents { id: 3 },
        ),
        ("The solver run", HistoryRequest::Restore { id: 3 }),
        (
            "The mesh run",
            HistoryRequest::UndoRollback { rollback_id: 11 },
        ),
    ] {
        let err = carry_out(
            &request,
            &live,
            &mut p.log,
            &mut p.snap,
            &p.dir,
            p.name,
            Some(job),
        )
        .unwrap_err();
        assert!(err.problem.contains(job), "{}", err.problem);
        assert!(err.problem.contains("left unchanged"), "{}", err.problem);
        assert_eq!(err.next_action, stop_instruction(job));
        assert!(err.next_action.contains("Stop it"));
        assert_eq!(p.log, log_before);
        assert_eq!(
            std::fs::read(change_history::history_path(&p.dir, p.name)).unwrap(),
            history_before
        );
        assert_eq!(
            std::fs::read(project_file_path(&p.dir, p.name)).unwrap(),
            project_before
        );
        assert_eq!(
            (
                p.snap.store().entry_count().unwrap(),
                p.snap.store().size_bytes().unwrap()
            ),
            store_before,
            "no snapshot"
        );
        assert!(!p.journal_present());
    }
}

// ---- TOR-06-1nZkFiD ---------------------------------------------------------------------

/// Runs a roll-back to `target` and "force-stops" it after `stop_after` of the journal's steps
/// (the hook unwinds out of the writer, leaving exactly what was on disk at that point).
fn crash_after(p: &mut Project, target: u64, stop_after: u32) {
    let live = p.state.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        carry_out_with(
            &HistoryRequest::RollBack { id: target },
            &live,
            &mut p.log,
            &mut p.snap,
            &p.dir.clone(),
            p.name,
            None,
            &mut |done| {
                if done == stop_after {
                    panic!("force-stop");
                }
            },
        )
    }));
    assert!(
        result.is_err(),
        "the process was stopped at step {stop_after}"
    );
}

#[test]
fn test_tor_06_1nzkfid_a_rollback_stopped_at_any_step_is_undone_when_the_project_is_opened() {
    // Steps: 1 journal written, 2 snapshot entry written, 3 history entry appended, 4 project
    // file replaced (the case is wholly the target's), 5 would be the commit.
    for stop_after in [1, 2, 3, 4] {
        let mut p = Project::new(&format!("crash-{stop_after}"), with_mesh(30));
        ten_changes(&mut p);
        let before = p.state.clone();
        let history_before = std::fs::read(change_history::history_path(&p.dir, p.name)).unwrap();
        let entries_before = p.snap.store().last_entry().unwrap();
        crash_after(&mut p, 4, stop_after);
        assert!(p.journal_present(), "step {stop_after}");
        if stop_after >= 3 {
            assert_eq!(p.history_on_disk().len(), 11, "the entry was written");
        }
        if stop_after >= 4 {
            assert_ne!(p.project_on_disk(), before, "the case was replaced");
        }

        // The process is gone; the project is opened again.
        assert!(recover_interrupted(&p.dir, p.name).unwrap());

        let mut reopened = Snapshotter::open(&p.dir, p.name).unwrap();
        let loaded = p.project_on_disk();
        assert_eq!(
            reopened.differences(&loaded, &before).unwrap(),
            vec![],
            "the case equals the state before the rollback began (step {stop_after})"
        );
        // No change of the interrupted rollback is applied.
        let log = ChangeLog::load(&p.dir, p.name).unwrap();
        assert_eq!(log.len(), 10);
        for id in 1..=10 {
            assert!(!log.is_rolled_back(id));
        }
        assert_eq!(
            std::fs::read(change_history::history_path(&p.dir, p.name)).unwrap(),
            history_before
        );
        assert_eq!(reopened.store().last_entry().unwrap(), entries_before);
        assert!(!p.journal_present());
        // Opened again: nothing more to recover.
        assert!(!recover_interrupted(&p.dir, p.name).unwrap());
        assert!(interrupted_banner().problem.contains("put back"));
        // And the roll-back can simply be done again.
        let live = loaded;
        let mut log = log;
        carry_out(
            &HistoryRequest::RollBack { id: 4 },
            &live,
            &mut log,
            &mut reopened,
            &p.dir,
            p.name,
            None,
        )
        .unwrap();
    }
}

#[test]
fn test_tor_06_1nzkfid_a_roll_back_that_finished_leaves_no_journal_to_undo() {
    let mut p = Project::new("crash-late", with_mesh(30));
    ten_changes(&mut p);
    let applied = p.run(HistoryRequest::RollBack { id: 4 }).unwrap();
    assert!(!recover_interrupted(&p.dir, p.name).unwrap());
    assert_eq!(p.project_on_disk(), applied.state);
    assert_eq!(p.history_on_disk().len(), 11);
}

#[test]
fn test_a_case_that_is_not_as_the_last_snapshot_refuses_the_rollback() {
    let mut p = Project::new("drifted", with_mesh(30));
    ten_changes(&mut p);
    // The case moved without a recorded change (nothing keeps a snapshot of it).
    p.state.geometry.domain.upstream_chords = 99.0;
    let err = p.run(HistoryRequest::RollBack { id: 4 }).unwrap_err();
    assert!(err.problem.contains("last snapshot"), "{}", err.problem);
    assert_eq!(p.log.len(), 10);
    assert!(!p.journal_present());
}

#[test]
fn test_tor_06_1nzkfid_a_failure_part_way_puts_everything_back() {
    let mut p = Project::new("failure", with_mesh(30));
    ten_changes(&mut p);
    let live = p.state.clone();
    let project_before = p.project_on_disk();
    // The history file cannot be written: it is replaced by a folder of the same name.
    let history = change_history::history_path(&p.dir, p.name);
    let kept = std::fs::read(&history).unwrap();
    std::fs::remove_file(&history).unwrap();
    std::fs::create_dir(&history).unwrap();
    let err = p.run(HistoryRequest::RollBack { id: 4 }).unwrap_err();
    assert!(
        err.problem.contains("could not be written"),
        "{}",
        err.problem
    );
    assert!(err.problem.contains("left unchanged"));
    assert_eq!(p.log.len(), 10, "the in-memory log is back as it was");
    assert_eq!(p.project_on_disk(), project_before);
    assert!(
        !p.journal_present(),
        "the journal does not outlive the failure"
    );
    std::fs::remove_dir(&history).unwrap();
    std::fs::write(&history, kept).unwrap();
    assert_eq!(p.state, live);
    // The same request goes through once the folder is writable again.
    p.run(HistoryRequest::RollBack { id: 4 }).unwrap();
}

#[test]
fn test_a_missing_snapshot_refuses_the_rollback_and_changes_nothing() {
    let mut p = Project::new("missing-snapshot", with_mesh(30));
    ten_changes(&mut p);
    let sid = p.log.entry(4).unwrap().snapshot.clone().unwrap();
    std::fs::remove_file(
        p.snap
            .store()
            .root()
            .join("entries")
            .join(format!("{sid}.json")),
    )
    .unwrap();
    let err = p.run(HistoryRequest::RollBack { id: 4 }).unwrap_err();
    assert!(
        err.problem.contains("roll back to change #4"),
        "{}",
        err.problem
    );
    assert_eq!(p.log.len(), 10);
    assert_eq!(p.history_on_disk().len(), 10);
    assert!(!p.journal_present());
}

// ---- TOR-06-0qWIpUu -----------------------------------------------------------------------

#[test]
fn test_tor_06_0qwipuu_snapshots_survive_a_reopen_and_roll_back_still_works() {
    let mut p = Project::new("reopen", with_mesh(30));
    ten_changes(&mut p);
    let after4 = p.after[3].clone();
    // A new process: nothing in memory but what the project folder holds.
    let mut snap = Snapshotter::open(&p.dir, p.name).unwrap();
    let mut log = ChangeLog::load(&p.dir, p.name).unwrap();
    let (live, _) =
        project_store::autosave::load_stamped::<ProjectState>(&project_file_path(&p.dir, p.name))
            .unwrap();
    let applied = carry_out(
        &HistoryRequest::RollBack { id: 4 },
        &live,
        &mut log,
        &mut snap,
        &p.dir,
        p.name,
        None,
    )
    .unwrap();
    assert_eq!(snap.differences(&applied.state, &after4).unwrap(), vec![]);
}

// ---- mesh status handoff and routing ------------------------------------------------------

#[test]
fn test_the_mesh_is_told_only_when_an_input_it_is_built_from_changed() {
    let mut p = Project::new("mesh-change", with_mesh(30));
    p.edit(edit(|s| s.geometry.domain.upstream_chords = 7.0)); // 1: mesh input
    p.edit(edit(|s| s.mesh.num_cores = Some(4))); // 2: core count, not an input
    let applied = p.run(HistoryRequest::RollBack { id: 1 }).unwrap();
    assert!(applied.mesh_change.is_none(), "core count only");
    p.state = applied.state;
    let applied = p.run(HistoryRequest::RollBack { id: 1 });
    // Already rolled back: refused, not applied twice.
    assert!(applied.is_err() || applied.unwrap().mesh_change.is_none());

    let mut p = Project::new("mesh-change-2", with_mesh(30));
    for n in 1..=3 {
        p.edit(edit(move |s| {
            s.geometry.domain.upstream_chords = 5.0 + f64::from(n)
        }));
    }
    let applied = p.run(HistoryRequest::RollBack { id: 1 }).unwrap();
    let change = applied.mesh_change.expect("a mesh input changed");
    assert_eq!(change.change_id, 1);
    assert!(change.description.contains("Rolled back to change #1"));
}

#[test]
fn test_case_setup_field_edits_are_left_to_the_screen() {
    let p = geometry_patch_condition();
    // #8 is a Case Setup field edit: the screen's own rebuild handles it.
    assert!(!handles(&p.log, &HistoryRequest::Suppress { id: 8 }));
    assert!(!handles(&p.log, &HistoryRequest::Restore { id: 8 }));
    assert!(handles(&p.log, &HistoryRequest::Suppress { id: 3 }));
    assert!(handles(&p.log, &HistoryRequest::RollBack { id: 8 }));
    assert!(handles(
        &p.log,
        &HistoryRequest::UndoRollback { rollback_id: 9 }
    ));
}

#[test]
fn test_rolling_back_over_case_setup_edits_restores_the_wizard_and_names_its_fields() {
    let mut p = Project::new("case-setup", with_mesh(30));
    p.edit(edit(|s| s.geometry.domain.upstream_chords = 6.0)); // 1
                                                               // 2: a Case Setup edit as the screen records it: the wizard's chord changes.
    p.state.case_setup.chord_m = Some(1.5);
    let mut entries = vec![ChangeEntry::field_edit("Chord (m)", "—", "1.5")];
    p.snap
        .assign_current(p.log.len() as u64 + 1, &p.state, &mut entries)
        .unwrap();
    change_history::append_entries(&p.dir, p.name, &entries).unwrap();
    p.log.record(entries.remove(0));
    p.after.push(p.state.clone());
    p.edits.push(edit(|s| s.case_setup.chord_m = Some(1.5)));
    p.save();
    p.edit(edit(|s| s.geometry.domain.upstream_chords = 8.0)); // 3

    let applied = p.run(HistoryRequest::RollBack { id: 1 }).unwrap();
    assert_eq!(applied.state.case_setup.chord_m, None);
    assert_eq!(applied.state.geometry.domain.upstream_chords, 6.0);
    assert_eq!(
        p.differences(&applied.state, &p.after[0].clone()),
        Vec::<String>::new()
    );
    assert_eq!(
        field_names(&applied),
        vec!["Chord (m)", "Domain upstream (chords)"]
    );
}

// ---- performance: the surface is not read or copied when it did not change ----------------

#[test]
fn test_rolling_back_a_non_geometry_change_does_not_read_or_copy_a_one_million_triangle_surface() {
    let started = std::time::Instant::now();
    let big = Arc::new(TriangleMesh {
        vertices: (0..1_000_002u32).map(|i| [i as f32, 0.5, 0.25]).collect(),
        triangles: (0..1_000_000u32).map(|i| [i, i + 1, i + 2]).collect(),
    });
    let mut base = ProjectState::default();
    base.geometry.imported_mesh = Some(big.clone());
    base.geometry.imported_file_name = Some("big.stl".into());
    let mut p = Project::new("big", base);
    for n in 1..=4 {
        p.edit(edit(move |s| {
            s.geometry.domain.upstream_chords = 5.0 + f64::from(n)
        }));
    }
    let recorded = started.elapsed();
    // The surface was stored once for all the snapshots.
    assert_eq!(
        std::fs::read_dir(p.snap.store().root().join("objects"))
            .unwrap()
            .count(),
        1
    );

    // Break the stored copy: reading it back would now fail (it no longer matches its hash).
    let blob = std::fs::read_dir(p.snap.store().root().join("objects"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let size = std::fs::metadata(&blob).unwrap().len();
    std::fs::write(&blob, b"not the surface").unwrap();

    let live_mesh = p.state.geometry.imported_mesh.clone().unwrap();
    let t = std::time::Instant::now();
    let applied = p.run(HistoryRequest::RollBack { id: 2 }).unwrap();
    let rolled = t.elapsed();
    let kept = applied.state.geometry.imported_mesh.as_ref().unwrap();
    assert!(
        Arc::ptr_eq(kept, &live_mesh),
        "the surface is shared with the case it came from, not read and decoded again"
    );
    assert_eq!(applied.state.geometry.domain.upstream_chords, 7.0);
    // The stored file was neither re-read nor re-written.
    assert_eq!(std::fs::read(&blob).unwrap(), b"not the surface");
    eprintln!(
        "1M-triangle surface ({size} bytes stored): recorded 4 changes in {recorded:?}, \
         rolled back in {rolled:?}"
    );
}

#[test]
fn test_rolling_back_a_geometry_change_reads_the_stored_surface_once() {
    let mut p = Project::new("geometry-back", ProjectState::default());
    p.edit(edit(|s| {
        s.geometry.imported_mesh = Some(mesh(50));
        s.geometry.imported_file_name = Some("a.stl".into());
    })); // 1
    p.edit(edit(|s| {
        s.geometry.imported_mesh = Some(mesh(60));
        s.geometry.imported_file_name = Some("b.stl".into());
    })); // 2
    let applied = p.run(HistoryRequest::RollBack { id: 1 }).unwrap();
    assert_eq!(
        applied
            .state
            .geometry
            .imported_mesh
            .as_ref()
            .unwrap()
            .triangles
            .len(),
        50
    );
    assert_eq!(
        p.differences(&applied.state, &p.after[0].clone()),
        Vec::<String>::new()
    );
    assert!(applied.mesh_change.is_some());
}

#[test]
fn test_ten_roll_backs_on_a_one_million_triangle_project_do_not_keep_ten_copies_of_it() {
    let big = Arc::new(TriangleMesh {
        vertices: (0..1_000_002u32).map(|i| [i as f32, 0.5, 0.25]).collect(),
        triangles: (0..1_000_000u32).map(|i| [i, i + 1, i + 2]).collect(),
    });
    let mut base = ProjectState::default();
    base.geometry.imported_mesh = Some(big);
    base.geometry.imported_file_name = Some("big.stl".into());
    let mut p = Project::new("big-growth", base);
    for n in 1..=3 {
        p.edit(edit(move |s| {
            s.geometry.domain.upstream_chords = 5.0 + f64::from(n)
        }));
    }
    // The project file as the actions rewrite it: its size is the cost of one copy.
    let first = p.run(HistoryRequest::RollBack { id: 1 }).unwrap();
    p.state = first.state;
    let project_bytes = std::fs::metadata(project_file_path(&p.dir, p.name))
        .unwrap()
        .len();
    assert!(
        project_bytes > 10_000_000,
        "the project file is large: {project_bytes}"
    );
    let undone = p
        .run(HistoryRequest::UndoRollback {
            rollback_id: p.log.len() as u64,
        })
        .unwrap();
    p.state = undone.state;

    let before = p.snap.store().size_bytes().unwrap();
    for _ in 0..5 {
        let rolled = p.run(HistoryRequest::RollBack { id: 1 }).unwrap();
        p.state = rolled.state;
        let undone = p
            .run(HistoryRequest::UndoRollback {
                rollback_id: p.log.len() as u64,
            })
            .unwrap();
        p.state = undone.state;
    }
    let grown = p.snap.store().size_bytes().unwrap() - before;
    assert!(
        grown < project_bytes / 2,
        "ten actions grew the store by {grown} bytes; one copy of the project is {project_bytes}"
    );
    // The store holds no stray copy of the project file: only the surface and the entries.
    for object in std::fs::read_dir(p.snap.store().root().join("objects")).unwrap() {
        let size = std::fs::metadata(object.unwrap().path()).unwrap().len();
        assert!(
            size < project_bytes,
            "an object the size of the project file is kept"
        );
    }
    assert!(!p.journal_present());
}
