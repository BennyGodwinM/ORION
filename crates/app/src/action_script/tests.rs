use super::*;
use crate::state_history;
use case_writer::wizard_state::{MeshPatch, PatchRole, SolverFamily, WizardState};
use geometry::mesh::TriangleMesh;
use std::sync::Arc;

fn dir(label: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "orion-action-script-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn mesh() -> Arc<TriangleMesh> {
    Arc::new(TriangleMesh {
        vertices: (0..30).map(|i| [i as f32, 0.5, 0.25]).collect(),
        triangles: (0..10u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
    })
}

const PATCHES: [(&str, &str, Option<PatchRole>); 5] = [
    ("inlet", "patch", Some(PatchRole::Inlet)),
    ("outlet", "patch", Some(PatchRole::Outlet)),
    ("walls", "wall", Some(PatchRole::Wall)),
    ("domain", "patch", Some(PatchRole::Freestream)),
    ("frontAndBack", "empty", None),
];

/// A wizard that Case Setup writes a case from (a metre project).
fn wizard() -> WizardState {
    let mut state = WizardState {
        solver_family: Some(SolverFamily::SteadyIncompressibleRans),
        inlet_velocity_text: "20".into(),
        turbulence_intensity_text: "5".into(),
        turbulence_length_scale_text: "0.01".into(),
        kinematic_viscosity_text: "1.5e-5".into(),
        reference_length_text: "0.5".into(),
        reference_area_text: "0.25".into(),
        force_monitoring: true,
        moment_centre_text: ["0".into(), "0".into(), "0".into()],
        freestream_density_text: "1.225".into(),
        drag_direction_text: "(1, 0, 0)".into(),
        lift_direction_text: "(0, 0, 1)".into(),
        reference_lengths_in_project_unit: true,
        ..WizardState::default()
    };
    let patches: Vec<MeshPatch> = PATCHES
        .iter()
        .map(|(name, t, _)| MeshPatch {
            name: name.to_string(),
            patch_type: Some(t.to_string()),
        })
        .collect();
    state.seed_patch_roles(&patches);
    for (assignment, (_, _, role)) in state.patch_roles.iter_mut().zip(PATCHES) {
        assignment.role = role;
    }
    state
}

/// A project driven the way the GUI drives it: every edit is recorded with its history entry
/// and snapshot, and the project file is saved.
struct Session {
    dir: PathBuf,
    name: &'static str,
    snap: Snapshotter,
    log: ChangeLog,
    state: ProjectState,
}

impl Session {
    fn new(label: &str, name: &'static str) -> Self {
        let dir = dir(label);
        crate::project::create(&dir, name, crate::project::Units::Meters).unwrap();
        let state = base_state(name, crate::project::Units::Meters);
        Self {
            snap: Snapshotter::open(&dir, name).unwrap(),
            dir,
            name,
            log: ChangeLog::new(),
            state,
        }
    }

    fn save(&self) {
        project_store::autosave::save_stamped(
            &project_store::project_file::project_file_path(&self.dir, self.name),
            &self.state,
            now_ns(),
        )
        .unwrap();
    }

    /// One edit outside Case Setup.
    fn project_edit(&mut self, f: impl FnOnce(&mut ProjectState)) {
        let before = self.state.clone();
        f(&mut self.state);
        let mut entries = state_history::changes(&before, &self.state, "2026-01-01T00:00:00Z");
        assert!(!entries.is_empty());
        self.snap
            .assign_project_edits(
                self.log.len() as u64 + 1,
                &before,
                &self.state,
                &mut entries,
            )
            .unwrap();
        change_history::append_entries(&self.dir, self.name, &entries).unwrap();
        for entry in entries {
            self.log.record(entry);
        }
        self.save();
    }

    /// One Case Setup field edit.
    fn setup_edit(&mut self, field: &str, old: &str, new: &str, f: impl FnOnce(&mut WizardState)) {
        f(&mut self.state.case_setup.wizard);
        let mut entries = vec![ChangeEntry::field_edit(field, old, new)];
        self.snap
            .assign_current(self.log.len() as u64 + 1, &self.state, &mut entries)
            .unwrap();
        change_history::append_entries(&self.dir, self.name, &entries).unwrap();
        self.log.record(entries.remove(0));
        self.save();
    }

    /// The 50-action session: the geometry import, 14 domain edits, 14 mesh-setting edits and
    /// 21 Case Setup edits.
    fn fifty_actions(&mut self) {
        self.project_edit(|s| {
            s.geometry.imported_mesh = Some(mesh());
            s.geometry.imported_file_name = Some("wing.stl".into());
        });
        for i in 0..14 {
            self.project_edit(|s| s.geometry.domain.upstream_chords = 5.0 + i as f64);
        }
        for i in 0..14 {
            self.project_edit(|s| {
                s.mesh.mesh_settings.base_cell_size = Some(0.5 - 0.01 * i as f64)
            });
        }
        for i in 0..7 {
            let (old, new) = (format!("{}", 20 + i), format!("{}", 21 + i));
            let text = new.clone();
            self.setup_edit("Inlet velocity (m/s)", &old, &new, |w| {
                w.inlet_velocity_text = text
            });
        }
        for i in 0..7 {
            let new = format!("{}", 3 + i);
            let text = new.clone();
            self.setup_edit("Turbulence intensity (%)", "5", &new, |w| {
                w.turbulence_intensity_text = text
            });
        }
        for i in 0..7 {
            let new = format!("0.0{}", i + 1);
            let text = new.clone();
            self.setup_edit("Turbulence length scale (m)", "0.01", &new, |w| {
                w.turbulence_length_scale_text = text
            });
        }
        assert_eq!(self.log.len(), 50, "{:?}", self.log.entries().len());
    }
}

/// A meshed case folder: what the mesh step leaves before Case Setup writes its files.
fn meshed_case(label: &str) -> PathBuf {
    let case = dir(label);
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "startFrom       latestTime;\nstopAt          endTime;\nendTime         1000;\n",
    )
    .unwrap();
    case
}

