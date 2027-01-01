//! The Mesh Workspace — runs `blockMesh` then `snappyHexMesh`, checks mesh quality, and
//! gates the Case Setup workflow-bar tab behind every check passing or a justified override
//! (Epic REIorbV). Mirrors `GeometryWorkspace`'s background-thread-plus-channel pattern for its
//! own Loading state.

use crate::screens::mesh_resolution::{ResolutionAction, ResolutionPanel};
use crate::widgets::core_count::CoreCountField;
use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::group::GroupExt;
use geometry::domain::{DomainBox, MaterialPointProblem, RefinementBox};
use geometry::mesh::TriangleMesh;
use geometry::patch::PatchSet;
use meshing::case_writer::{LengthUnit, MeshSettings};
use meshing::layer_coverage::LayerCoverage;
use meshing::poly_topology::{CellHighlight, PolyTopology};
use meshing::quality_parser::QualityCheck;
use meshing::runner::{
    run_mesh_sequence_with_options, FailureCause, MeshRunOptions, MeshRunOutcome, MeshStage,
};
use meshing::suggested_fix::SuggestedFix;
use meshing::yplus::{self, YPlusInputs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, OpenFoamInstallation};

/// MSH-35: the Mesh Workspace switch that writes the checked mesh for ParaView.
pub const EXPORT_VTK_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.export_vtk_label");

/// MSH-35: what the report says about the ParaView file of the last run: where it is (relative
/// to the case) and whether its cell count, read back from the file, is the mesh's.
pub fn vtk_export_text(case_dir: &std::path::Path, mesh_cells: Option<usize>) -> Option<String> {
    let files = meshing::vtk_mesh::find_files(case_dir)?;
    let shown = files
        .multiblock
        .strip_prefix(case_dir)
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|_| files.multiblock.file_name().unwrap_or_default().into())
        .to_string_lossy() // path-ok: relative to the case, or the file name alone
        .replace('\\', "/");
    Some(
        match (
            meshing::vtk_mesh::vtu_cell_count(&files.internal),
            mesh_cells,
        ) {
            (Ok(n), Some(mesh)) if n as usize == mesh => {
                ui_text::tr!(
                    "mesh_workspace.paraview_file_cells_the_same_as",
                    shown = shown,
                    n = n
                )
            }
            (Ok(n), Some(mesh)) => ui_text::tr!(
                "mesh_workspace.paraview_file_has_cells_but_the",
                shown = shown,
                n = n,
                mesh = mesh
            ),
            (Ok(n), None) => {
                ui_text::tr!("mesh_workspace.paraview_file_cells", shown = shown, n = n)
            }
            (Err(e), _) => ui_text::tr!(
                "mesh_workspace.paraview_file_could_not_be_checked",
                shown = shown,
                e = e
            ),
        },
    )
}

/// MSH-04: the Mesh Workspace switch that converts the finished mesh to polyhedral cells.
pub const POLYHEDRAL_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.polyhedral_label");
/// MSH-04: shown under the switch while it is on.
pub const POLYHEDRAL_NOTE: ui_text::Text = ui_text::text!("mesh_workspace.polyhedral_note");
/// Label of the Mesh Workspace's log action on a failure banner.
pub const VIEW_LOG_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.view_log_label");
/// Label of the Error state's way back: starts a new mesh run with the current settings.
pub const REMESH_LABEL: &str = "Re-mesh";
/// Issue #101 review: the button shown while the mesher is stopping — ends it at once.
pub const KILL_NOW_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.kill_now_label");
/// Issue #81: the note under the Mesh Check table when it has advisory rows.
pub const ADVISORY_NOTE: ui_text::Text = ui_text::text!("mesh_workspace.advisory_note");
/// BAS-07 (and TOR-02-eWkXWt8 / TOR-01-1Dpr8YH, which it tightens): Cancel is offered with
/// the progress indicator, once an operation has been going 1 s — so every operation over
/// 1 s, and therefore every one over 10 s, can be cancelled. The one value every screen uses.
pub const CANCEL_AFTER: Duration = Duration::from_secs(1);

/// The justification field's stable id (focus target on a rejected submit).
pub fn override_justification_field_id() -> egui::Id {
    egui::Id::new("mesh_override_justification_field")
}

/// MSH-14: the Layer Coverage summary line — wall faces that got layers, the percentage exactly
/// as snappyHexMesh's log printed it.
pub fn wall_face_coverage_text(c: &meshing::layer_coverage::WallFaceCoverage) -> String {
    ui_text::tr!(
        "mesh_workspace.wall_faces_with_layers_of_faces",
        percent = c.percent,
        extruded_faces = c.extruded_faces,
        total_faces = c.total_faces
    )
}

/// MSH-13: the y-plus calculator's button that sizes the boundary layers from its result.
pub const USE_FIRST_LAYER_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.use_first_layer_label");
/// MSH-13: the button that goes back to layers sized relative to the cell.
pub const RELATIVE_LAYERS_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.relative_layers_label");

/// MSH-13: the layer settings' line while an absolute first layer is set.
pub fn first_layer_text(t: f64) -> String {
    ui_text::tr!(
        "mesh_workspace.first_layer_thickness_m_from_the",
        t = format!("{:.3e}", t)
    )
}

/// TOR-02-u3UOhXx / UX Baseline "Screen states": the Layer Coverage section when the last
/// run's snappyHexMesh log has no layer-addition summary.
pub const LAYER_COVERAGE_EMPTY_TEXT: ui_text::Text =
    ui_text::text!("mesh_workspace.layer_coverage_empty_text");

/// TOR-02-Ioz8qju: the y-plus calculator's fields, in order: (label, name in messages, unit).
pub const YPLUS_FIELDS: [(ui_text::Text, ui_text::Text, ui_text::Text); 5] = [
    (
        ui_text::text!("mesh_workspace.freestream_speed_m_s"),
        ui_text::text!("mesh_workspace.freestream_speed"),
        ui_text::text!("mesh_workspace.m_s"),
    ),
    (
        ui_text::text!("mesh_workspace.reference_length_m"),
        ui_text::text!("mesh_workspace.reference_length"),
        ui_text::text!("mesh_workspace.m"),
    ),
    (
        ui_text::text!("mesh_workspace.density_kg_m_3"),
        ui_text::text!("mesh_workspace.density"),
        ui_text::text!("mesh_workspace.kg_m_3"),
    ),
    (
        ui_text::text!("mesh_workspace.kinematic_viscosity_m_2_s"),
        ui_text::text!("mesh_workspace.kinematic_viscosity"),
        ui_text::text!("mesh_workspace.m_2_s"),
    ),
    (
        ui_text::text!("mesh_workspace.target_y_plus_2"),
        ui_text::text!("mesh_workspace.target_y_plus"),
        ui_text::text!("mesh_workspace.dimensionless"),
    ),
];

/// The y-plus calculator field `i`'s stable id (focus target on a rejected Calculate).
pub fn yplus_field_id(i: usize) -> egui::Id {
    egui::Id::new(("yplus_field", i))
}

/// The Override dialog's window title — also its `egui::Window` id source.
pub const OVERRIDE_DIALOG_TITLE: ui_text::Text =
    ui_text::text!("mesh_workspace.override_dialog_title");

