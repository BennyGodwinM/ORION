//! The full persisted/undo-able project state — everything a "save and reopen" or an undo/redo
//! step must reproduce exactly. TOR-08-YN7t1Kz / TOR-08-DCa18VD.
//!
//! Lives in `crates/app` (not `crates/project-store`, which is generic over any `T` and must not
//! depend on `app` to avoid a dependency cycle) because it names `app::project::Project` and the
//! screen state types directly.
//!
//! The change history (`<name>.history.jsonl`, append-only) and the run history
//! (`<name>.runs.json`, updated in place while a run progresses) live in their own files next to
//! the project file; `ProjectState` names them (`HistoryFiles`) and `FullProjectState` is the
//! project state plus both histories as loaded from those files.

use crate::project::{Project, Units};
use crate::screens::case_setup_wizard::{CaseSetupWizard, ScreenState as CaseScreenState};
use crate::screens::geometry_workspace::{GeometryWorkspace, ScreenState as GeometryScreenState};
use crate::screens::mesh_workspace::{MeshWorkspace, ScreenState as MeshScreenState};
use crate::screens::run_monitoring::RunMonitoring;
use case_writer::wizard_state::WizardState;
use geometry::domain::{DomainBox, RefinementBox};
use geometry::mesh::TriangleMesh;
use geometry::patch::PatchSet;
use geometry::repair::RepairReport;
use geometry::wrap::WrapReport;
use meshing::case_writer::MeshSettings;
use meshing::runner::MeshRunOutcome;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeometryState {
    /// Shared, not copied, between snapshots: an undo entry or an autosave of an unchanged
    /// mesh costs a reference count, not a copy of every vertex.
    pub imported_mesh: Option<Arc<TriangleMesh>>,
    pub imported_file_name: Option<String>,
    pub watertight_loop_count: usize,
    pub repair_report: Option<RepairReport>,
    /// Issue #125: the last wrap's report with the project unit it was measured in — part of
    /// the state so that Undo hides it with the wrapped surface and Redo brings it back with it.
    /// Files saved before this field existed have none.
    #[serde(default)]
    pub wrap_report: Option<(WrapReport, Units)>,
    pub patches: PatchSet,
    pub domain: DomainBox,
    pub refinement_boxes: Vec<RefinementBox>,
    /// TOR-02-LHT4CV6: the material point set on S-01.
    #[serde(default)]
    pub material_point: [f32; 3],
    /// GEO-05: the transforms applied since import, in order. Files saved before GEO-05 have none.
    #[serde(default)]
    pub transforms: Vec<geometry::transform::GeometryTransform>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshState {
    pub last_outcome: Option<MeshRunOutcome>,
    pub override_recorded: bool,
    #[serde(default)]
    pub mesh_settings: MeshSettings,
    /// The material point the last mesh run checked.
    #[serde(default)]
    pub material_point: [f32; 3],
    /// TOR-02-beIdTso: the project core count (shared with `RunSettingsState::num_cores`). `None`
    /// in files saved before it was recorded, or while no count is set (detection failed and none
    /// was entered) — the live value is then left as it is.
    #[serde(default)]
    pub num_cores: Option<u32>,
    /// Issue #57: the stamp of the mesh files on disk when `last_outcome` was made
    /// (`case_files::mesh_stamp`) — what Undo/Redo checks before restoring this state. `None`
    /// in files saved before it was recorded.
    #[serde(default)]
    pub disk_stamp: Option<u64>,
    /// Epic czhzI0d (TOR-06-7j3FtMm / TOR-06-EA4pCRv): the mesh-relevant case inputs the current
    /// mesh was built from, recorded when a mesh run succeeds. `None` in files saved before it
    /// was recorded.
    #[serde(default)]
    pub built_from: Option<crate::mesh_currency::MeshBasis>,
    /// Epic czhzI0d (TOR-06-7j3FtMm): set when a suppression or roll-back changed what the mesh
    /// was built from, naming the change; cleared only by a state comparison finding 0
    /// differences from `built_from`, or by meshing again.
    #[serde(default)]
    pub out_of_date: Option<crate::mesh_currency::OutOfDate>,
}

/// The Case Setup Wizard's state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaseSetupState {
    pub wizard: WizardState,
    pub step_index: usize,
    pub solved: bool,
    pub chord_m: Option<f64>,
    /// Issue #57: the stamp of the files Case Setup wrote (`case_files::setup_stamp`) — Undo/Redo
    /// writes them again from this state when the disk no longer matches.
    #[serde(default)]
    pub written_stamp: Option<u64>,
}