fn files(case: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for name in crate::case_files::SETUP_FILES {
        if let Ok(text) = std::fs::read_to_string(case.join(name)) {
            found.push((name.to_string(), text));
        }
    }
    found
}

/// INT-04: a recorded session of 50 actions replays and gives the same final case files.
#[test]
fn test_int_04_a_session_of_50_actions_replays_to_the_same_case_files() {
    let mut session = Session::new("fifty", "wing");
    // The imported wizard starts as Case Setup's own: seed it as the first Case Setup state.
    session.state.case_setup.wizard = wizard();
    session.fifty_actions();
    let original_case = meshed_case("fifty-original-case");
    write_case_files(&session.state, &original_case).unwrap();
    assert!(!files(&original_case).is_empty());

    let (script, objects) = record(&session.dir, "wing").unwrap();
    assert_eq!(script.actions.len(), 50);
    assert_eq!(objects.len(), 1, "one imported surface");
    let target = dir("fifty-target");
    let file = target.join("session.json");
    save(&script, &objects, &file).unwrap();
    assert!(objects_folder(&file).join(&objects[0].0).is_file());

    let loaded = load(&file).unwrap();
    assert_eq!(loaded, script);
    let replayed = replay(&loaded, &objects_folder(&file), &target, "copy").unwrap();
    assert_eq!(replayed.actions, 50);

    // The same case inputs, part by part.
    let mut snap = Snapshotter::open(&target, "copy").unwrap();
    let copy_inputs = snap.inputs(&replayed.state).unwrap();
    let mut source_snap = Snapshotter::open(&session.dir, "wing").unwrap();
    let mut source = session.state.clone();
    source.project = replayed.state.project.clone().map(|mut p| {
        p.name = "copy".into();
        p
    });
    let source_inputs = source_snap.inputs(&source).unwrap();
    assert_eq!(copy_inputs, source_inputs);

    // The same Case Setup files, byte for byte.
    let replay_case = meshed_case("fifty-replay-case");
    write_case_files(&replayed.state, &replay_case).unwrap();
    assert_eq!(files(&original_case), files(&replay_case));

    // The same history: 50 entries, each with its own snapshot.
    let copied = ChangeLog::load(&target, "copy").unwrap();
    let recorded = ChangeLog::load(&session.dir, "wing").unwrap();
    assert_eq!(copied.len(), 50);
    for (a, b) in copied.entries().iter().zip(recorded.entries()) {
        assert_eq!(a.field, b.field);
        assert_eq!(a.old_value, b.old_value);
        assert_eq!(a.new_value, b.new_value);
        assert_eq!(a.snapshot, b.snapshot);
        assert_eq!(a.touches, b.touches);
    }
    // The copied project's own project file reads back as the replayed state.
    let (saved, _): (ProjectState, u64) =
        project_store::autosave::load_stamped(&replayed.project_file).unwrap();
    assert_eq!(saved, replayed.state);
}

/// INT-04: the script is plain text a person reads: one action per history entry.
#[test]
fn test_int_04_script_is_readable_text_naming_each_action() {
    let mut session = Session::new("text", "wing");
    session.state.case_setup.wizard = wizard();
    session.project_edit(|s| s.geometry.domain.upstream_chords = 7.0);
    session.setup_edit("Inlet velocity (m/s)", "20", "25", |w| {
        w.inlet_velocity_text = "25".into()
    });
    let (script, objects) = record(&session.dir, "wing").unwrap();
    let file = dir("text-out").join("s.json");
    save(&script, &objects, &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"orion_action_script\": 1"));
    assert!(text.contains("Inlet velocity (m/s)"));
    assert!(text.contains("geometry.domain.upstream_chords"));
    assert!(!objects_folder(&file).exists(), "no geometry, no folder");
    // Saving over an existing file is refused, with the fix named.
    let again = save(&script, &objects, &file).unwrap_err();
    assert!(again.contains("choose a new file name"), "{again}");
}