/// REL-08: the full meshing sequence with a checkpoint in the case folder for as long as it
/// runs, updated with each stage the run reaches (the caller removes it when the run is over).
fn run_checkpointed_mesh(
    backend: &mut (dyn Backend + Send),
    installation: &OpenFoamInstallation,
    case_dir: &std::path::Path,
    checkpoint: &meshing::checkpoint::MeshCheckpoint,
    cancelled: &AtomicBool,
    kill_now: &AtomicBool,
    current_stage: &Mutex<Option<meshing::runner::MeshStage>>,
) -> MeshRunOutcome {
    if let Err(e) = checkpoint.write(case_dir) {
        tracing::warn!("the meshing checkpoint could not be written: {e}");
    }
    run_mesh_sequence_with_options(
        backend,
        installation,
        case_dir,
        checkpoint.num_cores.unwrap_or(1),
        MeshRunOptions {
            polyhedral: checkpoint.polyhedral,
            topo_set: checkpoint.topo_set,
            create_baffles: checkpoint.create_baffles,
            export_vtk: checkpoint.export_vtk,
        },
        cancelled,
        kill_now,
        &|stage| {
            if let Ok(mut current) = current_stage.lock() {
                *current = Some(stage);
            }
            if let Err(e) = checkpoint.at_stage(stage.program()).write(case_dir) {
                tracing::warn!("the meshing checkpoint could not be updated: {e}");
            }
        },
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenState {
    Loading,
    Empty,
    Error,
    Populated,
}

/// The file "View log" writes in the case folder (issue #151: banners name it from here).
pub const MESH_RUN_LOG_FILE: &str = "mesh-run.log";

/// MSH-33: one check's failed cells in the colour map.
#[derive(Clone, Debug, PartialEq)]
pub struct HighlightLayer {
    pub check_name: String,
    pub colour: crate::theme::Rgb,
    pub highlight: CellHighlight,
}

/// MSH-33: the colour map switch and the cell-set choice.
/// RUN-02: checks the existing mesh alone.
pub const CHECK_ONLY_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.check_only_label");
/// REL-08: the notice after a meshing run was cut off, and its two controls.
pub const INTERRUPTED_HEADING: ui_text::Text = ui_text::text!("mesh_workspace.interrupted_heading");
pub const RERUN_INTERRUPTED_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.rerun_interrupted_label");
pub const DISMISS_INTERRUPTED_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.dismiss_interrupted_label");
/// MSH-05: the control that imports a Gmsh or Fluent mesh file.
pub const IMPORT_MESH_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.import_mesh_label");
/// INT-09 / INT-10: the control that writes the mesh to a Gmsh or VTK file.
pub const EXPORT_MESH_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.export_mesh_label");
/// The tooltip of every Import mesh button.
const IMPORT_MESH_TIP: ui_text::Text = ui_text::text!("mesh_workspace.import_mesh_tip");
pub const COLOUR_BY_CHECK_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.colour_by_check_label");
pub const CELL_SET_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.cell_set_label");
pub const NO_CELL_SET: ui_text::Text = ui_text::text!("mesh_workspace.no_cell_set");

/// MSH-21 / MSH-22: the guidance section's heading and the LES input's label.
/// The viewport outline of the rotating zone (UIX-09).
pub const ROTATING_ZONE_OUTLINE: ui_text::Text =
    ui_text::text!("mesh_workspace.rotating_zone_outline");
pub const GUIDANCE_HEADING: ui_text::Text = ui_text::text!("mesh_workspace.guidance_heading");
pub const LES_LENGTH_SCALE_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.les_length_scale_label");
/// MSH-23: the interface band field's caption.
pub const INTERFACE_BAND_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.interface_band_label");
/// MSH-24: the interface cell size fields' captions.
pub const INTERFACE_FLUID_CELL_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.interface_fluid_cell_label");
pub const INTERFACE_SOLID_CELL_LABEL: ui_text::Text =
    ui_text::text!("mesh_workspace.interface_solid_cell_label");
/// MSH-25: the chord field's caption.
pub const CHORD_LABEL: ui_text::Text = ui_text::text!("mesh_workspace.chord_label");
/// MSH-19: the heading of the solver family guidance.
pub const SOLVER_FAMILY_HEADING: ui_text::Text =
    ui_text::text!("mesh_workspace.solver_family_heading");

pub struct MeshWorkspace {
    pub state: ScreenState,
    pub error: Option<ErrorBanner>,
    pub mesh_started_at: Option<Instant>,
    /// Epic 5VCJdAl: the OpenFOAM installation the current (or last) mesh run uses — chosen
    /// in Settings > OpenFOAM.
    pub installation: Option<OpenFoamInstallation>,

    pending_mesh: Option<mpsc::Receiver<MeshRunOutcome>>,
    /// RUN-01: what the Empty state says after the pitzDaily template was copied in.
    pub template_note: Option<String>,
    /// Checked by the background thread between polls, so Cancel stops the run promptly rather
    /// than just abandoning its channel (TOR-02-eWkXWt8). A fresh flag per run: a quick re-mesh
    /// after Cancel can never un-cancel the previous run's still-stopping thread.
    mesh_cancelled: Arc<AtomicBool>,
    /// Issue #101 review: "Kill now" while the mesher is stopping — the run thread ends it at
    /// once instead of waiting out the stop timeout. A fresh flag per run.
    mesh_kill_now: Arc<AtomicBool>,
    /// Issue #101: Cancel was clicked and the mesher has not ended yet. The screen stays in
    /// Loading ("Stopping the mesher…") until the run thread reports back, so no new run can
    /// start on top of a process that is still writing the case.
    mesh_stopping: bool,
    /// The background thread of the latest run (kept so a test can observe it stopping).
    mesh_thread: Option<std::thread::JoinHandle<()>>,
    /// TOR-02-yyvFKQN: the stage the background run is in, for the progress indicator.
    current_stage: Arc<Mutex<Option<MeshStage>>>,

    /// The last completed run's outcome (its quality checks and log), once one has finished.
    pub last_outcome: Option<MeshRunOutcome>,
    /// TOR-02-Yo3vqyT: which Mesh Check row is selected, if any — drives the viewport's
    /// highlighted cells.
    pub highlighted_check: Option<usize>,
    /// Issue #83 review: the S-01 field a refused Mesh named, for gui.rs to switch to S-01 and
    /// focus it (taken once), or `None`.
    pub s01_focus: Option<crate::screens::geometry_workspace::S01Field>,
    /// Issue #125: the "Cannot mesh" banner a refused Mesh raised for an invalid S-01 value, and
    /// the state it replaced — so it can be dropped, and that state restored, once every S-01
    /// value is valid again (`clear_s01_field_banner`), not only when the user dismisses it.
    s01_banner: Option<(ErrorBanner, ScreenState)>,
    /// TOR-02-Yo3vqyT: the viewport geometry for exactly the selected check's failed cells.
    pub highlight: Option<CellHighlight>,
    /// Why the selected failed check's cells can't be highlighted (shown instead of silently
    /// highlighting nothing).
    pub highlight_problem: Option<String>,
    /// MSH-33: every failed check's cells at once, each check in its own colour (empty while
    /// the colour map is off).
    pub highlight_layers: Vec<HighlightLayer>,
    /// MSH-33: the cell or face set under `constant/polyMesh/sets/` chosen in "Cell set".
    pub selected_set: Option<String>,
    /// MSH-33: the sets "Cell set" offers, read once per mesh run (`None` = not read yet).
    available_sets: Option<Vec<String>>,
    /// UIX-36: the input whose "Pick" button is armed (set by `gui.rs`).
    pub pick_armed: Option<crate::picking::PickTarget>,
    /// UIX-36: the cell-set "Pick" button pressed this frame, for `gui.rs` to arm.
    pub pick_request: Option<crate::picking::PickTarget>,
    /// The last run's `constant/polyMesh` topology, read on first need.
    topology: Option<Arc<PolyTopology>>,
    /// F19: the boundary surface drawn for a mesh with no geometry, and the topology it is from.
    boundary_view: Option<(Arc<PolyTopology>, Arc<TriangleMesh>)>,

    /// TOR-02-tJ0k0k0: the snappyHexMesh settings the last run wrote (resolution from
    /// `resolution`, layers edited here); a Suggested Fix changes these before re-meshing.
    pub mesh_settings: MeshSettings,
    /// Issue #55 (Epic wrFr73e): the base cell size, surface levels, and refinement zones, as
    /// editable fields with geometry-derived defaults.
    pub resolution: ResolutionPanel,
    /// The geometry the last run meshed (what the sharp-feature rule inspects).
    meshed_geometry: Option<TriangleMesh>,
    /// TOR-02-tJ0k0k0: the documented remedy for the last run's failure pattern, if any.
    pub suggested_fix: Option<SuggestedFix>,
    /// Issue #62: why no Suggested Fix could be worked out for a failing mesh, when the mesh
    /// could not be read back (a pre-SI case, or one with no blockMeshDict). The card then shows
    /// this instead of vanishing without a word.
    pub suggested_fix_problem: Option<String>,

    /// TOR-02-hE7TqDN / TOR-02-JUj2d4X: true once a justified override has been recorded for
    /// the current run — a fresh `begin_mesh` call clears this, so an override never silently
    /// covers a later, different mesh.
    pub override_recorded: bool,
    pub override_dialog_open: bool,
    pub override_justification: String,
    /// `true` until the override dialog has requested its initial focus on "Cancel" (the safe
    /// default) for the frame it opened.
    pub override_needs_initial_focus: bool,
    /// Set after a submission `submit_override` rejected (an empty justification); shown next
    /// to the field until the dialog is closed or resubmitted (Forms TOR: the error stays next
    /// to the field that caused it, naming the fix).
    pub override_validation_error: Option<String>,
    /// Forms TOR: a rejected submission moves focus to the justification field next frame.
    pub override_focus_field: bool,
    /// The override could not be written to the change history (problem + next action).
    pub override_write_error: Option<ErrorBanner>,
    /// The "Override…" button's id — where focus returns when the dialog closes.
    pub override_button_id: Option<egui::Id>,
    /// Tab presses (`true` = Shift+Tab) taken out of the raw input while the modal dialog is
    /// open, replayed as focus moves within it.
    pending_modal_tabs: Vec<bool>,
    /// "View log" could not write/open the log (problem + next action).
    pub log_problem: Option<String>,
    /// Issue #57: the stamp of the mesh files when `last_outcome` was made
    /// (`case_files::mesh_stamp`), saved with the project state.
    pub disk_stamp: Option<u64>,
    /// Epic czhzI0d (TOR-06-7j3FtMm / TOR-06-EA4pCRv): what the current mesh was built from, and
    /// the mark that a suppression or roll-back changed it (see `crate::mesh_currency`). Saved
    /// with the project state.
    pub built_from: Option<crate::mesh_currency::MeshBasis>,
    pub out_of_date: Option<crate::mesh_currency::OutOfDate>,
    /// The basis of the run in flight (`gui.rs` takes it when the run starts); it becomes
    /// `built_from` only if that run succeeds, and then clears `out_of_date`.
    pub pending_basis: Option<crate::mesh_currency::MeshBasis>,
    /// REL-08: the checkpoint a meshing run left in the case folder when the application was cut
    /// off (`None`: nothing was cut off, or the notice was dismissed), and the case folder it
    /// was looked for in last.
    pub interrupted: Option<meshing::checkpoint::MeshCheckpoint>,
    interrupted_checked_for: Option<PathBuf>,
    /// Issue #98: the state an OpenFOAM-installation refusal replaced — restored as soon as a
    /// usable installation is chosen (`clear_refusal`), so Mesh/Re-mesh is offered again.
    refused_from: Option<ScreenState>,
    /// Issue #98 review: move focus to the restored Mesh/Re-mesh control (`focus_restored_control`).
    focus_after_refusal: bool,

    pub case_dir: PathBuf,

    /// TOR-02-LHT4CV6: the material point checked before any mesher process starts. Set from
    /// the Geometry Workspace; defaults to the origin, which is almost never a correct
    /// placement for real geometry, so a real project is expected to set this explicitly.
    pub material_point: [f32; 3],
    /// Issue #38 / TOR-01-SSU1p1F: the project's length unit — the unit the geometry, the
    /// refinement boxes, and the material point are in. The case is written in metres from it,
    /// and the SI mesh read back (failed-cell highlight, Suggested Fix) is converted back to it.
    /// Set from the project (`gui.rs`, `project_state.rs`); `None` (no project) blocks meshing
    /// with a named next step — never a default unit.
    pub length_unit: Option<LengthUnit>,
    /// TOR-02-beIdTso: the project's parallel core count — defaults to physical cores minus
    /// one, and is the same project value Run & Monitoring uses (TOR-04-RGQuJRC; `gui.rs`
    /// keeps the two screens' fields in step).
    pub cores: CoreCountField,

    /// TOR-02-Ioz8qju: the y-plus calculator's input fields (kept as text so an in-progress or
    /// invalid edit doesn't get silently coerced) and its last result.
    pub yplus_freestream_speed: String,
    pub yplus_reference_length: String,
    pub yplus_density: String,
    pub yplus_viscosity: String,
    pub yplus_target_y_plus: String,
    pub yplus_result: Option<Result<f64, String>>,
    /// MSH-21: the wall treatment the guidance is for (Case Setup's choice, kept in step by
    /// the app); a change puts its y+ target into the calculator.
    pub wall_treatment: Option<meshing::guidance::WallTreatment>,
    /// MSH-22: the LES estimator's integral length scale as typed, and its problem.
    pub les_length_scale: String,
    pub les_length_scale_error: Option<String>,
    /// MSH-19: the solver family the guidance is for (Case Setup's physics type, kept in step
    /// by the app).
    pub physics: Option<case_writer::physics::PhysicsType>,
    /// MSH-23: the interface band's thickness as typed.
    pub interface_band: String,
    /// MSH-24: the fluid and solid cell sizes at the interface as typed.
    pub interface_fluid_cell: String,
    pub interface_solid_cell: String,
    /// MSH-25: the chord as typed, for the leading-edge cell size.
    pub chord: String,
    /// MSH-26 / MSH-27: the rotating zone switch, its fields as typed, the problem with one
    /// (field index) and the field that takes focus next frame after a refused Mesh.
    pub rotor_enabled: bool,
    /// UIX-37: the settings panel's search box and advanced toggle.
    pub options_view: crate::option_panel::PanelView,
    pub rotor_fields: super::rotor_fields::RotorFields,
    pub rotor_error: Option<(usize, String)>,
    pub rotor_focus: Option<usize>,
    /// MSH-28 / MSH-29: the rotating AMI zones as typed, and the problem with them, if any.
    pub ami_fields: super::ami_fields::AmiFields,
    pub ami_error: Option<super::ami_fields::AmiProblem>,
    /// MSH-16: the adaptive refinement fields as typed, and the problem with one, if any.
    pub adaptive_fields: super::adaptive_fields::AdaptiveFields,
    pub adaptive_error: Option<(usize, String)>,
    /// UX Baseline "Forms": the invalid field (index into `YPLUS_FIELDS`) and its message.
    pub yplus_error: Option<(usize, String)>,
    /// The field that takes focus next frame after a rejected Calculate.
    pub yplus_focus: Option<usize>,
}

impl Default for MeshWorkspace {
    fn default() -> Self {
        Self {
            state: ScreenState::Empty,
            error: None,
            mesh_started_at: None,
            installation: None,
            pending_mesh: None,
            template_note: None,
            mesh_cancelled: Arc::new(AtomicBool::new(false)),
            mesh_kill_now: Arc::new(AtomicBool::new(false)),
            mesh_stopping: false,
            mesh_thread: None,
            current_stage: Arc::new(Mutex::new(None)),
            last_outcome: None,
            highlighted_check: None,
            s01_focus: None,
            s01_banner: None,
            highlight: None,
            highlight_problem: None,
            highlight_layers: Vec::new(),
            selected_set: None,
            available_sets: None,
            pick_armed: None,
            pick_request: None,
            topology: None,
            boundary_view: None,
            mesh_settings: MeshSettings::default(),
            resolution: ResolutionPanel::default(),
            meshed_geometry: None,
            suggested_fix: None,
            suggested_fix_problem: None,
            override_recorded: false,
            override_dialog_open: false,
            override_justification: String::new(),
            override_needs_initial_focus: true,
            override_validation_error: None,
            override_focus_field: false,
            override_write_error: None,
            override_button_id: None,
            pending_modal_tabs: Vec::new(),
            log_problem: None,
            disk_stamp: None,
            built_from: None,
            out_of_date: None,
            pending_basis: None,
            interrupted: None,
            interrupted_checked_for: None,
            refused_from: None,
            focus_after_refusal: false,
            case_dir: crate::project::unsaved_case_dir(),
            material_point: [0.0, 0.0, 0.0],
            length_unit: None,
            cores: CoreCountField::detect(),
            yplus_freestream_speed: String::new(),
            yplus_reference_length: String::new(),
            yplus_density: String::new(),
            yplus_viscosity: String::new(),
            yplus_target_y_plus: String::new(),
            wall_treatment: None,
            les_length_scale: String::new(),
            les_length_scale_error: None,
            physics: None,
            interface_band: String::new(),
            interface_fluid_cell: String::new(),
            interface_solid_cell: String::new(),
            chord: String::new(),
            rotor_enabled: false,
            options_view: Default::default(),
            rotor_fields: Default::default(),
            rotor_error: None,
            rotor_focus: None,
            ami_fields: Default::default(),
            ami_error: None,
            adaptive_fields: Default::default(),
            adaptive_error: None,
            yplus_result: None,
            yplus_error: None,
            yplus_focus: None,
        }
    }
}

impl MeshWorkspace {
    /// TOR-02-yyvFKQN / TOR-02-eWkXWt8: writes the case (blockMeshDict/snappyHexMeshDict/the
    /// geometry STL) and starts `blockMesh` → `snappyHexMesh` → `checkMesh` on a background
    /// thread, entering the Loading state so the UI keeps drawing a progress indicator (and,
    /// after 10s, a Cancel control) while the run is in flight.
    ///
    /// Returns `true` once it has (re)written the case's files, so the caller knows a case that
    /// Case Setup already wrote no longer holds the solver's dicts (PR #56 review: re-meshing
    /// replaces `controlDict`, `fvSchemes`, and `fvSolution` with their meshing versions).
    ///
    /// Issue #55 (Epic wrFr73e), before anything is written or started:
    /// - the resolution fields are parsed (TOR-02-YcWdTQp, TOR-02-vxorSeC: an invalid field
    ///   shows its problem and fix next to it, takes focus, and nothing starts);
    /// - meshing is blocked when the domain does not enclose every named patch (TOR-02-nR3Jm1M).
    ///
    /// Once the case is written, the run's resolution is recorded in the change history under
    /// `project` (directory, name), each value marked as a geometry-derived default or a user
    /// value (TOR-02-uCWaKpo). After the run, the background thread adds the "Named patches"
    /// check (TOR-02-EioUsOx).
    #[allow(clippy::too_many_arguments)]
    pub fn begin_mesh(
        &mut self,
        mesh: &TriangleMesh,
        domain: &DomainBox,
        refinement_boxes: &[RefinementBox],
        patches: &PatchSet,
        installation: &OpenFoamInstallation,
        project: Option<(&std::path::Path, &str)>,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send> + Send + 'static,
    ) -> bool {
        // Issue #101: never start on top of a mesher that is still stopping.
        if self.mesh_stopping {
            return false;
        }
        // Issue #83 review: an invalid S-01 domain or refinement-box value is named first, with
        // the field's own message (an invalid chord would otherwise read as "material point
        // outside the domain", and an invalid box as an unwritable folder). `s01_focus` tells
        // gui.rs which S-01 field to focus.
        if let Some((field, problem)) =
            crate::screens::geometry_workspace::first_invalid_s01_field(domain, refinement_boxes)
        {
            let banner = Self::s01_field_banner(&problem);
            if !self.showing_s01_field_banner() {
                let replaced = match self.state {
                    ScreenState::Populated => ScreenState::Populated,
                    _ => ScreenState::Empty,
                };
                self.s01_banner = Some((banner.clone(), replaced));
            } else if let Some((shown, _)) = &mut self.s01_banner {
                *shown = banner.clone();
            }
            self.error = Some(banner);
            self.state = ScreenState::Error;
            self.s01_focus = Some(field);
            return false;
        }
        if let Some(banner) = Self::check_material_point(mesh, domain, self.material_point) {
            self.error = Some(banner);
            self.state = ScreenState::Error;
            return false;
        }
        self.resolution
            .sync(mesh, domain, patches, refinement_boxes);
        let Some(mut settings) = self.resolution.parse_for_mesh(self.mesh_settings.layers) else {
            // TOR-02-YcWdTQp: the problem is shown next to its field; nothing starts.
            return false;
        };
        settings.feature_angle_deg = self.mesh_settings.feature_angle_deg;
        settings.stages = self.mesh_settings.stages;
        settings.polyhedral = self.mesh_settings.polyhedral;
        settings.export_vtk = self.mesh_settings.export_vtk;
        // MSH-34: the snappyHexMesh controls a Suggested Fix set are kept for the run.
        settings.tuning = self.mesh_settings.tuning;
        // MSH-16: an adaptive refinement field with a bad value is refused next to the field.
        settings.adaptive = match self.adaptive_for_run() {
            Ok(adaptive) => adaptive,
            Err(()) => return false,
        };
        // MSH-28: an AMI zone with a bad field is refused next to the field.
        settings.ami_zones = match self.ami_for_run() {
            Ok(zones) => zones,
            Err(()) => return false,
        };
        // MSH-26: a rotating zone with a bad field is refused next to the field.
        settings.rotor_zone = match self.rotor_for_run() {
            Ok(zone) => zone,
            Err(()) => return false,
        };
        if let Some(patch) = meshing::case_writer::patch_outside_domain(mesh, patches, domain) {
            self.error = Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.cannot_mesh_patch_lies_on_or", patch = patch),
                ui_text::tr!(
                    "mesh_workspace.set_the_upstream_and_downstream_distances",
                    patch = patch
                ),
                ui_text::tr!("mesh_workspace.ok"),
            ));
            self.state = ScreenState::Error;
            return false;
        }
        let Some(unit) = self.length_unit else {
            self.error = Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.cannot_mesh_the_project_has_no"),
                ui_text::tr!("mesh_workspace.create_a_project_with_new_project"),
                ui_text::tr!("mesh_workspace.ok"),
            ));
            self.state = ScreenState::Error;
            return false;
        };
        let Some(num_cores) = self.cores.value else {
            self.error = Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.cannot_mesh_the_project_has_no_2"),
                ui_text::tr!("mesh_workspace.enter_a_core_count_from_1"),
                ui_text::tr!("mesh_workspace.ok"),
            ));
            self.state = ScreenState::Error;
            return false;
        };

        // Epic hjPfSiw (TOR-02-EOJS2ka): shells whose estimated cell count is above the case's
        // limit are refused here, before any file is written or process started.
        // `write_case` repeats this check for every other route; here it shows the banner.
        if let Err(message) = meshing::case_writer::check_shell_cell_limit(mesh, domain, &settings)
        {
            let (problem, fix) = message.split_once(" Use fewer").map_or(
                (message.clone(), String::new()),
                |(p, rest)| {
                    (
                        p.to_string(),
                        ui_text::tr!("mesh_workspace.use_fewer", rest = rest),
                    )
                },
            );
            self.error = Some(ErrorBanner::new(
                problem,
                fix,
                ui_text::tr!("mesh_workspace.ok"),
            ));
            self.state = ScreenState::Error;
            return false;
        }

        self.mesh_settings = settings;
        if let Err(e) = meshing::case_writer::write_case(
            &self.case_dir,
            mesh,
            unit,
            domain,
            refinement_boxes,
            patches,
            self.material_point,
            &self.mesh_settings,
        ) {
            self.error = Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.could_not_start_meshing_the_case"),
                ui_text::tr!("mesh_workspace.check_the_project_folder_is_writable", e = e),
                ui_text::tr!("mesh_workspace.retry"),
            ));
            self.state = ScreenState::Error;
            // Some files may already have been replaced before the failure.
            return true;
        }

        // TOR-02-uCWaKpo: the run's resolution, each value tagged with where it came from.
        if let Some((project_dir, project_name)) = project {
            if let Err(e) = change_history::append_entry(
                project_dir,
                project_name,
                &change_history::ChangeEntry {
                    timestamp: change_history::now_rfc3339(),
                    kind: "mesh_resolution".to_string(),
                    description: ResolutionPanel::history_description(
                        &self.mesh_settings,
                        unit.label(),
                    ),
                    ..Default::default()
                },
            ) {
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("mesh_workspace.could_not_start_meshing_the_run", e = e),
                    ui_text::tr!("mesh_workspace.check_the_project_folder_is_writable_2"),
                    ui_text::tr!("mesh_workspace.ok"),
                ));
                self.state = ScreenState::Error;
                return true;
            }
        }
        let named_patches = meshing::case_writer::named_patches_with_faces(mesh, patches);

        self.override_recorded = false;
        self.highlighted_check = None;
        self.highlight = None;
        self.highlight_problem = None;
        self.highlight_layers.clear();
        self.selected_set = None;
        self.available_sets = None;
        self.topology = None;
        self.suggested_fix = None;
        self.suggested_fix_problem = None;
        self.log_problem = None;
        self.meshed_geometry = Some(mesh.clone());
        // A fresh flag (and stage cell) per run — see `mesh_cancelled`.
        self.mesh_cancelled = Arc::new(AtomicBool::new(false));
        self.current_stage = Arc::new(Mutex::new(None));
        let cancelled = Arc::clone(&self.mesh_cancelled);
        self.mesh_kill_now = Arc::new(AtomicBool::new(false));
        let kill_now = Arc::clone(&self.mesh_kill_now);
        let current_stage = Arc::clone(&self.current_stage);
        let case_dir = self.case_dir.clone();
        self.installation = Some(installation.clone());
        let run_installation = installation.clone();
        let polyhedral = self.mesh_settings.polyhedral;
        let topo_set = self.mesh_settings.rotor_zone.is_some();
        let create_baffles = !self.mesh_settings.ami_zones.is_empty();
        let export_vtk = self.mesh_settings.export_vtk;
        self.interrupted = None;
        self.interrupted_checked_for = Some(self.case_dir.clone());
        let checkpoint = meshing::checkpoint::MeshCheckpoint {
            num_cores: Some(num_cores),
            polyhedral,
            topo_set,
            create_baffles,
            export_vtk,
            stage: None,
        };

        let (tx, rx) = mpsc::channel();
        self.mesh_thread = Some(std::thread::spawn(move || {
            let mut backend = make_backend();
            let mut outcome = run_checkpointed_mesh(
                &mut *backend,
                &run_installation,
                &case_dir,
                &checkpoint,
                &cancelled,
                &kill_now,
                &current_stage,
            );
            // TOR-02-EioUsOx: every patch named on S-01 must end up with faces in the mesh.
            if outcome.stage_failed.is_none() && !outcome.cancelled && !outcome.checks.is_empty() {
                if let Some(check) =
                    meshing::patch_faces::named_patches_check(&case_dir, &named_patches)
                {
                    outcome.checks.push(check);
                }
            }
            // REL-08: the run ended (whatever the outcome), so nothing was cut off.
            meshing::checkpoint::MeshCheckpoint::clear(&case_dir);
            let _ = tx.send(outcome);
        }));

        self.pending_mesh = Some(rx);
        self.mesh_started_at = Some(Instant::now());
        self.state = ScreenState::Loading;
        true
    }

    /// REL-08: looks (once per case folder, and never while a run is in flight) for the
    /// checkpoint a cut-off meshing run left, so the notice offering Re-run can be shown.
    fn refresh_interrupted(&mut self) {
        if self.pending_mesh.is_some() || self.mesh_stopping {
            return;
        }
        if self.interrupted_checked_for.as_deref() == Some(self.case_dir.as_path()) {
            return;
        }
        self.interrupted_checked_for = Some(self.case_dir.clone());
        self.interrupted = meshing::checkpoint::MeshCheckpoint::read(&self.case_dir);
        if let Some(found) = &self.interrupted {
            tracing::warn!(
                "a meshing run was cut off (stage {})",
                found.stage.as_deref().unwrap_or("unknown")
            );
        }
    }

    /// REL-08: the user dismisses the notice: the checkpoint goes and nothing is re-run.
    pub fn dismiss_interrupted(&mut self) {
        meshing::checkpoint::MeshCheckpoint::clear(&self.case_dir);
        self.interrupted = None;
    }

    /// REL-08: Re-run after a cut-off run — the same meshing sequence on the dictionaries the
    /// case folder still holds (nothing is rewritten), with the cores and options the cut-off
    /// run used (this screen's own core count when the checkpoint did not keep one). The same
    /// Loading state, Cancel and Mesh Check table as any mesh run. Refused (returns `false`)
    /// while a mesher is still stopping or a run is in flight, or with nothing cut off.
    pub fn begin_rerun(
        &mut self,
        installation: &OpenFoamInstallation,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send> + Send + 'static,
    ) -> bool {
        if self.mesh_stopping || self.pending_mesh.is_some() {
            return false;
        }
        let Some(found) = self.interrupted.take() else {
            return false;
        };
        let Some(num_cores) = found.num_cores.or(self.cores.value) else {
            self.interrupted = Some(found);
            self.error = Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.cannot_re_run_meshing_the_project"),
                ui_text::tr!("mesh_workspace.enter_a_core_count_from_1_2"),
                ui_text::tr!("mesh_workspace.ok"),
            ));
            self.state = ScreenState::Error;
            return false;
        };
        tracing::info!("meshing: re-running the cut-off run on the case's own dictionaries");
        self.override_recorded = false;
        self.highlighted_check = None;
        self.highlight = None;
        self.highlight_problem = None;
        self.highlight_layers.clear();
        self.selected_set = None;
        self.available_sets = None;
        self.topology = None;
        self.suggested_fix = None;
        self.suggested_fix_problem = None;
        self.log_problem = None;
        self.error = None;
        self.mesh_cancelled = Arc::new(AtomicBool::new(false));
        self.current_stage = Arc::new(Mutex::new(None));
        self.mesh_kill_now = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&self.mesh_cancelled);
        let kill_now = Arc::clone(&self.mesh_kill_now);
        let current_stage = Arc::clone(&self.current_stage);
        let case_dir = self.case_dir.clone();
        self.installation = Some(installation.clone());
        let run_installation = installation.clone();
        let checkpoint = meshing::checkpoint::MeshCheckpoint {
            num_cores: Some(num_cores),
            stage: None,
            ..found
        };
        let (tx, rx) = mpsc::channel();
        self.mesh_thread = Some(std::thread::spawn(move || {
            let mut backend = make_backend();
            let outcome = run_checkpointed_mesh(
                &mut *backend,
                &run_installation,
                &case_dir,
                &checkpoint,
                &cancelled,
                &kill_now,
                &current_stage,
            );
            meshing::checkpoint::MeshCheckpoint::clear(&case_dir);
            let _ = tx.send(outcome);
        }));
        self.pending_mesh = Some(rx);
        self.mesh_started_at = Some(Instant::now());
        self.state = ScreenState::Loading;
        true
    }

    /// RUN-02: checks the mesh already in the case (`checkMesh -allGeometry` alone, plus the
    /// named-patches check) without meshing again — the same Loading state, Cancel and Mesh
    /// Check table as a full run. Refused (returns `false`) while a mesher is still stopping or
    /// a run is in flight.
    pub fn begin_check_only(
        &mut self,
        named_patches: Vec<String>,
        installation: &OpenFoamInstallation,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send> + Send + 'static,
    ) -> bool {
        tracing::info!("meshing: checking the existing mesh only");
        self.begin_existing_case_run(installation, make_backend, None, named_patches, false)
    }

    /// RUN-01: meshes a blockMesh-only case (a `blockMeshDict` and no `snappyHexMeshDict`, such
    /// as the pitzDaily template) with `blockMesh` and `checkMesh` on a background thread, with
    /// the same Loading state, Cancel and Mesh Check table as any mesh run.
    pub fn begin_block_mesh(
        &mut self,
        installation: &OpenFoamInstallation,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send> + Send + 'static,
    ) -> bool {
        tracing::info!("meshing: blockMesh and checkMesh of a blockMesh-only case");
        self.begin_existing_case_run(installation, make_backend, None, Vec::new(), true)
    }

    /// RUN-01: the pitzDaily template was copied into the case: the screen says what to do next.
    pub fn template_loaded(&mut self) {
        self.error = None;
        self.state = ScreenState::Empty;
        self.template_note =
            Some(ui_text::tr!("mesh_workspace.the_pitzdaily_template_is_loaded_open").to_string());
    }

    /// MSH-05: imports a Gmsh or Fluent `.msh` file as the case's mesh (`gmshToFoam` or
    /// `fluentMeshToFoam`, then `checkMesh -allGeometry`) on a background thread, with the same
    /// Loading state, Cancel and Mesh Check table as a mesh run. The imported mesh replaces the
    /// case's mesh, as Re-mesh does. Refused (returns `false`) while a mesher is still stopping
    /// or a run is in flight.
    pub fn begin_import(
        &mut self,
        mesh_file: PathBuf,
        installation: &OpenFoamInstallation,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send> + Send + 'static,
    ) -> bool {
        tracing::info!("meshing: importing an external mesh");
        self.begin_existing_case_run(
            installation,
            make_backend,
            Some(mesh_file),
            Vec::new(),
            false,
        )
    }

    /// The shared body of `begin_check_only` (`import` is `None`) and `begin_import`.
    fn begin_existing_case_run(
        &mut self,
        installation: &OpenFoamInstallation,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send> + Send + 'static,
        import: Option<PathBuf>,
        named_patches: Vec<String>,
        block_mesh: bool,
    ) -> bool {
        if self.mesh_stopping || self.pending_mesh.is_some() {
            return false;
        }
        self.override_recorded = false;
        self.highlighted_check = None;
        self.highlight = None;
        self.highlight_problem = None;
        self.highlight_layers.clear();
        self.selected_set = None;
        self.available_sets = None;
        self.topology = None;
        self.suggested_fix = None;
        self.suggested_fix_problem = None;
        self.log_problem = None;
        self.error = None;
        if import.is_some() {
            // The imported mesh is not built from the project's geometry or case.
            self.meshed_geometry = None;
            self.pending_basis = None;
        }
        self.mesh_cancelled = Arc::new(AtomicBool::new(false));
        self.current_stage = Arc::new(Mutex::new(None));
        self.mesh_kill_now = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&self.mesh_cancelled);
        let kill_now = Arc::clone(&self.mesh_kill_now);
        let current_stage = Arc::clone(&self.current_stage);
        let case_dir = self.case_dir.clone();
        self.installation = Some(installation.clone());
        let run_installation = installation.clone();
        let (tx, rx) = mpsc::channel();
        self.mesh_thread = Some(std::thread::spawn(move || {
            let mut backend = make_backend();
            let on_stage = |stage| {
                if let Ok(mut current) = current_stage.lock() {
                    *current = Some(stage);
                }
            };
            let mut outcome = match &import {
                Some(mesh_file) => meshing::runner::run_import_sequence(
                    &mut *backend,
                    &run_installation,
                    &case_dir,
                    mesh_file,
                    &cancelled,
                    &kill_now,
                    &on_stage,
                ),
                None if block_mesh => meshing::runner::run_block_mesh_sequence(
                    &mut *backend,
                    &run_installation,
                    &case_dir,
                    &cancelled,
                ),
                None => meshing::runner::run_check_only_sequence(
                    &mut *backend,
                    &run_installation,
                    &case_dir,
                    &cancelled,
                    &kill_now,
                    &on_stage,
                ),
            };
            if outcome.stage_failed.is_none() && !outcome.cancelled && !outcome.checks.is_empty() {
                if let Some(check) =
                    meshing::patch_faces::named_patches_check(&case_dir, &named_patches)
                {
                    outcome.checks.push(check);
                }
            }
            let _ = tx.send(outcome);
        }));
        self.pending_mesh = Some(rx);
        self.mesh_started_at = Some(Instant::now());
        self.state = ScreenState::Loading;
        true
    }

    /// Applies the background run's result if it has arrived. Returns `true` once done.
    pub fn poll_mesh(&mut self) -> bool {
        let Some(rx) = &self.pending_mesh else {
            return true;
        };
        match rx.try_recv() {
            Ok(outcome) => {
                if self.mesh_stopping {
                    // Cancelled: the mesher has ended, whatever the outcome says.
                    self.end_stopping();
                    return true;
                }
                self.finish_mesh(outcome);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                if self.mesh_stopping {
                    self.end_stopping();
                    return true;
                }
                self.pending_mesh = None;
                self.mesh_started_at = None;
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("mesh_workspace.mesh_generation_failed_the_run_stopped"),
                    ui_text::tr!("mesh_workspace.try_meshing_again"),
                    ui_text::tr!("mesh_workspace.retry"),
                ));
                self.state = ScreenState::Error;
                true
            }
        }
    }

    /// TOR-02-eWkXWt8: stops the in-flight run. The background thread sees its (own) flag at
    /// its next poll and kills the running program.
    ///
    /// Issue #101: the screen stays in Loading, showing "Stopping the mesher…", until the run
    /// thread has seen the mesher really end (it kills a mesher that ignores the stop); only
    /// then does it return to Empty and allow a new run.
    pub fn cancel_mesh(&mut self) {
        if self.pending_mesh.is_none() {
            self.state = ScreenState::Empty;
            return;
        }
        self.mesh_cancelled.store(true, Ordering::Relaxed);
        self.mesh_stopping = true;
    }
    /// Issue #101 review (UX Baseline: over 10 s can be cancelled): ends the stopping mesher and
    /// everything it started at once; the screen stays in Loading until the run thread reports.
    pub fn kill_now(&mut self) {
        if self.mesh_stopping {
            self.mesh_kill_now.store(true, Ordering::Relaxed);
        }
    }

    /// Whether Kill now has been asked for this run.
    pub fn kill_now_requested(&self) -> bool {
        self.mesh_kill_now.load(Ordering::Relaxed)
    }

    /// Issue #101: whether Cancel was clicked and the mesher has not ended yet.
    pub fn is_stopping(&self) -> bool {
        self.mesh_stopping
    }

    fn end_stopping(&mut self) {
        self.mesh_stopping = false;
        self.pending_mesh = None;
        self.mesh_started_at = None;
        self.state = ScreenState::Empty;
    }

    fn finish_mesh(&mut self, outcome: MeshRunOutcome) {
        self.pending_mesh = None;
        self.mesh_started_at = None;
        if outcome.cancelled {
            // cancel_mesh already moved the screen to Empty synchronously; a late outcome
            // carrying `cancelled: true` (a race between the thread noticing and the user
            // clicking Cancel) is simply discarded.
            return;
        }
        // Issue #57: whatever the run left at constant/polyMesh is what this outcome describes.
        self.disk_stamp = Some(crate::case_files::mesh_stamp(&self.case_dir));
        if outcome.stage_failed.is_some() {
            self.error = Some(Self::failure_banner(&outcome, self.installation.as_ref()));
            // Issue #125: the log names the stage, the cause and the installation's key — never a
            // path (the on-screen banner may name one: the user chose it).
            tracing::error!(
                "meshing: {}",
                Self::failure_log_text(&outcome, self.installation.as_ref())
            );
            self.last_outcome = Some(outcome);
            self.state = ScreenState::Error;
            return;
        }
        if outcome.checks.is_empty() {
            // H1: an empty check table is never a pass.
            tracing::error!("meshing: checkMesh reported no quality checks");
            self.error = Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.mesh_quality_could_not_be_checked"),
                ui_text::tr!("mesh_workspace.see_the_log_for_checkmesh_s"),
                VIEW_LOG_LABEL,
            ));
            self.last_outcome = Some(outcome);
            self.state = ScreenState::Error;
            return;
        }
        tracing::info!(
            "meshing: finished; {} of {} quality checks passed",
            outcome.checks.iter().filter(|c| c.passed).count(),
            outcome.checks.len()
        );
        self.last_outcome = Some(outcome);
        // Epic czhzI0d (TOR-06-7j3FtMm): a fresh mesh is the mesh of the case it was built from,
        // so it takes that case as its basis and is no longer out of date.
        self.built_from = self.pending_basis.take();
        self.out_of_date = None;
        self.error = None;
        self.state = ScreenState::Populated;
        self.suggested_fix = self.compute_suggested_fix();
    }

    /// TOR-02-tJ0k0k0 / MSH-34: runs the documented rule table against the finished run. The
    /// log-based rules (snapping, layers) apply even when every quality check passed; the mesh
    /// is read back only when a check failed, for the cell-based rules.
    fn compute_suggested_fix(&mut self) -> Option<SuggestedFix> {
        self.suggested_fix_problem = None;
        let geometry = self.meshed_geometry.clone()?;
        let checks = self.checks().to_vec();
        let log = self
            .last_outcome
            .as_ref()
            .map(|o| o.log_text.clone())
            .unwrap_or_default();
        let topology = if checks.iter().all(|c| c.passed) {
            None
        } else {
            match self.topology() {
                Ok(topology) => Some(topology),
                Err(e) => {
                    // Issue #62: the same explanation the highlight path gives, not silence.
                    self.suggested_fix_problem = Some(ui_text::tr!(
                        "mesh_workspace.no_suggested_fix_could_be_worked",
                        e = e
                    ));
                    return None;
                }
            }
        };
        meshing::suggested_fix::suggest_fix(
            &checks,
            &log,
            &geometry,
            topology.as_deref(),
            &self.mesh_settings,
        )
    }

    fn topology(&mut self) -> Result<Arc<PolyTopology>, String> {
        if let Some(t) = &self.topology {
            return Ok(Arc::clone(t));
        }
        // Issue #38: the mesh is in metres; the geometry it is drawn over and compared with is
        // in the project's unit.
        let unit = self.length_unit.ok_or_else(|| {
            ui_text::tr!("mesh_workspace.the_project_s_length_unit_is").to_string()
        })?;
        // Issue #38 review: a mm/inch case meshed before the SI fix is in the geometry's unit;
        // converting it again would put every cell 1000× (or 39.37×) off — refuse instead.
        meshing::case_writer::check_case_lengths_are_si(&self.case_dir, unit)?;
        let t = Arc::new(PolyTopology::load(&self.case_dir)?.into_unit(unit));
        self.topology = Some(Arc::clone(&t));
        Ok(t)
    }

    /// Issue #125: what a failed run writes to the log — `failure_banner`'s facts without any
    /// path: an installation is named by its `<distribution>:<version>` key, and a cause whose
    /// text can carry one (the backend's start error, a setup sentence) by its kind alone.
    fn failure_log_text(
        outcome: &MeshRunOutcome,
        installation: Option<&OpenFoamInstallation>,
    ) -> String {
        let named = installation
            .map(|i| format!("'{}'", i.key()))
            .unwrap_or_else(|| "chosen".to_string());
        let program = outcome
            .stage_failed
            .map(|s| s.program())
            .unwrap_or(ui_text::tr!("mesh_workspace.the_mesher"));
        match outcome.cause().unwrap_or(FailureCause::ExitedWithError) {
            FailureCause::ExitedWithError => {
                ui_text::tr!("mesh_workspace.exited_with_an_error", program = program)
            }
            FailureCause::OpenFoamMissing => {
                ui_text::tr!(
                    "mesh_workspace.could_not_start_the_openfoam_installation",
                    program = program,
                    named = named
                )
            }
            FailureCause::ProgramMissing => {
                ui_text::tr!(
                    "mesh_workspace.was_not_found_in_the_openfoam",
                    program = program,
                    named = named
                )
            }
            FailureCause::DistributionUnreachable { distribution } => ui_text::tr!(
                "mesh_workspace.could_not_start_wsl2_distribution_was",
                program = program,
                distribution = distribution
            ),
            FailureCause::CouldNotStart(_) => ui_text::tr!(
                "mesh_workspace.could_not_start_process_error",
                program = program
            ),
            FailureCause::Setup(_) => {
                ui_text::tr!("mesh_workspace.the_run_could_not_be_set", program = program)
            }
            FailureCause::QualityReportUnreadable(_) => {
                ui_text::tr!("mesh_workspace.mesh_quality_could_not_be_checked_2").to_string()
            }
        }
    }

    /// TOR-02-8ZWRzWX: the exact message a failed run shows, naming the failing stage and the
    /// real cause — a program that exited with an error, or one that could not start (and why).
    fn failure_banner(
        outcome: &MeshRunOutcome,
        installation: Option<&OpenFoamInstallation>,
    ) -> ErrorBanner {
        let named = installation
            .map(|i| ui_text::tr!("mesh_workspace.at", key = i.key(), path = i.path))
            .unwrap_or_else(|| "chosen".to_string());
        let program = outcome
            .stage_failed
            .map(|s| s.program())
            .unwrap_or(ui_text::tr!("mesh_workspace.the_mesher"));
        match outcome.cause().unwrap_or(FailureCause::ExitedWithError) {
            FailureCause::ExitedWithError => ErrorBanner::new(
                ui_text::tr!(
                    "mesh_workspace.mesh_generation_failed_exited_with_an",
                    program = program
                ),
                ui_text::tr!("mesh_workspace.see_the_log_for_the_failing"),
                VIEW_LOG_LABEL,
            ),
            FailureCause::OpenFoamMissing => ErrorBanner::new(
                ui_text::tr!(
                    "mesh_workspace.mesh_generation_failed_could_not_start",
                    program = program,
                    named = named
                ),
                ui_text::tr!("mesh_workspace.open_settings_openfoam_to_choose_another"),
                VIEW_LOG_LABEL,
            ),
            FailureCause::ProgramMissing => ErrorBanner::new(
                ui_text::tr!(
                    "mesh_workspace.mesh_generation_failed_was_not_found",
                    program = program,
                    named = named
                ),
                ui_text::tr!("mesh_workspace.reinstall_that_installation_in_full_or"),
                VIEW_LOG_LABEL,
            ),
            FailureCause::DistributionUnreachable { distribution } => ErrorBanner::new(
                ui_text::tr!(
                    "mesh_workspace.mesh_generation_failed_could_not_start_2",
                    program = program,
                    distribution = distribution
                ),
                ui_text::tr!("mesh_workspace.open_settings_openfoam_to_choose_a"),
                VIEW_LOG_LABEL,
            ),
            FailureCause::CouldNotStart(message) => ErrorBanner::new(
                ui_text::tr!(
                    "mesh_workspace.mesh_generation_failed_could_not_start_3",
                    program = program,
                    message = message
                ),
                ui_text::tr!("mesh_workspace.check_wsl2_and_the_openfoam_installation"),
                VIEW_LOG_LABEL,
            ),
            FailureCause::Setup(sentence) => ErrorBanner::new(
                sentence,
                ui_text::tr!("mesh_workspace.then_click_re_mesh"),
                VIEW_LOG_LABEL,
            ),
            FailureCause::QualityReportUnreadable(problem) => ErrorBanner::new(
                ui_text::tr!(
                    "mesh_workspace.mesh_quality_could_not_be_checked_3",
                    problem = problem
                ),
                ui_text::tr!("mesh_workspace.see_the_log_for_checkmesh_s"),
                VIEW_LOG_LABEL,
            ),
        }
    }

    /// TOR-02-JUj2d4X / TOR-02-EioUsOx: a failed check that cannot be overridden (the "Named
    /// patches" check) is failing on the latest run.
    pub fn non_overridable_failure(&self) -> bool {
        self.checks()
            .iter()
            .any(|c| c.overridable_blocked && !c.passed)
    }

    /// TOR-02-hE7TqDN / TOR-02-JUj2d4X: the Case Setup tab unlocks once the latest run passed
    /// every check, or an override has been recorded for it — never while a check that cannot
    /// be overridden fails. An empty or unreadable check table never unlocks it.
    pub fn case_setup_unlocked(&self) -> bool {
        if self.non_overridable_failure() {
            return false;
        }
        if self.override_recorded {
            return true;
        }
        // The same gate headless runs apply (`MeshRunOutcome::passes_quality_gate`).
        self.last_outcome
            .as_ref()
            .is_some_and(MeshRunOutcome::passes_quality_gate)
    }

    /// MSH-36: why the solver may not start on the current mesh, or `None` when it may. Only a
    /// mesh this app made and checked can block: a case meshed elsewhere has no check table here.
    /// The reason names the failing checks and where to go next.
    pub fn solver_start_block(&self) -> Option<String> {
        self.last_outcome.as_ref()?;
        if self.case_setup_unlocked() {
            return None;
        }
        let failing: Vec<&str> = self
            .checks()
            .iter()
            .filter(|c| !c.passed)
            .map(|c| c.name.as_str())
            .collect();
        let named = if failing.is_empty() {
            ui_text::tr!("mesh_workspace.the_mesh_has_no_passing_quality").to_string()
        } else {
            ui_text::tr!(
                "mesh_workspace.the_mesh_failed",
                failing = failing.join(", ")
            )
        };
        Some(if self.non_overridable_failure() {
            ui_text::tr!(
                "mesh_workspace.could_not_start_the_solver_which",
                named = named
            )
        } else {
            ui_text::tr!(
                "mesh_workspace.could_not_start_the_solver_open",
                named = named
            )
        })
    }

    pub fn checks(&self) -> &[QualityCheck] {
        self.last_outcome
            .as_ref()
            .map(|o| o.checks.as_slice())
            .unwrap_or(&[])
    }

    /// TOR-02-u3UOhXx: the last run's per-patch layer coverage rows.
    pub fn layer_coverage(&self) -> &[LayerCoverage] {
        self.last_outcome
            .as_ref()
            .map(|o| o.layer_coverage.as_slice())
            .unwrap_or(&[])
    }

    /// TOR-02-8ZWRzWX: writes the log, sliced to start at the failing stage, to
    /// `<case>/mesh-run.log` and returns its path — what "View log" opens.
    pub fn write_failing_stage_log(&self) -> Result<PathBuf, String> {
        let outcome = self
            .last_outcome
            .as_ref()
            .ok_or_else(|| ui_text::tr!("mesh_workspace.there_is_no_mesh_run_log").to_string())?;
        let text = match outcome.stage_failed {
            Some(stage) => meshing::runner::log_from_stage(&outcome.log_text, stage),
            None => &outcome.log_text,
        };
        let path = self.case_dir.join(MESH_RUN_LOG_FILE);
        std::fs::create_dir_all(&self.case_dir)
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| ui_text::tr!("mesh_workspace.the_mesh_log_could_not_be", e = e))?;
        Ok(path)
    }

    /// TOR-02-LHT4CV6: the exact banner to show (and block meshing with) when the material
    /// point is placed wrong — checked before any case is written or mesher process started.
    /// Issue #83 review: the banner for an invalid S-01 domain or refinement-box value. The
    /// problem carries the field's own message; the next action points to S-01, where the
    /// field is focused.
    pub fn s01_field_banner(field_problem: &str) -> ErrorBanner {
        ErrorBanner::new(
            ui_text::tr!("mesh_workspace.cannot_mesh", field_problem = field_problem),
            ui_text::tr!("mesh_workspace.correct_it_under_domain_refinement_on"),
            ui_text::tr!("mesh_workspace.ok"),
        )
    }

    pub fn check_material_point(
        mesh: &TriangleMesh,
        domain: &DomainBox,
        material_point: [f32; 3],
    ) -> Option<ErrorBanner> {
        let (domain_min, domain_max) = domain.world_bounds(mesh);
        match geometry::domain::check_material_point(material_point, mesh, domain_min, domain_max) {
            Some(MaterialPointProblem::InsideGeometry) => Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.cannot_mesh_the_material_point_is"),
                ui_text::tr!("mesh_workspace.move_the_material_point_into_the"),
                ui_text::tr!("mesh_workspace.ok"),
            )),
            Some(MaterialPointProblem::OutsideDomain) => Some(ErrorBanner::new(
                ui_text::tr!("mesh_workspace.cannot_mesh_the_material_point_is_2"),
                ui_text::tr!("mesh_workspace.move_the_material_point_inside_the"),
                ui_text::tr!("mesh_workspace.ok"),
            )),
            None => None,
        }
    }

    /// TOR-02-Ioz8qju: parses the calculator's text fields and computes the first-layer
    /// thickness, storing either the value or an error message naming the problem — never
    /// silently defaulting a missing/invalid field.
    /// UX Baseline "Forms": the first invalid field's error is shown next to that field
    /// (`yplus_error`) and focus moves to it on the next frame.
    pub fn calculate_yplus(&mut self) {
        let texts = [
            &self.yplus_freestream_speed,
            &self.yplus_reference_length,
            &self.yplus_density,
            &self.yplus_viscosity,
            &self.yplus_target_y_plus,
        ];
        let mut values = [0.0_f64; 5];
        for (i, (text, (_, name, unit))) in texts.iter().zip(YPLUS_FIELDS).enumerate() {
            let value = match text.trim().parse::<f64>() {
                Ok(v) if v.is_finite() => v,
                _ => {
                    let message = ui_text::tr!(
                        "mesh_workspace.enter_a_number_for_in",
                        name = name,
                        unit = unit
                    );
                    self.fail_yplus(i, message);
                    return;
                }
            };
            if value <= 0.0 {
                self.fail_yplus(
                    i,
                    ui_text::tr!(
                        "mesh_workspace.enter_a_greater_than_0",
                        name = name,
                        unit = unit
                    ),
                );
                return;
            }
            values[i] = value;
        }
        let inputs = YPlusInputs {
            freestream_speed_mps: values[0],
            reference_length_m: values[1],
            density_kg_m3: values[2],
            kinematic_viscosity_m2s: values[3],
            target_y_plus: values[4],
        };
        self.yplus_error = None;
        self.yplus_result = Some(yplus::first_layer_thickness_m(&inputs).map_err(|_| {
            ui_text::tr!("mesh_workspace.every_value_must_be_greater_than").to_string()
        }));
    }

    fn fail_yplus(&mut self, field: usize, message: String) {
        self.yplus_result = Some(Err(message.clone()));
        self.yplus_error = Some((field, message));
        self.yplus_focus = Some(field);
    }

    /// TOR-02-Yo3vqyT: selects (or, on a repeat click, clears) the check whose row was clicked,
    /// and builds the viewport geometry for exactly that check's failed cells (`highlight`) —
    /// read from the mesh's own `constant/polyMesh`. Returns the highlighted cells (empty when
    /// cleared, or when the check has no failed cells).
    pub fn toggle_highlighted_check(&mut self, index: usize) -> Vec<usize> {
        self.highlight = None;
        self.highlight_problem = None;
        self.highlight_layers.clear();
        self.selected_set = None;
        if self.highlighted_check == Some(index) {
            self.highlighted_check = None;
            return Vec::new();
        }
        self.highlighted_check = Some(index);
        let Some(check) = self.checks().get(index).cloned() else {
            return Vec::new();
        };
        if check.passed {
            return Vec::new();
        }
        if check.failed_cells.is_empty() {
            self.highlight_problem = Some(
                check
                    .failed_cells_problem
                    .map(|p| ui_text::tr!("mesh_workspace.the_failed_cells_could_not_be", p = p))
                    .unwrap_or_else(|| {
                        ui_text::tr!("mesh_workspace.checkmesh_recorded_no_individual_cells")
                            .to_string()
                    }),
            );
            return Vec::new();
        }
        match self.topology() {
            Ok(topology) => {
                let highlight = topology.highlight_cells(&check.failed_cells);
                let cells = highlight.cells.clone();
                self.highlight = Some(highlight);
                cells
            }
            Err(e) => {
                self.highlight_problem = Some(ui_text::tr!(
                    "mesh_workspace.the_mesh_could_not_be_read",
                    e = e
                ));
                Vec::new()
            }
        }
    }

    /// MSH-33: switches the colour map of failed cells on (every failed check's cells, each check
    /// in its own colour; a cell that failed several checks takes the first one's) or off.
    /// Returns how many cells are coloured. Clears a single-check or cell-set highlight.
    pub fn set_colour_by_check(&mut self, on: bool) -> usize {
        self.highlight = None;
        self.highlight_problem = None;
        self.highlight_layers.clear();
        self.highlighted_check = None;
        self.selected_set = None;
        if !on {
            return 0;
        }
        let checks = self.checks().to_vec();
        let groups = meshing::poly_topology::disjoint_failed_cell_groups(&checks);
        if groups.is_empty() {
            self.highlight_problem = Some(
                ui_text::tr!("mesh_workspace.no_failed_check_recorded_individual_cells")
                    .to_string(),
            );
            return 0;
        }
        let topology = match self.topology() {
            Ok(t) => t,
            Err(e) => {
                self.highlight_problem = Some(ui_text::tr!(
                    "mesh_workspace.the_mesh_could_not_be_read_2",
                    e = e
                ));
                return 0;
            }
        };
        for (slot, (index, cells)) in groups.into_iter().enumerate() {
            let colour = crate::theme_file::failed_metric_colour(slot);
            self.highlight_layers.push(HighlightLayer {
                check_name: checks[index].name.clone(),
                colour,
                highlight: topology.highlight_cells(&cells),
            });
        }
        self.highlight_layers
            .iter()
            .map(|l| l.highlight.cells.len())
            .sum()
    }

    /// UIX-36: the mesh's topology for picking cells in the view, once there is a mesh.
    pub fn pick_topology(&mut self) -> Option<Arc<PolyTopology>> {
        if self.state != ScreenState::Populated {
            return None;
        }
        self.topology().ok()
    }

    /// F19 (full-app test): the mesh's boundary faces as a surface to draw, for a mesh with no
    /// geometry surface (an imported OpenFOAM case or gmsh mesh). Each polygonal face is fanned
    /// into triangles; the surface is built once per mesh read. `None` before a mesh is shown
    /// or when it cannot be read.
    pub fn boundary_view(&mut self) -> Option<Arc<TriangleMesh>> {
        let topology = self.pick_topology()?;
        if let Some((from, view)) = &self.boundary_view {
            if Arc::ptr_eq(from, &topology) {
                return Some(Arc::clone(view));
            }
        }
        let view = Arc::new(boundary_surface(&topology));
        self.boundary_view = Some((topology, Arc::clone(&view)));
        Some(view)
    }

    /// MSH-41: the mesh's geometric directions (`quality_stats::geometric_directions`), all
    /// three when the mesh or its boundary file cannot be read.
    pub fn geometric_directions(&mut self) -> [bool; 3] {
        let Ok(topology) = self.topology() else {
            return [true; 3];
        };
        meshing::patch_faces::read_boundary(&self.case_dir)
            .map(|b| meshing::quality_stats::geometric_directions(&topology, &b))
            .unwrap_or([true; 3])
    }

    /// UIX-36: shows the first set (in "Cell set" order) holding `cell`, picked in the view.
    /// Returns the set's name, or a sentence saying no set holds the cell.
    pub fn pick_cell_set(&mut self, cell: usize) -> Result<String, String> {
        let topology = self.topology()?;
        let sets = self.available_sets().to_vec();
        for name in sets {
            let cells =
                meshing::poly_topology::cells_of_named_set(&self.case_dir, &topology, &name);
            if cells.is_ok_and(|c| c.binary_search(&cell).is_ok()) {
                self.select_cell_set(Some(name.clone()));
                return Ok(name);
            }
        }
        Err(ui_text::tr!(
            "mesh_workspace.no_cell_or_face_set_holds",
            cell = cell
        ))
    }

    /// MSH-33: the cell and face sets "Cell set" offers — checkMesh's failure sets and any made
    /// with topoSet — read from the case once per mesh run.
    pub fn available_sets(&mut self) -> &[String] {
        if self.available_sets.is_none() {
            self.available_sets = Some(meshing::poly_topology::list_sets(&self.case_dir));
        }
        self.available_sets.as_deref().unwrap_or(&[])
    }

    /// MSH-33: highlights exactly the cells of the set `name` (a face set's faces map to their
    /// cells), or clears the selection with `None`. Returns the highlighted cells.
    pub fn select_cell_set(&mut self, name: Option<String>) -> Vec<usize> {
        self.highlight = None;
        self.highlight_problem = None;
        self.highlight_layers.clear();
        self.highlighted_check = None;
        self.selected_set = name.clone();
        let Some(name) = name else {
            return Vec::new();
        };
        let result = self.topology().and_then(|t| {
            meshing::poly_topology::cells_of_named_set(&self.case_dir, &t, &name)
                .map(|cells| t.highlight_cells(&cells))
        });
        match result {
            Ok(highlight) => {
                let cells = highlight.cells.clone();
                self.highlight = Some(highlight);
                cells
            }
            Err(e) => {
                self.highlight_problem = Some(ui_text::tr!(
                    "mesh_workspace.the_set_could_not_be_shown",
                    name = name,
                    e = e
                ));
                Vec::new()
            }
        }
    }

    /// What the viewport draws over the mesh: the colour map's layers, or the one highlight in
    /// the highlight colour.
    pub fn highlight_overlays(&self) -> Vec<(&TriangleMesh, [f32; 3])> {
        if !self.highlight_layers.is_empty() {
            return self
                .highlight_layers
                .iter()
                .map(|l| (&l.highlight.mesh, crate::theme::rgb_f32(l.colour)))
                .collect();
        }
        self.highlight
            .iter()
            .map(|h| {
                (
                    &h.mesh,
                    crate::theme::rgb_f32(crate::theme::DARK.mesh_highlight),
                )
            })
            .collect()
    }

    /// TOR-02-tJ0k0k0: applies the suggested fix's settings change, so the next mesh run's
    /// written `snappyHexMeshDict` carries it.
    pub fn apply_suggested_fix(&mut self) -> bool {
        let Some(fix) = self.suggested_fix.take() else {
            return false;
        };
        fix.change.apply(&mut self.mesh_settings);
        // The raised levels are user values now, shown in the resolution fields.
        self.resolution.load_levels(&self.mesh_settings);
        true
    }

    /// TOR-02-JUj2d4X: records the override with its justification, both unlocking Case Setup
    /// and writing a change-history entry. Rejects an empty justification (Forms TOR: a
    /// validation error naming the fix, and focus moved to the field) rather than recording a
    /// meaningless one. A change-history write failure keeps the dialog open and shows the
    /// problem and the next action. Refused outright while the "Named patches" check fails —
    /// that failure cannot be overridden.
    pub fn submit_override(
        &mut self,
        project_dir: &std::path::Path,
        project_name: &str,
    ) -> Result<(), String> {
        self.override_write_error = None;
        if self.non_overridable_failure() {
            self.override_dialog_open = false;
            return Err(ui_text::tr!("mesh_workspace.a_named_patch_has_0_faces").to_string());
        }
        let justification = self.override_justification.trim();
        if justification.is_empty() {
            let err =
                ui_text::tr!("mesh_workspace.enter_a_one_line_justification_before").to_string();
            self.override_validation_error = Some(err.clone());
            self.override_focus_field = true;
            return Err(err);
        }
        self.override_validation_error = None;
        if let Err(e) = change_history::append_entry(
            project_dir,
            project_name,
            &change_history::ChangeEntry {
                timestamp: change_history::now_rfc3339(),
                kind: "mesh_quality_override".to_string(),
                description: ui_text::tr!("mesh_workspace.mesh_quality_gate_overridden")
                    .to_string(),
                justification: Some(justification.to_string()),
                ..Default::default()
            },
        ) {
            let banner = ErrorBanner::new(
                ui_text::tr!("mesh_workspace.could_not_record_the_override_in", e = e),
                ui_text::tr!("mesh_workspace.check_the_project_folder_is_writable_3"),
                ui_text::tr!("mesh_workspace.override_and_solve"),
            );
            let text = banner.display_text();
            self.override_write_error = Some(banner);
            return Err(text);
        }
        self.override_recorded = true;
        self.override_dialog_open = false;
        self.override_justification.clear();
        Ok(())
    }

    /// Keyboard & focus: while the Override dialog is open, every other control on the window
    /// is disabled (the dialog is modal) and Tab only cycles the dialog's own controls (see
    /// `filter_modal_input`).
    pub fn modal_open(&self) -> bool {
        self.override_dialog_open
    }

    /// Keyboard & focus: while the Override dialog is open, Tab/Shift+Tab key presses are taken
    /// out of the frame's raw input (so egui's own traversal can't move focus onto the disabled
    /// controls behind the dialog) and replayed by `render_override_dialog` as a cycle through
    /// the dialog's own controls. Call before the frame runs (`eframe::App::raw_input_hook`).
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if !self.override_dialog_open {
            return;
        }
        raw_input.events.retain(|event| match event {
            egui::Event::Key {
                key: egui::Key::Tab,
                pressed,
                modifiers,
                ..
            } => {
                if *pressed {
                    self.pending_modal_tabs.push(modifiers.shift);
                }
                false
            }
            _ => true,
        });
    }

    /// Moves focus one step through `order` (wrapping) for each Tab taken by
    /// `filter_modal_input`; focus that is outside the dialog lands on its first (Tab) or last
    /// (Shift+Tab) control.
    fn cycle_modal_focus(&mut self, ctx: &egui::Context, order: [Option<egui::Id>; 3]) {
        let order: Vec<egui::Id> = order.into_iter().flatten().collect();
        if order.is_empty() {
            return;
        }
        for shift in std::mem::take(&mut self.pending_modal_tabs) {
            let focused = ctx.memory(|m| m.focused());
            let current = focused.and_then(|f| order.iter().position(|id| *id == f));
            let next = match (current, shift) {
                (Some(i), false) => (i + 1) % order.len(),
                (Some(i), true) => (i + order.len() - 1) % order.len(),
                (None, false) => 0,
                (None, true) => order.len() - 1,
            };
            ctx.memory_mut(|m| m.request_focus(order[next]));
        }
    }
}