/// Run & Monitoring's settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RunSettingsState {
    /// TOR-04-RGQuJRC: the solver core count (`None` as for `MeshState::num_cores`).
    pub num_cores: Option<u32>,
}

/// The project's own history files, by file name within the project folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryFiles {
    pub change_history: String,
    pub run_history: String,
}

impl HistoryFiles {
    pub fn for_project(name: &str) -> Self {
        Self {
            change_history: format!("{name}.history.jsonl"),
            run_history: run_history_file_name(name),
        }
    }
}

/// `<name>.runs.json` — the Run History file for project `name`.
pub fn run_history_file_name(name: &str) -> String {
    run_control::history::history_file_name(name)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectState {
    pub project: Option<Project>,
    pub geometry: GeometryState,
    pub mesh: MeshState,
    #[serde(default)]
    pub case_setup: CaseSetupState,
    #[serde(default)]
    pub run: RunSettingsState,
    #[serde(default)]
    pub history_files: Option<HistoryFiles>,
    /// PHY-24 / PHY-27: the study parameters. Files saved before they existed have none.
    #[serde(default)]
    pub parameters: study::ParameterSet,
    /// PHY-28: the study matrix. Files saved before it existed have none.
    #[serde(default)]
    pub study_matrix: Option<study::StudyMatrix>,
}

/// TOR-08-YN7t1Kz: everything "the project" means to the user — its state plus its change
/// history and run history, as read back from their files.
#[derive(Clone, Debug, PartialEq)]
pub struct FullProjectState {
    pub state: ProjectState,
    pub change_history: Vec<change_history::ChangeEntry>,
    pub run_history: run_control::history::RunHistory,
}

/// The live screens a `ProjectState` is captured from and applied to.
pub struct Screens<'a> {
    pub geometry: &'a GeometryWorkspace,
    pub mesh: &'a MeshWorkspace,
    pub case_setup: &'a CaseSetupWizard,
    pub run: &'a RunMonitoring,
}

pub struct ScreensMut<'a> {
    pub geometry: &'a mut GeometryWorkspace,
    pub mesh: &'a mut MeshWorkspace,
    pub case_setup: &'a mut CaseSetupWizard,
    pub run: &'a mut RunMonitoring,
}

fn valid_core_count(n: Option<u32>) -> bool {
    n.is_none_or(|n| (1..=256).contains(&n))
}