/// INT-04: a script that was edited so an action no longer gives the recorded case is refused
/// at that action, and no project is left behind.
#[test]
fn test_int_04_an_edited_script_stops_at_the_changed_action() {
    let mut session = Session::new("edited", "wing");
    session.state.case_setup.wizard = wizard();
    session.project_edit(|s| s.geometry.domain.upstream_chords = 7.0);
    session.project_edit(|s| s.geometry.domain.upstream_chords = 8.0);
    let (mut script, _) = record(&session.dir, "wing").unwrap();
    let write = script.actions[1]
        .writes
        .iter_mut()
        .find(|w| w.path.ends_with("upstream_chords"))
        .unwrap();
    write.value = serde_json::json!(9.5);
    let target = dir("edited-target");
    let why = replay(&script, &target.join("none"), &target, "copy").unwrap_err();
    assert!(why.contains("action 2"), "{why}");
    assert!(why.contains("damaged or was edited"), "{why}");
    assert!(!project_store::project_file::project_exists(
        &target, "copy"
    ));
    assert!(
        crate::project::leftover_files(&target, "copy").is_empty(),
        "nothing left behind"
    );
}

/// INT-04: a project with no recorded changes, or one with a change made before snapshots were
/// kept, is refused with the next step named.
#[test]
fn test_int_04_refusals_name_the_problem_and_the_fix() {
    let session = Session::new("empty", "wing");
    let why = record(&session.dir, "wing").unwrap_err();
    assert!(why.contains("no recorded changes"), "{why}");

    let old = Session::new("legacy", "wing");
    let entry = ChangeEntry::field_edit("Inlet velocity (m/s)", "20", "25");
    change_history::append_entries(&old.dir, "wing", std::slice::from_ref(&entry)).unwrap();
    old.save();
    let why = record(&old.dir, "wing").unwrap_err();
    assert!(why.contains("before snapshots were kept"), "{why}");
    assert!(why.contains("Record a new session"), "{why}");
}

/// INT-04: a script of another format version is refused, and the project name that is already
/// used is refused too.
#[test]
fn test_int_04_load_and_replay_refuse_wrong_format_and_used_names() {
    let d = dir("format");
    let file = d.join("s.json");
    std::fs::write(&file, "{\"orion_action_script\": 9}").unwrap();
    assert!(load(&file).unwrap_err().contains("format 9"));
    std::fs::write(&file, "{}").unwrap();
    assert!(load(&file)
        .unwrap_err()
        .contains("not an ORION action script"));
    std::fs::write(&file, "nope").unwrap();
    assert!(load(&file).unwrap_err().contains("not a valid script"));

    let mut session = Session::new("used", "wing");
    session.state.case_setup.wizard = wizard();
    session.project_edit(|s| s.geometry.domain.upstream_chords = 7.0);
    let (script, _) = record(&session.dir, "wing").unwrap();
    let why = replay(&script, &d.join("none"), &session.dir, "wing").unwrap_err();
    assert!(
        why.contains("already exists") || why.contains("could not be made"),
        "{why}"
    );
    // The existing project is untouched.
    assert!(project_store::project_file::project_exists(
        &session.dir,
        "wing"
    ));
    assert!(ChangeLog::load(&session.dir, "wing").unwrap().len() == 1);
}

/// INT-04: the two commands, end to end — the second project's files equal the first's.
#[test]
fn test_int_04_cli_records_then_replays_with_the_case_files() {
    let mut session = Session::new("cli", "wing");
    session.state.case_setup.wizard = wizard();
    session.fifty_actions();
    let original_case = meshed_case("cli-original-case");
    write_case_files(&session.state, &original_case).unwrap();

    let out = dir("cli-out");
    let file = out.join("session.json");
    assert_eq!(crate::cli::record_actions(&session.dir, "wing", &file), 0);
    // An existing output file is never overwritten.
    assert_eq!(crate::cli::record_actions(&session.dir, "wing", &file), 2);

    let replay_case = meshed_case("cli-replay-case");
    let target = dir("cli-target");
    assert_eq!(
        crate::cli::replay_actions(&file, &target, "copy", Some(&replay_case)),
        0
    );
    assert_eq!(files(&original_case), files(&replay_case));
    // The name is used now: a second replay is an invalid invocation and changes nothing.
    assert_eq!(crate::cli::replay_actions(&file, &target, "copy", None), 2);
    assert_eq!(ChangeLog::load(&target, "copy").unwrap().len(), 50);
    // A script file that is not one is refused.
    let junk = out.join("junk.json");
    std::fs::write(&junk, "{}").unwrap();
    assert_eq!(crate::cli::replay_actions(&junk, &target, "other", None), 2);
}