impl MeshWorkspace {
    /// TOR-02-yyvFKQN: the Empty state's text and its one action.
    pub fn render_empty_state(ui: &mut egui::Ui) -> egui::Response {
        ui.add(crate::widgets::shell::primary_button(
            ui,
            ui_text::tr!("mesh_workspace.mesh"),
        ))
        .on_hover_text(ui_text::tr!(
            "mesh_workspace.generate_the_mesh_from_the_geometry"
        ))
    }

    /// TOR-02-beIdTso: the project's parallel core count, used by both meshing and solving.
    pub fn render_core_count_field(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            self.cores.ui(
                ui,
                ui_text::tr!("mesh_workspace.parallel_core_count"),
                egui::Id::new("mesh_core_count_field"),
            );
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.parallel_cores");
        });
    }

    /// Issue #55: the "Mesh resolution" panel (base cell size, surface levels, zones), in the
    /// project's length unit.
    pub fn render_resolution(&mut self, ui: &mut egui::Ui) -> ResolutionAction {
        let unit = self
            .length_unit
            .map(|u| u.label())
            .unwrap_or(ui_text::tr!("mesh_workspace.project_unit"));
        self.resolution.ui(ui, unit)
    }

    /// UIX-37: the settings of the Mesh Workspace in collapsible sections, under a search box
    /// that finds an option by name. Returns the refinement zone whose Browse button was pressed.
    pub fn render_settings(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        // not-ui-text: panel name, matched with options.csv
        const PANEL: &str = "Mesh Workspace";
        let mut view = std::mem::take(&mut self.options_view);
        ui.add_space(6.0);
        view.header(ui, PANEL);
        ui.add_space(6.0);
        let mut browse_zone = None;
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Parallel run", |ui| {
            self.render_core_count_field(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Mesh resolution", |ui| {
            browse_zone = self.render_resolution(ui).browse_zone;
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "snappyHexMesh stages", |ui| {
            self.render_stage_switches(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Rotor zone", |ui| {
            self.render_rotor_zone(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Rotating zones (AMI)", |ui| {
            self.render_ami_zones(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Adaptive refinement", |ui| {
            self.render_adaptive(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Boundary layers", |ui| {
            if self.mesh_settings.stages.add_layers {
                self.render_boundary_layers(ui);
            } else {
                ui.weak(ui_text::tr!(
                    "mesh_workspace.boundary_layers_are_off_turn_on"
                ));
            }
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Feature edges", |ui| {
            self.render_feature_angle(ui);
        });
        self.options_view = view;
        browse_zone
    }

    /// The settings a project save records: the resolution fields as they stand (if they
    /// parse; otherwise the last run's), with the layer settings.
    pub fn settings_for_save(&self) -> MeshSettings {
        self.resolution
            .parse(self.mesh_settings.layers, false)
            .map(|mut settings| {
                settings.feature_angle_deg = self.mesh_settings.feature_angle_deg;
                settings.stages = self.mesh_settings.stages;
                settings.polyhedral = self.mesh_settings.polyhedral;
                settings.export_vtk = self.mesh_settings.export_vtk;
                settings.tuning = self.mesh_settings.tuning;
                settings.ami_zones = self.ami_for_save();
                settings.adaptive = self.adaptive_for_save();
                settings.rotor_zone = self.rotor_for_save();
                settings
            })
            .unwrap_or_else(|_| self.mesh_settings.clone())
    }

    /// Restores saved settings into the screen (project load, recovery, undo/redo).
    pub fn restore_settings(&mut self, settings: &MeshSettings) {
        self.mesh_settings = settings.clone();
        self.resolution = ResolutionPanel::from_settings(settings);
        self.rotor_enabled = settings.rotor_zone.is_some();
        self.rotor_fields = settings
            .rotor_zone
            .as_ref()
            .map(super::rotor_fields::RotorFields::from_zone)
            .unwrap_or_default();
        self.rotor_error = None;
        self.ami_fields = super::ami_fields::AmiFields::from_zones(&settings.ami_zones);
        self.ami_error = None;
        self.adaptive_fields = super::adaptive_fields::AdaptiveFields::from_settings(
            settings.adaptive.as_ref().unwrap_or(&Default::default()),
            settings.adaptive.is_some(),
        );
        self.adaptive_error = None;
    }

    /// TOR-02-u3UOhXx: the boundary-layer settings written for every wall patch — visible,
    /// labelled, range-limited fields (no hidden default), with the declared defaults noted.
    /// GEO-10: the feature-edge angle snappyHexMesh's `.eMesh` is extracted at, with its
    /// declared default labelled while it is unchanged.
    pub fn render_feature_angle(&mut self, ui: &mut egui::Ui) {
        let mut angle = self.mesh_settings.feature_angle();
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("mesh_workspace.feature_edge_angle_deg"));
            let changed = ui
                .add(
                    egui::DragValue::new(&mut angle)
                        .range(1.0..=179.0)
                        .speed(0.5),
                )
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.the_angle_between_two_faces_above"
                ))
                .labelled_by(label.id)
                .changed();
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.feature_angle");
            if changed {
                self.mesh_settings.feature_angle_deg = Some(angle);
            }
        });
        if self.mesh_settings.feature_angle_deg.is_none() {
            ui.weak(ui_text::tr!(
                "mesh_workspace.default_degrees_edges_whose_faces_meet",
                features = geometry::features::DEFAULT_FEATURE_ANGLE_DEG
            ));
        }
    }

    /// MSH-03: one switch per snappyHexMesh stage. The layer fields below are shown only while
    /// layer addition is on.
    pub fn render_stage_settings(&mut self, ui: &mut egui::Ui) {
        self.render_stage_switches(ui);
        self.render_rotor_zone(ui);
        self.render_ami_zones(ui);
        self.render_adaptive(ui);
    }

    /// The stage switches and the polyhedral switch (without the rotor zone).
    fn render_stage_switches(&mut self, ui: &mut egui::Ui) {
        let before = self.mesh_settings.stages;
        let stages = &mut self.mesh_settings.stages;
        ui.label(ui_text::tr!("mesh_workspace.snappyhexmesh_stages"));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut stages.castellated,
                ui_text::tr!("mesh_workspace.castellated_mesh"),
            )
            .on_hover_text(ui_text::tr!(
                "mesh_workspace.snappyhexmesh_stage_1_refine_the"
            ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.castellated");
            ui.checkbox(
                &mut stages.snap,
                ui_text::tr!("mesh_workspace.snap_to_surface"),
            )
            .on_hover_text(ui_text::tr!(
                "mesh_workspace.snappyhexmesh_stage_2_move_the_mesh"
            ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.snap");
            ui.checkbox(
                &mut stages.add_layers,
                ui_text::tr!("mesh_workspace.add_boundary_layers"),
            )
            .on_hover_text(ui_text::tr!(
                "mesh_workspace.snappyhexmesh_stage_3_add_thin_prism"
            ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.add_layers");
        });
        // Snapping and layers act on the castellated mesh: turning castellation off turns them
        // off, and turning either on turns castellation back on.
        if before.castellated && !stages.castellated {
            stages.snap = false;
            stages.add_layers = false;
        } else if !stages.castellated && (stages.snap || stages.add_layers) {
            stages.castellated = true;
        }
        if !stages.castellated {
            ui.weak(ui_text::tr!(
                "mesh_workspace.only_the_blockmesh_background_mesh_is"
            ));
        }
        // MSH-04: polyDualMesh after meshing, before the quality check.
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.mesh_settings.polyhedral, POLYHEDRAL_LABEL)
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.convert_the_finished_mesh_to_polyhedral"
                ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.polyhedral");
        });
        if self.mesh_settings.polyhedral {
            ui.weak(POLYHEDRAL_NOTE);
        }
        // MSH-35: foamToVTK after the quality check.
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.mesh_settings.export_vtk, EXPORT_VTK_LABEL)
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.after_the_quality_check_write_the"
                ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "mesh.export_vtk");
        });
    }

    pub fn render_layer_settings(&mut self, ui: &mut egui::Ui) {
        self.render_stage_settings(ui);
        self.render_boundary_layers(ui);
    }

    /// The boundary-layer fields, shown only while layer addition is on.
    fn render_boundary_layers(&mut self, ui: &mut egui::Ui) {
        if !self.mesh_settings.stages.add_layers {
            return;
        }
        let layers = &mut self.mesh_settings.layers;
        let defaults = meshing::case_writer::LayerSettings::default();
        ui.label(ui_text::tr!(
            "mesh_workspace.boundary_layers_every_wall_patch"
        ));
        egui::Grid::new("layer_settings_grid").show(ui, |ui| {
            let label = ui.label(ui_text::tr!("mesh_workspace.layers_per_wall_patch"));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut layers.n_surface_layers)
                        .range(1..=meshing::case_writer::MAX_SURFACE_LAYERS),
                )
                .on_hover_text(ui_text::tr!("mesh_workspace.how_many_prism_layers_to_grow"))
                .labelled_by(label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "mesh.layer_count");
            });
            ui.end_row();
            let label = ui.label(ui_text::tr!("mesh_workspace.expansion_ratio"));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut layers.expansion_ratio)
                        .range(1.0..=meshing::case_writer::MAX_EXPANSION_RATIO)
                        .speed(0.01),
                )
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.how_much_thicker_each_layer_is"
                ))
                .labelled_by(label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "mesh.layer_expansion");
            });
            ui.end_row();
            // MSH-13: an absolute first layer from the y-plus calculator replaces the relative
            // final/minimum thicknesses.
            if layers.first_layer_thickness_m.is_some() {
                return;
            }
            let label = ui.label(ui_text::tr!(
                "mesh_workspace.final_layer_thickness_ratio_to_cell"
            ));
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut layers.final_layer_thickness)
                        .range(0.01..=1.0)
                        .speed(0.01),
                )
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.thickness_of_the_outermost_layer_as"
                ))
                .labelled_by(label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "mesh.layer_final");
            });
            ui.end_row();
            let label = ui.label(ui_text::tr!(
                "mesh_workspace.minimum_thickness_ratio_to_cell"
            ));
            let max_min = layers.final_layer_thickness;
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut layers.min_thickness)
                        .range(0.001..=max_min)
                        .speed(0.005),
                )
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.the_thinnest_a_layer_may_become"
                ))
                .labelled_by(label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "mesh.layer_min");
            });
            ui.end_row();
        });
        if let Some(t) = layers.first_layer_thickness_m {
            ui.label(first_layer_text(t));
            if ui
                .button(RELATIVE_LAYERS_LABEL)
                .on_hover_text(ui_text::tr!("mesh_workspace.go_back_to_the_relative_final"))
                .clicked()
            {
                layers.first_layer_thickness_m = None;
            }
        }
        ui.weak(ui_text::tr!(
            "mesh_workspace.default_layers_expansion_final_layer",
            n_surface_layers = defaults.n_surface_layers,
            expansion_ratio = defaults.expansion_ratio,
            final_layer_thickness = defaults.final_layer_thickness,
            min_thickness = defaults.min_thickness
        ));
    }

    /// MSH-21: follows the wall treatment chosen in Case Setup; a change puts that
    /// treatment's y+ target into the calculator's target field.
    pub fn set_wall_treatment(&mut self, treatment: meshing::guidance::WallTreatment) {
        if self.wall_treatment != Some(treatment) {
            self.wall_treatment = Some(treatment);
            let target = meshing::guidance::y_plus_target(treatment).target;
            self.yplus_target_y_plus = format!("{target}");
            self.yplus_result = None;
        }
    }

    /// MSH-22: the LES estimator's lines for the typed integral length scale, or the problem
    /// with what was typed (empty: nothing to show).
    pub fn les_guidance_lines(&self) -> Result<Vec<String>, String> {
        let text = self.les_length_scale.trim();
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let unit = self.length_unit.map_or("", |u| u.label());
        text.parse::<f64>()
            .ok()
            .and_then(|l11| meshing::guidance::les_guidance(l11, unit))
            .ok_or_else(|| {
                ui_text::tr!("mesh_workspace.enter_the_integral_length_scale_as").to_string()
            })
    }

    /// MSH-26: the zone a run uses: `None` when the switch is off; a field that does not parse
    /// is shown next to it, takes focus, and refuses the run (`Err`).
    fn rotor_for_run(&mut self) -> Result<Option<meshing::rotor_zone::RotorZone>, ()> {
        if !self.rotor_enabled {
            return Ok(None);
        }
        match self.rotor_fields.parse() {
            Ok(zone) => {
                self.rotor_error = None;
                Ok(Some(zone))
            }
            Err((index, message)) => {
                self.rotor_focus = Some(index);
                self.rotor_error = Some((index, message));
                Err(())
            }
        }
    }

    /// The flux pairs adaptive refinement keeps (not typed in the panel).
    fn adaptive_fluxes(&self) -> Vec<(String, String)> {
        self.mesh_settings
            .adaptive
            .as_ref()
            .map(|a| a.fluxes.clone())
            .unwrap_or_else(|| meshing::adaptive::AdaptiveRefinement::default().fluxes)
    }

    /// MSH-16: the adaptive settings a mesh run uses, or `Err` with the problem shown beside its
    /// field.
    fn adaptive_for_run(&mut self) -> Result<Option<meshing::adaptive::AdaptiveRefinement>, ()> {
        match self.adaptive_fields.parse(&self.adaptive_fluxes()) {
            Ok(adaptive) => {
                self.adaptive_error = None;
                Ok(adaptive)
            }
            Err(problem) => {
                self.adaptive_error = Some(problem);
                Err(())
            }
        }
    }

    /// MSH-16: what a project save records: the fields as they stand if they parse, otherwise
    /// the last good settings.
    fn adaptive_for_save(&self) -> Option<meshing::adaptive::AdaptiveRefinement> {
        match self.adaptive_fields.parse(&self.adaptive_fluxes()) {
            Ok(adaptive) => adaptive,
            Err(_) => self.mesh_settings.adaptive.clone(),
        }
    }

    /// MSH-16: the adaptive refinement section: switch, fields (each labelled, with its problem
    /// as text beside it) and the unrefine option.
    pub fn render_adaptive(&mut self, ui: &mut egui::Ui) {
        use super::adaptive_fields::{
            ADAPTIVE_HEADING, ADAPTIVE_SWITCH_LABEL, FIELD_LABELS, UNREFINE_LABEL,
        };
        ui.separator();
        ui.label(egui::RichText::new(ADAPTIVE_HEADING).strong());
        let mut changed = ui
            .checkbox(&mut self.adaptive_fields.enabled, ADAPTIVE_SWITCH_LABEL)
            .on_hover_text(ui_text::tr!(
                "mesh_workspace.refine_the_mesh_again_while_the"
            ))
            .changed();
        if self.adaptive_fields.enabled {
            for (i, caption) in FIELD_LABELS.iter().enumerate() {
                if i == 7 && !self.adaptive_fields.unrefine {
                    changed |= ui
                        .checkbox(&mut self.adaptive_fields.unrefine, UNREFINE_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "mesh_workspace.also_merge_cells_back_where_the"
                        ))
                        .changed();
                    continue;
                }
                if i == 7 {
                    changed |= ui
                        .checkbox(&mut self.adaptive_fields.unrefine, UNREFINE_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "mesh_workspace.also_merge_cells_back_where_the"
                        ))
                        .changed();
                }
                ui.horizontal(|ui| {
                    let label = ui.label(*caption);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.adaptive_fields.text[i])
                                .desired_width(90.0),
                        )
                        .on_hover_text(ui_text::tr!(
                            "mesh_workspace.a_number_a_problem_with_it",
                            caption = caption
                        ))
                        .labelled_by(label.id)
                        .changed();
                    if let Some((bad, message)) = &self.adaptive_error {
                        if *bad == i {
                            ui.colored_label(ui.visuals().error_fg_color, message);
                        }
                    }
                });
            }
            ui.weak(ui_text::tr!(
                "mesh_workspace.openfoam_can_split_every_cell_in"
            ));
        }
        if changed {
            match self.adaptive_fields.parse(&self.adaptive_fluxes()) {
                Ok(adaptive) => {
                    self.adaptive_error = None;
                    self.mesh_settings.adaptive = adaptive;
                }
                Err(problem) => self.adaptive_error = Some(problem),
            }
        }
    }

    /// MSH-28: the AMI zones a mesh run uses, or `Err` with the problem shown beside its field.
    fn ami_for_run(&mut self) -> Result<Vec<meshing::ami::AmiZone>, ()> {
        match self.ami_fields.parse() {
            Ok(zones) => {
                self.ami_error = None;
                Ok(zones)
            }
            Err(problem) => {
                self.ami_error = Some(problem);
                Err(())
            }
        }
    }

    /// MSH-28: the zones a project save records: the fields as they stand if they parse,
    /// otherwise the last good ones.
    fn ami_for_save(&self) -> Vec<meshing::ami::AmiZone> {
        self.ami_fields
            .parse()
            .unwrap_or_else(|_| self.mesh_settings.ami_zones.clone())
    }

    /// MSH-28 / MSH-29: the rotating AMI zones section: a block of labelled fields per zone with
    /// its problem as text beside the field, and the buttons that add and remove zones.
    pub fn render_ami_zones(&mut self, ui: &mut egui::Ui) {
        use super::ami_fields::{AmiRow, AMI_ADD_LABEL, AMI_HEADING, LEVEL_LABEL, MAX_ZONES};
        use super::rotor_fields::{RateUnit, FIELD_LABELS};
        ui.separator();
        ui.label(egui::RichText::new(AMI_HEADING).strong());
        let unit = self.length_unit.map_or("", |u| u.label()).to_string();
        let mut changed = false;
        let mut remove = None;
        for r in 0..self.ami_fields.rows.len() {
            ui.push_id(("ami_zone", r), |ui| {
                ui.label(
                    egui::RichText::new(ui_text::tr!("mesh_workspace.zone", r = r + 1)).strong(),
                );
                for (i, caption) in FIELD_LABELS.iter().enumerate() {
                    let caption = match i {
                        1..=3 | 7 | 8 if !unit.is_empty() => format!("{caption} ({unit})"),
                        4..=6 => format!("{caption} (-)"),
                        9 => format!(
                            "{caption} ({})",
                            self.ami_fields.rows[r].fields.unit.label()
                        ),
                        _ => caption.to_string(),
                    };
                    ui.horizontal(|ui| {
                        let label = ui.label(&caption);
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(
                                    &mut self.ami_fields.rows[r].fields.text[i],
                                )
                                .desired_width(90.0),
                            )
                            .on_hover_text(ui_text::tr!(
                                "mesh_workspace.of_rotating_zone_a_problem_with",
                                caption = caption,
                                r = r + 1
                            ))
                            .labelled_by(label.id)
                            .changed();
                        if i == 9 {
                            egui::ComboBox::from_id_source(("ami_rate_unit", r))
                                .selected_text(self.ami_fields.rows[r].fields.unit.label())
                                .show_ui(ui, |ui| {
                                    for u in [RateUnit::Rpm, RateUnit::RadPerSecond] {
                                        changed |= crate::widgets::selectable::selectable_value(
                                            ui,
                                            &mut self.ami_fields.rows[r].fields.unit,
                                            u,
                                            u.label(),
                                        )
                                        .on_hover_text(crate::option_hints::rate_unit(u))
                                        .changed();
                                    }
                                })
                                .response
                                .on_hover_text(ui_text::tr!(
                                    "mesh_workspace.the_unit_the_rotation_rate_is"
                                ));
                        }
                        if let Some(p) = &self.ami_error {
                            if p.place == Some((r, i)) {
                                ui.colored_label(ui.visuals().error_fg_color, &p.message);
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    let label = ui.label(LEVEL_LABEL);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.ami_fields.rows[r].level)
                                .desired_width(40.0),
                        )
                        .on_hover_text(ui_text::tr!(
                            "mesh_workspace.the_refinement_level_of_the_cells"
                        ))
                        .labelled_by(label.id)
                        .changed();
                    if let Some(p) = &self.ami_error {
                        if p.place == Some((r, FIELD_LABELS.len())) {
                            ui.colored_label(ui.visuals().error_fg_color, &p.message);
                        }
                    }
                });
                if ui
                    .button(ui_text::tr!("mesh_workspace.remove_zone", r = r + 1))
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.remove_this_rotating_zone_from_the"
                    ))
                    .clicked()
                {
                    remove = Some(r);
                }
            });
        }
        if let Some(r) = remove {
            self.ami_fields.rows.remove(r);
            changed = true;
        }
        if let Some(p) = &self.ami_error {
            if p.place.is_none() {
                ui.colored_label(ui.visuals().error_fg_color, &p.message);
            }
        }
        let room = self.ami_fields.rows.len() < MAX_ZONES;
        if crate::widgets::skippable::add_enabled_skippable(
            ui,
            room,
            egui::Button::new(AMI_ADD_LABEL),
        )
        .on_hover_text(ui_text::tr!(
            "mesh_workspace.add_another_rotating_zone_to_the"
        ))
        .clicked()
        {
            let n = self.ami_fields.rows.len() + 1;
            self.ami_fields.rows.push(AmiRow::new(n));
            changed = true;
        }
        if changed {
            match self.ami_fields.parse() {
                Ok(zones) => {
                    self.ami_error = None;
                    self.mesh_settings.ami_zones = zones;
                }
                Err(problem) => self.ami_error = Some(problem),
            }
        }
        ui.weak(ui_text::tr!("mesh_workspace.each_zone_is_a_cylinder_about"));
    }

    /// MSH-26: the zone a project save records: the fields as they stand if they parse,
    /// otherwise the last good one.
    /// UIX-09 / GEO-13: what the viewport draws for the zones typed so far: the refinement
    /// shapes and shells (`MeshResolutionFields::outlines`) and, when the rotating zone is
    /// switched on and its fields parse, the rotating cylinder (named "Rotating zone"): its
    /// axis through the origin, `extent` long and centred on the origin, `radius` wide.
    pub fn outlines(&self) -> Vec<(String, Vec<meshing::zone_outline::Polyline>)> {
        let mut out = self.resolution.outlines();
        if !self.rotor_enabled {
            return out;
        }
        let Ok(zone) = self.rotor_fields.parse() else {
            return out;
        };
        let length = zone.axis.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !(length > 0.0 && length.is_finite() && zone.extent > 0.0 && zone.radius > 0.0) {
            return out;
        }
        let half = zone.extent / 2.0;
        let end =
            |sign: f64| [0, 1, 2].map(|k| zone.origin[k] + sign * half * zone.axis[k] / length);
        out.push((
            ROTATING_ZONE_OUTLINE.to_string(),
            meshing::zone_outline::cylinder_outline(end(-1.0), end(1.0), zone.radius),
        ));
        out
    }

    fn rotor_for_save(&self) -> Option<meshing::rotor_zone::RotorZone> {
        if !self.rotor_enabled {
            return None;
        }
        self.rotor_fields
            .parse()
            .ok()
            .or_else(|| self.mesh_settings.rotor_zone.clone())
    }

    /// MSH-26 / MSH-27: the rotating zone section: switch, fields (each labelled, with its
    /// problem as text beside it) and the rate's unit.
    pub fn render_rotor_zone(&mut self, ui: &mut egui::Ui) {
        use super::rotor_fields::{
            RateUnit, FIELD_LABELS, PATCHES_LABEL, ROTOR_HEADING, ROTOR_SWITCH_LABEL,
        };
        ui.separator();
        ui.label(egui::RichText::new(ROTOR_HEADING).strong());
        let switched = ui
            .horizontal(|ui| {
                let changed = ui
                    .checkbox(&mut self.rotor_enabled, ROTOR_SWITCH_LABEL)
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.mesh_a_cylindrical_zone_that_spins"
                    ))
                    .changed();
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "mesh.rotor_zone");
                changed
            })
            .inner;
        if switched {
            self.rotor_error = None;
            self.mesh_settings.rotor_zone = self.rotor_for_save();
        }
        if !self.rotor_enabled {
            return;
        }
        let unit = self.length_unit.map_or("", |u| u.label()).to_string();
        let focus = self.rotor_focus.take();
        let mut changed = false;
        for (i, caption) in FIELD_LABELS.iter().enumerate() {
            let caption = match i {
                1..=3 | 7 | 8 if !unit.is_empty() => format!("{caption} ({unit})"),
                4..=6 => format!("{caption} (-)"),
                9 => format!("{caption} ({})", self.rotor_fields.unit.label()),
                _ => caption.to_string(),
            };
            ui.horizontal(|ui| {
                let label = ui.label(&caption);
                let response = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.rotor_fields.text[i])
                            .desired_width(90.0),
                    )
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.of_the_rotating_zone_a_problem",
                        caption = caption
                    ))
                    .labelled_by(label.id);
                if focus == Some(i) {
                    response.request_focus();
                }
                changed |= response.changed();
                if i == 1 {
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "mesh.rotor_fields");
                }
                if i == 9 {
                    egui::ComboBox::from_id_source("rotor_rate_unit")
                        .selected_text(self.rotor_fields.unit.label())
                        .show_ui(ui, |ui| {
                            for u in [RateUnit::Rpm, RateUnit::RadPerSecond] {
                                changed |= crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.rotor_fields.unit,
                                    u,
                                    u.label(),
                                )
                                .on_hover_text(crate::option_hints::rate_unit(u))
                                .changed();
                            }
                        })
                        .response
                        .on_hover_text(ui_text::tr!(
                            "mesh_workspace.the_unit_the_rotation_rate_is"
                        ));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "mesh.rotor_rate");
                }
                if let Some((bad, message)) = &self.rotor_error {
                    if *bad == i {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            let label = ui.label(PATCHES_LABEL);
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut self.rotor_fields.patches).desired_width(160.0),
                )
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.the_patches_of_the_rotating_zone"
                ))
                .labelled_by(label.id)
                .changed();
        });
        if changed {
            match self.rotor_fields.parse() {
                Ok(zone) => {
                    self.rotor_error = None;
                    self.mesh_settings.rotor_zone = Some(zone);
                }
                Err(problem) => self.rotor_error = Some(problem),
            }
        }
        ui.weak(ui_text::tr!(
            "mesh_workspace.the_zone_is_a_cylinder_centred"
        ));
    }

    /// MSH-19: follows the physics type chosen in Case Setup.
    pub fn set_physics(&mut self, physics: Option<case_writer::physics::PhysicsType>) {
        self.physics = physics;
    }

    /// A positive number typed into a guidance field, or what to fix.
    fn typed_size(text: &str, what: &str) -> Result<Option<f64>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        text.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(Some)
            .ok_or_else(|| {
                ui_text::tr!("mesh_workspace.enter_the_as_a_number_greater", what = what)
            })
    }

    /// MSH-23: the interface refinement lines for the typed band thickness (empty: nothing
    /// typed), or the problem with it.
    pub fn interface_band_lines(&self) -> Result<Vec<String>, String> {
        let unit = self.length_unit.map_or("", |u| u.label());
        Ok(
            match Self::typed_size(
                &self.interface_band,
                ui_text::tr!("mesh_workspace.interface_band_thickness"),
            )? {
                Some(band) => {
                    meshing::guidance::interface_band_guidance(band, unit).unwrap_or_default()
                }
                None => Vec::new(),
            },
        )
    }

    /// MSH-25: the leading-edge cell size line for the typed chord (empty: nothing typed), or
    /// the problem with it.
    pub fn leading_edge_lines(&self) -> Result<Vec<String>, String> {
        let unit = self.length_unit.map_or("", |u| u.label());
        Ok(
            match Self::typed_size(&self.chord, ui_text::tr!("mesh_workspace.chord_length"))? {
                Some(chord) => meshing::guidance::leading_edge_guidance(chord, unit)
                    .into_iter()
                    .collect(),
                None => Vec::new(),
            },
        )
    }

    /// MSH-24: the fluid to solid size ratio line (and a warning when it is over the limit)
    /// for the typed sizes (empty until both are typed), or the problem with one.
    pub fn interface_size_lines(&self) -> Result<(Vec<String>, Option<String>), String> {
        let fluid = Self::typed_size(
            &self.interface_fluid_cell,
            ui_text::tr!("mesh_workspace.fluid_cell_size"),
        )?;
        let solid = Self::typed_size(
            &self.interface_solid_cell,
            ui_text::tr!("mesh_workspace.solid_cell_size"),
        )?;
        let (Some(fluid), Some(solid)) = (fluid, solid) else {
            return Ok((Vec::new(), None));
        };
        Ok(
            match meshing::guidance::interface_size_check(fluid, solid) {
                Some((ratio, warning)) => (
                    vec![ui_text::tr!(
                        "mesh_workspace.fluid_to_solid_cell_size_ratio",
                        ratio = format!("{:.2}", ratio),
                        guidance = meshing::guidance::MAX_INTERFACE_SIZE_RATIO
                    )],
                    warning,
                ),
                None => (Vec::new(), None),
            },
        )
    }

    /// One labelled single-line field with its error (UX Baseline "Forms").
    fn guidance_field(
        ui: &mut egui::Ui,
        label: &str,
        unit: &str,
        text: &mut String,
        error: Option<&String>,
    ) {
        ui.horizontal(|ui| {
            let l = ui.label(format!("{label} ({unit})"));
            ui.add(egui::TextEdit::singleline(text).desired_width(80.0))
                .labelled_by(l.id)
                .on_hover_text(crate::widgets::enter_hover(label));
            if let Some(error) = error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
    }

    /// MSH-19 / MSH-23 / MSH-24: the guidance for the solver family chosen in Case Setup.
    fn render_family_guidance(&mut self, ui: &mut egui::Ui) {
        use case_writer::physics::PhysicsType;
        ui.label(egui::RichText::new(SOLVER_FAMILY_HEADING).strong());
        let Some(physics) = self.physics else {
            ui.label(ui_text::tr!(
                "mesh_workspace.answer_the_physics_questions_on_case"
            ));
            ui.separator();
            return;
        };
        for line in meshing::guidance::solver_family_guidance(physics) {
            ui.label(line);
        }
        let error = self.leading_edge_lines().err();
        let unit = self
            .length_unit
            .map_or(ui_text::tr!("mesh_workspace.model_units"), |u| u.label());
        Self::guidance_field(ui, CHORD_LABEL.get(), unit, &mut self.chord, error.as_ref());
        if let Ok(lines) = self.leading_edge_lines() {
            for line in lines {
                ui.label(line);
            }
        }
        match physics {
            PhysicsType::Multiphase => {
                let error = self.interface_band_lines().err();
                Self::guidance_field(
                    ui,
                    INTERFACE_BAND_LABEL.get(),
                    unit,
                    &mut self.interface_band,
                    error.as_ref(),
                );
                if let Ok(lines) = self.interface_band_lines() {
                    for line in lines {
                        ui.label(line);
                    }
                }
            }
            PhysicsType::HeatTransfer => {
                let error = self.interface_size_lines().err();
                Self::guidance_field(
                    ui,
                    INTERFACE_FLUID_CELL_LABEL.get(),
                    unit,
                    &mut self.interface_fluid_cell,
                    error.as_ref(),
                );
                Self::guidance_field(
                    ui,
                    INTERFACE_SOLID_CELL_LABEL.get(),
                    unit,
                    &mut self.interface_solid_cell,
                    error.as_ref(),
                );
                if let Ok((lines, warning)) = self.interface_size_lines() {
                    for line in lines {
                        ui.label(line);
                    }
                    if let Some(w) = warning {
                        ui.colored_label(ui.visuals().warn_fg_color, w);
                    }
                }
            }
            _ => {}
        }
        ui.separator();
    }

    /// MSH-21 / MSH-22: the meshing guidance for the turbulence approach, folded.
    pub fn render_guidance(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(GUIDANCE_HEADING)
            .default_open(false)
            .show_remembered(ui, "mesh_workspace/meshing_guidance", |ui| {
                self.render_family_guidance(ui);
                ui.label(
                    egui::RichText::new(ui_text::tr!("mesh_workspace.rans_incompressible"))
                        .strong(),
                );
                match self.wall_treatment {
                    Some(treatment) => {
                        for line in meshing::guidance::rans_guidance(treatment) {
                            ui.label(line);
                        }
                    }
                    None => {
                        ui.label(ui_text::tr!(
                            "mesh_workspace.choose_the_wall_treatment_on_case"
                        ));
                    }
                }
                ui.separator();
                ui.label(egui::RichText::new(ui_text::tr!("mesh_workspace.les_and_des")).strong());
                ui.horizontal(|ui| {
                    let unit = self
                        .length_unit
                        .map_or(ui_text::tr!("mesh_workspace.model_units"), |u| u.label());
                    let label = ui.label(format!("{LES_LENGTH_SCALE_LABEL} ({unit})"));
                    let response = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.les_length_scale)
                                .desired_width(80.0),
                        )
                        .labelled_by(label.id)
                        .on_hover_text(ui_text::tr!("mesh_workspace.enter_the_size_of_the_large"));
                    if response.changed() {
                        self.les_length_scale_error = self.les_guidance_lines().err();
                    }
                    if let Some(error) = &self.les_length_scale_error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
                match self.les_guidance_lines() {
                    Ok(lines) if lines.is_empty() => {
                        ui.label(ui_text::tr!(
                            "mesh_workspace.enter_the_integral_length_scale_of"
                        ));
                    }
                    Ok(lines) => {
                        for line in lines {
                            ui.label(line);
                        }
                        ui.label(meshing::guidance::SPECTRUM_NOTE);
                    }
                    Err(_) => {}
                }
            });
    }

    /// TOR-02-Ioz8qju: the y-plus first-layer-thickness calculator panel, with the Cf formula it
    /// uses stated alongside the result. UX Baseline "Forms": every field is labelled, and an
    /// invalid field's error is shown next to it and takes focus.
    pub fn render_yplus_calculator(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(ui_text::tr!("mesh_workspace.y_plus_calculator")).strong());
        let focus = self.yplus_focus.take();
        let error = self.yplus_error.clone();
        egui::Grid::new("yplus_calculator_grid").show(ui, |ui| {
            for (i, value) in [
                &mut self.yplus_freestream_speed,
                &mut self.yplus_reference_length,
                &mut self.yplus_density,
                &mut self.yplus_viscosity,
                &mut self.yplus_target_y_plus,
            ]
            .into_iter()
            .enumerate()
            {
                let label = ui.label(YPLUS_FIELDS[i].0);
                let response = ui
                    .add(egui::TextEdit::singleline(value).id(yplus_field_id(i)))
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.a_number_a_problem_with_it_2",
                        i = YPLUS_FIELDS[i].0
                    ))
                    .labelled_by(label.id);
                if focus == Some(i) {
                    response.request_focus();
                }
                match &error {
                    Some((field, message)) if *field == i => {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                    _ => {
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
        if ui
            .button(ui_text::tr!("mesh_workspace.calculate"))
            .on_hover_text(ui_text::tr!(
                "mesh_workspace.work_out_the_first_layer_thickness"
            ))
            .clicked()
        {
            self.calculate_yplus();
        }
        ui.label(yplus::CF_FORMULA_STATEMENT);
        ui.label(yplus::Y_PLUS_CONVENTION_STATEMENT);
        match &self.yplus_result {
            Some(Ok(value)) => {
                let value = *value;
                ui.label(ui_text::tr!(
                    "mesh_workspace.first_layer_thickness_m",
                    value = format!("{:.3e}", value)
                ));
                // MSH-13: the result feeds the boundary layers.
                if ui
                    .button(USE_FIRST_LAYER_LABEL)
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.use_this_thickness_for_the_boundary"
                    ))
                    .clicked()
                {
                    self.mesh_settings.layers.first_layer_thickness_m = Some(value);
                    self.mesh_settings.stages.add_layers = true;
                }
            }
            Some(Err(message)) if self.yplus_error.is_none() => {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            _ => {}
        }
    }

    /// TOR-02-yyvFKQN / TOR-02-eWkXWt8: progress indicator always visible; Cancel only once the
    /// run has been going for at least `CANCEL_AFTER`. Mirrors
    /// `GeometryWorkspace::render_loading_state`'s elapsed-time gate.
    pub fn render_loading_state(ui: &mut egui::Ui, elapsed: Duration) -> bool {
        ui.label(ui_text::tr!("mesh_workspace.generating_mesh"));
        ui.spinner();
        if elapsed >= CANCEL_AFTER {
            ui.button(ui_text::tr!("mesh_workspace.cancel"))
                .on_hover_text(ui_text::tr!(
                    "mesh_workspace.stop_meshing_the_geometry_and_settings"
                ))
                .clicked()
        } else {
            false
        }
    }

    /// The Loading state as the screen shows it at time `now`: the progress indicator, the
    /// stage currently running, and — once the run has lasted `CANCEL_AFTER` — Cancel, which
    /// stops the run when clicked. `now` is a parameter so a test can inject the clock.
    pub fn render_loading(&mut self, ui: &mut egui::Ui, now: Instant) {
        let elapsed = self
            .mesh_started_at
            .map(|t| now.saturating_duration_since(t))
            .unwrap_or_default();
        let stage = self.current_stage.lock().ok().and_then(|s| *s);
        if let Some(stage) = stage {
            ui.label(ui_text::tr!(
                "mesh_workspace.running",
                program = stage.program()
            ));
        }
        if self.mesh_stopping {
            ui.label(ui_text::tr!("mesh_workspace.stopping_the_mesher"));
            ui.spinner();
            if ui.button(KILL_NOW_LABEL).clicked() {
                self.kill_now();
            }
        } else if Self::render_loading_state(ui, elapsed) {
            self.cancel_mesh();
        }
    }

    /// TOR-04-b66ezBU / TOR-04-oIYjuop / TOR-04-GAvLFt0: Mesh was refused before any mesher
    /// started (no usable OpenFOAM installation) — shown on the Error state with its "Open
    /// Settings" action. The state it replaced is kept for `clear_refusal` (issue #98).
    pub fn show_refusal(&mut self, banner: ErrorBanner) {
        if !self.showing_refusal() {
            self.refused_from = Some(match self.state {
                ScreenState::Populated => ScreenState::Populated,
                _ => ScreenState::Empty,
            });
        }
        self.error = Some(banner);
        self.state = ScreenState::Error;
    }

    /// Issue #125: whether the Error state still shows the banner a refused Mesh raised for an
    /// invalid S-01 value (`begin_mesh`) — not one that has since been replaced by another.
    pub fn showing_s01_field_banner(&self) -> bool {
        self.state == ScreenState::Error
            && self
                .s01_banner
                .as_ref()
                .is_some_and(|(banner, _)| self.error.as_ref() == Some(banner))
    }

    /// Issue #125: the S-01 values are valid again, so the "Cannot mesh" banner that named one
    /// no longer holds — it is dropped and the screen returns to the state it replaced (Empty
    /// offers "Mesh", Populated "Re-mesh"). Returns whether a banner was cleared.
    pub fn clear_s01_field_banner(&mut self) -> bool {
        if !self.showing_s01_field_banner() {
            return false;
        }
        let replaced = self.s01_banner.take().map(|(_, state)| state);
        self.error = None;
        self.state = replaced.unwrap_or(ScreenState::Empty);
        true
    }

    /// Whether the Error state shows an OpenFOAM-installation refusal (`ErrorBanner::refusal`).
    pub fn showing_refusal(&self) -> bool {
        self.state == ScreenState::Error && self.error.as_ref().is_some_and(ErrorBanner::is_refusal)
    }

    /// Issue #98 (TOR-04-YpbpMsh): a usable installation is now chosen, so a refusal shown
    /// earlier no longer holds — it is dropped and the screen returns to the state it replaced
    /// (Empty offers "Mesh", Populated "Re-mesh"). Returns whether a refusal was cleared.
    pub fn clear_refusal(&mut self) -> bool {
        if !self.showing_refusal() {
            return false;
        }
        self.error = None;
        self.state = self.refused_from.take().unwrap_or(ScreenState::Empty);
        true
    }

    /// Issue #98 review (UX Baseline "Keyboard & focus"): the restored Mesh/Re-mesh control takes
    /// focus the first frame it can (once Settings > OpenFOAM, whose "Open Settings" invoker is
    /// gone, has closed).
    pub fn focus_restored_control(&mut self) {
        self.focus_after_refusal = true;
    }

    fn take_restored_focus(&mut self, ui: &egui::Ui, control: &egui::Response) {
        if self.focus_after_refusal && ui.is_enabled() {
            control.request_focus();
            self.focus_after_refusal = false;
        }
    }

    /// TOR-02-8ZWRzWX: the Error state — the banner (problem, next action, and its own action,
    /// usually "View log"), plus "Re-mesh" so the screen is never a dead end.
    pub fn render_error_state(&self, ui: &mut egui::Ui) -> ErrorAction {
        let banner = self.error.clone().unwrap_or_else(|| {
            ErrorBanner::new(
                ui_text::tr!("mesh_workspace.mesh_generation_failed"),
                ui_text::tr!("mesh_workspace.try_again"),
                ui_text::tr!("mesh_workspace.retry"),
            )
        });
        let mut action = ErrorAction {
            // An "Open Settings" action already asked the shell for S-07 (TOR-04-WPrADCJ).
            banner_clicked: banner.ui(ui).clicked() && !banner.opens_settings(),
            ..ErrorAction::default()
        };
        if banner.action_label == VIEW_LOG_LABEL
            && ui
                .button(REMESH_LABEL)
                .on_hover_text(ui_text::tr!("mesh_workspace.run_the_mesh_again_with_the"))
                .clicked()
        {
            action.remesh = true;
        }
        if let Some(problem) = &self.log_problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        action
    }

    /// TOR-02-O3QQncJ / TOR-02-Yo3vqyT / TOR-02-tJ0k0k0 / TOR-02-JUj2d4X: the Mesh Check table,
    /// Suggested Fix card, and Override control. Row clicks select the highlighted check (and
    /// build its cell highlight), "Apply and Re-mesh" applies the fix's settings change and
    /// reports `apply_fix` so the caller starts the new run. Drawn disabled while the Override
    /// dialog is open (it is modal).
    pub fn render_populated_state(&mut self, ui: &mut egui::Ui) -> PopulatedAction {
        let mut action = PopulatedAction::default();
        let enabled = !self.modal_open();
        crate::widgets::skippable::add_enabled_ui_behind_modal(ui, !enabled, |ui| {
            self.render_populated_body(ui, &mut action)
        });
        action
    }

    /// MSH-33: "Colour failed cells by check" with its legend (a swatch, the check, and its cell
    /// count per colour), and the "Cell set" choice of any set under `constant/polyMesh/sets/`.
    fn render_cell_colour_controls(&mut self, ui: &mut egui::Ui) {
        let mut on = !self.highlight_layers.is_empty();
        if ui
            .checkbox(&mut on, COLOUR_BY_CHECK_LABEL)
            .on_hover_text(ui_text::tr!(
                "mesh_workspace.colour_the_cells_that_failed_a"
            ))
            .changed()
        {
            self.set_colour_by_check(on);
        }
        for layer in &self.highlight_layers {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 2.0, crate::theme::color32(layer.colour));
                ui.label(ui_text::tr!(
                    "mesh_workspace.cells",
                    check_name = layer.check_name,
                    cells = layer.highlight.cells.len()
                ));
            });
        }
        if self.highlight_layers.len() > 1 {
            ui.weak(ui_text::tr!("mesh_workspace.a_cell_that_failed_more_than"));
        }
        let sets = self.available_sets().to_vec();
        let label = ui.label(CELL_SET_LABEL);
        let mut chosen = self.selected_set.clone();
        let mut changed = false;
        egui::ComboBox::from_id_source("mesh_check_cell_set")
            .selected_text(chosen.clone().unwrap_or_else(|| NO_CELL_SET.to_string()))
            .show_ui(ui, |ui| {
                changed |= crate::widgets::selectable::selectable_value(
                    ui,
                    &mut chosen,
                    None,
                    NO_CELL_SET,
                )
                .on_hover_text(ui_text::tr!("mesh_workspace.show_no_set_of_failed_cells"))
                .changed();
                for name in &sets {
                    changed |= crate::widgets::selectable::selectable_value(
                        ui,
                        &mut chosen,
                        Some(name.clone()),
                        name,
                    )
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.show_the_cells_of_the_set",
                        name = name
                    ))
                    .changed();
                }
            })
            .response
            .on_hover_text(ui_text::tr!("mesh_workspace.choose_a_saved_set_of_cells"))
            .labelled_by(label.id);
        if !sets.is_empty()
            && crate::picking::pick_button(ui, crate::picking::PickTarget::CellSet, self.pick_armed)
        {
            self.pick_request = Some(crate::picking::PickTarget::CellSet);
        }
        if sets.is_empty() {
            ui.weak(ui_text::tr!("mesh_workspace.no_cell_or_face_sets_in"));
        }
        if changed {
            self.select_cell_set(chosen);
        }
    }

    fn render_populated_body(&mut self, ui: &mut egui::Ui, action: &mut PopulatedAction) {
        let checks = self.checks().to_vec();
        egui::Grid::new("mesh_check_table")
            .striped(false)
            .show(ui, |ui| {
                ui.label(ui_text::tr!("mesh_workspace.check"));
                ui.label(ui_text::tr!("mesh_workspace.value"));
                ui.label(ui_text::tr!("mesh_workspace.limit"));
                ui.label(ui_text::tr!("mesh_workspace.status"));
                ui.end_row();
                for (i, check) in checks.iter().enumerate() {
                    let selected = self.highlighted_check == Some(i);
                    if crate::widgets::selectable::selectable_label(ui, selected, &check.name)
                        .on_hover_text(ui_text::tr!("mesh_workspace.show_the_cells_that_fail_this"))
                        .clicked()
                    {
                        action.row_clicked = Some(i);
                    }
                    // TOR-02-O3QQncJ: the measured value exactly as checkMesh printed it.
                    if check.value_text.is_empty() {
                        ui.label(format!("{}", check.value));
                    } else {
                        ui.label(&check.value_text);
                    }
                    ui.label(&check.limit);
                    // Issue #81: an advisory -allGeometry row never fails the mesh; past its
                    // threshold it says so in text, in the warning colour.
                    match check.advisory {
                        Some(true) => {
                            ui.colored_label(ui.visuals().warn_fg_color, check.status_text());
                        }
                        Some(false) => {
                            ui.label(check.status_text());
                        }
                        None if check.passed => {
                            ui.label(check.status_text());
                        }
                        None => {
                            ui.strong(check.status_text());
                        }
                    }
                    ui.end_row();
                }
            });
        if checks.iter().any(|c| c.advisory.is_some()) {
            ui.label(ADVISORY_NOTE);
        }
        if let Some(index) = action.row_clicked {
            self.toggle_highlighted_check(index);
        }
        self.render_cell_colour_controls(ui);
        if let Some(highlight) = &self.highlight {
            ui.label(ui_text::tr!(
                "mesh_workspace.highlighting_failed_cells_in_the_viewport",
                cells = highlight.cells.len()
            ));
        }
        if let Some(problem) = &self.highlight_problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        // TOR-02-EioUsOx: a failed check ORION computes itself names its problem and fix.
        for check in checks.iter().filter(|c| !c.passed) {
            if let Some(problem) = &check.problem {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        }

        // TOR-02-u3UOhXx: one row per wall patch from snappyHexMesh's layer-addition summary,
        // the percentage exactly as the log printed it; an explicit empty state otherwise.
        let layer_coverage = self.layer_coverage().to_vec();
        ui.separator();
        ui.label(ui_text::tr!("mesh_workspace.layer_coverage"));
        if layer_coverage.is_empty() {
            ui.label(LAYER_COVERAGE_EMPTY_TEXT);
        } else {
            egui::Grid::new("layer_coverage_table")
                .striped(false)
                .show(ui, |ui| {
                    ui.label(ui_text::tr!("mesh_workspace.patch"));
                    ui.label(ui_text::tr!("mesh_workspace.faces"));
                    ui.label(ui_text::tr!("mesh_workspace.average_layers"));
                    ui.label(ui_text::tr!("mesh_workspace.layer_thickness_of_requested"));
                    ui.end_row();
                    for row in &layer_coverage {
                        ui.label(&row.patch);
                        ui.label(row.faces.to_string());
                        ui.label(row.average_layers.to_string());
                        ui.label(format!("{}%", row.percent));
                        ui.end_row();
                    }
                });
        }
        // MSH-14: the share of all wall faces that got layers, as snappyHexMesh's log gave it.
        if let Some(c) = self
            .last_outcome
            .as_ref()
            .and_then(|o| o.wall_face_coverage())
        {
            ui.label(wall_face_coverage_text(&c));
        }
        if let Some(n) = self.last_outcome.as_ref().and_then(|o| o.snappy_processes) {
            ui.label(ui_text::tr!(
                "mesh_workspace.snappyhexmesh_log_nprocs",
                n = n
            ));
        }
        // MSH-35: the ParaView file the run wrote, with its cell count against the mesh's.
        if let Some(outcome) = self.last_outcome.as_ref() {
            let ran = outcome.log_text.contains("=== foamToVTK ===");
            if ran && outcome.stage_failed.is_none() {
                let cells = meshing::vtk_mesh::checkmesh_cells(meshing::runner::stage_log(
                    &outcome.log_text,
                    meshing::runner::MeshStage::CheckMesh,
                ));
                if let Some(text) = vtk_export_text(&self.case_dir, cells) {
                    ui.label(text);
                }
            }
        }

        if let Some(problem) = &self.suggested_fix_problem {
            ui.separator();
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(
                    egui::RichText::new(ui_text::tr!("mesh_workspace.suggested_fix")).strong(),
                );
                ui.label(problem.as_str());
            });
        }
        if let Some(fix) = &self.suggested_fix {
            let remedy = fix.remedy.clone();
            ui.separator();
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(
                    egui::RichText::new(ui_text::tr!("mesh_workspace.suggested_fix")).strong(),
                );
                ui.label(remedy);
                if ui
                    .button(ui_text::tr!("mesh_workspace.apply_and_re_mesh"))
                    .clicked()
                {
                    action.apply_fix = self.apply_suggested_fix();
                }
            });
        }

        ui.separator();
        if self.case_setup_unlocked() {
            ui.label(ui_text::tr!("mesh_workspace.case_setup_is_unlocked"));
        } else if self.non_overridable_failure() {
            // TOR-02-JUj2d4X: no override is offered for a named patch with 0 faces.
            ui.label(ui_text::tr!(
                "mesh_workspace.case_setup_stays_locked_until_every"
            ));
        } else {
            let response = ui
                .push_id("mesh_override_open_button", |ui| {
                    ui.button(ui_text::tr!("mesh_workspace.override"))
                        .on_hover_text(ui_text::tr!(
                            "mesh_workspace.give_a_reason_and_continue_with"
                        ))
                })
                .inner;
            self.override_button_id = Some(response.id);
            if response.clicked() {
                self.override_dialog_open = true;
                self.override_needs_initial_focus = true;
                self.override_validation_error = None;
                self.override_write_error = None;
            }
        }
    }

    fn close_override_dialog(&mut self, ctx: &egui::Context) {
        self.pending_modal_tabs.clear();
        self.override_dialog_open = false;
        self.override_validation_error = None;
        self.override_write_error = None;
        if let Some(id) = self.override_button_id {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// TOR-02-JUj2d4X + UX Baseline (Keyboard & focus, Forms, Destructive actions): the modal
    /// Override dialog. "Cancel" (the safe option) takes initial focus and Escape closes it;
    /// closing returns focus to "Override…". The labelled Justification field takes focus after
    /// a rejected submit. Submitting records the override under `project_dir`/`project_name`.
    /// Call after the rest of the window (drawn disabled while `modal_open()`).
    pub fn render_override_dialog(
        &mut self,
        ctx: &egui::Context,
        project_dir: &std::path::Path,
        project_name: &str,
    ) {
        if !self.override_dialog_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_override_dialog(ctx);
            return;
        }
        // A dimmed, click-absorbing backdrop under the dialog (the rest of the window is also
        // disabled, so nothing behind it can take focus or clicks).
        egui::Area::new(egui::Id::new("mesh_override_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(ctx.screen_rect().min)
            .movable(false)
            .interactable(true)
            .show(ctx, |ui| {
                let rect = ctx.screen_rect();
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(96));
                ui.allocate_rect(rect, egui::Sense::click());
            });

        let mut cancel = false;
        let mut submit = false;
        let field_id = Some(override_justification_field_id());
        let mut cancel_id = None;
        let mut submit_id = None;
        egui::Window::new(OVERRIDE_DIALOG_TITLE)
            .order(egui::Order::Tooltip)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .movable(false)
            .show(ctx, |ui| {
                ui.label(ui_text::tr!("mesh_workspace.solving_on_a_mesh_that_failed"));
                let label = ui.label(ui_text::tr!("mesh_workspace.justification"));
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.override_justification)
                            .id(override_justification_field_id()),
                    )
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.why_you_accept_the_failed_checks"
                    ))
                    .labelled_by(label.id);
                if self.override_focus_field {
                    field.request_focus();
                    self.override_focus_field = false;
                }
                if let Some(err) = &self.override_validation_error {
                    ui.colored_label(ui.visuals().error_fg_color, err);
                }
                if let Some(banner) = &self.override_write_error {
                    ui.colored_label(ui.visuals().error_fg_color, &banner.problem);
                    ui.label(&banner.next_action);
                }
                ui.horizontal(|ui| {
                    let cancel_button = ui
                        .button(ui_text::tr!("mesh_workspace.cancel"))
                        .on_hover_text(ui_text::tr!("mesh_workspace.keep_the_mesh_blocked_escape"));
                    cancel_id = Some(cancel_button.id);
                    if self.override_needs_initial_focus {
                        cancel_button.request_focus();
                        self.override_needs_initial_focus = false;
                    }
                    cancel = cancel_button.clicked();
                    let submit_button = ui
                        .button(ui_text::tr!("mesh_workspace.override_and_solve"))
                        .on_hover_text(ui_text::tr!(
                            "mesh_workspace.record_your_reason_and_allow_the"
                        ));
                    submit_id = Some(submit_button.id);
                    submit = submit_button.clicked();
                });
            });
        self.cycle_modal_focus(ctx, [field_id, cancel_id, submit_id]);
        // Cancel closes; a submit closes only once the override was recorded (a rejected or
        // failed submit keeps the dialog open with its error shown).
        let recorded = !cancel && submit && self.submit_override(project_dir, project_name).is_ok();
        if cancel || recorded {
            self.close_override_dialog(ctx);
        }
    }
}