impl ProjectState {
    /// Checked after loading from disk (an `Open Project…` pick, a relaunch, or a recovery
    /// read) and before `apply` — a project file or recovery segment is untrusted input
    /// (hand-edited, corrupted, or crafted), and `apply`'s callers (rendering,
    /// `triangle_centroid`, `faces_in_box`, …) all index `vertices`/`triangles` directly
    /// without bounds checks, so an out-of-range index or a non-finite coordinate here would
    /// panic deep inside a later frame instead of being rejected up front with a named problem.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(project) = &self.project {
            if let Some(problem) = crate::project::name_problem(&project.name) {
                return Err(problem);
            }
        }
        match (&self.project, &self.history_files) {
            (_, None) => {}
            (Some(project), Some(files)) if *files == HistoryFiles::for_project(&project.name) => {}
            _ => {
                return Err(
                    ui_text::tr!("project_state.the_project_s_history_file_names").to_string(),
                )
            }
        }
        for patch in &self.geometry.patches.patches {
            if !meshing::case_writer::is_valid_openfoam_word(&patch.name) {
                return Err(ui_text::tr!(
                    "project_state.patch_name_is_not_a_valid",
                    patch = patch.name
                ));
            }
        }

        if let Some(mesh) = &self.geometry.imported_mesh {
            for v in &mesh.vertices {
                if v.iter().any(|c| !c.is_finite()) {
                    return Err(
                        ui_text::tr!("project_state.the_imported_mesh_contains_a_non").to_string(),
                    );
                }
            }
            for tri in &mesh.triangles {
                for &idx in tri {
                    if idx as usize >= mesh.vertices.len() {
                        return Err(ui_text::tr!(
                            "project_state.the_imported_mesh_has_a_triangle",
                            idx = idx,
                            vertices = mesh.vertices.len()
                        ));
                    }
                }
            }
            for patch in &self.geometry.patches.patches {
                for &idx in &patch.face_indices {
                    if idx as usize >= mesh.triangles.len() {
                        return Err(ui_text::tr!(
                            "project_state.patch_references_face_but_the_mesh",
                            patch = patch.name,
                            idx = idx,
                            triangles = mesh.triangles.len()
                        ));
                    }
                }
            }
        } else if !self.geometry.patches.patches.is_empty() {
            return Err(ui_text::tr!("project_state.patches_are_recorded_but_no_mesh").to_string());
        }

        self.mesh.mesh_settings.validate_stored()?;

        for rb in &self.geometry.refinement_boxes {
            if rb
                .center
                .iter()
                .chain(rb.half_extents.iter())
                .any(|c| !c.is_finite())
            {
                return Err(
                    ui_text::tr!("project_state.a_refinement_box_contains_a_non").to_string(),
                );
            }
        }
        if !self.geometry.domain.upstream_chords.is_finite()
            || !self.geometry.domain.downstream_chords.is_finite()
        {
            return Err(ui_text::tr!("project_state.the_domain_box_contains_a_non").to_string());
        }
        if self
            .geometry
            .material_point
            .iter()
            .chain(self.mesh.material_point.iter())
            .any(|c| !c.is_finite())
        {
            return Err(
                ui_text::tr!("project_state.the_material_point_contains_a_non").to_string(),
            );
        }

        if let Some(outcome) = &self.mesh.last_outcome {
            for check in &outcome.checks {
                if !check.value.is_finite() {
                    return Err(ui_text::tr!(
                        "project_state.mesh_check_has_a_non_finite",
                        check = check.name
                    ));
                }
            }
        }
        if !valid_core_count(self.mesh.num_cores) || !valid_core_count(self.run.num_cores) {
            return Err(ui_text::tr!("project_state.a_core_count_is_outside_1").to_string());
        }

        let case = &self.case_setup;
        if case.step_index > 3 {
            return Err(ui_text::tr!(
                "project_state.the_case_setup_step_does_not",
                step_index = case.step_index + 1
            ));
        }
        if case.chord_m.is_some_and(|c| !c.is_finite() || c <= 0.0) {
            return Err(ui_text::tr!("project_state.the_case_setup_chord_length_is").to_string());
        }
        for assignment in &case.wizard.patch_roles {
            if !meshing::case_writer::is_valid_openfoam_word(&assignment.patch_name) {
                return Err(ui_text::tr!(
                    "project_state.case_setup_patch_name_is_not",
                    patch_name = assignment.patch_name
                ));
            }
        }

        Ok(())
    }

    /// Captures the current, live state of every screen — the snapshot save, autosave, and
    /// `UndoStack::push` all work from.
    pub fn capture(screens: Screens<'_>) -> Self {
        let Screens {
            geometry,
            mesh,
            case_setup,
            run,
        } = screens;
        Self {
            project: geometry.project.clone(),
            geometry: GeometryState {
                imported_mesh: geometry.shared_mesh(),
                imported_file_name: geometry.imported_file_name.clone(),
                watertight_loop_count: geometry.watertight_loop_count,
                repair_report: geometry.repair_report,
                wrap_report: geometry.wrap_report,
                patches: geometry.patches.clone(),
                domain: geometry.domain,
                refinement_boxes: geometry.refinement_boxes.clone(),
                material_point: geometry.material_point,
                transforms: geometry.transforms.clone(),
            },
            mesh: MeshState {
                last_outcome: mesh.last_outcome.clone(),
                override_recorded: mesh.override_recorded,
                // Issue #55: the resolution fields as they stand, so an edit is saved.
                mesh_settings: without_derived(mesh.settings_for_save()),
                material_point: mesh.material_point,
                num_cores: mesh.cores.value,
                disk_stamp: mesh.disk_stamp,
                built_from: mesh.built_from.clone(),
                out_of_date: mesh.out_of_date.clone(),
            },
            case_setup: CaseSetupState {
                wizard: case_setup.wizard.clone(),
                step_index: case_setup.step_index,
                solved: case_setup.solved,
                chord_m: case_setup.chord_m,
                written_stamp: case_setup.written_stamp,
            },
            run: RunSettingsState {
                num_cores: run.cores.value,
            },
            history_files: geometry
                .project
                .as_ref()
                .map(|p| HistoryFiles::for_project(&p.name)),
            parameters: case_setup.study.set.clone(),
            study_matrix: case_setup.study.matrix.matrix.clone(),
        }
    }

    /// The inverse of `capture`: writes this snapshot's fields back onto the live screens — used
    /// by project load, recovery, and undo/redo. Each screen's displayed state follows the data
    /// it now holds (a screen mid-operation, e.g. importing, is left in its Loading state).
    pub fn apply(&self, screens: ScreensMut<'_>) {
        let ScreensMut {
            geometry,
            mesh,
            case_setup,
            run,
        } = screens;
        geometry.project = self.project.clone();
        geometry.set_shared_mesh(self.geometry.imported_mesh.clone());
        geometry.imported_file_name = self.geometry.imported_file_name.clone();
        geometry.watertight_loop_count = self.geometry.watertight_loop_count;
        geometry.repair_report = self.geometry.repair_report;
        geometry.wrap_report = self.geometry.wrap_report;
        geometry.patches = self.geometry.patches.clone();
        geometry.domain = self.geometry.domain;
        geometry.refinement_boxes = self.geometry.refinement_boxes.clone();
        geometry.material_point = self.geometry.material_point;
        geometry.transforms = self.geometry.transforms.clone();
        geometry.selected_faces.clear();
        if geometry.state != GeometryScreenState::Loading {
            geometry.error = None;
            geometry.state = if geometry.imported_mesh.is_some() {
                GeometryScreenState::Populated
            } else {
                GeometryScreenState::Empty
            };
        }

        mesh.last_outcome = self.mesh.last_outcome.clone();
        mesh.override_recorded = self.mesh.override_recorded;
        mesh.restore_settings(&self.mesh.mesh_settings);
        mesh.material_point = self.mesh.material_point;
        mesh.disk_stamp = self.mesh.disk_stamp;
        mesh.built_from = self.mesh.built_from.clone();
        mesh.out_of_date = self.mesh.out_of_date.clone();
        // Issue #38: a restored mesh is in metres; its highlight converts back to this unit.
        mesh.length_unit = self.project.as_ref().map(|p| p.units.into());
        if let Some(n) = self.mesh.num_cores {
            mesh.cores.set(n);
        }
        if mesh.state != MeshScreenState::Loading {
            let succeeded = mesh
                .last_outcome
                .as_ref()
                .is_some_and(|o| o.stage_failed.is_none() && !o.checks.is_empty());
            mesh.error = None;
            mesh.state = if succeeded {
                MeshScreenState::Populated
            } else {
                MeshScreenState::Empty
            };
        }

        case_setup.wizard = self.case_setup.wizard.clone();
        case_setup.step_index = self.case_setup.step_index;
        case_setup.solved = self.case_setup.solved;
        case_setup.chord_m = self.case_setup.chord_m;
        case_setup.written_stamp = self.case_setup.written_stamp;
        case_setup
            .study
            .restore(&self.parameters, &self.study_matrix);
        case_setup.error_messages.clear();
        case_setup.show_step_errors = false;
        case_setup.state = if case_setup.wizard.solver_family.is_some() {
            CaseScreenState::Populated
        } else {
            CaseScreenState::Empty
        };

        if let Some(n) = self.run.num_cores {
            run.cores.set(n);
        }
    }
}

/// A base cell size or surface level taken from the geometry follows the geometry, which is
/// compared itself.
/// Filling it in (the first visit to the Mesh tab does) is not an edit of the project.
fn without_derived(mut settings: MeshSettings) -> MeshSettings {
    if settings.base_cell_size_derived {
        settings.base_cell_size = None;
        settings.base_cell_size_derived = false;
    }
    settings.surface_levels.retain(|level| !level.derived);
    settings
}
/// A cheap fingerprint of every screen's project state, for per-frame edit detection: the
/// imported mesh is represented by its revision counter and patch face lists by a fast word
/// hash, so the cost does not grow with the mesh's triangle count the way cloning and
/// comparing a whole `ProjectState` does.
pub fn fingerprint(screens: Screens<'_>) -> u64 {
    use std::hash::Hasher;

    #[derive(Serialize)]
    struct View<'a> {
        project: &'a Option<Project>,
        mesh_revision: u64,
        imported_file_name: &'a Option<String>,
        watertight_loop_count: usize,
        repair_report: &'a Option<RepairReport>,
        wrap_report: &'a Option<(WrapReport, Units)>,
        patch_names: Vec<&'a str>,
        domain: &'a DomainBox,
        refinement_boxes: &'a [RefinementBox],
        material_point: [f32; 3],
        transforms: &'a [geometry::transform::GeometryTransform],
        last_outcome: &'a Option<MeshRunOutcome>,
        override_recorded: bool,
        mesh_settings: MeshSettings,
        mesh_material_point: [f32; 3],
        mesh_num_cores: Option<u32>,
        mesh_disk_stamp: Option<u64>,
        mesh_built_from: Option<&'a str>,
        mesh_out_of_date: &'a Option<crate::mesh_currency::OutOfDate>,
        wizard: &'a WizardState,
        step_index: usize,
        solved: bool,
        written_stamp: Option<u64>,
        chord_m: Option<f64>,
        run_num_cores: Option<u32>,
        parameters: &'a study::ParameterSet,
        study_matrix: &'a Option<study::StudyMatrix>,
    }

    struct HashWriter(std::collections::hash_map::DefaultHasher);
    impl std::io::Write for HashWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.write(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let Screens {
        geometry,
        mesh,
        case_setup,
        run,
    } = screens;
    let view = View {
        project: &geometry.project,
        mesh_revision: geometry.mesh_revision,
        imported_file_name: &geometry.imported_file_name,
        watertight_loop_count: geometry.watertight_loop_count,
        repair_report: &geometry.repair_report,
        wrap_report: &geometry.wrap_report,
        patch_names: geometry
            .patches
            .patches
            .iter()
            .map(|p| p.name.as_str())
            .collect(),
        domain: &geometry.domain,
        refinement_boxes: &geometry.refinement_boxes,
        material_point: geometry.material_point,
        transforms: &geometry.transforms,
        last_outcome: &mesh.last_outcome,
        override_recorded: mesh.override_recorded,
        mesh_settings: without_derived(mesh.settings_for_save()),
        mesh_material_point: mesh.material_point,
        mesh_num_cores: mesh.cores.value,
        mesh_disk_stamp: mesh.disk_stamp,
        mesh_built_from: mesh.built_from.as_ref().map(|b| b.fingerprint.as_str()),
        mesh_out_of_date: &mesh.out_of_date,
        wizard: &case_setup.wizard,
        step_index: case_setup.step_index,
        solved: case_setup.solved,
        written_stamp: case_setup.written_stamp,
        chord_m: case_setup.chord_m,
        run_num_cores: run.cores.value,
        parameters: &case_setup.study.set,
        study_matrix: &case_setup.study.matrix.matrix,
    };
    let mut writer = HashWriter(std::collections::hash_map::DefaultHasher::new());
    // Serializing plain data into a hasher cannot fail.
    let _ = serde_json::to_writer(&mut writer, &view);
    let mut hasher = writer.0;
    for patch in &geometry.patches.patches {
        hasher.write_u64(fast_hash_u32s(&patch.face_indices));
    }
    hasher.finish()
}