/// What the caller should do after rendering the Populated state this frame — the viewport
/// update lives in `gui.rs`, which owns it.
#[derive(Clone, Debug, Default)]
pub struct PopulatedAction {
    pub row_clicked: Option<usize>,
    /// The suggested fix has been applied to `mesh_settings`; start a new mesh run.
    pub apply_fix: bool,
}

/// What the caller should do after rendering the Error state this frame.
#[derive(Clone, Debug, Default)]
pub struct ErrorAction {
    /// The banner's own action button ("View log", "Retry", "OK") was clicked.
    pub banner_clicked: bool,
    /// "Re-mesh" was clicked: start a new mesh run.
    pub remesh: bool,
}

/// What the caller (which owns the geometry, backend, and OS integration) should do after
/// `render_screen` this frame.
#[derive(Clone, Debug, Default)]
pub struct ScreenAction {
    /// "Mesh", "Re-mesh", or "Apply and Re-mesh" was clicked: write the case and start a run.
    pub start_mesh: bool,
    /// RUN-02: "Check mesh only" was clicked: check the existing mesh without meshing again.
    pub check_only: bool,
    /// MSH-05: "Import mesh…" was clicked: open a native `.msh` dialog and pass the file to
    /// `begin_import`.
    pub import_mesh: bool,
    /// INT-09 / INT-10: "Export mesh…" was clicked: ask where to save and write the mesh.
    pub export_mesh: bool,
    /// REL-08: "Re-run same dictionaries" was clicked after a cut-off run.
    pub rerun_interrupted: bool,
    /// RUN-01: "Copy pitzDaily template" was clicked: copy the installed tutorial into the case.
    pub load_template: bool,
    /// "View log" was clicked: open `view_log()`'s file.
    pub view_log: bool,
    /// TOR-02-MJCfHfs: "Browse…" was clicked for this closed-surface zone: open a native STL
    /// dialog and pass the file to `resolution.set_zone_source`.
    pub browse_zone: Option<usize>,
}