/// FNV-style mixing over 64-bit words — several times faster than SipHash on large face
/// lists, and collision resistance against an adversary is not needed here.
fn fast_hash_u32s(data: &[u32]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ data.len() as u64;
    for chunk in data.chunks(2) {
        let word = chunk[0] as u64 | (chunk.get(1).copied().unwrap_or(0) as u64) << 32;
        h = (h ^ word)
            .wrapping_mul(0x0000_0100_0000_01B3)
            .rotate_left(23);
    }
    h
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::project::Units;
    use case_writer::wizard_state::{FieldCondition, PatchAssignment, PatchRole, SolverFamily};
    use meshing::quality_parser::QualityCheck;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn unique_path(label: &str) -> std::path::PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-project-state-test-{label}-{}-{n}.orion.json",
            std::process::id()
        ))
    }

    pub(crate) fn non_trivial_state() -> ProjectState {
        let mesh = TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        let mut patches = PatchSet::default();
        patches.name_patch(&[0], "inlet");
        // GEO-08: a non-default patch type survives the round trip.
        patches.patches[0].kind = geometry::patch::PatchKind::Inlet;
        ProjectState {
            project: Some(Project {
                name: "Wing Study".to_string(),
                units: Units::Meters,
            }),
            geometry: GeometryState {
                imported_mesh: Some(Arc::new(mesh)),
                imported_file_name: Some("wing.stl".to_string()),
                watertight_loop_count: 2,
                repair_report: Some(RepairReport {
                    loops_fixed: 2,
                    volume_before: 1.0,
                    volume_after: 1.001,
                    remaining_open_loops: 0,
                    duplicates_removed: 3,
                    degenerates_removed: 2,
                    normals_flipped: 4,
                }),
                wrap_report: Some((
                    WrapReport {
                        largest_deviation: 0.25,
                        wrapped_to_original: 0.25,
                        original_to_wrapped: 0.125,
                        ..WrapReport::default()
                    },
                    Units::Meters,
                )),
                patches,
                domain: DomainBox {
                    upstream_chords: 10.0,
                    downstream_chords: 20.0,
                    ..Default::default()
                },
                refinement_boxes: vec![RefinementBox {
                    center: [0.5, 0.5, 0.0],
                    half_extents: [0.5, 0.5, 0.1],
                }],
                material_point: [0.25, 0.5, 0.0],
                transforms: vec![
                    geometry::transform::GeometryTransform::Rotate {
                        axis: geometry::transform::Axis::Z,
                        degrees: 90.0,
                        center: [0.0; 3],
                    },
                    geometry::transform::GeometryTransform::Scale {
                        factors: [0.001; 3],
                        center: [0.0; 3],
                    },
                    geometry::transform::GeometryTransform::Translate {
                        offset: [1.0, 0.0, 0.0],
                    },
                    geometry::transform::GeometryTransform::Mirror {
                        axis: geometry::transform::Axis::Y,
                        offset: 0.0,
                    },
                ],
            },
            mesh: MeshState {
                last_outcome: Some(MeshRunOutcome {
                    stage_failed: None,
                    failure_cause: None,
                    log_text: "=== blockMesh ===\nok\n".to_string(),
                    checks: vec![QualityCheck {
                        name: "Skewness".to_string(),
                        value: 2.0,
                        value_text: "2".to_string(),
                        limit: "max 4".to_string(),
                        passed: true,
                        failed_cells: vec![],
                        failed_cells_problem: None,
                        advisory: None,
                        overridable_blocked: false,
                        problem: None,
                    }],
                    layer_coverage: vec![],
                    snappy_processes: Some(3),
                    cancelled: false,
                }),
                override_recorded: false,
                mesh_settings: MeshSettings {
                    base_cell_size: Some(0.5),
                    surface_levels: vec![meshing::case_writer::PatchLevels {
                        patch: "wing".to_string(),
                        min: 2,
                        max: 4,
                        derived: false,
                    }],
                    layers: meshing::case_writer::LayerSettings {
                        n_surface_layers: 5,
                        expansion_ratio: 1.1,
                        final_layer_thickness: 0.4,
                        min_thickness: 0.2,
                        first_layer_thickness_m: Some(2.5e-5),
                    },
                    feature_angle_deg: Some(45.0),
                    stages: meshing::case_writer::SnappyStages {
                        castellated: true,
                        snap: true,
                        add_layers: false,
                    },
                    ..MeshSettings::default()
                },
                material_point: [0.25, 0.5, 0.0],
                num_cores: Some(3),
                disk_stamp: Some(0x5eed_0001),
                built_from: Some(crate::mesh_currency::MeshBasis::from_case_inputs(
                    &serde_json::json!({
                        "geometry": { "domain": { "upstream_chords": 5.0 } },
                        "mesh_settings": { "base_cell_size": 0.5 },
                    }),
                )),
                out_of_date: Some(
                    crate::mesh_currency::OutOfDate::new(4, "Domain upstream (chords)")
                        .with_how(crate::mesh_currency::HowChanged::Suppressed),
                ),
            },
            case_setup: CaseSetupState {
                wizard: WizardState {
                    solver_family: Some(SolverFamily::SteadyIncompressibleRans),
                    patch_roles: vec![PatchAssignment {
                        patch_name: "inlet".to_string(),
                        mesh_patch_type: Some("wall".to_string()),
                        role: Some(PatchRole::Inlet),
                        velocity_condition: Some(FieldCondition::FixedValue),
                        pressure_condition: Some(FieldCondition::TotalPressure),
                    }],
                    inlet_velocity_text: "25".to_string(),
                    turbulence_intensity_text: "1".to_string(),
                    turbulence_length_scale_text: "0.07".to_string(),
                    kinematic_viscosity_text: "1.5e-5".to_string(),
                    wall_thermal: case_writer::wall_thermal::WallThermalKind::RadiativeEquilibrium,
                    wall_emissivity_text: "0.8".to_string(),
                    surroundings_temperature_text: "250".to_string(),
                    unit_system: case_writer::units::UnitSystem::Imperial,
                    ..WizardState::default()
                },
                step_index: 2,
                solved: false,
                chord_m: Some(1.0),
                written_stamp: Some(0x5eed_0002),
            },
            run: RunSettingsState { num_cores: Some(5) },
            history_files: Some(HistoryFiles::for_project("Wing Study")),
            parameters: {
                let mut set = study::ParameterSet::default();
                set.add(study::Parameter::new(
                    "alpha",
                    study::ParameterKind::Alpha,
                    4.0,
                ))
                .unwrap();
                set
            },
            study_matrix: Some(study::StudyMatrix::FullFactorial {
                factors: vec![study::Factor::new("alpha", &[0.0, 4.0, 8.0])],
            }),
        }
    }

    /// The project file round-trips the whole state through JSON with zero differences.
    #[test]
    fn test_save_then_load_round_trips_full_state() {
        let path = unique_path("round-trip");
        let original = non_trivial_state();

        project_store::atomic_write::save_json(&path, &original).unwrap();
        let loaded: ProjectState = project_store::atomic_write::load_json(&path).unwrap();

        assert_eq!(loaded, original);
        let _ = std::fs::remove_file(&path);
    }

    /// TOR-08-YN7t1Kz (from PR #30): a project saved before the mesh run's layer coverage was
    /// persisted (no `layer_coverage` key) still opens, with no coverage rows.
    #[test]
    fn test_project_saved_before_layer_coverage_still_loads() {
        let original = non_trivial_state();
        let mut json = serde_json::to_value(&original).unwrap();
        let outcome = json["mesh"]["last_outcome"].as_object_mut().unwrap();
        assert!(outcome.remove("layer_coverage").is_some());
        let path = unique_path("pre-layer-coverage");
        std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

        let loaded: ProjectState = project_store::atomic_write::load_json(&path).unwrap();

        let outcome = loaded.mesh.last_outcome.as_ref().unwrap();
        assert!(outcome.layer_coverage.is_empty());
        assert_eq!(loaded, original);
        let _ = std::fs::remove_file(&path);
    }

    /// Issue #125: a project saved before the wrap report was part of the state (no
    /// `wrap_report` key) still opens, with no report.
    #[test]
    fn test_project_saved_before_the_wrap_report_still_loads() {
        let original = non_trivial_state();
        assert!(original.geometry.wrap_report.is_some());
        let mut json = serde_json::to_value(&original).unwrap();
        let geometry = json["geometry"].as_object_mut().unwrap();
        assert!(geometry.remove("wrap_report").is_some());
        let path = unique_path("pre-wrap-report");
        std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

        let loaded: ProjectState = project_store::atomic_write::load_json(&path).unwrap();

        assert_eq!(loaded.geometry.wrap_report, None);
        let mut expected = original;
        expected.geometry.wrap_report = None;
        assert_eq!(loaded, expected);
        let _ = std::fs::remove_file(&path);
    }

    /// `capture`/`apply` round-trip through the real screen structs, not just the DTO.
    #[test]
    fn test_capture_then_apply_restores_screens_exactly() {
        let mut geometry = GeometryWorkspace::default();
        let mut mesh = MeshWorkspace::default();
        let mut case_setup = CaseSetupWizard::default();
        let mut run = RunMonitoring::default();
        let state = non_trivial_state();
        state.apply(ScreensMut {
            geometry: &mut geometry,
            mesh: &mut mesh,
            case_setup: &mut case_setup,
            run: &mut run,
        });

        let recaptured = ProjectState::capture(Screens {
            geometry: &geometry,
            mesh: &mesh,
            case_setup: &case_setup,
            run: &run,
        });
        assert_eq!(recaptured, state);
        assert_eq!(case_setup.state, CaseScreenState::Populated);
        assert_eq!(geometry.state, GeometryScreenState::Populated);
        // Issue #38: the restored Mesh Workspace knows the project's unit, so a restored
        // mesh's highlight converts back from metres.
        assert_eq!(
            mesh.length_unit,
            Some(meshing::case_writer::LengthUnit::Metre)
        );
    }

    /// Issue #38: a restored millimetre project's Mesh Workspace converts in millimetres.
    #[test]
    fn test_issue_38_apply_sets_mesh_length_unit_from_project() {
        let mut geometry = GeometryWorkspace::default();
        let mut mesh = MeshWorkspace::default();
        let mut case_setup = CaseSetupWizard::default();
        let mut run = RunMonitoring::default();
        let mut state = non_trivial_state();
        state.project.as_mut().unwrap().units = Units::Millimeters;
        state.apply(ScreensMut {
            geometry: &mut geometry,
            mesh: &mut mesh,
            case_setup: &mut case_setup,
            run: &mut run,
        });
        assert_eq!(
            mesh.length_unit,
            Some(meshing::case_writer::LengthUnit::Millimetre)
        );
    }

    /// The per-frame fingerprint changes on a small edit and on a mesh replacement, and is
    /// stable when nothing changed.
    #[test]
    fn test_fingerprint_tracks_edits() {
        let geometry = GeometryWorkspace::default();
        let mut mesh = MeshWorkspace::default();
        let case_setup = CaseSetupWizard::default();
        let run = RunMonitoring::default();
        let mut geometry = geometry;
        let fp = |g: &GeometryWorkspace, m: &MeshWorkspace| {
            fingerprint(Screens {
                geometry: g,
                mesh: m,
                case_setup: &case_setup,
                run: &run,
            })
        };
        let a = fp(&geometry, &mesh);
        assert_eq!(a, fp(&geometry, &mesh));
        geometry.domain.upstream_chords = 11.0;
        let b = fp(&geometry, &mesh);
        assert_ne!(a, b);
        geometry.set_shared_mesh(Some(Arc::new(TriangleMesh::default())));
        let c = fp(&geometry, &mesh);
        assert_ne!(b, c);
        mesh.cores.set(mesh.cores.value.unwrap_or(1) + 1);
        assert_ne!(c, fp(&geometry, &mesh));
    }

    /// A well-formed state (this fixture) must validate.
    #[test]
    fn test_validate_accepts_non_trivial_state() {
        assert_eq!(non_trivial_state().validate(), Ok(()));
    }

    /// Security: a history-file reference that does not match the project's own name (e.g. a
    /// path elsewhere on disk) is rejected.
    #[test]
    fn test_validate_rejects_foreign_history_file_reference() {
        let mut state = non_trivial_state();
        state.history_files.as_mut().unwrap().run_history = "../../elsewhere.json".to_string();
        assert!(state.validate().is_err());
    }

    /// Security: a hand-edited refinement level (huge, or min above max) is rejected before it
    /// can reach snappyHexMeshDict or overflow the Suggested Fix's level + 1.
    #[test]
    fn test_validate_rejects_out_of_range_mesh_settings() {
        let mut state = non_trivial_state();
        state.mesh.mesh_settings.surface_levels[0].max = u32::MAX;
        assert!(state.validate().is_err());
        let mut state = non_trivial_state();
        state.mesh.mesh_settings.surface_levels[0].min = 3;
        state.mesh.mesh_settings.surface_levels[0].max = 1;
        assert!(state.validate().is_err());
        let mut state = non_trivial_state();
        state.mesh.mesh_settings.base_cell_size = Some(-1.0);
        assert!(state.validate().is_err());
        let mut state = non_trivial_state();
        state.mesh.mesh_settings.legacy_level_min = Some(3);
        state.mesh.mesh_settings.legacy_level_max = Some(1);
        assert!(state.validate().is_err());
    }

    /// Security: an out-of-range triangle vertex index must be rejected, not reach `apply` where
    /// `vertices[idx]` would panic.
    #[test]
    fn test_validate_rejects_out_of_range_triangle_index() {
        let mut state = non_trivial_state();
        Arc::make_mut(state.geometry.imported_mesh.as_mut().unwrap()).triangles[0][0] = 999;
        assert!(state.validate().is_err());
    }

    /// Security: a patch referencing a face index beyond the mesh's triangle count must be
    /// rejected, not reach `apply` where later face lookups would panic.
    #[test]
    fn test_validate_rejects_out_of_range_patch_face_index() {
        let mut state = non_trivial_state();
        state.geometry.patches.patches[0].face_indices = vec![999];
        assert!(state.validate().is_err());
    }

    /// Security: a non-finite vertex coordinate must be rejected.
    #[test]
    fn test_validate_rejects_non_finite_vertex() {
        let mut state = non_trivial_state();
        Arc::make_mut(state.geometry.imported_mesh.as_mut().unwrap()).vertices[0] =
            [f32::NAN, 0.0, 0.0];
        assert!(state.validate().is_err());
    }

    /// Security: a patch name that would inject dict syntax into a generated
    /// `snappyHexMeshDict` (via `meshing::case_writer`) must be rejected before `apply`, not
    /// just at the point `write_case` happens to run.
    #[test]
    fn test_validate_rejects_dict_injection_patch_name() {
        let mut state = non_trivial_state();
        state.geometry.patches.patches[0].name = "inlet } }; patch { type wall".to_string();
        assert!(state.validate().is_err());
    }

    /// Security: a project name containing path-traversal characters must be rejected, even
    /// though it only ever reaches `validate` via a loaded/recovered file, not the New Project
    /// dialog's own `name_problem` check.
    #[test]
    fn test_validate_rejects_path_traversal_project_name() {
        let mut state = non_trivial_state();
        state.project.as_mut().unwrap().name = "../../escape".to_string();
        assert!(state.validate().is_err());
    }
}

#[cfg(test)]
#[path = "schema_guard_tests.rs"]
pub(crate) mod schema_guard_tests;