impl MeshWorkspace {
    /// The Mesh Workspace body for its current state (the 3D viewport, which `gui.rs` owns, is
    /// drawn above this in the Populated state). `now` drives the Loading state's Cancel gate.
    pub fn render_screen(&mut self, ui: &mut egui::Ui, now: Instant) -> ScreenAction {
        let mut action = ScreenAction::default();
        self.refresh_interrupted();
        if self.state != ScreenState::Loading {
            action.rerun_interrupted = self.render_interrupted_notice(ui);
        }
        match self.state {
            ScreenState::Empty => {
                ui.label(ui_text::tr!("mesh_workspace.no_mesh_generated_yet"));
                ui.horizontal_wrapped(|ui| {
                    let mesh_button = Self::render_empty_state(ui);
                    self.take_restored_focus(ui, &mesh_button);
                    if mesh_button.clicked() {
                        action.start_mesh = true;
                    }
                    if ui
                        .button(IMPORT_MESH_LABEL)
                        .on_hover_text(IMPORT_MESH_TIP)
                        .clicked()
                    {
                        action.import_mesh = true;
                    }
                    if ui
                        .button(crate::run_pipeline::LOAD_TEMPLATE_LABEL)
                        .on_hover_text(crate::run_pipeline::LOAD_TEMPLATE_TIP)
                        .clicked()
                    {
                        action.load_template = true;
                    }
                });
                if let Some(note) = &self.template_note {
                    ui.label(note.as_str());
                }
                action.browse_zone = self.render_settings(ui);
            }
            ScreenState::Loading => {
                if !self.poll_mesh() {
                    self.render_loading(ui, now);
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
            ScreenState::Error => {
                let error_action = self.render_error_state(ui);
                if error_action.remesh {
                    action.start_mesh = true;
                } else if error_action.banner_clicked {
                    let label = self.error.as_ref().map(|b| b.action_label.clone());
                    if label.as_deref() == Some(VIEW_LOG_LABEL.get()) {
                        action.view_log = true;
                    } else {
                        self.error = None;
                        self.state = ScreenState::Empty;
                    }
                }
                if ui
                    .button(IMPORT_MESH_LABEL)
                    .on_hover_text(IMPORT_MESH_TIP)
                    .clicked()
                {
                    action.import_mesh = true;
                }
                // Re-mesh uses these settings, so they stay editable here.
                action.browse_zone = self.render_settings(ui);
            }
            ScreenState::Populated => {
                let populated = crate::widgets::shell::card(
                    ui,
                    Some(ui_text::tr!("mesh_workspace.mesh_quality_checks")),
                    |ui| self.render_populated_state(ui),
                );
                ui.add_space(8.0);
                if populated.apply_fix {
                    action.start_mesh = true;
                }
                crate::widgets::skippable::add_enabled_ui_behind_modal(
                    ui,
                    self.modal_open(),
                    |ui| {
                        // Issue #55: the resolution is editable here, so a new run with it must be
                        // one click away (seen on screen: no way to mesh again otherwise).
                        ui.horizontal_wrapped(|ui| {
                            let remesh = ui.button(REMESH_LABEL).on_hover_text(ui_text::tr!(
                                "mesh_workspace.run_the_mesh_again_with_the"
                            ));
                            self.take_restored_focus(ui, &remesh);
                            if remesh.clicked() {
                                action.start_mesh = true;
                            }
                            if ui
                                .button(CHECK_ONLY_LABEL)
                                .on_hover_text(ui_text::tr!(
                                    "mesh_workspace.run_the_mesh_checks_on_the"
                                ))
                                .clicked()
                            {
                                action.check_only = true;
                            }
                            if ui
                                .button(IMPORT_MESH_LABEL)
                                .on_hover_text(IMPORT_MESH_TIP)
                                .clicked()
                            {
                                action.import_mesh = true;
                            }
                            if ui
                                .button(EXPORT_MESH_LABEL)
                                .on_hover_text(ui_text::tr!(
                                    "mesh_workspace.write_this_mesh_to_a_gmsh"
                                ))
                                .clicked()
                            {
                                action.export_mesh = true;
                            }
                        });
                        action.browse_zone = self.render_settings(ui);
                    },
                );
            }
        }
        action
    }

    /// REL-08: the notice after a cut-off run — what was cut off, with Re-run (the case's own
    /// dictionaries are used again) and Dismiss. Returns whether Re-run was clicked.
    fn render_interrupted_notice(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(found) = self.interrupted.clone() else {
            return false;
        };
        let mut rerun = false;
        let mut dismiss = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(egui::RichText::new(INTERRUPTED_HEADING).strong());
            let stage = found.stage.as_deref().map_or(String::new(), |s| {
                ui_text::tr!("mesh_workspace.it_had_reached", s = s)
            });
            ui.label(ui_text::tr!(
                "mesh_workspace.a_meshing_run_was_cut_off",
                stage = stage
            ));
            ui.horizontal(|ui| {
                rerun = ui
                    .button(RERUN_INTERRUPTED_LABEL)
                    .on_hover_text(ui_text::tr!(
                        "mesh_workspace.run_meshing_again_with_the_dictionaries"
                    ))
                    .clicked();
                dismiss = ui
                    .button(DISMISS_INTERRUPTED_LABEL)
                    .on_hover_text(ui_text::tr!("mesh_workspace.hide_this_notice_the_case_s"))
                    .clicked();
            });
        });
        if dismiss {
            self.dismiss_interrupted();
        }
        rerun
    }

    /// TOR-02-8ZWRzWX: "View log" — writes the log sliced at the failing stage and returns the
    /// file to open, or records the problem (shown on the Error state) and returns `None`.
    pub fn view_log(&mut self) -> Option<PathBuf> {
        match self.write_failing_stage_log() {
            Ok(path) => {
                self.log_problem = None;
                Some(path)
            }
            Err(e) => {
                self.log_problem = Some(ui_text::tr!(
                    "mesh_workspace.could_not_open_the_log_check",
                    e = e
                ));
                None
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// GEO-10: the feature angle the user sets survives the save and a restore (undo, reload),
    /// and an unset one shows its declared default.
    /// MSH-21: changing the wall treatment between wall functions and low-Reynolds changes
    /// the y+ target in the panel (and in the calculator's target field).
    #[test]
    fn test_msh_21_wall_treatment_change_changes_the_y_plus_target() {
        use meshing::guidance::WallTreatment;
        let mut screen = MeshWorkspace::default();
        screen.set_wall_treatment(WallTreatment::WallFunctions);
        assert_eq!(screen.yplus_target_y_plus, "50");
        screen.set_wall_treatment(WallTreatment::ResolveWall);
        assert_eq!(screen.yplus_target_y_plus, "1");
        // The same treatment again leaves a target the user typed alone.
        screen.yplus_target_y_plus = "0.8".to_string();
        screen.set_wall_treatment(WallTreatment::ResolveWall);
        assert_eq!(screen.yplus_target_y_plus, "0.8");
    }

    /// MSH-19 / MSH-23 / MSH-24: the panel's data follows the typed band and cell sizes, and
    /// names the fix for a bad one.
    #[test]
    fn test_msh_23_24_interface_guidance_follows_the_typed_sizes() {
        let mut screen = MeshWorkspace::default();
        assert_eq!(screen.interface_band_lines(), Ok(Vec::new()));
        screen.length_unit = Some(meshing::case_writer::LengthUnit::Metre);
        screen.interface_band = "0.05".to_string();
        let lines = screen.interface_band_lines().unwrap().join(" ");
        assert!(lines.contains("at least 10 cells"), "{lines}");
        screen.interface_band = "thick".to_string();
        assert!(screen
            .interface_band_lines()
            .unwrap_err()
            .contains("greater than 0"));

        screen.interface_fluid_cell = "0.001".to_string();
        assert_eq!(screen.interface_size_lines(), Ok((Vec::new(), None)));
        screen.interface_solid_cell = "0.002".to_string();
        let (lines, warning) = screen.interface_size_lines().unwrap();
        assert!(
            lines[0].contains("ratio at the interface: 2.00"),
            "{lines:?}"
        );
        assert!(warning.is_none());
        screen.interface_solid_cell = "0.004".to_string();
        let (_, warning) = screen.interface_size_lines().unwrap();
        assert!(warning.unwrap().contains("solid cells"));
        screen.interface_solid_cell = "-1".to_string();
        assert!(screen.interface_size_lines().is_err());
    }

    /// MSH-26 / MSH-27: the rotating zone's fields give the zone a save records and a restore
    /// puts back; a bad field is named next to it, takes focus and refuses a run.
    #[test]
    fn test_msh_26_rotor_fields_save_restore_and_refuse_a_bad_field() {
        let mut screen = MeshWorkspace::default();
        assert!(!screen.rotor_enabled);
        assert_eq!(screen.rotor_for_run(), Ok(None));
        assert!(screen.settings_for_save().rotor_zone.is_none());

        screen.rotor_enabled = true;
        screen.rotor_fields.text[7] = "0.3".into();
        screen.rotor_fields.text[8] = "0.4".into();
        screen.rotor_fields.text[9] = "600".into();
        let zone = screen.rotor_for_run().unwrap().unwrap();
        assert_eq!(zone.radius, 0.3);
        assert_eq!(screen.rotor_for_save(), Some(zone.clone()));

        let mut reopened = MeshWorkspace::default();
        let saved = meshing::case_writer::MeshSettings {
            rotor_zone: Some(zone.clone()),
            ..Default::default()
        };
        reopened.restore_settings(&saved);
        assert!(reopened.rotor_enabled);
        assert_eq!(reopened.rotor_fields.parse().unwrap(), zone);

        screen.rotor_fields.text[7] = "wide".into();
        assert_eq!(screen.rotor_for_run(), Err(()));
        assert_eq!(screen.rotor_focus, Some(7));
        assert!(screen
            .rotor_error
            .as_ref()
            .unwrap()
            .1
            .contains("zone radius"));
    }

    /// MSH-28 / MSH-29: the AMI zones' fields give the zones a save records and a restore puts
    /// back; the section shows each zone's fields; a bad field is named next to it and refuses
    /// a run.
    #[test]
    fn test_msh_28_ami_zone_fields_save_restore_render_and_refuse_a_bad_field() {
        use super::super::ami_fields::AmiRow;
        let mut screen = MeshWorkspace::default();
        assert_eq!(screen.ami_for_run(), Ok(Vec::new()));
        assert!(screen.settings_for_save().ami_zones.is_empty());

        let row = |name: &str, x: &str, rate: &str| {
            let mut row = AmiRow::new(1);
            row.fields.text[0] = name.into();
            row.fields.text[1] = x.into();
            row.fields.text[7] = "0.4".into();
            row.fields.text[8] = "1".into();
            row.fields.text[9] = rate.into();
            row
        };
        screen.ami_fields.rows = vec![row("left", "-0.6", "150"), row("right", "0.6", "-150")];
        let zones = screen.ami_for_run().unwrap();
        assert_eq!(zones.len(), 2);
        assert_eq!(screen.ami_for_save(), zones);

        let mut reopened = MeshWorkspace::default();
        reopened.restore_settings(&meshing::case_writer::MeshSettings {
            ami_zones: zones.clone(),
            ..Default::default()
        });
        assert_eq!(reopened.ami_fields.parse().unwrap(), zones);

        // The section shows the fields of both zones.
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| screen.render_ami_zones(ui));
        });
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                texts.push(t.galley.text().to_string());
            }
        }
        for want in ["Rotating zones (AMI)", "Zone 1", "Zone 2", "Remove zone 2"] {
            assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
        }

        screen.mesh_settings.ami_zones = zones.clone();
        screen.ami_fields.rows[1].fields.text[7] = "wide".into();
        assert_eq!(screen.ami_for_run(), Err(()));
        let problem = screen.ami_error.clone().unwrap();
        assert_eq!(problem.place, Some((1, 7)));
        assert!(
            problem.message.contains("zone radius"),
            "{}",
            problem.message
        );
        // A bad field leaves the last good zones in what a save records.
        assert_eq!(screen.ami_for_save(), zones);
    }

    /// MSH-16: the adaptive refinement fields give the settings a save records and a restore puts
    /// back; the section shows its fields once switched on; a bad field is named beside it and
    /// refuses a run.
    #[test]
    fn test_msh_16_adaptive_fields_save_restore_render_and_refuse_a_bad_field() {
        let mut screen = MeshWorkspace::default();
        assert_eq!(screen.adaptive_for_run(), Ok(None));
        assert_eq!(screen.adaptive_for_save(), None);

        screen.adaptive_fields.enabled = true;
        screen.adaptive_fields.text[4] = "50000".into();
        screen.adaptive_fields.unrefine = true;
        screen.adaptive_fields.text[7] = "0.01".into();
        let settings = screen.adaptive_for_run().unwrap().unwrap();
        assert_eq!(settings.max_cells, 50_000);
        assert_eq!(settings.unrefine_below, Some(0.01));
        assert_eq!(screen.adaptive_for_save(), Some(settings.clone()));

        let mut reopened = MeshWorkspace::default();
        reopened.restore_settings(&meshing::case_writer::MeshSettings {
            adaptive: Some(settings.clone()),
            ..Default::default()
        });
        assert!(reopened.adaptive_fields.enabled);
        assert_eq!(reopened.adaptive_for_save(), Some(settings.clone()));

        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| screen.render_adaptive(ui));
        });
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                texts.push(t.galley.text().to_string());
            }
        }
        for want in [
            "Adaptive refinement",
            "Maximum cell count",
            "Buffer layers",
            "Unrefine below",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
        }

        screen.mesh_settings.adaptive = Some(settings.clone());
        screen.adaptive_fields.text[4] = "many".into();
        assert_eq!(screen.adaptive_for_run(), Err(()));
        let (index, message) = screen.adaptive_error.clone().unwrap();
        assert_eq!(index, 4);
        assert!(message.contains("maximum cell count"), "{message}");
        // A bad field leaves the last good settings in what a save records.
        assert_eq!(screen.adaptive_for_save(), Some(settings));
    }

    /// MSH-25: the leading-edge cell size in the panel follows the typed chord.
    #[test]
    fn test_msh_25_leading_edge_line_follows_the_chord() {
        let mut screen = MeshWorkspace::default();
        assert_eq!(screen.leading_edge_lines(), Ok(Vec::new()));
        screen.length_unit = Some(meshing::case_writer::LengthUnit::Metre);
        screen.chord = "1".to_string();
        let one = screen.leading_edge_lines().unwrap();
        screen.chord = "2".to_string();
        let two = screen.leading_edge_lines().unwrap();
        assert_ne!(one, two);
        assert!(two[0].contains("0.00200 m"), "{two:?}");
        screen.chord = "wide".to_string();
        assert!(screen
            .leading_edge_lines()
            .unwrap_err()
            .contains("greater than 0"));
    }

    /// MSH-22: the LES estimator gives the cell size for 80 % resolved energy from the typed
    /// integral length scale, and names the fix for a value that is not a positive number.
    #[test]
    fn test_msh_22_les_estimator_shows_the_cell_size() {
        let mut screen = MeshWorkspace::default();
        assert_eq!(screen.les_guidance_lines(), Ok(Vec::new()));
        screen.length_unit = Some(meshing::case_writer::LengthUnit::Metre);
        screen.les_length_scale = "0.1".to_string();
        let lines = screen.les_guidance_lines().unwrap().join(" ");
        assert!(
            lines.contains("resolves 80 % of the turbulent kinetic energy"),
            "{lines}"
        );
        assert!(lines.contains("L11 / Δ = 5.1"), "{lines}");
        screen.les_length_scale = "-1".to_string();
        assert!(screen
            .les_guidance_lines()
            .unwrap_err()
            .contains("greater than 0"));
    }

    #[test]
    fn test_geo_10_feature_angle_is_saved_and_restored() {
        let mut screen = MeshWorkspace::default();
        assert_eq!(screen.mesh_settings.feature_angle(), 30.0);
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| screen.render_feature_angle(ui));
        });
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                texts.push(t.galley.text().to_string());
            }
        }
        assert!(
            texts.iter().any(|t| t == "Feature edge angle (deg)"),
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.starts_with("Default: 30 degrees")),
            "{texts:?}"
        );

        screen.mesh_settings.feature_angle_deg = Some(45.0);
        let saved = screen.settings_for_save();
        assert_eq!(saved.feature_angle_deg, Some(45.0));
        let mut reopened = MeshWorkspace::default();
        reopened.restore_settings(&saved);
        assert_eq!(reopened.mesh_settings.feature_angle(), 45.0);
    }

    /// UIX-37: the settings are in collapsible sections; a search for an option shows only the
    /// sections that hold a match, names what it found, and says so when nothing matches.
    #[test]
    fn test_uix_37_mesh_settings_are_grouped_and_searchable() {
        let mut screen = MeshWorkspace::default();
        let ctx = egui::Context::default();
        // Each section is a card, so the page is taller than the standard test screen and the
        // lower sections would be culled: use a tall one.
        let tall = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(SCREEN.x, 3000.0),
            )),
            ..Default::default()
        };
        let frame = |screen: &mut MeshWorkspace| {
            let output = ctx.run(tall(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    screen.render_settings(ui);
                });
            });
            text_list(&output)
        };
        let shown = frame(&mut screen);
        for section in [
            "Parallel run",
            "Mesh resolution",
            "snappyHexMesh stages",
            "Rotor zone",
            "Boundary layers",
            "Feature edges",
        ] {
            assert!(shown.iter().any(|t| t == section), "{section}: {shown:?}");
        }
        // Rotating zones (AMI) and adaptive refinement are advanced options: hidden until the
        // panel's advanced toggle is on, then shown.
        assert!(
            shown.iter().any(|t| t == "Show advanced options"),
            "{shown:?}"
        );
        for section in ["Rotating zones (AMI)", "Adaptive refinement"] {
            assert!(!shown.iter().any(|t| t == section), "{section}: {shown:?}");
        }
        screen.options_view.show_advanced = true;
        let shown = frame(&mut screen);
        for section in ["Rotating zones (AMI)", "Adaptive refinement"] {
            assert!(shown.iter().any(|t| t == section), "{section}: {shown:?}");
        }
        screen.options_view.show_advanced = false;

        screen.options_view.query = "expansion".into();
        let shown = frame(&mut screen);
        assert!(shown.iter().any(|t| t == "Boundary layers"), "{shown:?}");
        assert!(!shown.iter().any(|t| t == "Rotor zone"), "{shown:?}");
        assert!(!shown.iter().any(|t| t == "Parallel run"), "{shown:?}");
        assert!(
            shown
                .iter()
                .any(|t| t == "Found: Expansion ratio (Boundary layers)."),
            "{shown:?}"
        );

        screen.options_view.query = "no such option".into();
        let shown = frame(&mut screen);
        assert!(
            shown
                .iter()
                .any(|t| t == "No option is named like 'no such option'."),
            "{shown:?}"
        );
    }

    /// MSH-04: the stage settings show the polyhedral switch (off by default, and off for a
    /// MSH-35: the report line for the ParaView file: same count, a different count, and no
    /// file at all.
    #[test]
    fn test_msh_35_vtk_export_text() {
        let case = std::env::temp_dir().join(format!("orion-msh35-text-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        assert_eq!(vtk_export_text(&case, Some(5)), None);
        let dir = case.join("VTK/case_0");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("internal.vtu"),
            "<VTKFile type='UnstructuredGrid'><UnstructuredGrid><Piece NumberOfPoints='9' NumberOfCells='5'>",
        )
        .unwrap();
        assert_eq!(
            vtk_export_text(&case, Some(5)).unwrap(),
            "ParaView file: VTK/case_0.vtm (5 cells, the same as the mesh)"
        );
        assert!(vtk_export_text(&case, Some(6))
            .unwrap()
            .contains("has 5 cells but the mesh has 6"));
        let _ = std::fs::remove_dir_all(&case);
    }

    /// project saved before it existed), its note only while on, and a save keeps it.
    #[test]
    fn test_msh_04_polyhedral_switch_is_shown_saved_and_restored() {
        let texts_of = |screen: &mut MeshWorkspace| {
            let ctx = egui::Context::default();
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| screen.render_stage_settings(ui));
            });
            output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut screen = MeshWorkspace::default();
        assert!(!screen.mesh_settings.polyhedral);
        let texts = texts_of(&mut screen);
        assert!(texts.iter().any(|t| t == POLYHEDRAL_LABEL), "{texts:?}");
        assert!(!texts.iter().any(|t| t == POLYHEDRAL_NOTE), "{texts:?}");

        screen.mesh_settings.polyhedral = true;
        let texts = texts_of(&mut screen);
        assert!(texts.iter().any(|t| t == POLYHEDRAL_NOTE), "{texts:?}");
        let saved = screen.settings_for_save();
        assert!(saved.polyhedral);
        let mut reopened = MeshWorkspace::default();
        reopened.restore_settings(&saved);
        assert!(reopened.mesh_settings.polyhedral);

        let old: MeshSettings = serde_json::from_str("{}").unwrap();
        assert!(
            !old.polyhedral,
            "an older project loads with the switch off"
        );
    }

    /// MSH-13: the y-plus calculator's result is one click from the boundary layers: "Use as
    /// first layer thickness" sets the layers' absolute first layer (and turns layers on), the
    /// layer settings then say so, and "Relative layer size" goes back.
    #[test]
    fn test_msh_13_yplus_result_feeds_the_first_layer_thickness() {
        let mut screen = MeshWorkspace {
            yplus_freestream_speed: "30".to_string(),
            yplus_reference_length: "1".to_string(),
            yplus_density: "1.225".to_string(),
            yplus_viscosity: "1.8e-5".to_string(),
            yplus_target_y_plus: "1".to_string(),
            ..MeshWorkspace::default()
        };
        screen.mesh_settings.stages.add_layers = false;
        screen.calculate_yplus();
        let value = screen.yplus_result.clone().unwrap().unwrap();
        let ctx = egui::Context::default();
        let run = |screen: &mut MeshWorkspace, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1024.0, 2000.0),
                )),
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    screen.render_yplus_calculator(ui);
                    screen.render_layer_settings(ui);
                });
            })
        };
        let texts = |output: &egui::FullOutput| -> Vec<(String, egui::Rect)> {
            output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        egui::Rect::from_min_size(t.pos, t.galley.size()),
                    )),
                    _ => None,
                })
                .collect()
        };
        let click = |screen: &mut MeshWorkspace, label: &str| {
            run(screen, vec![]);
            let output = run(screen, vec![]);
            let pos = texts(&output)
                .into_iter()
                .find(|(t, _)| t == label)
                .unwrap_or_else(|| panic!("{label} on screen"))
                .1
                .center();
            run(screen, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                run(
                    screen,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
            run(screen, vec![])
        };

        let output = click(&mut screen, USE_FIRST_LAYER_LABEL.get());
        assert_eq!(
            screen.mesh_settings.layers.first_layer_thickness_m,
            Some(value)
        );
        assert!(screen.mesh_settings.stages.add_layers, "layers turned on");
        let shown = texts(&output);
        assert!(
            shown.iter().any(|(t, _)| *t == first_layer_text(value)),
            "{shown:?}"
        );
        assert!(
            !shown
                .iter()
                .any(|(t, _)| t.starts_with("Final layer thickness (relative")),
            "the relative final thickness is not offered alongside"
        );

        click(&mut screen, RELATIVE_LAYERS_LABEL.get());
        assert_eq!(screen.mesh_settings.layers.first_layer_thickness_m, None);
    }

    /// The installation the screen tests mesh with (chosen in Settings > OpenFOAM).
    pub(crate) fn test_install() -> OpenFoamInstallation {
        OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406",
            wsl2_bridge::OpenFoamVersion::V2406,
        )
    }
    use geometry::mesh::TriangleMesh;
    use stub_backend::{fixtures, StubBackend};

    fn test_mesh() -> TriangleMesh {
        TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        }
    }

    fn unit_domain() -> DomainBox {
        DomainBox {
            upstream_chords: 1.0,
            downstream_chords: 1.0,
            ..Default::default()
        }
    }

    fn named_patches() -> PatchSet {
        let mut patches = PatchSet::default();
        patches.name_patch(&[0], "wing");
        patches
    }

    fn unique_case_dir() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-mesh-workspace-test-{}-{n}",
            std::process::id()
        ))
    }

    /// A metre project's workspace (the fixtures' geometry is in metres).
    /// `constant/polyMesh/boundary` as snappyHexMesh writes it for a mesh that contains the
    /// named patch `wing` with `wing_faces` faces (TOR-02-EioUsOx reads it).
    fn boundary_with_wing(wing_faces: usize) -> String {
        format!(
            "FoamFile
{{
    version     2.0;
    format      ascii;
    class       polyBoundaryMesh;
    location    \"constant/polyMesh\";
    object      boundary;
}}

             2
(
    domain
    {{
        type            patch;
        nFaces          26;
        startFace       5;
    }}
    wing
    {{
        type            wall;
        inGroups        1(wall);
        nFaces          {wing_faces};
        startFace       31;
    }}
)
"
        )
    }

    /// A metre-project workspace with its own case folder. A run clears the folder's previous
    /// mesh before blockMesh (`runner::clear_previous_mesh`), so a mesh boundary for the
    /// "Named patches" check must come from the run itself: `failing_checkmesh_backend` writes
    /// one with `wing` resolved. A plain `StubBackend` run leaves none, and its Named patches
    /// row then fails as unreadable.
    fn workspace() -> MeshWorkspace {
        MeshWorkspace {
            case_dir: unique_case_dir(),
            length_unit: Some(LengthUnit::Metre),
            ..MeshWorkspace::default()
        }
    }

    /// Waits for the stub run to finish. Issue #144: a fixed 5 s wait failed when many suites ran
    /// at once, though the run was only slow. The run signals completion through `poll_mesh`, so
    /// this waits for that and gives up only after a bound no loaded machine reaches; a run that
    /// never ends still fails, naming how long it waited.
    fn wait_for_run(workspace: &mut MeshWorkspace) {
        let started = std::time::Instant::now();
        while !workspace.poll_mesh() {
            assert!(
                started.elapsed() < Duration::from_secs(120),
                "mesh run did not finish within {:?}",
                started.elapsed()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The checkMesh files a run of the 6-cell fixture mesh writes when it fails exactly the
    /// non-orthogonality (face 0 → cells 0, 1), skewness (face 3 → cells 3, 4), and aspect-ratio
    /// (cell 5) checks.
    fn failing_checkmesh_backend() -> StubBackend {
        let mut files = fixtures::block_row_polymesh_files(6);
        // The fixture's boundary holds only `domain`; this mesh also resolved `wing`.
        for (path, text) in &mut files {
            if path.ends_with("/boundary") {
                *text = boundary_with_wing(120);
            }
        }
        files.push(fixtures::set_file("faceSet", "nonOrthoFaces", &[0]));
        files.push(fixtures::set_file("faceSet", "skewFaces", &[3]));
        files.push(fixtures::set_file("cellSet", "highAspectRatioCells", &[5]));
        StubBackend::new()
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_FAIL_3))
            .with_program_files("checkMesh", files)
    }

    // ---- egui harness -------------------------------------------------------------------

    const SCREEN: egui::Vec2 = egui::vec2(1024.0, 768.0);

    fn raw_input(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        }
    }

    /// One frame of the Mesh Workspace tab exactly as `gui.rs` lays it out: the body in the
    /// central panel (disabled while the modal Override dialog is open), the y-plus
    /// calculator below it, then the Override dialog on top.
    fn screen_frame(
        ctx: &egui::Context,
        workspace: &mut MeshWorkspace,
        events: Vec<egui::Event>,
        now: Instant,
        project_dir: &std::path::Path,
    ) -> (egui::FullOutput, ScreenAction) {
        let mut action = ScreenAction::default();
        // What gui.rs's raw_input_hook does before every frame.
        let mut input = raw_input(events);
        workspace.filter_modal_input(&mut input);
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let modal = workspace.modal_open();
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        action = workspace.render_screen(ui, now);
                        workspace.render_yplus_calculator(ui);
                    });
                });
            });
            workspace.render_override_dialog(ctx, project_dir, "demo");
        });
        (output, action)
    }

    fn collect_texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => out.push((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, out)),
            _ => {}
        }
    }

    /// Every text the frame painted, in paint order, with its on-screen rect.
    fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
        let mut out = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut out);
        }
        out
    }

    fn text_list(output: &egui::FullOutput) -> Vec<String> {
        texts(output).into_iter().map(|(t, _)| t).collect()
    }

    fn rect_of(output: &egui::FullOutput, text: &str) -> egui::Rect {
        texts(output)
            .into_iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("{text:?} is not on screen: {:?}", text_list(output)))
            .1
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// Clicks the on-screen text `label` (move, press, release) and returns the last frame's
    /// output and the screen action of the release frame.
    fn click_text(
        ctx: &egui::Context,
        workspace: &mut MeshWorkspace,
        last: &egui::FullOutput,
        label: &str,
        now: Instant,
        project_dir: &std::path::Path,
    ) -> (egui::FullOutput, ScreenAction) {
        let pos = rect_of(last, label).center();
        screen_frame(
            ctx,
            workspace,
            vec![egui::Event::PointerMoved(pos)],
            now,
            project_dir,
        );
        screen_frame(ctx, workspace, vec![pointer(pos, true)], now, project_dir);
        screen_frame(ctx, workspace, vec![pointer(pos, false)], now, project_dir)
    }

    // ---- Epic czhzI0d: the mesh's basis ---------------------------------------------------

    /// TOR-06-7j3FtMm / TOR-06-EA4pCRv: a successful mesh run takes the basis recorded when it
    /// started and clears the out-of-date mark; a failed run changes neither.
    #[test]
    fn test_tor_06_ea4pcrv_a_fresh_successful_mesh_takes_its_basis_and_clears_the_mark() {
        use crate::mesh_currency::{MeshBasis, OutOfDate};
        let basis = MeshBasis::from_case_inputs(&serde_json::json!({
            "geometry": { "domain": { "upstream_chords": 1.0 } },
            "mesh_settings": {},
        }));
        let mark = OutOfDate::new(4, "Domain upstream (chords)");
        let mut ws = workspace();
        ws.out_of_date = Some(mark.clone());
        ws.pending_basis = Some(basis.clone());

        // A run whose mesher failed leaves the mark and takes no basis.
        ws.finish_mesh(MeshRunOutcome {
            stage_failed: Some(MeshStage::SnappyHexMesh),
            ..MeshRunOutcome::default()
        });
        assert_eq!(ws.state, ScreenState::Error);
        assert_eq!(ws.out_of_date, Some(mark.clone()));
        assert_eq!(ws.built_from, None);
        // So does one whose checkMesh reported nothing.
        ws.finish_mesh(MeshRunOutcome::default());
        assert_eq!(ws.out_of_date, Some(mark));
        assert_eq!(ws.built_from, None);

        // A cancelled run neither.
        ws.finish_mesh(MeshRunOutcome {
            cancelled: true,
            ..MeshRunOutcome::default()
        });
        assert_eq!(ws.built_from, None);

        // A run that meshed and checked takes the basis it started with, and clears the mark.
        ws.finish_mesh(MeshRunOutcome {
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
            ..MeshRunOutcome::default()
        });
        assert_eq!(ws.state, ScreenState::Populated, "{:?}", ws.error);
        assert_eq!(ws.out_of_date, None);
        assert_eq!(ws.built_from, Some(basis));
        assert_eq!(ws.pending_basis, None);
    }

    // ---- TOR-02-yyvFKQN -----------------------------------------------------------------

    /// TOR-02-yyvFKQN: Given a geometry with named patches and a defined domain, When the user
    /// clicks "Mesh" on S-02, Then a progress indicator ("Generating mesh…" with a spinner) is
    /// visible while blockMesh and then snappyHexMesh run, And on completion the Mesh Check
    /// table is populated from checkMesh's real output.
    #[test]
    fn test_tor_02_yyvfkqn_mesh_click_shows_progress_then_populated_table() {
        let ctx = egui::Context::default();
        let dir = unique_case_dir();
        let mut ws = MeshWorkspace {
            case_dir: dir.clone(),
            length_unit: Some(LengthUnit::Metre),
            ..MeshWorkspace::default()
        };
        let now = Instant::now();
        let (first, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (_, action) = click_text(&ctx, &mut ws, &first, "Mesh", now, &dir);
        assert!(action.start_mesh, "clicking Mesh starts a run");
        // What gui.rs's start_mesh_run does on that action.
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(StubBackend::new().with_delay_polls(10)),
        );
        assert_eq!(ws.state, ScreenState::Loading);

        let mut stages_seen: Vec<String> = Vec::new();
        let mut last = None;
        for _ in 0..2000 {
            let (output, _) = screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
            if ws.state != ScreenState::Loading {
                last = Some(output);
                break;
            }
            let texts = text_list(&output);
            if texts.iter().any(|t| t.starts_with("Running ")) {
                assert!(
                    texts.contains(&"Generating mesh…".to_string()),
                    "progress indicator text missing while running: {texts:?}"
                );
                for t in texts.into_iter().filter(|t| t.starts_with("Running ")) {
                    if stages_seen.last() != Some(&t) {
                        stages_seen.push(t);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let block = stages_seen.iter().position(|s| s == "Running blockMesh");
        let snappy = stages_seen
            .iter()
            .position(|s| s == "Running snappyHexMesh");
        assert!(
            matches!((block, snappy), (Some(b), Some(s)) if b < s),
            "progress shown for blockMesh then snappyHexMesh: {stages_seen:?}"
        );
        assert!(last.is_some(), "the run never finished");
        assert_eq!(ws.state, ScreenState::Populated);

        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        let texts = text_list(&output);
        let header = texts
            .iter()
            .position(|t| t == "Status")
            .expect("table header");
        assert_eq!(
            texts[header + 1..header + 5],
            ["Non-orthogonality", "0", "max 70", "Pass"].map(String::from)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- TOR-02-eWkXWt8 -----------------------------------------------------------------

    /// TOR-02-eWkXWt8: Given a run in progress, the "Cancel" control is absent before 10 s and
    /// visible at 10 s (clock injected); clicking it stops the run — the background thread
    /// exits — within 3 seconds.
    #[test]
    fn test_tor_02_ewkxwt8_cancel_offered_after_10s_and_stops_run_within_3s() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(StubBackend::new().with_delay_polls(usize::MAX)),
        );
        let started = ws.mesh_started_at.expect("run started");
        // The run thread reports its stage asynchronously, and that "Running <program>" line
        // sits above Cancel; wait for it so Cancel's position is stable between frames.
        let waiting_since = Instant::now();
        while ws.current_stage.lock().unwrap().is_none() {
            assert!(
                waiting_since.elapsed() < Duration::from_secs(5),
                "run thread never reported its stage"
            );
            std::thread::sleep(Duration::from_millis(1));
        }

        let (before, _) = screen_frame(
            &ctx,
            &mut ws,
            vec![],
            started + Duration::from_millis(900),
            &dir,
        );
        assert!(text_list(&before).contains(&"Generating mesh…".to_string()));
        assert!(!text_list(&before).contains(&"Cancel".to_string()));

        // BAS-07: Cancel is offered from 1 s on (so certainly past 10 s).
        assert_eq!(CANCEL_AFTER, Duration::from_secs(1));
        let at_10s = started + CANCEL_AFTER;
        let (shown, _) = screen_frame(&ctx, &mut ws, vec![], at_10s, &dir);
        assert!(text_list(&shown).contains(&"Cancel".to_string()));

        let thread = {
            let pos = rect_of(&shown, "Cancel").center();
            screen_frame(
                &ctx,
                &mut ws,
                vec![egui::Event::PointerMoved(pos)],
                at_10s,
                &dir,
            );
            screen_frame(&ctx, &mut ws, vec![pointer(pos, true)], at_10s, &dir);
            let clicked_at = Instant::now();
            screen_frame(&ctx, &mut ws, vec![pointer(pos, false)], at_10s, &dir);
            // Issue #101: Cancel only asks; the screen says it is stopping until the run ends.
            assert_eq!(ws.state, ScreenState::Loading);
            assert!(ws.is_stopping());
            (ws.mesh_thread.take().expect("run thread"), clicked_at)
        };
        let (handle, clicked_at) = thread;
        while !handle.is_finished() {
            assert!(
                clicked_at.elapsed() < Duration::from_secs(3),
                "mesh run still running 3 s after Cancel"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        // Once the run thread has ended the next frame returns the screen to Empty.
        screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        assert_eq!(ws.state, ScreenState::Empty);
        assert!(!ws.is_stopping());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review (BAS-08): while the mesher is stopping, "Kill now" is drawn; clicking
    /// it ends a mesher that ignores Stop at once, long before the stop timeout.
    #[test]
    fn test_issue_101_kill_now_ends_a_stopping_mesh_run() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || {
                Box::new(
                    StubBackend::new()
                        .with_delay_polls(usize::MAX)
                        .with_ignores_cancel(),
                )
            },
        );
        let started = ws.mesh_started_at.expect("run started");
        let waiting_since = Instant::now();
        while ws.current_stage.lock().unwrap().is_none() {
            assert!(waiting_since.elapsed() < Duration::from_secs(5), "no stage");
            std::thread::sleep(Duration::from_millis(1));
        }
        let at = started + CANCEL_AFTER;
        let (shown, _) = screen_frame(&ctx, &mut ws, vec![], at, &dir);
        assert!(!text_list(&shown).contains(&KILL_NOW_LABEL.to_string()));
        let pos = rect_of(&shown, "Cancel").center();
        screen_frame(
            &ctx,
            &mut ws,
            vec![egui::Event::PointerMoved(pos)],
            at,
            &dir,
        );
        screen_frame(&ctx, &mut ws, vec![pointer(pos, true)], at, &dir);
        screen_frame(&ctx, &mut ws, vec![pointer(pos, false)], at, &dir);
        assert!(ws.is_stopping());
        let (stopping, _) = screen_frame(&ctx, &mut ws, vec![], at, &dir);
        assert!(text_list(&stopping).contains(&"Stopping the mesher…".to_string()));
        assert!(text_list(&stopping).contains(&KILL_NOW_LABEL.to_string()));
        assert!(!ws.kill_now_requested());
        let pos = rect_of(&stopping, KILL_NOW_LABEL.get()).center();
        screen_frame(
            &ctx,
            &mut ws,
            vec![egui::Event::PointerMoved(pos)],
            at,
            &dir,
        );
        screen_frame(&ctx, &mut ws, vec![pointer(pos, true)], at, &dir);
        let clicked_at = Instant::now();
        screen_frame(&ctx, &mut ws, vec![pointer(pos, false)], at, &dir);
        assert!(ws.kill_now_requested());
        let handle = ws.mesh_thread.take().expect("run thread");
        while !handle.is_finished() {
            assert!(
                clicked_at.elapsed() < Duration::from_secs(10),
                "mesh run still running 10 s after Kill now"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        assert_eq!(ws.state, ScreenState::Empty);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-eWkXWt8: each run gets its own cancel flag — Cancel then an immediate re-mesh
    /// leaves the first run cancelled (so its thread stops) instead of resetting a shared flag.
    #[test]
    fn test_tor_02_ewkxwt8_remesh_after_cancel_does_not_revive_old_run() {
        let mut ws = workspace();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(StubBackend::new().with_delay_polls(usize::MAX)),
        );
        let first_flag = Arc::clone(&ws.mesh_cancelled);
        let first_thread = ws.mesh_thread.take().unwrap();
        ws.cancel_mesh();
        // Issue #101: a re-mesh is refused while the first mesher is still stopping.
        assert!(!ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(StubBackend::new().with_delay_polls(usize::MAX)),
        ));
        assert!(
            first_flag.load(Ordering::Relaxed),
            "first run stays cancelled"
        );
        let t0 = Instant::now();
        while !first_thread.is_finished() {
            assert!(t0.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
        while !ws.poll_mesh() {
            assert!(t0.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ws.state, ScreenState::Empty);
        // Only now does a new run start, with its own live flag.
        assert!(ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(StubBackend::new().with_delay_polls(usize::MAX)),
        ));
        assert!(
            !ws.mesh_cancelled.load(Ordering::Relaxed),
            "new run is live"
        );
        ws.cancel_mesh();
        let _ = std::fs::remove_dir_all(&ws.case_dir);
    }

    // ---- TOR-02-8ZWRzWX -----------------------------------------------------------------

    /// TOR-02-8ZWRzWX: Given a geometry that makes snappyHexMesh exit with an error, When the
    /// user clicks "Mesh", Then S-02 shows exactly "Mesh generation failed: snappyHexMesh exited
    /// with an error. See the log for the failing stage." And "View log" opens the log at the
    /// failing stage.
    #[test]
    fn test_tor_02_8zwrzwx_snappyhexmesh_failure_message_and_view_log() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || {
                Box::new(
                    StubBackend::new()
                        .with_program_output(
                            "snappyHexMesh",
                            vec!["--> FOAM FATAL ERROR: surface geometry.stl is not closed".into()],
                        )
                        .with_program_exit_code("snappyHexMesh", 1),
                )
            },
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Error);

        let now = Instant::now();
        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let texts = text_list(&output);
        assert!(texts
            .contains(&"Mesh generation failed: snappyHexMesh exited with an error.".to_string()));
        assert!(texts.contains(&"See the log for the failing stage.".to_string()));
        assert_eq!(
            ws.error.as_ref().unwrap().display_text(),
            "Mesh generation failed: snappyHexMesh exited with an error. See the log for the \
             failing stage."
        );
        assert!(texts.contains(&VIEW_LOG_LABEL.to_string()));
        assert!(
            texts.contains(&REMESH_LABEL.to_string()),
            "the Error state offers a way back"
        );

        let (_, action) = click_text(&ctx, &mut ws, &output, VIEW_LOG_LABEL.get(), now, &dir);
        assert!(action.view_log);
        let log_path = ws.view_log().expect("log written");
        let log = std::fs::read_to_string(log_path).unwrap();
        assert!(log.starts_with("=== snappyHexMesh ===\n"), "{log}");
        assert!(log.contains("FOAM FATAL ERROR: surface geometry.stl is not closed"));
        assert!(!log.contains("=== blockMesh ==="));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-8ZWRzWX: a stage that could not start names the real cause and the next action
    /// (not "exited with an error"), and "Re-mesh" leads back to a new run.
    #[test]
    fn test_tor_02_8zwrzwx_start_failure_names_cause_and_offers_remesh() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(StubBackend::forced_unreachable("Ubuntu")),
        );
        wait_for_run(&mut ws);
        assert_eq!(
            ws.error.as_ref().unwrap().display_text(),
            "Mesh generation failed: blockMesh could not start because WSL2 distribution \
             'Ubuntu' was not found. Open Settings > OpenFOAM to choose a distribution, then \
             click Re-mesh."
        );
        let now = Instant::now();
        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (_, action) = click_text(&ctx, &mut ws, &output, REMESH_LABEL, now, &dir);
        assert!(action.start_mesh);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- TOR-02-O3QQncJ -----------------------------------------------------------------

    /// TOR-02-O3QQncJ: Given a mesh with known non-orthogonality, skewness, and aspect-ratio
    /// values, When the mesh check completes, Then the table lists each check with its
    /// measured value (exactly as checkMesh printed it) and limit, And a check whose value
    /// exceeds its limit is marked failed.
    #[test]
    fn test_tor_02_o3qqncj_table_shows_exact_values_limits_and_status() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Populated);

        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        let texts = text_list(&output);
        let header = texts
            .iter()
            .position(|t| t == "Check")
            .expect("table header");
        let expected = [
            "Check",
            "Value",
            "Limit",
            "Status",
            "Non-orthogonality",
            "82.4",
            "max 70",
            "Fail",
            "Skewness",
            "5.1",
            "max 4",
            "Fail",
            "Aspect ratio",
            "1.2e+03",
            "max 1000",
            "Fail",
            "Min volume",
            "1",
            "> 0",
            "Pass",
            "Volume ratio",
            "0.03",
            "min 0.01",
            "Pass",
        ];
        assert_eq!(
            texts[header..header + expected.len()],
            expected.map(String::from)
        );
        assert!(!ws.case_setup_unlocked());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #81 (MSH-32, TOR-02-O3QQncJ): a real snappy mesh's `checkMesh -allGeometry`
    /// output (v2406, 237 concave cells) fills the table with the four advisory rows after the
    /// gating ones, each with its measured value and threshold. Concave cells reads "Advisory,
    /// not a failure", the others "Pass (advisory)", the advisory note is shown, and the
    /// mesh passes the gate (Case Setup unlocks).
    #[test]
    fn test_issue_81_advisory_rows_are_shown_and_do_not_gate() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || {
                let mut files = fixtures::block_row_polymesh_files(6);
                for (path, text) in &mut files {
                    if path.ends_with("/boundary") {
                        *text = boundary_with_wing(120);
                    }
                }
                Box::new(
                    StubBackend::new()
                        .with_program_output(
                            "checkMesh",
                            fixtures::lines(fixtures::CHECKMESH_ALLGEOMETRY_SNAPPY_V2406),
                        )
                        .with_program_files("checkMesh", files),
                )
            },
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Populated);
        screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], Instant::now(), &dir);
        let texts = text_list(&output);
        let start = texts
            .iter()
            .position(|t| t == "Face tets")
            .expect("advisory rows");
        let expected = [
            "Face tets",
            "0",
            "max 0",
            "Pass (advisory)",
            "Cell determinant",
            "0.124996",
            "min 0.001",
            "Pass (advisory)",
            "Concave cells",
            "237",
            "max 0",
            "Advisory, not a failure",
            "Interpolation weight",
            "0.327974",
            "min 0.05",
            "Pass (advisory)",
        ];
        assert_eq!(
            texts[start..start + expected.len()],
            expected.map(String::from)
        );
        assert!(texts.iter().any(|t| t == ADVISORY_NOTE));
        assert!(ws.case_setup_unlocked(), "advisory rows never gate");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H1: a finished run with no parsed checks is an error state, never a populated (and so
    /// passing) table; the Case Setup gate stays locked.
    #[test]
    fn test_empty_check_table_is_an_error_and_never_unlocks_case_setup() {
        let mut ws = workspace();
        ws.finish_mesh(MeshRunOutcome::default());
        assert_eq!(ws.state, ScreenState::Error);
        assert_eq!(
            ws.error.as_ref().unwrap().display_text(),
            "Mesh quality could not be checked: checkMesh reported no quality checks. See the \
             log for checkMesh's output, then click Re-mesh."
        );
        assert!(!ws.case_setup_unlocked());
    }

    /// H1: unparseable checkMesh output ends in an error naming the problem, not a pass.
    #[test]
    fn test_unparseable_checkmesh_output_is_an_error_state() {
        let mut ws = workspace();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || {
                Box::new(
                    StubBackend::new().with_program_output("checkMesh", vec!["End".to_string()]),
                )
            },
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Error);
        assert_eq!(
            ws.error.as_ref().unwrap().problem,
            "Mesh quality could not be checked: checkMesh did not report the Non-orthogonality \
             check."
        );
        assert!(!ws.case_setup_unlocked());
        let _ = std::fs::remove_dir_all(&ws.case_dir);
    }

    // ---- REL-08 -------------------------------------------------------------------------

    /// REL-08 — a meshing run keeps a checkpoint in the case folder while it runs (naming the
    /// stage it reached) and removes it when it ends, whatever the outcome.
    #[test]
    fn test_rel_08_a_run_keeps_a_checkpoint_only_while_it_runs() {
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        let checkpoint = || meshing::checkpoint::MeshCheckpoint::read(&dir);
        // A run that does not end by itself: the checkpoint names the stage it is at.
        let backend = StubBackend::new().with_keeps_running();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            move || Box::new(backend),
        );
        let deadline = Instant::now() + std::time::Duration::from_secs(30);
        loop {
            if checkpoint().is_some_and(|c| c.stage.as_deref() == Some("blockMesh")) {
                break;
            }
            assert!(Instant::now() < deadline, "no checkpoint at blockMesh");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(checkpoint().unwrap().num_cores.is_some());
        // Cancelled by the user: the run ended, so nothing was cut off.
        ws.cancel_mesh();
        wait_for_run(&mut ws);
        assert_eq!(checkpoint(), None, "a cancelled run leaves none");
        // A finished run leaves none either.
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        assert_eq!(checkpoint(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-08 — a checkpoint left by a run that was cut off shows the notice with "Re-run with
    /// the same dictionaries" and "Dismiss"; Re-run runs the meshing sequence again on the
    /// case's own dictionaries (none are rewritten), with the cores the run used, and removes the
    /// checkpoint; Dismiss removes it without running anything.
    #[test]
    fn test_rel_08_a_cut_off_run_offers_rerun_with_the_same_dictionaries() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/blockMeshDict"), "kept as written\n").unwrap();
        meshing::checkpoint::MeshCheckpoint {
            num_cores: Some(3),
            polyhedral: false,
            topo_set: false,
            create_baffles: false,
            export_vtk: false,
            stage: Some("snappyHexMesh".to_string()),
        }
        .write(&dir)
        .unwrap();

        let now = Instant::now();
        let (output, action) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(!action.rerun_interrupted);
        let shown = text_list(&output);
        assert!(shown.iter().any(|t| t == INTERRUPTED_HEADING), "{shown:?}");
        assert!(
            shown
                .iter()
                .any(|t| t.contains("It had reached snappyHexMesh")),
            "{shown:?}"
        );
        let (_, action) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(!action.rerun_interrupted);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (_, action) = click_text(
            &ctx,
            &mut ws,
            &output,
            RERUN_INTERRUPTED_LABEL.get(),
            now,
            &dir,
        );
        assert!(action.rerun_interrupted);

        let backend = StubBackend::new()
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS));
        let observed = backend.observations();
        assert!(ws.begin_rerun(&test_install(), move || Box::new(backend)));
        assert_eq!(ws.state, ScreenState::Loading);
        assert!(ws.interrupted.is_none());
        wait_for_run(&mut ws);
        let launched: Vec<String> = observed
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.launched.clone())
            .collect();
        assert!(launched.iter().any(|p| p == "blockMesh"), "{launched:?}");
        assert!(launched.iter().any(|p| p == "checkMesh"), "{launched:?}");
        assert_eq!(
            std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap(),
            "kept as written\n",
            "the dictionaries are used as they are"
        );
        assert_eq!(meshing::checkpoint::MeshCheckpoint::read(&dir), None);
        // Nothing cut off now: no notice, and no Re-run.
        assert!(!ws.begin_rerun(&test_install(), || Box::new(StubBackend::new())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-08 — Dismiss removes the checkpoint and the notice and runs nothing.
    #[test]
    fn test_rel_08_dismissing_the_notice_removes_the_checkpoint() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        std::fs::create_dir_all(&dir).unwrap();
        meshing::checkpoint::MeshCheckpoint {
            num_cores: None,
            polyhedral: false,
            topo_set: false,
            create_baffles: false,
            export_vtk: false,
            stage: None,
        }
        .write(&dir)
        .unwrap();
        let now = Instant::now();
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(text_list(&output).iter().any(|t| t == INTERRUPTED_HEADING));
        let (output, action) = click_text(
            &ctx,
            &mut ws,
            &output,
            DISMISS_INTERRUPTED_LABEL.get(),
            now,
            &dir,
        );
        assert!(!action.rerun_interrupted);
        assert_eq!(meshing::checkpoint::MeshCheckpoint::read(&dir), None);
        assert!(ws.interrupted.is_none());
        let (output2, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(!text_list(&output2).iter().any(|t| t == INTERRUPTED_HEADING));
        let _ = output;
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- TOR-02-Yo3vqyT -----------------------------------------------------------------

    /// RUN-02 — Given a meshed case whose check failed, When the user clicks "Check mesh only",
    /// Then only checkMesh runs (no blockMesh or snappyHexMesh), the mesh on disk is kept, and
    /// the Mesh Check table shows the new report; a case with no mesh says to mesh first.
    #[test]
    fn test_run_02_check_mesh_only_runs_checkmesh_alone_on_the_existing_mesh() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Populated);
        assert!(ws.checks().iter().any(|c| !c.passed));
        let faces = std::fs::read(dir.join("constant/polyMesh/faces")).unwrap();

        let now = Instant::now();
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (_, action) = click_text(&ctx, &mut ws, &output, CHECK_ONLY_LABEL.get(), now, &dir);
        assert!(action.check_only);

        let backend = StubBackend::new()
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS));
        let observed = backend.observations();
        assert!(ws.begin_check_only(vec![], &test_install(), move || Box::new(backend)));
        assert_eq!(ws.state, ScreenState::Loading);
        wait_for_run(&mut ws);
        let programs: Vec<String> = observed
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.launched.clone())
            .collect();
        assert_eq!(programs, ["checkMesh"]);
        assert_eq!(
            std::fs::read(dir.join("constant/polyMesh/faces")).unwrap(),
            faces
        );
        assert_eq!(ws.state, ScreenState::Populated);
        assert!(ws.checks().iter().all(|c| c.passed), "{:?}", ws.checks());

        // No mesh: a named problem, and checkMesh never starts.
        std::fs::remove_dir_all(dir.join("constant/polyMesh")).unwrap();
        let backend = StubBackend::new();
        let observed = backend.observations();
        assert!(ws.begin_check_only(vec![], &test_install(), move || Box::new(backend)));
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Error);
        assert!(observed.lock().unwrap().is_empty());
        let banner = ws.error.as_ref().unwrap().display_text();
        assert!(banner.contains("no mesh yet"), "{banner}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-05 — Given the Mesh Workspace with no mesh, When the user clicks "Import mesh…" and
    /// chooses a Gmsh file, Then gmshToFoam converts it and checkMesh alone runs (no blockMesh or
    /// snappyHexMesh) on a background thread behind the Loading state, and the Mesh Check table
    /// shows the report; a file that is not a Gmsh or Fluent mesh shows an error naming the fix.
    #[test]
    fn test_msh_05_import_mesh_button_converts_and_checks_the_file() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        let now = Instant::now();
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (_, action) = click_text(&ctx, &mut ws, &output, IMPORT_MESH_LABEL.get(), now, &dir);
        assert!(action.import_mesh);
        assert!(!action.start_mesh);

        let source = dir.with_extension("msh");
        std::fs::write(&source, "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n").unwrap();
        let backend = StubBackend::new()
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS));
        let observed = backend.observations();
        assert!(ws.begin_import(source.clone(), &test_install(), move || Box::new(backend)));
        assert_eq!(ws.state, ScreenState::Loading);
        // One run at a time.
        assert!(
            !ws.begin_import(source.clone(), &test_install(), || Box::new(
                StubBackend::new()
            ))
        );
        wait_for_run(&mut ws);
        let programs: Vec<String> = observed
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.launched.clone())
            .collect();
        assert_eq!(programs, ["gmshToFoam", "checkMesh"]);
        assert!(dir.join("constant/imported.msh").is_file());
        assert_eq!(ws.state, ScreenState::Populated);
        assert!(ws.checks().iter().all(|c| c.passed), "{:?}", ws.checks());
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(text_list(&output).iter().any(|t| t == IMPORT_MESH_LABEL));

        // Not a mesh: a named problem and fix, and no converter starts.
        std::fs::write(&source, "solid wing\n").unwrap();
        let backend = StubBackend::new();
        let observed = backend.observations();
        assert!(ws.begin_import(source.clone(), &test_install(), move || Box::new(backend)));
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Error);
        assert!(observed.lock().unwrap().is_empty());
        let banner = ws.error.as_ref().unwrap().display_text();
        assert!(
            banner.contains("Export the mesh from Gmsh or Fluent"),
            "{banner}"
        );
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(text_list(&output).iter().any(|t| t == IMPORT_MESH_LABEL));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&source);
    }

    /// MSH-33 — Given a mesh with 3 failed checks, When the user checks "Colour failed cells by
    /// check", Then every failed check's cells are drawn in its own colour, with a legend naming
    /// the check and its cell count; When the user then chooses the checkMesh set "skewFaces" in
    /// "Cell set", Then exactly the cells of the Skewness failure set are highlighted (MSH-33.1)
    /// and the colour map is off.
    #[test]
    fn test_msh_33_colour_map_by_check_and_cell_set_selection() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        let names: Vec<String> = ws
            .checks()
            .iter()
            .filter(|c| !c.passed)
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(names.len(), 3);

        let now = Instant::now();
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        click_text(
            &ctx,
            &mut ws,
            &output,
            COLOUR_BY_CHECK_LABEL.get(),
            now,
            &dir,
        );
        let layers = ws.highlight_layers.clone();
        assert_eq!(
            layers
                .iter()
                .map(|l| l.highlight.cells.clone())
                .collect::<Vec<_>>(),
            vec![vec![0, 1], vec![3, 4], vec![5]]
        );
        for (i, layer) in layers.iter().enumerate() {
            assert_eq!(layer.check_name, names[i]);
            assert_eq!(layer.colour, crate::theme::FAILED_METRIC_COLOURS[i]);
        }
        let (after, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let texts = text_list(&after);
        for layer in &layers {
            let line = format!(
                "{}: {} cells",
                layer.check_name,
                layer.highlight.cells.len()
            );
            assert!(texts.contains(&line), "{line}: {texts:?}");
        }
        // The viewport draws each layer's triangles in that layer's colour.
        let overlays = ws.highlight_overlays();
        let vertex_data = crate::viewport::build_vertex_data_with_overlays(&test_mesh(), &overlays);
        for layer in &layers {
            let colour = crate::theme::rgb_f32(layer.colour);
            let n = vertex_data.iter().filter(|v| v.color == colour).count();
            assert_eq!(
                n,
                layer.highlight.mesh.triangles.len() * 3,
                "{}",
                layer.check_name
            );
        }

        assert_eq!(
            ws.available_sets(),
            ["highAspectRatioCells", "nonOrthoFaces", "skewFaces"]
        );
        let skew = ws
            .checks()
            .iter()
            .find(|c| c.name == names[1])
            .unwrap()
            .failed_cells
            .clone();
        let cells = ws.select_cell_set(Some("skewFaces".to_string()));
        assert_eq!(cells, skew);
        assert_eq!(ws.highlight.as_ref().unwrap().cells, vec![3, 4]);
        assert!(ws.highlight_layers.is_empty());
        assert_eq!(ws.highlight_overlays().len(), 1);
        let (after, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(
            text_list(&after).contains(&"Highlighting 2 failed cells in the viewport.".to_string())
        );
        assert!(ws.select_cell_set(None).is_empty());
        assert!(ws.highlight.is_none());
        let _ = std::fs::remove_dir_all(&ws.case_dir);
    }

    /// TOR-02-Yo3vqyT: Given a mesh with 3 failed checks, When the user clicks the "Skewness"
    /// failed-check row, Then the viewport highlights exactly the cells that failed skewness
    /// (cells 3 and 4, either side of skew face 3) — every face of those cells and no other —
    /// and no cell from the other failed checks.
    #[test]
    fn test_tor_02_yo3vqyt_clicking_skewness_highlights_exactly_its_cells() {
        let ctx = egui::Context::default();
        let mut ws = workspace();
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.checks().iter().filter(|c| !c.passed).count(), 3);

        let now = Instant::now();
        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (after, _) = click_text(&ctx, &mut ws, &output, "Skewness", now, &dir);

        assert_eq!(ws.highlighted_check, Some(1));
        let highlight = ws.highlight.clone().expect("skewness cells highlighted");
        assert_eq!(highlight.cells, vec![3, 4]);
        let (points, faces, owner, neighbour) = fixtures::block_row_topology(6);
        let expected_faces: Vec<usize> = (0..faces.len())
            .filter(|&f| {
                [3, 4].contains(&owner[f]) || neighbour.get(f).is_some_and(|n| [3, 4].contains(n))
            })
            .collect();
        assert_eq!(highlight.faces, expected_faces);
        // Every highlighted triangle lies inside cells 3-4's box x in [3, 5]: nothing from
        // cells 0-1 (non-orthogonality) or 5 (aspect ratio) is drawn.
        assert_eq!(highlight.mesh.triangles.len(), expected_faces.len() * 2);
        for v in &highlight.mesh.vertices {
            assert!(
                (3.0..=5.0).contains(&v[0]),
                "vertex {v:?} outside cells 3-4"
            );
        }
        assert_eq!(points.len(), 28);
        // The viewport flags exactly those triangles (and none of the geometry's) as
        // highlighted.
        let vertex_data =
            crate::viewport::build_vertex_data_with_overlay(&test_mesh(), Some(&highlight.mesh));
        let flagged = vertex_data
            .iter()
            .filter(|v| v.color == crate::theme::rgb_f32(crate::theme::DARK.mesh_highlight))
            .count();
        assert_eq!(flagged, highlight.mesh.triangles.len() * 3);
        assert_eq!(vertex_data.len() - flagged, test_mesh().triangles.len() * 3);
        assert!(
            text_list(&after).contains(&"Highlighting 2 failed cells in the viewport.".to_string())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #38 / TOR-02-Yo3vqyT: in a millimetre project the case (and so the mesh) is in
    /// metres, but the geometry it is drawn over stays in millimetres — the highlighted cells
    /// 3-4 (x in [3, 5] m in the SI mesh) are drawn at x in [3000, 5000] mm, on the geometry.
    #[test]
    fn test_issue_38_millimetre_project_highlight_is_drawn_in_millimetres() {
        let mut ws = MeshWorkspace {
            length_unit: Some(LengthUnit::Millimetre),
            ..workspace()
        };
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        let skewness = ws
            .checks()
            .iter()
            .position(|c| c.name.to_lowercase().contains("skew"))
            .expect("a skewness check");
        assert_eq!(ws.toggle_highlighted_check(skewness), vec![3, 4]);
        let highlight = ws.highlight.clone().expect("cells highlighted");
        assert!(!highlight.mesh.vertices.is_empty());
        for v in &highlight.mesh.vertices {
            assert!(
                (3000.0..=5000.0).contains(&v[0]),
                "vertex {v:?} is not in millimetres"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #38: with no project unit the case cannot be written in metres, so meshing is
    /// blocked with the problem and the next step named — never a default unit — and no mesher
    /// process starts.
    #[test]
    fn test_issue_38_begin_mesh_without_a_project_unit_is_blocked() {
        let mut ws = MeshWorkspace {
            length_unit: None,
            ..workspace()
        };
        let started = Arc::new(AtomicBool::new(false));
        let started_clone = started.clone();
        let rewritten = ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            {
                move || {
                    started_clone.store(true, Ordering::Relaxed);
                    Box::new(StubBackend::new())
                }
            },
        );
        assert!(!rewritten, "no case file is written");
        assert_eq!(ws.state, ScreenState::Error);
        assert_eq!(
            ws.error.as_ref().unwrap().display_text(),
            "Cannot mesh: the project has no length unit, so the case could not be written in \
             metres. Create a project with \"New Project\" on the Geometry Workspace to \
             choose its unit, then click Mesh."
        );
        assert!(!started.load(Ordering::Relaxed));
        assert!(!ws.case_dir.join("system/blockMeshDict").exists());
    }

    /// TOR-02-yyvFKQN / issue #38: clicking Mesh in a millimetre project writes the case
    /// blockMesh and snappyHexMesh run on in metres — the 1 mm geometry edge is 0.001 in the
    /// STL and the background block — and stamps it as SI.
    #[test]
    fn test_tor_02_yyvfkqn_millimetre_project_mesh_case_is_written_in_metres() {
        let mut ws = MeshWorkspace {
            length_unit: Some(LengthUnit::Millimetre),
            material_point: [-0.5, 0.5, 0.0],
            ..workspace()
        };
        let dir = ws.case_dir.clone();
        assert!(ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || { Box::new(StubBackend::new()) }
        ));
        wait_for_run(&mut ws);
        let stl = std::fs::read_to_string(dir.join("constant/triSurface/geometry.stl")).unwrap();
        assert!(stl.contains("    vertex 0.001 0 0\n"), "{stl}");
        let block = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert!(
            block.contains(meshing::case_writer::SI_LENGTHS_MARKER),
            "{block}"
        );
        // 1 mm chord, 1 chord upstream/downstream: x from -1 mm to 2 mm.
        assert!(block.contains("    (-0.001 -0.001 -0.001)\n"), "{block}");
        assert!(block.contains("    (0.002 "), "{block}");
        let snappy = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(
            snappy.contains("    locationInMesh (-0.0005 0.0005 0);\n"),
            "{snappy}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #38 review: a millimetre case meshed before the SI fix has its mesh in mm.
    /// Reopened without re-meshing, its failed cells are not converted a second time (1000×
    /// off): the highlight is refused, naming the problem and the next step. The same old case
    /// in a metre project was already SI and still highlights.
    #[test]
    fn test_issue_38_pre_si_millimetre_case_refuses_highlight_and_asks_for_remesh() {
        let mut ws = MeshWorkspace {
            length_unit: Some(LengthUnit::Millimetre),
            ..workspace()
        };
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        // The case as the pre-#38 writer left it: no SI stamp in blockMeshDict.
        let block_path = dir.join("system/blockMeshDict");
        let old = std::fs::read_to_string(&block_path)
            .unwrap()
            .replace(meshing::case_writer::SI_LENGTHS_MARKER, "");
        std::fs::write(&block_path, old).unwrap();
        let skewness = ws
            .checks()
            .iter()
            .position(|c| c.name.to_lowercase().contains("skew"))
            .expect("a skewness check");

        // Reopened project (ProjectState::apply): same case and outcome, no cached topology.
        let reopened = |unit| MeshWorkspace {
            case_dir: dir.clone(),
            length_unit: Some(unit),
            last_outcome: ws.last_outcome.clone(),
            ..MeshWorkspace::default()
        };
        let mut mm = reopened(LengthUnit::Millimetre);
        assert_eq!(mm.toggle_highlighted_check(skewness), Vec::<usize>::new());
        assert!(mm.highlight.is_none());
        assert_eq!(
            mm.highlight_problem.as_deref(),
            Some(
                "The mesh could not be read to highlight its cells: this mesh was written \
                 before ORION converted lengths to metres, so it is not in the same units \
                 as the geometry. Re-mesh, then try again."
            )
        );

        let mut m = reopened(LengthUnit::Metre);
        assert_eq!(m.toggle_highlighted_check(skewness), vec![3, 4]);
        assert!(m.highlight_problem.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #62: a failing mesh whose case cannot be read back in a millimetre project (a case
    /// meshed before the SI fix, or an imported mesh with no blockMeshDict) used to lose its
    /// Suggested Fix card without a word. The card now shows the same explanation the highlight
    /// path gives, naming what is wrong and the next step; a metre project is unaffected.
    #[test]
    fn test_issue_62_suggested_fix_explains_a_case_it_cannot_read_back() {
        let ctx = egui::Context::default();
        let mut ws = MeshWorkspace {
            length_unit: Some(LengthUnit::Millimetre),
            ..workspace()
        };
        let dir = ws.case_dir.clone();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        let block_path = dir.join("system/blockMeshDict");
        let stamped = std::fs::read_to_string(&block_path).unwrap();
        // A project reopened without re-meshing: same case and outcome, nothing cached.
        let reopened = |unit| MeshWorkspace {
            case_dir: dir.clone(),
            length_unit: Some(unit),
            state: ScreenState::Populated,
            last_outcome: ws.last_outcome.clone(),
            meshed_geometry: ws.meshed_geometry.clone(),
            ..MeshWorkspace::default()
        };

        for (what, case, expected) in [
            (
                "a pre-SI case",
                Some(stamped.replace(meshing::case_writer::SI_LENGTHS_MARKER, "")),
                "No Suggested Fix could be worked out: the mesh could not be read: this mesh was \
                 written before ORION converted lengths to metres, so it is not in the same \
                 units as the geometry. Re-mesh, then try again.",
            ),
            (
                "an imported mesh with no blockMeshDict",
                None,
                "No Suggested Fix could be worked out: the mesh could not be read: this mesh has \
                 no system/blockMeshDict, so it cannot be confirmed to be in metres. A mm \
                 project needs metres to place it over the geometry. It is an imported mesh, \
                 or ORION did not write it. Re-mesh, then try again.",
            ),
        ] {
            match case {
                Some(text) => std::fs::write(&block_path, text).unwrap(),
                None => std::fs::remove_file(&block_path).unwrap(),
            }
            let mut mm = reopened(LengthUnit::Millimetre);
            mm.suggested_fix = mm.compute_suggested_fix();
            assert!(mm.suggested_fix.is_none(), "{what}");
            assert_eq!(
                mm.suggested_fix_problem.as_deref(),
                Some(expected),
                "{what}"
            );
            let now = Instant::now();
            screen_frame(&ctx, &mut mm, vec![], now, &dir);
            let (output, _) = screen_frame(&ctx, &mut mm, vec![], now, &dir);
            let texts = text_list(&output);
            assert!(
                texts.contains(&"Suggested Fix".to_string()),
                "{what}: {texts:?}"
            );
            assert!(texts.contains(&expected.to_string()), "{what}: {texts:?}");
            assert!(!texts.contains(&"Apply and Re-mesh".to_string()), "{what}");
        }

        // A metre project needs no stamp: an old or missing file is no problem there.
        let mut m = reopened(LengthUnit::Metre);
        std::fs::write(
            &block_path,
            stamped.replace(meshing::case_writer::SI_LENGTHS_MARKER, ""),
        )
        .unwrap();
        m.suggested_fix = m.compute_suggested_fix();
        assert!(m.suggested_fix_problem.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-tJ0k0k0 / issue #38 review: in a millimetre project Suggested Fix reads the SI
    /// mesh back in millimetres, so the failing cells still sit at the geometry's sharp
    /// features and the remedy is offered — the same result as the metre-project test below.
    #[test]
    fn test_tor_02_tj0k0k0_millimetre_project_suggested_fix_reads_mesh_back_in_millimetres() {
        let ctx = egui::Context::default();
        let mut ws = MeshWorkspace {
            length_unit: Some(LengthUnit::Millimetre),
            material_point: [-500.0, 500.0, 500.0],
            ..workspace()
        };
        let dir = ws.case_dir.clone();
        // A 1000 mm cube at [400, 1400] mm on each axis. The fixture's failing cells are
        // [0, 2] m along x — [0, 2000] mm once read back in millimetres, beside the cube's edges
        // (within one cell size). Read back unconverted they would sit at [0, 2] "mm", ~690 mm
        // from any edge, and no remedy would be offered — so this test fails without the
        // conversion.
        let mut cube = unit_cube_mesh();
        for v in &mut cube.vertices {
            *v = v.map(|c| c * 1000.0 + 400.0);
        }
        let domain = DomainBox {
            upstream_chords: 2.0,
            downstream_chords: 2.0,
            ..Default::default()
        };
        // The user has set every surface to level 0 (issue #55: levels are per surface).
        ws.resolution.sync(&cube, &domain, &named_patches(), &[]);
        for row in &mut ws.resolution.rows {
            row.min = "0".to_string();
            row.max = "0".to_string();
            row.derived = false;
        }
        ws.begin_mesh(
            &cube,
            &domain,
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Populated);
        assert!(ws.suggested_fix.is_some(), "a remedy is computed");

        let now = Instant::now();
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let texts = text_list(&output);
        let remedy = "Non-orthogonal cells are at a sharp feature: add a refinement level at \
                      sharp features (level 0 → 1).";
        assert!(texts.contains(&remedy.to_string()), "{texts:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- TOR-02-tJ0k0k0 -----------------------------------------------------------------

    fn unit_cube_mesh() -> TriangleMesh {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let triangles = vec![
            [0, 1, 2],
            [0, 2, 3],
            [4, 6, 5],
            [4, 7, 6],
            [0, 5, 1],
            [0, 4, 5],
            [3, 2, 6],
            [3, 6, 7],
            [0, 3, 7],
            [0, 7, 4],
            [1, 5, 6],
            [1, 6, 2],
        ];
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    /// TOR-02-tJ0k0k0: Given a mesh failing non-orthogonality near a sharp feature (cells 0-1,
    /// touching the cube's 90-degree edges), When the mesh check completes, Then a "Suggested
    /// Fix" card names the documented remedy, And "Apply and Re-mesh" applies it (the
    /// surface refinement max level at sharp features goes 0 → 1 in the next run's
    /// snappyHexMeshDict) and starts a new mesh run.
    #[test]
    fn test_tor_02_tj0k0k0_suggested_fix_applies_and_remeshes() {
        let ctx = egui::Context::default();
        let mut ws = MeshWorkspace {
            material_point: [-0.5, 0.5, 0.5],
            ..workspace()
        };
        let dir = ws.case_dir.clone();
        let cube = unit_cube_mesh();
        let domain = DomainBox {
            upstream_chords: 2.0,
            downstream_chords: 2.0,
            ..Default::default()
        };
        // The user has set every surface to level 0 (issue #55: levels are per surface).
        ws.resolution.sync(&cube, &domain, &named_patches(), &[]);
        for row in &mut ws.resolution.rows {
            row.min = "0".to_string();
            row.max = "0".to_string();
            row.derived = false;
        }
        ws.begin_mesh(
            &cube,
            &domain,
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        let first_dict = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(
            first_dict.contains("            level (0 0);\n"),
            "{first_dict}"
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Populated);

        let now = Instant::now();
        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let texts = text_list(&output);
        assert!(texts.contains(&"Suggested Fix".to_string()), "{texts:?}");
        let remedy = "Non-orthogonal cells are at a sharp feature: add a refinement level at \
                      sharp features (level 0 → 1).";
        assert!(texts.contains(&remedy.to_string()), "{texts:?}");

        let (_, action) = click_text(&ctx, &mut ws, &output, "Apply and Re-mesh", now, &dir);
        assert!(action.start_mesh, "Apply and Re-mesh triggers a new run");
        assert!(ws.mesh_settings.surface_levels.iter().all(|l| l.max == 1));
        // The raised level shows in the resolution fields as a user value.
        assert!(ws
            .resolution
            .rows
            .iter()
            .all(|r| r.max == "1" && !r.derived));
        // gui.rs's start_mesh_run on that action:
        ws.begin_mesh(
            &cube,
            &domain,
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(StubBackend::new()),
        );
        assert_eq!(ws.state, ScreenState::Loading);
        let second_dict = std::fs::read_to_string(dir.join("system/snappyHexMeshDict")).unwrap();
        assert!(
            second_dict.contains("            level (0 1);\n"),
            "{second_dict}"
        );
        wait_for_run(&mut ws);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- UX Baseline: modal Override dialog, Forms ----------------------------------------

    fn failing_workspace_populated() -> MeshWorkspace {
        let mut ws = workspace();
        ws.begin_mesh(
            &test_mesh(),
            &unit_domain(),
            &[],
            &named_patches(),
            &test_install(),
            None,
            || Box::new(failing_checkmesh_backend()),
        );
        wait_for_run(&mut ws);
        assert_eq!(ws.state, ScreenState::Populated);
        ws
    }

    fn focused_layer(ctx: &egui::Context) -> Option<egui::Order> {
        let id = ctx.memory(|m| m.focused())?;
        ctx.read_response(id).map(|r| r.layer_id.order)
    }

    /// UX Baseline Keyboard & focus: the Override dialog is modal — opening it moves
    /// focus to "Cancel" (the safe default), Tab and Shift+Tab never leave the dialog, and
    /// Escape closes it and returns focus to the "Override…" button.
    #[test]
    fn test_override_dialog_is_modal_traps_tab_and_returns_focus() {
        let ctx = egui::Context::default();
        let mut ws = failing_workspace_populated();
        let dir = ws.case_dir.clone();
        let now = Instant::now();
        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        click_text(&ctx, &mut ws, &output, "Override…", now, &dir);
        assert!(ws.override_dialog_open);
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (shown, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let cancel_rect = rect_of(&shown, "Cancel");
        let focused = ctx
            .memory(|m| m.focused())
            .expect("focus moved into the dialog");
        assert!(ctx
            .read_response(focused)
            .unwrap()
            .rect
            .contains(cancel_rect.center()));

        let field = override_justification_field_id();
        for modifiers in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
            let mut visited = std::collections::HashSet::new();
            for _ in 0..6 {
                screen_frame(
                    &ctx,
                    &mut ws,
                    vec![key(egui::Key::Tab, modifiers)],
                    now,
                    &dir,
                );
                screen_frame(&ctx, &mut ws, vec![], now, &dir);
                assert_eq!(
                    focused_layer(&ctx),
                    Some(egui::Order::Tooltip),
                    "Tab left the modal dialog"
                );
                visited.insert(ctx.memory(|m| m.focused()).unwrap());
            }
            // Tab really moves: it cycles through exactly the dialog's three controls
            // (Justification, Cancel, Override and Solve).
            assert_eq!(visited.len(), 3, "{modifiers:?}");
            assert!(visited.contains(&field));
        }

        screen_frame(
            &ctx,
            &mut ws,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
            now,
            &dir,
        );
        assert!(!ws.override_dialog_open, "Escape closes the dialog");
        assert!(!ws.override_recorded, "Escape takes the safe option");
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert_eq!(ctx.memory(|m| m.focused()), ws.override_button_id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// UX Baseline Forms: the Justification field is programmatically labelled
    /// "Justification", and an empty submit shows the error next to it and moves focus to it.
    #[test]
    fn test_override_justification_labelled_and_focused_on_rejected_submit() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut ws = failing_workspace_populated();
        let dir = ws.case_dir.clone();
        let now = Instant::now();
        // Grids lay out on their first frame and paint from the second.
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (output, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        click_text(&ctx, &mut ws, &output, "Override…", now, &dir);
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (opened, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);

        let update = opened
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accesskit tree");
        let field_id = egui::accesskit::NodeId::from(override_justification_field_id().value());
        let field = &update
            .nodes
            .iter()
            .find(|(id, _)| *id == field_id)
            .expect("justification field node")
            .1;
        let label_names: Vec<Option<&str>> = field
            .labelled_by()
            .iter()
            .map(|label| {
                update
                    .nodes
                    .iter()
                    .find(|(id, _)| id == label)
                    .and_then(|(_, n)| n.name())
            })
            .collect();
        assert_eq!(label_names, vec![Some("Justification")]);

        let (after, _) = click_text(&ctx, &mut ws, &opened, "Override and Solve", now, &dir);
        assert!(
            ws.override_dialog_open,
            "an empty justification is rejected"
        );
        screen_frame(&ctx, &mut ws, vec![], now, &dir);
        let (shown, _) = screen_frame(&ctx, &mut ws, vec![], now, &dir);
        assert!(text_list(&shown)
            .contains(&"Enter a one-line justification before overriding.".to_string()));
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(override_justification_field_id()),
            "focus moves to the invalid field"
        );
        let _ = after;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Medium: an override whose change-history write fails keeps the dialog open and shows
    /// the problem and the next action, instead of being silently dropped.
    #[test]
    fn test_override_write_failure_is_shown() {
        let mut ws = failing_workspace_populated();
        ws.override_dialog_open = true;
        ws.override_justification = "coarse study".to_string();
        // A file where the project directory should be: the history file can't be created.
        let blocker = ws.case_dir.join("not-a-dir");
        std::fs::write(&blocker, "x").unwrap();
        assert!(ws.submit_override(&blocker, "demo").is_err());
        assert!(!ws.override_recorded);
        let banner = ws.override_write_error.clone().expect("write error shown");
        assert!(banner
            .problem
            .starts_with("Could not record the override in the change history:"));
        assert_eq!(
            banner.next_action,
            "Check the project folder is writable, then click Override and Solve again."
        );
        let _ = std::fs::remove_dir_all(&ws.case_dir);
    }

    /// Issue #48 point 3 (TOR-01-zunCHHB): a mesh stage the bridge wrapper refused names the real
    /// cause, the chosen installation, and the next action — as exact single-line sentences.
    #[test]
    fn test_missing_installation_mesh_banners_exact_text() {
        let eleven = OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            wsl2_bridge::OpenFoamVersion::V11,
        );
        let outcome = |cause| MeshRunOutcome {
            stage_failed: Some(MeshStage::BlockMesh),
            failure_cause: Some(cause),
            ..MeshRunOutcome::default()
        };
        assert_eq!(
            MeshWorkspace::failure_banner(&outcome(FailureCause::OpenFoamMissing), Some(&eleven))
                .display_text(),
            "Mesh generation failed: blockMesh could not start because the OpenFOAM installation \
             'Ubuntu:11' at /opt/openfoam11 is missing. Open Settings > OpenFOAM to choose another \
             installation, then click Re-mesh."
        );
        assert_eq!(
            MeshWorkspace::failure_banner(&outcome(FailureCause::ProgramMissing), Some(&eleven))
                .display_text(),
            "Mesh generation failed: blockMesh was not found in the OpenFOAM installation \
             'Ubuntu:11' at /opt/openfoam11. Reinstall that installation in full, or open Settings \
             > OpenFOAM to choose another, then click Re-mesh."
        );
    }

    /// Issue #125: the log line for a failed mesh run names the stage, the cause and the
    /// installation's `<distribution>:<version>` key — never a path. An installation built from
    /// source under a home folder, and a start error or setup sentence that carries the case
    /// path, leave no path in what the workspace logs, though the on-screen banner may name one.
    #[test]
    fn test_issue_125_meshing_failure_log_line_has_no_path() {
        let home = wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/home/alice/OpenFOAM/OpenFOAM-v2406",
            wsl2_bridge::OpenFoamVersion::V2406,
        );
        let outcome = |cause| MeshRunOutcome {
            stage_failed: Some(MeshStage::BlockMesh),
            failure_cause: Some(cause),
            ..MeshRunOutcome::default()
        };
        for cause in [
            FailureCause::ExitedWithError,
            FailureCause::OpenFoamMissing,
            FailureCause::ProgramMissing,
            FailureCause::DistributionUnreachable {
                distribution: "Ubuntu".to_string(),
            },
            FailureCause::CouldNotStart(r"case path C:\Users\alice\proj&co is unsafe".to_string()),
            FailureCause::Setup("could not write /mnt/c/Users/alice/proj/system".to_string()),
            FailureCause::QualityReportUnreadable("/mnt/c/Users/alice/log".to_string()),
        ] {
            let text = MeshWorkspace::failure_log_text(&outcome(cause.clone()), Some(&home));
            for private in ["/home/alice", "alice", "OpenFOAM-v2406", "proj", "C:\\"] {
                assert!(!text.contains(private), "{cause:?}: {text}");
            }
        }
        assert_eq!(
            MeshWorkspace::failure_log_text(&outcome(FailureCause::OpenFoamMissing), Some(&home)),
            "blockMesh could not start: the OpenFOAM installation 'Ubuntu:v2406' is missing"
        );
        // The line the workspace really logs when such a run finishes (the shared Log buffer
        // is read back for this test's own marker line).
        let mut workspace = MeshWorkspace {
            installation: Some(home.clone()),
            case_dir: std::env::temp_dir().join(format!("orion-125-{}", std::process::id())),
            ..MeshWorkspace::default()
        };
        tracing::subscriber::with_default(
            crate::logging::subscriber(tracing_subscriber::EnvFilter::new("info")),
            || workspace.finish_mesh(outcome(FailureCause::ProgramMissing)),
        );
        let logged = crate::logging::recent_lines()
            .into_iter()
            .rev()
            .find(|l| l.contains("meshing: blockMesh was not found in the OpenFOAM installation"))
            .expect("the failure was logged");
        assert!(logged.starts_with("ERROR "), "{logged}");
        assert!(logged.contains("'Ubuntu:v2406'"), "{logged}");
        assert!(!logged.contains("/home/alice"), "{logged}");
        // The banner is unchanged: it still names the path for the user.
        assert!(MeshWorkspace::failure_banner(
            &outcome(FailureCause::OpenFoamMissing),
            Some(&home)
        )
        .problem
        .contains("/home/alice/OpenFOAM/OpenFOAM-v2406"));
    }

    // ---- earlier behavior, kept -----------------------------------------------------------

    fn workspace_with_checks(checks: Vec<QualityCheck>) -> MeshWorkspace {
        MeshWorkspace {
            last_outcome: Some(MeshRunOutcome {
                checks,
                ..MeshRunOutcome::default()
            }),
            ..MeshWorkspace::default()
        }
    }

    fn check(name: &str, passed: bool) -> QualityCheck {
        QualityCheck {
            name: name.to_string(),
            value: 5.0,
            value_text: "5".to_string(),
            limit: "max 4".to_string(),
            passed,
            failed_cells: vec![],
            failed_cells_problem: None,
            advisory: None,
            overridable_blocked: false,
            problem: None,
        }
    }

    /// MSH-36: a failed mandatory check blocks the solver start and names the check; an
    /// override lifts the block; a case with no in-app mesh check is never blocked.
    #[test]
    fn test_msh_36_solver_start_block_names_the_failed_check() {
        assert_eq!(MeshWorkspace::default().solver_start_block(), None);
        let mut workspace = workspace_with_checks(vec![
            check("Skewness", false),
            check("Non-orthogonality", true),
        ]);
        let reason = workspace.solver_start_block().expect("blocked");
        assert!(reason.contains("failed Skewness"), "{reason}");
        assert!(!reason.contains("Non-orthogonality"), "{reason}");
        assert!(reason.contains("Override"), "{reason}");
        workspace.override_recorded = true;
        assert_eq!(workspace.solver_start_block(), None);
        workspace.override_recorded = false;
        workspace.last_outcome.as_mut().unwrap().checks[0].passed = true;
        assert_eq!(workspace.solver_start_block(), None);
    }

    /// TOR-02-hE7TqDN: the Case Setup tab stays locked with one failed check and no override,
    /// and unlocks once every check passes, or separately once an override is recorded.
    #[test]
    fn test_case_setup_tab_gate() {
        let mut workspace = workspace_with_checks(vec![check("Skewness", false)]);
        assert!(!workspace.case_setup_unlocked());

        workspace.override_recorded = true;
        assert!(workspace.case_setup_unlocked());

        workspace.override_recorded = false;
        workspace.last_outcome.as_mut().unwrap().checks[0].passed = true;
        assert!(workspace.case_setup_unlocked());

        workspace.last_outcome.as_mut().unwrap().checks.clear();
        assert!(!workspace.case_setup_unlocked(), "empty is never a pass");
    }

    /// TOR-02-JUj2d4X: submitting a justified override unlocks Case Setup and writes exactly
    /// one change-history entry naming the override and its justification.
    #[test]
    fn test_override_enables_case_setup_and_writes_change_log_entry() {
        let dir = unique_case_dir();
        std::fs::create_dir_all(&dir).unwrap();

        let mut workspace = workspace_with_checks(vec![check("Skewness", false)]);
        workspace.override_justification = "Known acceptable for this coarse study".to_string();

        workspace
            .submit_override(&dir, "demo")
            .expect("override should be accepted");
        assert!(workspace.case_setup_unlocked());

        let log_path = dir.join("demo.history.jsonl");
        let contents = std::fs::read_to_string(&log_path).unwrap();
        let lines: Vec<&str> = contents.lines().collect();
        assert_eq!(lines.len(), 1);
        let entry: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(entry["kind"], "mesh_quality_override");
        assert_eq!(
            entry["justification"],
            "Known acceptable for this coarse study"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-JUj2d4X: an empty justification is rejected rather than recorded.
    #[test]
    fn test_empty_justification_rejected() {
        let mut workspace = MeshWorkspace {
            override_justification: "   ".to_string(),
            ..MeshWorkspace::default()
        };
        let dir = unique_case_dir();
        assert!(workspace.submit_override(&dir, "demo").is_err());
        assert!(!workspace.override_recorded);
        assert!(workspace.override_focus_field);
    }

    /// TOR-02-LHT4CV6: a material point inside a closed geometry blocks meshing with the exact
    /// named problem and fix, and no mesher process starts.
    #[test]
    fn test_begin_mesh_blocked_when_material_point_inside_geometry() {
        let mesh = unit_cube_mesh();
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 10.0,
            ..Default::default()
        };
        let mut workspace = MeshWorkspace {
            material_point: [0.5, 0.5, 0.5], // inside the unit cube
            ..workspace()
        };
        let started = Arc::new(AtomicBool::new(false));
        let started_clone = started.clone();
        workspace.begin_mesh(
            &mesh,
            &domain,
            &[],
            &PatchSet::default(),
            &test_install(),
            None,
            move || {
                started_clone.store(true, Ordering::Relaxed);
                Box::new(StubBackend::new())
            },
        );

        assert_eq!(workspace.state, ScreenState::Error);
        assert_eq!(
            workspace.error.as_ref().unwrap().display_text(),
            "Cannot mesh: the material point is inside the geometry, so the wrong region would \
             be meshed. Move the material point into the fluid region on the Geometry Workspace."
        );
        assert!(
            !started.load(Ordering::Relaxed),
            "no mesher process should start"
        );
    }

    /// TOR-02-LHT4CV6: a material point outside the domain box blocks meshing with the exact
    /// named problem and fix.
    #[test]
    fn test_begin_mesh_blocked_when_material_point_outside_domain() {
        let mesh = unit_cube_mesh();
        let mut workspace = MeshWorkspace {
            material_point: [1000.0, 1000.0, 1000.0], // outside both geometry and domain
            ..workspace()
        };
        let started = Arc::new(AtomicBool::new(false));
        let started_clone = started.clone();
        workspace.begin_mesh(
            &mesh,
            &unit_domain(),
            &[],
            &PatchSet::default(),
            &test_install(),
            None,
            move || {
                started_clone.store(true, Ordering::Relaxed);
                Box::new(StubBackend::new())
            },
        );

        assert_eq!(workspace.state, ScreenState::Error);
        assert_eq!(
            workspace.error.as_ref().unwrap().display_text(),
            "Cannot mesh: the material point is outside the domain. Move the material point \
             inside the domain box on the Geometry Workspace."
        );
        assert!(!started.load(Ordering::Relaxed));
    }

    /// TOR-02-Ioz8qju: the exact TOR example produces a first-layer thickness within 1% of
    /// 7.69e-6 m, via the real calculator state machine (text fields -> Calculate -> result).
    #[test]
    fn test_calculate_yplus_from_fields_matches_tor_example() {
        let mut workspace = MeshWorkspace {
            yplus_freestream_speed: "50".to_string(),
            yplus_reference_length: "1".to_string(),
            yplus_density: "1.225".to_string(),
            yplus_viscosity: "1.5e-5".to_string(),
            yplus_target_y_plus: "1".to_string(),
            ..MeshWorkspace::default()
        };
        workspace.calculate_yplus();
        let value = workspace
            .yplus_result
            .expect("should have a result")
            .expect("should be Ok");
        let expected = 7.69e-6;
        assert!((value - expected).abs() / expected <= 0.01);
    }

    /// An invalid calculator field names the problem rather than silently defaulting.
    #[test]
    fn test_calculate_yplus_rejects_invalid_field() {
        let mut workspace = MeshWorkspace {
            yplus_freestream_speed: "not a number".to_string(),
            yplus_reference_length: "1".to_string(),
            yplus_density: "1.225".to_string(),
            yplus_viscosity: "1.5e-5".to_string(),
            yplus_target_y_plus: "1".to_string(),
            ..MeshWorkspace::default()
        };
        workspace.calculate_yplus();
        assert!(workspace.yplus_result.unwrap().is_err());
    }

    /// TOR-02-u3UOhXx: a run whose outcome carries layer-coverage rows exposes them unchanged.
    #[test]
    fn test_layer_coverage_exposes_last_outcome_rows() {
        let workspace = MeshWorkspace {
            last_outcome: Some(MeshRunOutcome {
                layer_coverage: vec![
                    LayerCoverage {
                        patch: "wing".to_string(),
                        percent: 97.3,
                        ..Default::default()
                    },
                    LayerCoverage {
                        patch: "fuselage".to_string(),
                        percent: 88.1,
                        ..Default::default()
                    },
                ],
                ..MeshRunOutcome::default()
            }),
            ..MeshWorkspace::default()
        };
        assert_eq!(workspace.layer_coverage().len(), 2);
        assert_eq!(workspace.layer_coverage()[0].patch, "wing");
    }
}

/// Epic wrFr73e (issue #55): the mesh-resolution requirements on the wing box reference case.
#[cfg(test)]
#[path = "mesh_workspace_resolution_tests.rs"]
mod resolution_tests;

/// Issue #98: the refusal records and restores the state it replaced, and only a refusal clears.
#[cfg(test)]
mod refusal_tests {
    use super::*;

    fn refusal() -> ErrorBanner {
        ErrorBanner::open_settings(
            "No OpenFOAM installation is chosen.",
            "Open Settings > OpenFOAM to choose one.",
        )
    }

    #[test]
    fn test_issue_98_refusal_over_a_meshed_case_restores_populated_re_mesh() {
        let mut ws = MeshWorkspace {
            state: ScreenState::Populated,
            ..MeshWorkspace::default()
        };
        ws.show_refusal(refusal());
        // A second refused click must not forget the state the first one replaced.
        ws.show_refusal(refusal());
        assert!(ws.showing_refusal());
        assert!(ws.clear_refusal());
        assert_eq!(ws.state, ScreenState::Populated);
        assert!(ws.error.is_none());
        assert!(!ws.clear_refusal(), "nothing left to clear");
    }

    #[test]
    fn test_issue_98_refusal_over_a_failed_run_returns_to_empty_mesh() {
        let mut ws = MeshWorkspace {
            state: ScreenState::Error,
            error: Some(ErrorBanner::new(
                "Mesh generation failed.",
                "Try again.",
                "View log",
            )),
            ..MeshWorkspace::default()
        };
        ws.show_refusal(refusal());
        assert!(ws.clear_refusal());
        assert_eq!(ws.state, ScreenState::Empty);
    }

    #[test]
    fn test_issue_98_other_errors_are_never_cleared() {
        let failure = ErrorBanner::new("Mesh generation failed.", "Try again.", "View log");
        let mut ws = MeshWorkspace {
            state: ScreenState::Error,
            error: Some(failure.clone()),
            ..MeshWorkspace::default()
        };
        assert!(!ws.clear_refusal());
        assert_eq!(ws.state, ScreenState::Error);
        assert_eq!(ws.error, Some(failure));
    }
}

/// Epic hjPfSiw (issue #76): the distance refinement shells requirements.
#[cfg(test)]
#[path = "mesh_workspace_shells_tests.rs"]
mod shells_tests;

/// F19: `topology`'s boundary faces (every face after the internal ones, which are the faces
/// that have a neighbour) fanned into triangles, over all of the mesh's points.
pub fn boundary_surface(topology: &PolyTopology) -> TriangleMesh {
    let vertices = topology
        .points
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let triangles = topology.faces[topology.neighbour.len().min(topology.faces.len())..]
        .iter()
        .flat_map(|face| {
            (1..face.len().saturating_sub(1))
                .map(move |i| [face[0] as u32, face[i] as u32, face[i + 1] as u32])
        })
        .collect();
    TriangleMesh {
        vertices,
        triangles,
    }
}

#[cfg(test)]
mod boundary_surface_tests {
    use super::*;

    /// F19: two hexahedral cells side by side: one internal face, ten boundary quads, so
    /// twenty triangles, none of them from the internal face.
    #[test]
    fn the_boundary_faces_are_fanned_into_triangles() {
        let t = PolyTopology {
            points: vec![[0.0; 3]; 12],
            faces: std::iter::once(vec![100, 101, 102, 103])
                .chain((0..10).map(|i| vec![i, i + 1, i + 2, i % 3]))
                .collect(),
            owner: vec![0; 11],
            neighbour: vec![1],
        };
        let s = boundary_surface(&t);
        assert_eq!(s.triangles.len(), 20);
        assert!(s.triangles.iter().all(|t| t.iter().all(|&v| v < 100)));
        assert_eq!(s.vertices.len(), 12);
    }
}
