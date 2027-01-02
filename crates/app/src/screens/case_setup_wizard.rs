//! The Case Setup Wizard — assigns a boundary-condition role to every mesh patch,
//! collects the inflow and fluid values, applies documented scheme defaults unless overridden,
//! and writes a complete, solver-ready OpenFOAM case (Epic OD4mavv).
//!
//! Every field keeps the raw text the user typed (never silently erased or defaulted); its
//! validation error is shown in text next to it naming the problem and the fix, and a blocked
//! "Next" moves focus to the first invalid field (UX Baseline "Forms").
//!
//! Epic notBBDU (TOR-06-euXu5ZG): every committed field edit — a text field losing focus
//! (including Enter), a role/model selection, "Reset to defaults", Back/Next/Solve — is
//! recorded as a change-history entry (field, old value, new value, timestamp), never once per
//! keystroke. `gui.rs` drains them into the project's `.history.jsonl` each frame.

use crate::widgets::group::GroupExt;
use crate::widgets::tool_button::{self, Icon};
use case_writer::atmosphere::GAMMA_AIR;
use case_writer::atmosphere::{flow_condition_in, AtmosphereModel, FlowCondition, SpeedInput};
use case_writer::initial_conditions::InitialCondition;
use case_writer::nonequilibrium::{
    nonequilibrium_warning, stagnation_temperature_k, NONEQUILIBRIUM_LIMIT_K,
};
use case_writer::units::{LengthUnit, Quantity, UnitSystem};
use case_writer::wall_thermal::WallThermalKind;
use case_writer::wizard_state::{
    depends_on_inflow_patch, BoundaryField, ErrorLocation, FieldError, FieldId, MeshPatch,
    PatchAssignment, PatchRole, SchemeDefaults, SchemePreset, SolverControls, SolverFamily,
    TimeScheme, TurbulenceModel, WallTreatment, WizardState, AIR_CP, UNASSIGNED_ROLE,
    WALL_THERMAL_FIELD, WALL_TREATMENT_FIELD,
};
use change_history::{ChangeEntry, FieldChange};
use geometry::patch::PatchSet;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScreenState {
    #[default]
    Empty,
    Error,
    Populated,
}

/// The wizard's steps, in order. No TOR names an exact step count; four is the minimal sequence
/// that satisfies all six of this epic's anchors (see the epic's Context).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardStep {
    PatchRoles,
    BoundaryConditions,
    Numerics,
    Review,
}

const STEPS: [WizardStep; 4] = [
    WizardStep::PatchRoles,
    WizardStep::BoundaryConditions,
    WizardStep::Numerics,
    WizardStep::Review,
];

impl WizardStep {
    fn label(&self) -> &'static str {
        match self {
            WizardStep::PatchRoles => ui_text::tr!("case_setup_wizard.patch_roles"),
            WizardStep::BoundaryConditions => ui_text::tr!("case_setup_wizard.boundary_conditions"),
            WizardStep::Numerics => ui_text::tr!("case_setup_wizard.numerics"),
            WizardStep::Review => ui_text::tr!("case_setup_wizard.review"),
        }
    }

    /// This step's own validation errors (none on Review, which only summarises). `unit` is the
    /// project's length unit (the force and moment references are entered in it).
    fn errors(&self, wizard: &WizardState, unit: Option<LengthUnit>) -> Vec<FieldError> {
        match self {
            WizardStep::PatchRoles => wizard.patch_role_errors(),
            WizardStep::BoundaryConditions => wizard.boundary_condition_errors(unit),
            WizardStep::Numerics => wizard.numerics_errors(),
            WizardStep::Review => Vec::new(),
        }
    }
}

/// UX Baseline "Destructive actions": the title of the confirmation Solve shows before it
/// overwrites case files that were edited outside ORION.
pub const OVERWRITE_DIALOG_TITLE: ui_text::Text =
    ui_text::text!("case_setup_wizard.overwrite_dialog_title");

/// PHY-17: the initial-conditions field's label.
pub const INITIAL_CONDITIONS_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.initial_conditions_label");
/// PHY-19: the linear-solver preset's label.
pub const LINEAR_SOLVERS_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.linear_solvers_label");
/// PHY-17: the button that picks the previous case to map from.
pub const CHOOSE_MAP_SOURCE_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.choose_map_source_label");
/// PHY-17: what a mapped start does, under the choice.
pub const MAP_NOTE: ui_text::Text = ui_text::text!("case_setup_wizard.map_note");
/// INT-06: the setup file buttons.
pub const SETUP_EXPORT_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.setup_export_label");
pub const SETUP_IMPORT_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.setup_import_label");
/// ORN-C-002 / ORN-C-004: reads reference values and the flight condition from a design-point
/// file (`orion-design-point/1`, e.g. written by AVIDES next to its geometry).
pub const DESIGN_POINT_IMPORT_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.design_point_import_label");

/// A path's file name for a note (never the whole path).
fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// PHY-17: what a potential-flow start does, under the choice.
pub const POTENTIAL_FLOW_NOTE: ui_text::Text =
    ui_text::text!("case_setup_wizard.potential_flow_note");

/// ADV-34: which Import chemistry button of a reacting case was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChemistryRequest {
    /// OpenFOAM `reactions` and thermo files.
    OpenFoamFiles,
    /// A CHEMKIN mechanism, converted by `chemkinToFoam`.
    Chemkin,
}

/// ADV-34: the Chemistry section's heading and buttons.
pub const CHEMISTRY_HEADING: ui_text::Text = ui_text::text!("case_setup_wizard.chemistry_heading");
pub const CHEMISTRY_IMPORT_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.chemistry_import_label");
pub const CHEMISTRY_CHEMKIN_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.chemistry_chemkin_label");
pub const CHEMISTRY_REFERENCE_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.chemistry_reference_label");
pub const CHEMISTRY_BUILTIN_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.chemistry_builtin_label");
/// What the Chemistry section says while the built-in chemistry is in use.
pub const CHEMISTRY_BUILTIN_TEXT: ui_text::Text =
    ui_text::text!("case_setup_wizard.chemistry_builtin_text");

#[derive(Default)]
pub struct CaseSetupWizard {
    /// PHY-17: set when Choose previous case is pressed; the app asks for the folder.
    pub map_source_request: bool,
    /// INT-06: Export setup (text)… / Import setup (text)… were pressed (the app asks for
    /// the file), and what the last one did.
    pub setup_export_request: bool,
    pub setup_import_request: bool,
    pub setup_note: Option<Result<String, String>>,
    /// ORN-C-004: Import design point… was pressed (the app asks for the file), and what
    /// the last import set, one line per value with where it came from.
    pub design_point_request: bool,
    pub design_point_note: Option<Result<Vec<String>, String>>,
    /// ADV-34: an Import chemistry button was pressed (the app asks for the files), and what
    /// the last chemistry change did.
    pub chemistry_request: Option<ChemistryRequest>,
    pub chemistry_note: Option<Result<String, String>>,
    /// PHY-11 / PHY-12: Help Me Choose (its answers and last recommendation).
    pub help: HelpMeChoose,
    /// The Case Setup files as ORION last left them (kept by `gui.rs`); a file that
    /// differs on disk was edited by someone else, and Solve asks before overwriting it.
    pub files_as_written: Option<crate::case_files::SetupFileStamps>,
    /// The edited files Solve is waiting to overwrite ("Overwrite edited case files?").
    pub overwrite_confirm: Option<Vec<&'static str>>,
    overwrite_needs_initial_focus: bool,
    overwrite_focus: crate::widgets::modal::ModalFocus,
    pub state: ScreenState,
    pub wizard: WizardState,
    pub step_index: usize,
    /// Set by a blocked "Next": the current step's errors — "required" ones included — are then
    /// shown next to their fields. Errors for text the user has typed show regardless.
    pub show_step_errors: bool,
    /// Set by a blocked "Next": the next frame moves focus to the step's first invalid field.
    pub needs_focus: bool,
    /// F5 (full-app test): the fields that showed an error since the last "Next" or step
    /// change. A fixed field keeps an empty line where its error was, so the fields below do
    /// not jump up under the pointer while the user works down the list.
    error_slots: std::cell::RefCell<Vec<ErrorLocation>>,
    pub solved: bool,
    /// Issue #57: the stamp of the files the last successful write produced
    /// (`case_files::setup_stamp`), saved with the project state.
    pub written_stamp: Option<u64>,
    /// The Error state's messages (each names the problem and the next action).
    pub error_messages: Vec<String>,
    /// The egui id of each patch row's role control, as last rendered.
    patch_role_ids: Vec<(String, egui::Id)>,
    /// The Review step's "Write case" button, as last rendered.
    pub solve_button_id: Option<egui::Id>,
    /// The geometry chord in metres when the wizard started (TOR-03-IKDRVS2 length-scale
    /// default); `None` when no geometry/project unit was available.
    pub chord_m: Option<f64>,
    /// TOR-03-vR41Xtr / TOR-03-M4puXO2: the project's length unit — the moment centre and
    /// reference lengths are entered in it and written in metres. Set from the project by
    /// `gui.rs` every frame; `None` (no project) makes switched-on monitoring an error naming
    /// the next action, never an assumed unit.
    pub length_unit: Option<LengthUnit>,
    /// TOR-06-euXu5ZG: every field's value as of the last committed edit — what the next
    /// commit diffs against. `None` until the wizard has started (or after a load, until the
    /// next frame re-baselines it).
    committed_values: Option<Vec<(String, String)>>,
    /// Set by an edit-completion event this frame (lost focus, a selection, a button).
    commit_requested: bool,
    /// PHY-15: the Boundary Conditions step's standard-atmosphere calculator (not saved).
    pub flow_calculator: FlowCalculator,
    /// Committed edits not yet appended to the project's change history (drained by `gui.rs`).
    pending_history: Vec<ChangeEntry>,
    /// Committed edits whose write to the change history failed; written ahead of the next.
    unsaved_history: Vec<ChangeEntry>,
    /// PHY-22: the Review step's generated-file preview and raw editor.
    pub raw_editor: crate::screens::raw_file_editor::RawFileEditor,
    /// UIX-37: the Case Setup panel's advanced toggle (manual dictionary edits are advanced).
    pub options_view: crate::option_panel::PanelView,
    /// PHY-24 / PHY-27: the study parameters section (its parameters are saved with the project).
    pub study: crate::screens::study_parameters::StudyParameters,
    /// PHY-13: a solver-family change waiting for the user's yes or no, with what it would do.
    /// Nothing is changed until Apply; Cancel (or Escape) drops it.
    pub family_change: Option<case_writer::wizard_state::FamilyChange>,
    /// Whether focus has been moved to the family-change panel's safe button (Cancel) yet.
    family_change_focused: bool,
}

/// What applying a History & Trust rebuild did to the written case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaseRebuild {
    /// The case had not been written yet; the wizard now holds the rebuilt values.
    WizardUpdated,
    /// The case had been written; its dictionaries were rewritten with the rebuilt values.
    CaseRewritten,
    /// The case had been written, but the rebuilt values do not validate: the wizard holds
    /// them and must be completed again before the case can be written (the message names the
    /// first problem).
    NeedsSetup(String),
}

/// TOR-03-U7VCOFp: the force and moment monitoring checkbox's label.
pub const FORCE_MONITORING_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.force_monitoring_label");
/// PHY-26: the checkbox that makes the force axes follow alpha and beta.
pub const FORCE_AXES_FOLLOW_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.force_axes_follow_label");
/// PHY-21: the function-object list's heading and choices.
pub const FUNCTION_OBJECTS_HEADING: ui_text::Text =
    ui_text::text!("case_setup_wizard.function_objects_heading");
pub const PROBES_LABEL: ui_text::Text = ui_text::text!("case_setup_wizard.probes_label");
pub const RESIDUALS_LABEL: ui_text::Text = ui_text::text!("case_setup_wizard.residuals_label");
pub const FIELD_AVERAGE_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.field_average_label");
pub const SURFACE_SAMPLING_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.surface_sampling_label");
pub const FIELD_MIN_MAX_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.field_min_max_label");
pub const SURFACE_AVERAGES_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.surface_averages_label");

/// A direction as the Review step and the pitch read-out show it: `(1, 0, 0)` — components at
/// full precision, with a negative zero shown as `0`.
pub fn vector_display(v: [f64; 3]) -> String {
    let c = |x: f64| {
        if x == 0.0 {
            "0".to_string()
        } else {
            x.to_string()
        }
    };
    format!("({}, {}, {})", c(v[0]), c(v[1]), c(v[2]))
}

/// The egui id of a wizard text field.
pub fn field_id(field: FieldId) -> egui::Id {
    egui::Id::new(("orion.case_setup.field", field))
}

pub fn inlet_velocity_field_id() -> egui::Id {
    field_id(FieldId::InletVelocity)
}

/// Every boundary patch of the case's mesh: read from the real `constant/polyMesh/boundary` when
/// the mesh exists; otherwise the patches meshing will create — one `wall` patch per Geometry
/// Workspace patch (snappyHexMesh writes them as `type wall`) plus blockMesh's outer
/// `domain` patch. A boundary file that exists but cannot be read is an error, never skipped.
pub fn mesh_patches(case_dir: &Path, geometry: &PatchSet) -> Result<Vec<MeshPatch>, String> {
    let boundary_path = case_dir.join("constant/polyMesh/boundary");
    match std::fs::read_to_string(&boundary_path) {
        Ok(text) => post_processing::poly_mesh::parse_boundary(&text)
            .map(|patches| {
                patches
                    .into_iter()
                    .map(|p| MeshPatch {
                        name: p.name,
                        patch_type: Some(p.patch_type),
                    })
                    .collect()
            })
            .map_err(|_| {
                ui_text::tr!("case_setup_wizard.the_mesh_s_patch_list_constant").to_string()
            }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut patches: Vec<MeshPatch> = geometry
                .patches
                .iter()
                .map(|p| MeshPatch {
                    name: p.name.clone(),
                    // GEO-08: the type snappyHexMesh is told to give it.
                    patch_type: Some(p.kind.openfoam_type().to_string()),
                })
                .collect();
            patches.extend(
                meshing::case_writer::DOMAIN_FACES
                    .iter()
                    .map(|f| MeshPatch {
                        name: f.name.to_string(),
                        patch_type: Some("patch".to_string()),
                    }),
            );
            Ok(patches)
        }
        Err(e) => Err(ui_text::tr!(
            "case_setup_wizard.the_mesh_s_patch_list_constant_2",
            e = e
        )),
    }
}

/// PHY-10: a transient family's Numerics-step time controls, in on-screen order.
const TRANSIENT_CONTROL_FIELDS: [(FieldId, ui_text::Text); 4] = [
    (
        FieldId::EndTime,
        ui_text::text!("case_setup_wizard.end_time_s"),
    ),
    (
        FieldId::TimeStep,
        ui_text::text!("case_setup_wizard.time_step_s"),
    ),
    (
        FieldId::MaxCourant,
        ui_text::text!("case_setup_wizard.maximum_courant_number"),
    ),
    (
        FieldId::WriteInterval,
        ui_text::text!("case_setup_wizard.write_interval_s"),
    ),
];

/// PHY-10: the adjustable time step checkbox.
pub const TIME_SCHEME_LABEL: ui_text::Text = ui_text::text!("case_setup_wizard.time_scheme_label");
pub const ADJUST_TIME_STEP_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.adjust_time_step_label");

/// PHY-07: the Numerics step's solver-control fields, in on-screen order.
const SOLVER_CONTROL_FIELDS: [(FieldId, ui_text::Text); 7] = [
    (
        FieldId::Iterations,
        ui_text::text!("case_setup_wizard.number_of_iterations"),
    ),
    (
        FieldId::ResidualTargetP,
        ui_text::text!("case_setup_wizard.residual_target_p"),
    ),
    (
        FieldId::ResidualTargetU,
        ui_text::text!("case_setup_wizard.residual_target_u"),
    ),
    (
        FieldId::ResidualTargetTurbulence,
        ui_text::text!("case_setup_wizard.residual_target_turbulence_fields"),
    ),
    (
        FieldId::RelaxationP,
        ui_text::text!("case_setup_wizard.relaxation_factor_p"),
    ),
    (
        FieldId::RelaxationU,
        ui_text::text!("case_setup_wizard.relaxation_factor_u"),
    ),
    (
        FieldId::RelaxationTurbulence,
        ui_text::text!("case_setup_wizard.relaxation_factor_turbulence_fields"),
    ),
];

/// ADV-02: how a nonequilibrium warning starts.
const NONEQUILIBRIUM_PREFIX: ui_text::Text =
    ui_text::text!("case_setup_wizard.nonequilibrium_prefix");

/// PHY-15: the standard-atmosphere flow-condition calculator's inputs, in the project's unit
/// system. Not saved: "Use these values" copies the result into the saved fields.
#[derive(Default)]
pub struct FlowCalculator {
    /// MIL-10: the atmosphere model (the standard atmosphere until another is chosen).
    pub model: AtmosphereModel,
    pub altitude_text: String,
    /// `None` reads as Mach number.
    pub speed_input: Option<SpeedInput>,
    pub value_text: String,
    pub reference_length_text: String,
}

/// `value` rounded to 6 significant digits, in Rust's shortest form.
fn six_significant(value: f64) -> String {
    format!("{value:.5e}")
        .parse::<f64>()
        .map(|v| v.to_string())
        .unwrap_or_else(|_| value.to_string())
}

/// UIX-04: the help (option_help.txt id) of a wizard field that is a marked hard option.
fn field_help(id: FieldId) -> Option<&'static str> {
    Some(match id {
        FieldId::InletVelocity => "case.inlet_velocity",
        FieldId::TurbulenceIntensity => "case.turbulence_intensity",
        FieldId::TurbulenceLengthScale => "case.turbulence_length_scale",
        FieldId::KinematicViscosity => "case.kinematic_viscosity",
        FieldId::ReferenceLength => "case.reference_length",
        FieldId::ReferenceArea => "case.reference_area",
        FieldId::MomentCentreX => "case.moment_centre",
        FieldId::FreestreamDensity => "case.freestream_density",
        FieldId::DragDirection => "case.drag_direction",
        FieldId::LiftDirection => "case.lift_direction",
        FieldId::ReferencePressure => "case.reference_pressure",
        FieldId::DivScheme => "case.div_scheme",
        FieldId::GradScheme => "case.grad_scheme",
        FieldId::LaplacianScheme => "case.laplacian_scheme",
        FieldId::AngleOfAttack => "case.angle_of_attack",
        FieldId::Sideslip => "case.sideslip",
        FieldId::Iterations => "case.iterations",
        FieldId::ResidualTargetP => "case.residual_p",
        FieldId::ResidualTargetU => "case.residual_u",
        FieldId::ResidualTargetTurbulence => "case.residual_turbulence",
        FieldId::RelaxationP => "case.relax_p",
        FieldId::RelaxationU => "case.relax_u",
        FieldId::RelaxationTurbulence => "case.relax_turbulence",
        FieldId::ProbeLocations => "case.probe_locations",
        FieldId::MomentCentreY | FieldId::MomentCentreZ => return None,
        FieldId::EndTime => "case.end_time",
        FieldId::TimeStep => "case.time_step",
        FieldId::MaxCourant => "case.max_courant",
        FieldId::WriteInterval => "case.write_interval",
        FieldId::FreestreamTemperature => "case.freestream_temperature",
        FieldId::FreestreamPressure => "case.freestream_pressure",
        FieldId::Gravity => "case.gravity",
        FieldId::WallTemperature => "case.wall_temperature",
        FieldId::WallEmissivity => "case.wall_emissivity",
        FieldId::SurroundingsTemperature => "case.surroundings_temperature",
        FieldId::FuelMassFraction => "case.fuel_mass_fraction",
        FieldId::IgnitionTemperature => "case.ignition_temperature",
        FieldId::AveragingStart => "case.averaging_start",
        FieldId::SeparatedCellSize => "case.separated_cell_size",
        FieldId::ShearLayerThickness => "case.shear_layer_thickness",
    })
}

/// PHY-03: a labelled drop-down over `all`; `Some(choice)` the frame a different one is picked.
#[allow(clippy::too_many_arguments)]
fn labelled_choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    id_source: &str,
    current: T,
    all: &[T],
    name: impl Fn(T) -> String,
    describe: impl Fn(T) -> &'static str,
    hover: &str,
    help: &str,
) -> Option<T> {
    let mut picked = None;
    ui.horizontal(|ui| {
        let label = ui.label(label);
        egui::ComboBox::from_id_source(id_source)
            .selected_text(name(current))
            .show_ui(ui, |ui| {
                for candidate in all {
                    if crate::widgets::selectable::selectable_label(
                        ui,
                        current == *candidate,
                        name(*candidate),
                    )
                    .on_hover_text(describe(*candidate))
                    .clicked()
                    {
                        picked = Some(*candidate);
                    }
                }
            })
            .response
            .on_hover_text(hover)
            .labelled_by(label.id);
        crate::option_help::button(ui, help);
    });
    picked.filter(|p| *p != current)
}

/// A labelled single-line text field with its validation error (if any) directly beneath it.
/// Returns `true` when the edit was completed this frame (the field lost focus — which Enter
/// also does on a single-line field).
fn text_field(
    ui: &mut egui::Ui,
    label: &str,
    text: &mut String,
    id: egui::Id,
    error: Option<&str>,
    focus: bool,
    help: Option<&str>,
) -> bool {
    let caption = label;
    let label = ui.label(label);
    let mut add_field = |ui: &mut egui::Ui| {
        ui.add(egui::TextEdit::singleline(text).id(id))
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.a_value_a_problem_with_it",
                caption = caption
            ))
            .labelled_by(label.id)
    };
    // UIX-04: a hard option has its help button beside the field.
    let response = match help {
        Some(help) => {
            ui.horizontal(|ui| {
                let response = add_field(ui);
                crate::option_help::button(ui, help);
                response
            })
            .inner
        }
        None => add_field(ui),
    };
    if focus {
        // F6 (full-app test): the field is brought into view as well as focused.
        response.request_focus();
        response.scroll_to_me(Some(egui::Align::Center));
    }
    if let Some(error) = error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    response.lost_focus()
}

impl CaseSetupWizard {
    fn current_step(&self) -> WizardStep {
        STEPS[self.step_index]
    }

    /// PHY-13: the "Change solver family" control. Picking a family does not change the case:
    /// it shows what would be removed, added and changed, and only Apply changes the family.
    fn render_family_change(&mut self, ui: &mut egui::Ui) {
        let Some(change) = self.family_change.clone() else {
            let current = self.wizard.family();
            let label = ui.label(ui_text::tr!("case_setup_wizard.change_solver_family"));
            let mut picked = None;
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_source("case_setup_change_family")
                    .selected_text(current.label())
                    .show_ui(ui, |ui| {
                        for family in SolverFamily::ALL {
                            if crate::widgets::selectable::selectable_label(
                                ui,
                                family == current,
                                family.label(),
                            )
                            .on_hover_text(ui_text::tr!(
                                "case_setup_wizard.change_the_case_to",
                                label = family.label()
                            ))
                            .clicked()
                                && family != current
                            {
                                picked = Some(family);
                            }
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.pick_another_solver_family_to_see"
                    ))
                    .labelled_by(label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "case.change_family");
            });
            if let Some(to) = picked {
                self.family_change = Some(self.wizard.family_change_preview(
                    to,
                    self.chord_m,
                    self.length_unit,
                ));
            }
            return;
        };
        let mut apply = false;
        let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
        ui.group(|ui| {
            ui.strong(ui_text::tr!(
                "case_setup_wizard.change_the_solver_family_from_to",
                label = change.from.label(),
                label2 = change.to.label()
            ));
            ui.label(ui_text::tr!(
                "case_setup_wizard.settings_of_the_old_family_that"
            ));
            let list = |ui: &mut egui::Ui, title: &str, rows: Vec<String>| {
                ui.label(format!("{title} ({}):", rows.len()));
                if rows.is_empty() {
                    ui.label(ui_text::tr!("case_setup_wizard.none"));
                }
                for row in rows {
                    ui.label(format!("  {row}"));
                }
            };
            list(
                ui,
                ui_text::tr!("case_setup_wizard.settings_removed"),
                change.removed.clone(),
            );
            list(
                ui,
                ui_text::tr!("case_setup_wizard.settings_added"),
                change
                    .added
                    .iter()
                    .map(|(n, v)| ui_text::tr!("case_setup_wizard.starts_at", n = n, v = v))
                    .collect(),
            );
            list(
                ui,
                ui_text::tr!("case_setup_wizard.settings_whose_value_changes"),
                change
                    .changed
                    .iter()
                    .map(|(n, old, new)| format!("{n}: {old} -> {new}"))
                    .collect(),
            );
            if change.files_known {
                list(
                    ui,
                    ui_text::tr!("case_setup_wizard.case_files_removed"),
                    change.files_removed.clone(),
                );
                list(
                    ui,
                    ui_text::tr!("case_setup_wizard.case_files_added"),
                    change.files_added.clone(),
                );
            } else {
                ui.label(ui_text::tr!(
                    "case_setup_wizard.case_files_listed_once_the_case"
                ));
            }
            ui.horizontal(|ui| {
                let cancel_button = ui
                    .button(ui_text::tr!("case_setup_wizard.cancel"))
                    .on_hover_text(ui_text::tr!("case_setup_wizard.keep_the_case_as_it_is"));
                if !ui.memory(|m| m.has_focus(cancel_button.id)) && !self.family_change_focused {
                    cancel_button.request_focus();
                    self.family_change_focused = true;
                }
                cancel |= cancel_button.clicked();
                apply = ui
                    .button(ui_text::tr!("case_setup_wizard.apply_change"))
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.change_the_solver_family_and_add"
                    ))
                    .clicked();
            });
        });
        if apply {
            self.wizard.apply_family_change(change.to, self.chord_m);
            self.family_change = None;
            self.family_change_focused = false;
            self.commit_requested = true;
        } else if cancel {
            self.family_change = None;
            self.family_change_focused = false;
        }
    }

    /// The role control's egui id for the named patch row, as last rendered.
    pub fn patch_role_control_id(&self, patch_name: &str) -> Option<egui::Id> {
        self.patch_role_ids
            .iter()
            .find(|(name, _)| name == patch_name)
            .map(|(_, id)| *id)
    }

    /// The whole S-03 body for its current state — what `gui.rs` renders in the tab.
    /// `case_dir` is the meshed case the wizard completes; `geometry` the named patches.
    /// `chord_m` is the geometry chord in metres, if known (declared length-scale default).
    pub fn render_screen(
        &mut self,
        ui: &mut egui::Ui,
        case_dir: &Path,
        geometry: &PatchSet,
        chord_m: Option<f64>,
    ) {
        match self.state {
            ScreenState::Empty => {
                let physics = self.wizard.physics.get_or_insert(DEFAULT_PHYSICS);
                crate::widgets::shell::card(ui, None, |ui| {
                    render_physics_wizard(ui, physics, &mut self.help)
                });
                ui.add_space(8.0);
                let choice = *physics;
                let chosen = crate::widgets::shell::card(ui, None, |ui| {
                    Self::render_empty_state(ui, choice)
                });
                if let Some(family) = chosen {
                    match mesh_patches(case_dir, geometry) {
                        Ok(patches) => {
                            self.chord_m = chord_m;
                            self.start_with_geometry(family, &patches, geometry);
                        }
                        Err(message) => {
                            tracing::error!("case setup: {message}");
                            self.error_messages = vec![message];
                            self.state = ScreenState::Error;
                        }
                    }
                }
            }
            ScreenState::Error => self.render_error_state(ui),
            ScreenState::Populated => {
                // A project file from before Epic KkBQccl kept lRef/Aref in metres: convert them
                // once into the project's unit (a no-op afterwards).
                if let Some(unit) = self.length_unit {
                    self.wizard.migrate_legacy_reference_units(unit);
                }
                if self.solved {
                    ui.label(ui_text::tr!(
                        "case_setup_wizard.case_written_no_manual_dictionary_edit"
                    ));
                    // The written case stays as it is until Solve is pressed again.
                    if ui
                        .button(ui_text::tr!("case_setup_wizard.edit_setup"))
                        .on_hover_text(ui_text::tr!("case_setup_wizard.edit_setup_hover"))
                        .clicked()
                    {
                        self.solved = false;
                        self.step_index = STEPS.len() - 1;
                        self.show_step_errors = false;
                    }
                    return;
                }
                if self.committed_values.is_none() {
                    self.rebaseline_history();
                }
                let solve = self.render_populated_state(ui);
                if self.commit_requested || solve {
                    self.commit_edits();
                }
                if solve {
                    // Destructive actions: files changed outside ORION are never
                    // overwritten without an explicit yes.
                    let edited = self
                        .files_as_written
                        .as_ref()
                        .map(|w| w.changed_on_disk(case_dir))
                        .unwrap_or_default();
                    if edited.is_empty() {
                        self.write_solved_case(case_dir);
                    } else {
                        self.overwrite_confirm = Some(edited);
                        self.overwrite_needs_initial_focus = true;
                    }
                }
            }
        }
    }

    /// Writes the case from the wizard (Solve): on success the case is solved; on failure the
    /// Error state names each problem.
    pub fn write_solved_case(&mut self, case_dir: &Path) {
        match case_writer::dict_writer::write_case(case_dir, &self.wizard, self.length_unit) {
            Ok(()) => {
                tracing::info!("case setup: case written");
                self.solved = true;
                self.written_stamp = Some(crate::case_files::setup_stamp(case_dir));
            }
            Err(errors) => {
                for error in &errors {
                    tracing::error!("case setup: {}", error.message);
                }
                self.error_messages = errors.into_iter().map(|e| e.message).collect();
                self.state = ScreenState::Error;
            }
        }
    }

    /// Keyboard & focus: the overwrite confirmation is modal.
    pub fn modal_open(&self) -> bool {
        self.overwrite_confirm.is_some()
    }

    /// Call before the frame runs (`eframe::App::raw_input_hook`).
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.modal_open() {
            self.overwrite_focus.filter_input(raw_input);
        }
    }

    /// UX Baseline "Destructive actions": "Overwrite edited case files?" names the files
    /// edited outside ORION. "Cancel" (the safe option) takes initial focus and Escape
    /// triggers it, leaving every file as it is; only "Overwrite" writes the case.
    pub fn render_overwrite_confirm(&mut self, ctx: &egui::Context, case_dir: &Path) {
        let Some(files) = self.overwrite_confirm.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.overwrite_confirm = None;
            return;
        }
        crate::widgets::modal::backdrop(ctx, "case_overwrite_backdrop");
        let mut cancel = None;
        let mut overwrite = None;
        crate::widgets::modal::dialog_window(OVERWRITE_DIALOG_TITLE.get()).show(ctx, |ui| {
            ui.label(ui_text::tr!(
                "case_setup_wizard.changed_outside_orion_since_it_last",
                files = files.join(", "),
                else_value = if files.len() == 1 { "it" } else { "them" }
            ));
            ui.horizontal(|ui| {
                cancel = Some(
                    ui.button(ui_text::tr!("case_setup_wizard.cancel"))
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.keep_the_edited_files_and_do"
                        )),
                );
                overwrite = Some(
                    ui.button(ui_text::tr!("case_setup_wizard.overwrite"))
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.write_orion_s_settings_over_the"
                        )),
                );
            });
        });
        let (Some(cancel), Some(overwrite)) = (cancel, overwrite) else {
            return;
        };
        if self.overwrite_needs_initial_focus {
            cancel.request_focus();
            self.overwrite_needs_initial_focus = false;
        }
        self.overwrite_focus.cycle(ctx, &[cancel.id, overwrite.id]);
        if cancel.clicked() {
            self.overwrite_confirm = None;
        } else if overwrite.clicked() {
            self.overwrite_confirm = None;
            tracing::info!("case setup: overwriting {} edited file(s)", files.len());
            self.write_solved_case(case_dir);
        }
    }

    /// The Error state: what went wrong and what to do next, then Retry.
    fn render_error_state(&mut self, ui: &mut egui::Ui) {
        ui.colored_label(
            ui.visuals().error_fg_color,
            ui_text::tr!("case_setup_wizard.could_not_set_up_the_case"),
        );
        for message in &self.error_messages {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        if ui
            .button(ui_text::tr!("case_setup_wizard.retry"))
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.clear_these_messages_and_check_the"
            ))
            .clicked()
        {
            self.error_messages.clear();
            self.state = if self.wizard.solver_family.is_some() {
                ScreenState::Populated
            } else {
                ScreenState::Empty
            };
        }
    }

    /// TOR-03-gpGbgWg: the Empty state's text and family selector. Choosing a family in the
    /// selector is what starts the wizard — nothing is pre-chosen.
    pub fn render_empty_state(
        ui: &mut egui::Ui,
        physics: case_writer::physics::PhysicsChoice,
    ) -> Option<SolverFamily> {
        // UIX-03: only the families the Physics answers call for are offered, so no control of
        // another family can appear.
        let families = SolverFamily::fitting(physics);
        if families.is_empty() {
            ui.label(no_family_message(physics));
            return None;
        }
        ui.label(ui_text::tr!(
            "case_setup_wizard.choose_a_solver_family_to_begin"
        ));
        let mut chosen = None;
        let label = ui.label(ui_text::tr!("case_setup_wizard.solver_family"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_source("case_setup_solver_family")
                .selected_text(ui_text::tr!("case_setup_wizard.select_a_solver_family"))
                .show_ui(ui, |ui| {
                    for family in &families {
                        if crate::widgets::selectable::selectable_label(ui, false, family.label())
                            .on_hover_text(ui_text::tr!(
                                "case_setup_wizard.set_the_case_up_for",
                                label = family.label()
                            ))
                            .clicked()
                        {
                            chosen = Some(*family);
                        }
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "case_setup_wizard.the_solver_family_the_case_is"
                ))
                .labelled_by(label.id);
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "case.solver_family");
        });
        chosen
    }

    /// TOR-03-gpGbgWg: starts the wizard once a family is chosen, seeding one role-assignment
    /// row per boundary patch of the mesh.
    pub fn start(&mut self, family: SolverFamily, patches: &[MeshPatch]) {
        self.wizard.solver_family = Some(family);
        self.wizard.seed_patch_roles(patches);
        // GEO-08: the domain box's own faces start with the role their position implies (inlet
        // upstream, outlet downstream, freestream on the sides); the user can change each.
        for row in &mut self.wizard.patch_roles {
            use meshing::case_writer::DomainFaceKind;
            match meshing::case_writer::domain_patch_kind(&row.patch_name) {
                Some(DomainFaceKind::Inlet) => row.role = Some(PatchRole::Inlet),
                Some(DomainFaceKind::Outlet) => row.role = Some(PatchRole::Outlet),
                Some(DomainFaceKind::Side) => row.role = Some(PatchRole::Freestream),
                // The mesh fixes a symmetry plane's boundary condition itself.
                Some(DomainFaceKind::Symmetry) | None => {}
            }
        }
        // TOR-03-IKDRVS2: declared, visible defaults (never inlet velocity/intensity).
        self.wizard.prefill_declared_defaults(self.chord_m);
        self.step_index = 0;
        self.show_step_errors = false;
        self.needs_focus = false;
        self.solved = false;
        self.state = ScreenState::Populated;
        // The seeded roles and declared defaults are the starting point, not user edits.
        self.rebaseline_history();
    }

    /// GEO-08: `start`, then each geometry patch begins with the role its type on the Geometry
    /// Workspace implies (a symmetry patch is a constraint patch and takes no role). The user
    /// can change each; the seeded roles are the starting point, not edits.
    pub fn start_with_geometry(
        &mut self,
        family: SolverFamily,
        patches: &[MeshPatch],
        geometry: &PatchSet,
    ) {
        self.start(family, patches);
        for row in &mut self.wizard.patch_roles {
            let Some(patch) = geometry
                .patches
                .iter()
                .find(|p| p.name.trim() == row.patch_name)
            else {
                continue;
            };
            row.role = match patch.kind {
                geometry::patch::PatchKind::Wall => Some(PatchRole::Wall),
                geometry::patch::PatchKind::Inlet => Some(PatchRole::Inlet),
                geometry::patch::PatchKind::Outlet => Some(PatchRole::Outlet),
                geometry::patch::PatchKind::Symmetry => row.role,
            };
        }
        self.rebaseline_history();
    }

    /// Takes the current values as the committed baseline without recording anything — after
    /// the wizard starts, a project load/recovery, or a History & Trust rebuild (which records
    /// its own suppression/restoration entry).
    pub fn rebaseline_history(&mut self) {
        self.committed_values = Some(self.wizard.history_field_values());
        self.commit_requested = false;
    }

    /// TOR-06-euXu5ZG: records one field-edit entry (field, old, new, timestamp) per field whose
    /// value differs from the last committed baseline, in on-screen order, then re-baselines.
    /// A patch-role edit defines that patch (`patch_created`); an inflow value edit references
    /// the patch it is applied to (`patch_referenced`), so suppressing the role assignment it
    /// depends on is detected (TOR-06-XJQfbcf). Called on edit completion, never per keystroke.
    pub fn commit_edits(&mut self) {
        self.commit_requested = false;
        let current = self.wizard.history_field_values();
        let Some(baseline) = self.committed_values.replace(current.clone()) else {
            return;
        };
        let inflow_patch = self.wizard.inflow_patch().map(str::to_string);
        for (field, new_value) in current {
            let old_value = match baseline.iter().find(|(f, _)| *f == field) {
                Some((_, old)) => old.clone(),
                // A patch the baseline did not have starts unassigned (how rows are seeded).
                None if field.starts_with("Patch role (") => UNASSIGNED_ROLE.to_string(),
                // PHY-14: a new patch's condition types start at the role default.
                None if field.contains(" condition (") => {
                    case_writer::wizard_state::DEFAULT_CONDITION.to_string()
                }
                None => String::new(),
            };
            if old_value == new_value {
                continue;
            }
            let mut entry = ChangeEntry::field_edit(field.clone(), old_value, new_value);
            if let Some(patch) = field
                .strip_prefix("Patch role (")
                .and_then(|rest| rest.strip_suffix(')'))
            {
                entry.patch_created = Some(patch.to_string());
            } else if depends_on_inflow_patch(&field) {
                entry.patch_referenced = inflow_patch.clone();
            }
            self.pending_history.push(entry);
        }
        // PHY-22: a reverted raw edit drops its field; record it going back to generated.
        for (field, old_value) in baseline {
            if field.starts_with(case_writer::wizard_state::RAW_EDIT_FIELD_PREFIX)
                && !self
                    .committed_values
                    .as_ref()
                    .is_some_and(|c| c.iter().any(|(f, _)| *f == field))
            {
                self.pending_history.push(ChangeEntry::field_edit(
                    field,
                    old_value,
                    case_writer::wizard_state::RAW_EDIT_REVERTED.to_string(),
                ));
            }
        }
    }

    /// The committed edits not yet written to the change history, oldest first — empty until
    /// a new edit is committed (so edits whose write failed are retried with the next edit,
    /// not on every frame).
    pub fn take_pending_history(&mut self) -> Vec<ChangeEntry> {
        if self.pending_history.is_empty() {
            return Vec::new();
        }
        let mut entries = std::mem::take(&mut self.unsaved_history);
        entries.append(&mut self.pending_history);
        entries
    }

    /// Issue #149: every edit still waiting to be written — the committed ones and those whose
    /// earlier write failed — for a project switch, which must write them to the project they
    /// belong to or refuse (`take_pending_history` leaves failed ones for the next commit).
    pub fn take_all_history(&mut self) -> Vec<ChangeEntry> {
        let mut entries = std::mem::take(&mut self.unsaved_history);
        entries.append(&mut self.pending_history);
        entries
    }

    /// Puts edits whose write failed back, ahead of whatever is committed next.
    pub fn requeue_pending_history(&mut self, entries: Vec<ChangeEntry>) {
        self.unsaved_history = entries;
    }

    /// INT-06: the Export/Import setup buttons and the last one's note.
    pub fn render_setup_file_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .button(SETUP_EXPORT_LABEL)
                .on_hover_text(ui_text::tr!(
                    "case_setup_wizard.save_every_case_setup_input_as"
                ))
                .clicked()
            {
                self.setup_export_request = true;
            }
            let can_import = self.state == ScreenState::Populated;
            let import = crate::widgets::skippable::add_enabled_skippable(
                ui,
                can_import,
                egui::Button::new(SETUP_IMPORT_LABEL),
            )
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.read_every_case_setup_input_from"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "case_setup_wizard.start_case_setup_first_then_import"
            ));
            if import.clicked() {
                self.setup_import_request = true;
            }
            let design_point = crate::widgets::skippable::add_enabled_skippable(
                ui,
                can_import,
                egui::Button::new(DESIGN_POINT_IMPORT_LABEL),
            )
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.fill_the_reference_area_chord_moment"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "case_setup_wizard.start_case_setup_first_then_import_2"
            ));
            if design_point.clicked() {
                self.design_point_request = true;
            }
        });
        match &self.setup_note {
            Some(Ok(note)) => {
                ui.label(note.as_str());
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            }
            None => {}
        }
        match &self.design_point_note {
            Some(Ok(lines)) => {
                for line in lines {
                    ui.label(line.as_str());
                }
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            }
            None => {}
        }
    }

    /// ORN-C-002 / ORN-C-004: fills Case Setup from the design-point file at `path`. Each value
    /// set is listed with the file key it came from, and the change history keeps that source as
    /// the edit's justification. A written case goes back to the wizard for review.
    pub fn import_design_point_from(&mut self, path: &Path) {
        use case_writer::design_point;
        let name = file_name_of(path);
        if self.state != ScreenState::Populated {
            self.design_point_note = Some(Err(ui_text::tr!(
                "case_setup_wizard.generate_the_mesh_first_then_import"
            )
            .to_string()));
            return;
        }
        let parsed = std::fs::read_to_string(path)
            .map_err(|e| {
                ui_text::tr!(
                    "case_setup_wizard.could_not_read_choose_a_file",
                    name = name,
                    e = e
                )
            })
            .and_then(|text| {
                design_point::parse(&text).map_err(|e| {
                    ui_text::tr!(
                        "case_setup_wizard.could_not_import_choose_a_file",
                        name = name,
                        e = e,
                        design_point = design_point::SCHEMA
                    )
                })
            });
        let dp = match parsed {
            Ok(dp) => dp,
            Err(e) => {
                self.design_point_note = Some(Err(e));
                return;
            }
        };
        let mut wizard = self.wizard.clone();
        let applied = match design_point::apply(&dp, &mut wizard, self.length_unit, &name) {
            Ok(a) => a,
            Err(e) => {
                self.design_point_note = Some(Err(ui_text::tr!(
                    "case_setup_wizard.could_not_import",
                    name = name,
                    e = e
                )));
                return;
            }
        };
        if self.committed_values.is_none() {
            self.rebaseline_history();
        }
        self.wizard = wizard;
        let first_new = self.pending_history.len();
        self.commit_edits();
        for entry in &mut self.pending_history[first_new..] {
            let Some(field) = entry.field.as_deref() else {
                continue;
            };
            let source = applied.values.iter().find(|v| {
                case_writer::wizard_state::HISTORY_FIELDS
                    .iter()
                    .any(|(id, n)| *id == v.id && *n == field)
            });
            entry.justification = Some(match source {
                Some(v) => ui_text::tr!("case_setup_wizard.imported_from", source = v.source),
                None => ui_text::tr!("case_setup_wizard.imported_with_design_point", name = name),
            });
        }
        if self.solved {
            self.solved = false;
            self.step_index = 0;
            self.show_step_errors = false;
        }
        let producer = &dp.producer;
        let mut lines = vec![ui_text::tr!(
            "case_setup_wizard.imported_from_review_the_setup_then",
            name = name,
            tool = producer.tool.trim(),
            v = producer
                .tool_version
                .as_deref()
                .map(|v| format!(" {v}"))
                .unwrap_or_default(),
            p = producer
                .project_name
                .as_deref()
                .map(|p| ui_text::tr!("case_setup_wizard.project", p = p))
                .unwrap_or_default()
        )];
        for v in &applied.values {
            lines.push(ui_text::tr!(
                "case_setup_wizard.from",
                field = v.field,
                value = v.value,
                source = v.source
            ));
        }
        if !applied.shown_only.is_empty() {
            lines.push(ui_text::tr!(
                "case_setup_wizard.also_in_the_file_not_a",
                shown_only = applied.shown_only.join(", ")
            ));
        }
        if let Some(g) = &dp.geometry {
            if let Ok(t) = design_point::geometry_transform(g) {
                let unit_differs = self.length_unit.is_some_and(|u| u != t.length_unit);
                if !t.is_identity_rotation() || unit_differs {
                    lines.push(ui_text::tr!(
                        "case_setup_wizard.the_file_s_geometry_is_in",
                        label = t.length_unit.label(),
                        axes_x = g.axes.x,
                        axes_y = g.axes.y,
                        axes_z = g.axes.z
                    ));
                }
            }
        }
        self.design_point_note = Some(Ok(lines));
    }

    /// ADV-34: the Chemistry section of a reacting case: what is in use, and the buttons that
    /// import a mechanism (OpenFOAM files or CHEMKIN), use the reference flame's, or go back to
    /// the built-in one. The import itself is done by the app (it asks for the files).
    fn render_chemistry(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(CHEMISTRY_HEADING)
            .default_open(true)
            .show_remembered(ui, "case_setup/chemistry", |ui| {
                match &self.wizard.imported_chemistry {
                    Some(c) => {
                        ui.label(c.summary());
                        let candidates: Vec<String> =
                            c.fuel_candidates().iter().map(|s| s.to_string()).collect();
                        let mut fuel = c.fuel.clone();
                        egui::ComboBox::from_label(ui_text::tr!("case_setup_wizard.fuel_species"))
                            .selected_text(fuel.as_str())
                            .show_ui(ui, |ui| {
                                for name in &candidates {
                                    crate::widgets::selectable::selectable_value(
                                        ui,
                                        &mut fuel,
                                        name.clone(),
                                        name,
                                    )
                                    .on_hover_text(
                                        ui_text::tr!(
                                            "case_setup_wizard.burn_as_the_fuel",
                                            name = name
                                        ),
                                    );
                                }
                            })
                            .response
                            .on_hover_text(ui_text::tr!(
                                "case_setup_wizard.the_species_in_the_mechanism_that"
                            ));
                        if fuel != c.fuel {
                            let mut changed = c.clone();
                            changed.fuel = fuel;
                            self.set_chemistry(
                                Some(changed),
                                ui_text::tr!("case_setup_wizard.fuel_species_changed"),
                            );
                        }
                    }
                    None => {
                        ui.label(CHEMISTRY_BUILTIN_TEXT);
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(CHEMISTRY_IMPORT_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.choose_a_reactions_file_and_its"
                        ))
                        .clicked()
                    {
                        self.chemistry_request = Some(ChemistryRequest::OpenFoamFiles);
                    }
                    if ui
                        .button(CHEMISTRY_CHEMKIN_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.convert_a_chemkin_mechanism_with"
                        ))
                        .clicked()
                    {
                        self.chemistry_request = Some(ChemistryRequest::Chemkin);
                    }
                    if ui
                        .button(CHEMISTRY_REFERENCE_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.one_step_methane_tuned_to_a"
                        ))
                        .clicked()
                    {
                        self.set_chemistry(
                            Some(case_writer::chemistry_import::reference_flame()),
                            ui_text::tr!("case_setup_wizard.reference_flame_chemistry"),
                        );
                    }
                    let imported = self.wizard.imported_chemistry.is_some();
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        imported,
                        egui::Button::new(CHEMISTRY_BUILTIN_LABEL),
                    )
                    .on_hover_text(ui_text::tr!("case_setup_wizard.go_back_to_the_built_in"))
                    .on_disabled_hover_text(ui_text::tr!(
                        "case_setup_wizard.the_built_in_chemistry_is_already"
                    ))
                    .clicked()
                    {
                        self.set_chemistry(
                            None,
                            ui_text::tr!("case_setup_wizard.built_in_chemistry"),
                        );
                    }
                });
                match &self.chemistry_note {
                    Some(Ok(note)) => {
                        ui.label(note.as_str());
                    }
                    Some(Err(e)) => {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    None => {}
                }
            });
    }

    /// ADV-34: makes `chemistry` (or the built-in one, for `None`) the case's chemistry, records
    /// the change in the change history and sends a written case back to Solve.
    pub fn set_chemistry(
        &mut self,
        chemistry: Option<case_writer::chemistry_import::ImportedChemistry>,
        source: &str,
    ) {
        let describe = |c: &Option<case_writer::chemistry_import::ImportedChemistry>| {
            c.as_ref()
                .map_or_else(|| "built-in".to_string(), |c| c.summary())
        };
        let (old, new) = (
            describe(&self.wizard.imported_chemistry),
            describe(&chemistry),
        );
        if old == new && self.wizard.imported_chemistry == chemistry {
            return;
        }
        if self.committed_values.is_none() {
            self.rebaseline_history();
        }
        self.wizard.imported_chemistry = chemistry;
        // not-ui-text: change history field name
        let mut entry = ChangeEntry::field_edit("Chemistry".to_string(), old, new.clone());
        entry.justification = Some(ui_text::tr!("case_setup_wizard.chemistry", source = source));
        self.pending_history.push(entry);
        if self.solved {
            self.solved = false;
            self.show_step_errors = false;
        }
        self.chemistry_note = Some(Ok(ui_text::tr!(
            "case_setup_wizard.chemistry_changed_press_solve_to_write",
            source = source
        )));
    }

    /// ADV-34: imports the OpenFOAM `reactions` and thermo files at the two paths, checking them
    /// first; a failure leaves the case's chemistry as it was and says what to fix.
    pub fn import_chemistry_from(&mut self, reactions: &Path, thermo: &Path) {
        let read = |path: &Path| {
            std::fs::read_to_string(path).map_err(|e| {
                ui_text::tr!(
                    "case_setup_wizard.could_not_read_choose_a_file_2",
                    path = file_name_of(path),
                    e = e
                )
            })
        };
        let result = read(reactions).and_then(|r| {
            let t = read(thermo)?;
            case_writer::chemistry_import::import_chemistry(&r, &t).map_err(|e| {
                ui_text::tr!(
                    "case_setup_wizard.could_not_import_and",
                    reactions = file_name_of(reactions),
                    thermo = file_name_of(thermo),
                    e = e
                )
            })
        });
        self.apply_chemistry_import(result, &file_name_of(reactions));
    }

    /// ADV-34: the result of an import (OpenFOAM files or CHEMKIN) reaches the case, or its
    /// error reaches the screen.
    pub fn apply_chemistry_import(
        &mut self,
        result: Result<case_writer::chemistry_import::ImportedChemistry, String>,
        source: &str,
    ) {
        match result {
            Ok(chemistry) => self.set_chemistry(
                Some(chemistry),
                &ui_text::tr!("case_setup_wizard.imported_from_2", source = source),
            ),
            Err(e) => self.chemistry_note = Some(Err(e)),
        }
    }

    /// INT-06: writes the setup to `path` as text, with a note saying what happened.
    pub fn export_setup_to(&mut self, path: &Path) {
        let name = file_name_of(path);
        self.setup_note = Some(
            crate::setup_file::to_text(&self.wizard)
                .and_then(|text| {
                    project_store::atomic_write::atomic_write(path, text.as_bytes()).map_err(|e| {
                        ui_text::tr!("case_setup_wizard.could_not_be_written", name = name, e = e)
                    })
                })
                .map(|()| ui_text::tr!("case_setup_wizard.exported_the_case_setup_to", name = name))
                .map_err(|e| {
                    ui_text::tr!("case_setup_wizard.could_not_export_the_case_setup", e = e)
                }),
        );
    }

    /// INT-06: replaces the setup with the one in `path` (patch roles only for this mesh's
    /// patches), recording each changed setting in the change history. A written case goes
    /// back to the wizard so the imported setup is reviewed and written with Solve.
    pub fn import_setup_from(&mut self, path: &Path) {
        let name = file_name_of(path);
        if self.state != ScreenState::Populated {
            self.setup_note = Some(Err(ui_text::tr!(
                "case_setup_wizard.generate_the_mesh_first_then_import_2"
            )
            .to_string()));
            return;
        }
        let imported = std::fs::read_to_string(path)
            .map_err(|e| {
                ui_text::tr!(
                    "case_setup_wizard.could_not_read_choose_a_file",
                    name = name,
                    e = e
                )
            })
            .and_then(|text| {
                crate::setup_file::from_text(&text).map_err(|e| {
                    ui_text::tr!(
                        "case_setup_wizard.could_not_import_choose_a_file_2",
                        name = name,
                        e = e,
                        trim_end_matches = SETUP_EXPORT_LABEL.trim_end_matches('…')
                    )
                })
            });
        let imported = match imported {
            Ok(w) => w,
            Err(e) => {
                self.setup_note = Some(Err(e));
                return;
            }
        };
        if self.committed_values.is_none() {
            self.rebaseline_history();
        }
        let (merged, missing) = crate::setup_file::merge_into_current(&self.wizard, imported);
        let changed = self.wizard != merged;
        self.wizard = merged;
        self.commit_edits();
        if self.solved {
            self.solved = false;
            self.step_index = 0;
            self.show_step_errors = false;
        }
        let mut note = if !changed {
            ui_text::tr!(
                "case_setup_wizard.imported_it_matches_the_current_setup",
                name = name
            )
        } else {
            ui_text::tr!(
                "case_setup_wizard.imported_review_the_setup_then_press",
                name = name
            )
        };
        if !missing.is_empty() {
            note.push_str(&ui_text::tr!(
                "case_setup_wizard.this_mesh_has_no_patch_named",
                missing = missing.join(", "),
                else_value = if missing.len() == 1 { "its" } else { "their" },
                tr = if missing.len() == 1 {
                    ui_text::tr!("case_setup_wizard.was")
                } else {
                    ui_text::tr!("case_setup_wizard.s_were")
                }
            ));
        }
        self.setup_note = Some(Ok(note));
    }

    /// TOR-06-iTPXv3J: the wizard state a History & Trust rebuild would produce — every changed
    /// field set to its rebuilt value — without changing anything. All-or-nothing: any
    /// Case Setup field that cannot take its value is an error naming it. A field no Case Setup
    /// control owns is not this screen's to rebuild and is left out (logged).
    pub fn rebuilt_wizard(&self, changes: &[FieldChange]) -> Result<WizardState, String> {
        let mut wizard = self.wizard.clone();
        for change in changes {
            let Some(value) = &change.after else {
                if wizard.apply_history_field(&change.field, "")? {
                    return Err(ui_text::tr!(
                        "case_setup_wizard.would_have_no_recorded_value_after",
                        field = change.field
                    ));
                }
                continue;
            };
            match wizard.apply_history_field(&change.field, value) {
                Ok(true) => {}
                Ok(false) => tracing::warn!(
                    "change history: '{}' is not a Case Setup field; nothing to rebuild for it",
                    change.field
                ),
                Err(problem) => return Err(format!("{}: {problem}", change.field)),
            }
        }
        Ok(wizard)
    }

    /// TOR-06-iTPXv3J: applies a rebuilt wizard state (from `rebuilt_wizard`) to the live case
    /// setup without recording it as new field edits (the suppression/restoration entry is the
    /// record). If the case had already been written, its dictionaries are rewritten from the
    /// rebuilt values so the next run uses them; if those values no longer validate, the case
    /// is marked unwritten and the wizard reopens on its first step, so the user completes it
    /// again instead of running a case that disagrees with its history.
    pub fn apply_rebuilt_wizard(&mut self, wizard: WizardState, case_dir: &Path) -> CaseRebuild {
        self.wizard = wizard;
        self.rebaseline_history();
        if !self.solved {
            return CaseRebuild::WizardUpdated;
        }
        if let Some(first) = self.wizard.all_errors(self.length_unit).into_iter().next() {
            self.solved = false;
            self.step_index = 0;
            self.show_step_errors = false;
            return CaseRebuild::NeedsSetup(first.message);
        }
        match case_writer::dict_writer::write_case(case_dir, &self.wizard, self.length_unit) {
            Ok(()) => {
                tracing::info!("case setup: case rewritten from the rebuilt change history");
                self.written_stamp = Some(crate::case_files::setup_stamp(case_dir));
                CaseRebuild::CaseRewritten
            }
            Err(errors) => {
                self.solved = false;
                self.step_index = 0;
                CaseRebuild::NeedsSetup(
                    errors
                        .into_iter()
                        .next()
                        .map(|e| e.message)
                        .unwrap_or_else(|| {
                            ui_text::tr!("case_setup_wizard.the_case_could_not_be_written")
                                .to_string()
                        }),
                )
            }
        }
    }

    /// The error to show next to `location`, if any: always for text the user typed, and for
    /// a still-empty required field only after a blocked "Next".
    fn visible_error<'a>(
        &self,
        errors: &'a [FieldError],
        location: &ErrorLocation,
        typed: bool,
    ) -> Option<&'a str> {
        let shown = errors
            .iter()
            .find(|e| &e.location == location)
            .filter(|_| self.show_step_errors || typed)
            .map(|e| e.message.as_str());
        let mut slots = self.error_slots.borrow_mut();
        match shown {
            Some(_) if !slots.contains(location) => slots.push(location.clone()),
            None if slots.contains(location) => return Some(""),
            _ => {}
        }
        shown
    }

    /// `true` once (then cleared) if `location` is the step's first invalid field and a blocked
    /// "Next" asked for focus.
    fn take_focus(&mut self, errors: &[FieldError], location: &ErrorLocation) -> bool {
        let first = errors.first().map(|e| &e.location);
        if self.needs_focus && first == Some(location) {
            self.needs_focus = false;
            return true;
        }
        false
    }

    /// TOR-03-uvQrkP0 / PHY-14: one row per mesh patch — name, role control (labelled by the name), and
    /// that row's validation error beside it.
    fn render_patch_roles_step(&mut self, ui: &mut egui::Ui) {
        let errors = WizardStep::PatchRoles.errors(&self.wizard, self.length_unit);
        let mut ids = Vec::new();
        let rows: Vec<(String, Option<String>)> = self
            .wizard
            .patch_roles
            .iter()
            .map(|p| {
                (
                    p.patch_name.clone(),
                    p.constraint_type().map(str::to_string),
                )
            })
            .collect();
        egui::Grid::new("case_setup_patch_roles").show(ui, |ui| {
            ui.label(ui_text::tr!("case_setup_wizard.patch"));
            ui.horizontal(|ui| {
                ui.label(ui_text::tr!("case_setup_wizard.role"));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "case.patch_role");
            });
            // PHY-14: the condition type per field, from the types valid for that field.
            for field in BoundaryField::ALL {
                ui.label(field.label());
            }
            ui.end_row();
            for (index, (name, constraint)) in rows.iter().enumerate() {
                let location = ErrorLocation::Patch(name.clone());
                let name_label = ui.label(name);
                if let Some(constraint) = constraint {
                    ui.label(ui_text::tr!(
                        "case_setup_wizard.set_by_the_mesh",
                        constraint = constraint
                    ));
                    for _ in BoundaryField::ALL {
                        ui.label(constraint.as_str());
                    }
                } else {
                    let assignment = &mut self.wizard.patch_roles[index];
                    let mut selected = false;
                    let response = egui::ComboBox::from_id_source(("patch_role", name))
                        .selected_text(assignment.role.map(|r| r.label()).unwrap_or("—"))
                        .show_ui(ui, |ui| {
                            for role in PatchRole::ALL {
                                selected |= crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut assignment.role,
                                    Some(role),
                                    role.label(),
                                )
                                .on_hover_text(crate::option_hints::patch_role(role))
                                .changed();
                            }
                        })
                        .response
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.what_the_patch_is_inlet_outlet",
                            name = name
                        ))
                        .labelled_by(name_label.id);
                    self.commit_requested |= selected;
                    ids.push((name.clone(), response.id));
                    if self.take_focus(&errors, &location) {
                        response.request_focus();
                        response.scroll_to_me(Some(egui::Align::Center));
                    }
                    let family = self
                        .wizard
                        .solver_family
                        .unwrap_or(SolverFamily::SteadyIncompressibleRans);
                    for field in BoundaryField::ALL {
                        self.commit_requested |= render_condition_choice(
                            ui,
                            &mut self.wizard.patch_roles[index],
                            field,
                            family,
                        );
                    }
                }
                match self.visible_error(&errors, &location, false) {
                    Some(message) => {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                    None => {
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
        self.patch_role_ids = ids;
    }

    /// TOR-03-tJKl1WO: the inflow and fluid values, each required, with inline errors.
    /// PHY-09: heat-transfer and free-surface options show only for the chosen physics.
    fn render_boundary_conditions_step(&mut self, ui: &mut egui::Ui) {
        self.render_unit_system_switch(ui);
        let errors = WizardStep::BoundaryConditions.errors(&self.wizard, self.length_unit);
        let unit = |id| self.wizard.unit_of(id).unwrap_or("");
        let fields = [
            (
                FieldId::InletVelocity,
                ui_text::tr!(
                    "case_setup_wizard.inlet_velocity",
                    unit = unit(FieldId::InletVelocity)
                ),
            ),
            (
                FieldId::TurbulenceIntensity,
                ui_text::tr!("case_setup_wizard.turbulence_intensity").to_string(),
            ),
            (
                FieldId::TurbulenceLengthScale,
                ui_text::tr!(
                    "case_setup_wizard.turbulence_length_scale",
                    unit = unit(FieldId::TurbulenceLengthScale)
                ),
            ),
            (
                FieldId::KinematicViscosity,
                ui_text::tr!(
                    "case_setup_wizard.kinematic_viscosity",
                    unit = unit(FieldId::KinematicViscosity)
                ),
            ),
            // PHY-16: the flow direction.
            (
                FieldId::AngleOfAttack,
                ui_text::tr!("case_setup_wizard.angle_of_attack_deg").to_string(),
            ),
            (
                FieldId::Sideslip,
                ui_text::tr!("case_setup_wizard.sideslip_angle_deg").to_string(),
            ),
        ];
        // PHY-10: a compressible family's freestream state, after the fluid's viscosity.
        let thermo = self
            .wizard
            .family()
            .is_compressible()
            .then(|| {
                [
                    (
                        FieldId::FreestreamTemperature,
                        ui_text::tr!("case_setup_wizard.freestream_temperature_k").to_string(),
                    ),
                    (
                        FieldId::FreestreamPressure,
                        ui_text::tr!(
                            "case_setup_wizard.freestream_pressure_absolute",
                            unit = unit(FieldId::FreestreamPressure)
                        ),
                    ),
                ]
            })
            .into_iter()
            .flatten();
        // A buoyant family's gravity vector and (optional) wall temperature follow.
        let buoyancy = [
            (
                self.wizard.family().uses_gravity(),
                FieldId::Gravity,
                ui_text::tr!("case_setup_wizard.gravity_m_s_2_x_y"),
            ),
            (
                self.wizard.family().is_buoyant(),
                FieldId::WallTemperature,
                ui_text::tr!("case_setup_wizard.wall_temperature_k_blank_adiabatic_walls"),
            ),
        ]
        .into_iter()
        .filter(|(shown, ..)| *shown)
        .map(|(_, id, label)| (id, label.to_string()));
        // ADV-05: the inputs of the chosen wall thermal condition follow its choice.
        let wall_thermal_fields = if self.wizard.has_wall_thermal_choice() {
            match self.wizard.wall_thermal {
                WallThermalKind::Adiabatic => Vec::new(),
                WallThermalKind::Isothermal => {
                    vec![(
                        FieldId::WallTemperature,
                        ui_text::tr!("case_setup_wizard.wall_temperature_k").to_string(),
                    )]
                }
                WallThermalKind::RadiativeEquilibrium => vec![
                    (
                        FieldId::WallEmissivity,
                        ui_text::tr!("case_setup_wizard.wall_emissivity_above_0_at_most")
                            .to_string(),
                    ),
                    (
                        FieldId::SurroundingsTemperature,
                        ui_text::tr!("case_setup_wizard.surroundings_temperature_k_what_the_wall")
                            .to_string(),
                    ),
                ],
            }
        } else {
            Vec::new()
        };
        // A reacting family's inflow mixture and starting gas temperature follow.
        let fuel_label = ui_text::tr!(
            "case_setup_wizard.fuel_mass_fraction_0_to_0",
            fuel = self
                .wizard
                .imported_chemistry
                .as_ref()
                .map_or("methane", |c| c.fuel.as_str())
        );
        let reacting = [
            (FieldId::FuelMassFraction, fuel_label.as_str()),
            (
                FieldId::IgnitionTemperature,
                ui_text::tr!("case_setup_wizard.ignition_temperature_k_gas_in_the"),
            ),
        ]
        .into_iter()
        .filter(|_| self.wizard.family().is_reacting())
        .map(|(id, label)| (id, label.to_string()));
        let fields: Vec<(FieldId, String)> = fields[..4]
            .iter()
            .cloned()
            .chain(thermo)
            .chain(buoyancy)
            .chain(wall_thermal_fields)
            .chain(reacting)
            .chain(fields[4..].iter().cloned())
            .collect();
        // A laminar family (icoFoam) has no turbulence inputs.
        let laminar = self.wizard.family().is_laminar();
        // A free-surface family (interFoam) uses water and air as they are.
        let vof = self.wizard.family().has_fixed_fluid();
        // An LES case asks for the intensity and length scale only when it uses them.
        let (uses_intensity, uses_length) = (
            self.wizard.uses_turbulence_intensity(),
            self.wizard.uses_turbulence_length_scale(),
        );
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.inflow_and_fluid"))
            .default_open(true)
            .show_remembered(ui, "case_setup/inflow", |ui| {
                if self.wizard.has_wall_thermal_choice() {
                    if let Some(kind) = labelled_choice(
                        ui,
                        WALL_THERMAL_FIELD,
                        "case_setup_wall_thermal",
                        self.wizard.wall_thermal,
                        &WallThermalKind::ALL,
                        |k| k.label().to_string(),
                        crate::option_hints::wall_thermal,
                        ui_text::tr!("case_setup_wizard.what_the_walls_do_with_heat"),
                        "case.wall_thermal",
                    ) {
                        self.wizard.wall_thermal = kind;
                        self.commit_requested = true;
                    }
                }
                for (id, label) in fields.into_iter().filter(|(id, _)| {
                    !(!uses_intensity && *id == FieldId::TurbulenceIntensity)
                        && !(!uses_length && *id == FieldId::TurbulenceLengthScale)
                        && !(vof && *id == FieldId::KinematicViscosity)
                }) {
                    let label = label.as_str();
                    let location = ErrorLocation::Field(id);
                    let focus = self.take_focus(&errors, &location);
                    let typed = !self.text_of(id).trim().is_empty();
                    let error = self
                        .visible_error(&errors, &location, typed)
                        .map(str::to_string);
                    self.commit_requested |= text_field(
                        ui,
                        label,
                        self.text_of_mut(id),
                        field_id(id),
                        error.as_deref(),
                        focus,
                        field_help(id),
                    );
                    // TOR-03-IKDRVS2: a prefilled declared default says so while it is unchanged.
                    if let Some(hint) = self.default_hint(id) {
                        ui.weak(hint);
                    }
                }

                // ADV-02: the flow needs models the perfect-gas solver does not have.
                if let Some(warning) = self.wizard.nonequilibrium_warning() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("{NONEQUILIBRIUM_PREFIX}{warning}"),
                    );
                }

                // ADV-15: a high angle of attack warns that a steady solve may not converge.
                if let Some(warning) = self.wizard.separated_flow_warning() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        ui_text::tr!(
                            "case_setup_wizard.separated_flow",
                            message = warning.message
                        ),
                    );
                    if ui
                        .button(ui_text::tr!(
                            "case_setup_wizard.use_instead",
                            v2406_application = warning.offer.v2406_application()
                        ))
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.switch_the_case_to",
                            label = warning.offer.label()
                        ))
                        .clicked()
                    {
                        self.wizard.switch_to_transient();
                        self.commit_requested = true;
                    }
                }

                // ADV-13: a compressible family below Mach 0.3 warns and offers the incompressible one.
                if let Some(warning) = self.wizard.low_mach_warning() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        ui_text::tr!(
                            "case_setup_wizard.low_mach_number",
                            message = warning.message
                        ),
                    );
                    ui.label(case_writer::wizard_state::LOW_MACH_GUIDANCE);
                    if ui
                        .button(ui_text::tr!(
                            "case_setup_wizard.use_instead",
                            v2406_application = warning.offer.v2406_application()
                        ))
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.switch_the_case_to",
                            label = warning.offer.label()
                        ))
                        .clicked()
                    {
                        self.wizard.switch_to_incompressible();
                        self.commit_requested = true;
                    }
                }
            });

        self.render_flow_calculator(ui);
        if self.wizard.family().is_reacting() {
            self.render_chemistry(ui);
        }
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.force_monitoring"))
            .default_open(true)
            .show_remembered(ui, "case_setup/force_monitoring", |ui| {
                self.render_force_monitoring(ui, &errors);
            });
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.function_objects_heading"))
            .default_open(true)
            .show_remembered(ui, "case_setup/function_objects", |ui| {
                self.render_function_objects(ui, &errors);
            });

        if laminar {
            ui.label(ui_text::tr!(
                "case_setup_wizard.laminar_flow_no_turbulence_model_is"
            ));
            return;
        }
        let des = self.wizard.family().is_des();
        // PHY-03: large-eddy simulation has a sub-grid-scale model, not a RANS one.
        if self.wizard.family().is_les() {
            self.render_les_settings(ui, &errors);
            return;
        }
        if self.wizard.family().is_des() {
            self.render_des_settings(ui, &errors);
        }
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.turbulence_model"))
            .default_open(true)
            .show_remembered(ui, "case_setup/turbulence", |ui| {
                let label = ui.label(ui_text::tr!("case_setup_wizard.turbulence_model"));
                let model = &mut self.wizard.schemes.turbulence_model;
                let mut selected = false;
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_source("case_setup_turbulence_model")
                        .selected_text(model.name())
                        .show_ui(ui, |ui| {
                            for candidate in TurbulenceModel::ALL.into_iter().filter(|m| {
                                // PHY-04: k-epsilon has no detached-eddy form.
                                !(des && *m == TurbulenceModel::KEpsilon)
                            }) {
                                selected |= crate::widgets::selectable::selectable_value(
                                    ui,
                                    model,
                                    candidate,
                                    candidate.name(),
                                )
                                .on_hover_text(crate::option_hints::turbulence_model(candidate))
                                .changed();
                            }
                        })
                        .response
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.the_turbulence_model_the_solver_uses"
                        ))
                        .labelled_by(label.id);
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "case.turbulence_model");
                });
                self.commit_requested |= selected;
                // PHY-04: a DES case built on a model that has no DES form.
                if let Some(error) = self
                    .visible_error(&errors, &ErrorLocation::TurbulenceModel, true)
                    .map(str::to_string)
                {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }

                // PHY-05: the wall treatment, with its error (k-epsilon cannot resolve the wall).
                let label = ui.label(WALL_TREATMENT_FIELD);
                let treatment = &mut self.wizard.wall_treatment;
                let mut selected = false;
                let response = ui
                    .horizontal(|ui| {
                        let r = egui::ComboBox::from_id_source("case_setup_wall_treatment")
                            .selected_text(treatment.label())
                            .show_ui(ui, |ui| {
                                for candidate in WallTreatment::ALL {
                                    selected |= crate::widgets::selectable::selectable_value(
                                        ui,
                                        treatment,
                                        candidate,
                                        candidate.label(),
                                    )
                                    .on_hover_text(crate::option_hints::wall_treatment(candidate))
                                    .changed();
                                }
                            })
                            .response
                            .on_hover_text(ui_text::tr!(
                                "case_setup_wizard.how_the_flow_is_modelled_next"
                            ))
                            .labelled_by(label.id);
                        // not-ui-text: option help id (option_help.txt, options.csv)
                        crate::option_help::button(ui, "case.wall_treatment");
                        r
                    })
                    .inner;
                self.commit_requested |= selected;
                let location = ErrorLocation::WallTreatment;
                if self.take_focus(&errors, &location) {
                    response.request_focus();
                    response.scroll_to_me(Some(egui::Align::Center));
                }
                if let Some(error) = self
                    .visible_error(&errors, &location, true)
                    .map(str::to_string)
                {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            });
    }

    /// PHY-03: the large-eddy simulation inputs: the SGS model, the filter width, the time the
    /// averaging starts (no default) and the inflow turbulence.
    fn render_les_settings(&mut self, ui: &mut egui::Ui, errors: &[FieldError]) {
        use case_writer::les::{LesDelta, SgsModel, LES_DELTA_FIELD, SGS_MODEL_FIELD};
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.large_eddy_simulation"))
            .default_open(true)
            .show_remembered(ui, "case_setup/les", |ui| {
                if let Some(model) = labelled_choice(
                    ui,
                    SGS_MODEL_FIELD,
                    "case_setup_sgs_model",
                    self.wizard.les.sgs_model,
                    &SgsModel::ALL,
                    |m| m.name().to_string(),
                    crate::option_hints::sgs_model,
                    ui_text::tr!("case_setup_wizard.the_sub_grid_scale_model_how"),
                    "case.sgs_model",
                ) {
                    self.wizard.les.sgs_model = model;
                    self.commit_requested = true;
                }
                if let Some(delta) = labelled_choice(
                    ui,
                    LES_DELTA_FIELD,
                    "case_setup_les_delta",
                    self.wizard.les.delta,
                    &LesDelta::ALL,
                    |d| d.name().to_string(),
                    crate::option_hints::les_delta,
                    ui_text::tr!("case_setup_wizard.how_the_cell_size_sets_the"),
                    "case.les_delta",
                ) {
                    self.wizard.les.delta = delta;
                    self.commit_requested = true;
                }
                self.render_averaging_and_inflow(ui, errors);
            });
    }

    /// PHY-03 / PHY-04: the inflow turbulence choice and the averaging start time, shared by the
    /// LES and DES families.
    fn render_averaging_and_inflow(&mut self, ui: &mut egui::Ui, errors: &[FieldError]) {
        use case_writer::les::{InflowGeneration, AVERAGING_START_FIELD, INFLOW_GENERATION_FIELD};
        if let Some(inflow) = labelled_choice(
            ui,
            INFLOW_GENERATION_FIELD,
            "case_setup_inflow_turbulence",
            self.wizard.les.inflow,
            &InflowGeneration::ALL,
            |g| g.label().to_string(),
            crate::option_hints::inflow,
            ui_text::tr!("case_setup_wizard.whether_the_inlet_adds_random"),
            "case.inflow_turbulence",
        ) {
            self.wizard.les.inflow = inflow;
            self.commit_requested = true;
        }
        let id = FieldId::AveragingStart;
        let location = ErrorLocation::Field(id);
        let focus = self.take_focus(errors, &location);
        // Required with no default, so its error shows from the start (not only once typed).
        let error = self
            .visible_error(errors, &location, true)
            .map(str::to_string);
        self.commit_requested |= text_field(
            ui,
            AVERAGING_START_FIELD,
            self.text_of_mut(id),
            field_id(id),
            error.as_deref(),
            focus,
            field_help(id),
        );
    }

    /// PHY-04: the detached-eddy simulation inputs: the variant, the separated-region cell size
    /// and shear-layer thickness (with the grey-area warning), the inflow turbulence and the
    /// averaging start time.
    fn render_des_settings(&mut self, ui: &mut egui::Ui, errors: &[FieldError]) {
        use case_writer::les::{DesVariant, DES_VARIANT_FIELD};
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.detached_eddy_simulation"))
            .default_open(true)
            .show_remembered(ui, "case_setup/des", |ui| {
                if let Some(variant) = labelled_choice(
                    ui,
                    DES_VARIANT_FIELD,
                    "case_setup_des_variant",
                    self.wizard.des.variant,
                    &DesVariant::ALL,
                    |v| v.label().to_string(),
                    crate::option_hints::des_variant,
                    ui_text::tr!("case_setup_wizard.which_detached_eddy_model_des_delayed"),
                    "case.des_variant",
                ) {
                    self.wizard.des.variant = variant;
                    self.commit_requested = true;
                }
                for (id, label) in [
                    (
                        FieldId::SeparatedCellSize,
                        ui_text::tr!(
                            "case_setup_wizard.separated_region_cell_size",
                            unit_of = self
                                .wizard
                                .unit_of(FieldId::SeparatedCellSize)
                                .unwrap_or("m")
                        ),
                    ),
                    (
                        FieldId::ShearLayerThickness,
                        ui_text::tr!(
                            "case_setup_wizard.shear_layer_thickness",
                            unit_of = self
                                .wizard
                                .unit_of(FieldId::ShearLayerThickness)
                                .unwrap_or("m")
                        ),
                    ),
                ] {
                    let location = ErrorLocation::Field(id);
                    let focus = self.take_focus(errors, &location);
                    let typed = !self.text_of(id).trim().is_empty();
                    let error = self
                        .visible_error(errors, &location, typed)
                        .map(str::to_string);
                    self.commit_requested |= text_field(
                        ui,
                        &label,
                        self.text_of_mut(id),
                        field_id(id),
                        error.as_deref(),
                        focus,
                        field_help(id),
                    );
                }
                // The grey-area check is a warning, never an error: the case still runs.
                for warning in self.wizard.des_warnings() {
                    ui.colored_label(ui.visuals().warn_fg_color, warning);
                }
                self.render_averaging_and_inflow(ui, errors);
            });
    }

    /// PHY-21: the function-object list — forces and force coefficients (switched by "Monitor
    /// forces and moments" above), then probes (with their points), residuals, field averaging
    /// and surface sampling, each unchecked until picked.
    fn render_function_objects(&mut self, ui: &mut egui::Ui, errors: &[FieldError]) {
        ui.add_space(4.0);
        ui.strong(FUNCTION_OBJECTS_HEADING);
        ui.weak(ui_text::tr!(
            "case_setup_wizard.forces_and_force_coefficients_above",
            else_value = if self.wizard.force_monitoring {
                "on"
            } else {
                "off"
            },
            FORCE_MONITORING_LABEL = FORCE_MONITORING_LABEL
        ));
        let mut changed = false;
        changed |= ui
            .checkbox(&mut self.wizard.function_objects.probes, PROBES_LABEL)
            .on_hover_text(ui_text::tr!("case_setup_wizard.write_p_and_u_at_the"))
            .changed();
        if self.wizard.function_objects.probes {
            let unit = self
                .length_unit
                .map(LengthUnit::label)
                .unwrap_or(ui_text::tr!("case_setup_wizard.no_project_unit"));
            let id = FieldId::ProbeLocations;
            let location = ErrorLocation::Field(id);
            let focus = self.take_focus(errors, &location);
            let typed = !self.text_of(id).trim().is_empty();
            let error = self
                .visible_error(errors, &location, typed)
                .map(str::to_string);
            changed |= text_field(
                ui,
                &ui_text::tr!(
                    "case_setup_wizard.probe_locations_separate_points_with",
                    unit = unit
                ),
                self.text_of_mut(id),
                field_id(id),
                error.as_deref(),
                focus,
                field_help(id),
            );
        }
        changed |= ui
            .checkbox(&mut self.wizard.function_objects.residuals, RESIDUALS_LABEL)
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.write_the_residuals_of_every_field"
            ))
            .changed();
        // UIX-37 / A.3: function objects beyond forces, probes and residuals are advanced options,
        // hidden until the toggle is on. One that is already checked stays in view so it cannot
        // be forgotten.
        changed |= ui
            .checkbox(
                &mut self.options_view.show_advanced,
                ui_text::tr!("case_setup_wizard.show_advanced_options_more_function"),
            )
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.also_show_the_less_common_quantities"
            ))
            .changed();
        let f = &self.wizard.function_objects;
        let any_checked =
            f.field_average || f.surface_sampling || f.field_min_max || f.surface_averages;
        if self.options_view.show_advanced || any_checked {
            let f = &mut self.wizard.function_objects;
            changed |= ui
                .horizontal(|ui| {
                    let r = ui
                        .checkbox(&mut f.field_average, FIELD_AVERAGE_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.write_the_time_averaged_u_and"
                        ))
                        .changed();
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "case.fo_field_average");
                    r
                })
                .inner;
            changed |= ui
                .horizontal(|ui| {
                    let r = ui
                        .checkbox(&mut f.surface_sampling, SURFACE_SAMPLING_LABEL)
                        .on_hover_text(ui_text::tr!("case_setup_wizard.write_p_and_u_on_the"))
                        .changed();
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "case.fo_surface_sampling");
                    r
                })
                .inner;
            changed |= ui
                .horizontal(|ui| {
                    let r = ui
                        .checkbox(&mut f.field_min_max, FIELD_MIN_MAX_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.write_the_smallest_and_largest_value"
                        ))
                        .changed();
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "case.fo_field_min_max");
                    r
                })
                .inner;
            changed |= ui
                .checkbox(&mut f.surface_averages, SURFACE_AVERAGES_LABEL)
                .on_hover_text(ui_text::tr!("case_setup_wizard.write_the_average_p_and_u"))
                .changed();
        }
        if let Some(error) = self
            .visible_error(errors, &ErrorLocation::FunctionObjects, true)
            .map(str::to_string)
        {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        self.commit_requested |= changed;
    }

    /// PHY-21: the Review step's function-object line.
    pub fn function_objects_review_line(&self) -> String {
        let f = &self.wizard.function_objects;
        let mut picked = Vec::new();
        if self.wizard.force_monitoring {
            picked.push(ui_text::tr!("case_setup_wizard.forces_force_coefficients").to_string());
        }
        if f.probes {
            let count = f
                .probe_locations_text
                .split(';')
                .filter(|p| !p.trim().is_empty())
                .count();
            picked.push(ui_text::tr!(
                "case_setup_wizard.probes_points",
                count = count
            ));
        }
        if f.residuals {
            picked.push("residuals".to_string());
        }
        if f.field_average {
            picked.push(ui_text::tr!("case_setup_wizard.field_averaging").to_string());
        }
        if f.surface_sampling {
            picked.push(ui_text::tr!("case_setup_wizard.surface_sampling").to_string());
        }
        if f.field_min_max {
            picked.push(ui_text::tr!("case_setup_wizard.field_minimum_and_maximum").to_string());
        }
        if f.surface_averages {
            picked.push(ui_text::tr!("case_setup_wizard.surface_averages").to_string());
        }
        if picked.is_empty() {
            ui_text::tr!("case_setup_wizard.function_objects_none").to_string()
        } else {
            ui_text::tr!(
                "case_setup_wizard.function_objects",
                picked = picked.join(", ")
            )
        }
    }

    /// TOR-03-U7VCOFp / TOR-03-N4s1gMg / TOR-03-PgMEjaV: the "Monitor forces and moments"
    /// choice — unchecked until the user checks it — and, once checked, its inputs, each shown
    /// empty until typed (no prefill), with its unit in the label (the project's length unit for
    /// lengths) and its error beneath it; then the pitch axis the drag and lift directions give
    /// (lift × drag), read-only.
    /// PHY-15: the flow condition from altitude plus velocity, Mach or Reynolds number, with
    /// the standard atmosphere's temperature, pressure, density and viscosity. "Use these
    /// values" fills Inlet velocity, Kinematic viscosity and Freestream density.
    fn render_flow_calculator(&mut self, ui: &mut egui::Ui) {
        let units = self.wizard.unit_system;
        let length = units.unit(Quantity::Length);
        let header = egui::CollapsingHeader::new(ui_text::tr!(
            "case_setup_wizard.flow_condition_calculator"
        ));
        header.show_remembered(ui, "case_setup_wizard/flow_calculator", |ui| {
            if self.flow_calculator.reference_length_text.is_empty() {
                if let Some(chord) = self.chord_m {
                    self.flow_calculator.reference_length_text =
                        six_significant(units.from_si(Quantity::Length, chord));
                }
            }
            let calc = &mut self.flow_calculator;
            let model_label = ui.label(ui_text::tr!("case_setup_wizard.atmosphere_model"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_source("flow_calculator_model")
                    .selected_text(calc.model.label())
                    .show_ui(ui, |ui| {
                        for model in AtmosphereModel::ALL {
                            if crate::widgets::selectable::selectable_label(
                                ui,
                                calc.model == model,
                                model.label(),
                            )
                            .on_hover_text(crate::option_hints::atmosphere(model))
                            .clicked()
                            {
                                calc.model = model;
                            }
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.the_standard_atmosphere_the_flight"
                    ))
                    .labelled_by(model_label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "case.atmosphere_model");
            });
            text_field(
                ui,
                &ui_text::tr!("case_setup_wizard.altitude", length = length),
                &mut calc.altitude_text,
                egui::Id::new("flow_calculator_altitude"),
                None,
                false,
                Some("case.altitude"),
            );
            let current = calc.speed_input.unwrap_or(SpeedInput::Mach);
            let label = ui.label(ui_text::tr!("case_setup_wizard.speed_given_as"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_source("flow_calculator_speed_input")
                    .selected_text(current.label())
                    .show_ui(ui, |ui| {
                        for input in SpeedInput::ALL {
                            if crate::widgets::selectable::selectable_label(
                                ui,
                                current == input,
                                input.label(),
                            )
                            .on_hover_text(crate::option_hints::speed_input(input))
                            .clicked()
                            {
                                calc.speed_input = Some(input);
                            }
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.whether_the_speed_is_typed_as"
                    ))
                    .labelled_by(label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "case.speed_given_as");
            });
            let current = calc.speed_input.unwrap_or(SpeedInput::Mach);
            let value_label = match current {
                SpeedInput::Velocity => {
                    ui_text::tr!(
                        "case_setup_wizard.velocity",
                        unit = units.unit(Quantity::Velocity)
                    )
                }
                other => other.label().to_string(),
            };
            text_field(
                ui,
                &value_label,
                &mut calc.value_text,
                egui::Id::new("flow_calculator_value"),
                None,
                false,
                None,
            );
            text_field(
                ui,
                &ui_text::tr!(
                    "case_setup_wizard.reynolds_reference_length",
                    length = length
                ),
                &mut calc.reference_length_text,
                egui::Id::new("flow_calculator_length"),
                None,
                false,
                Some("case.reynolds_length"),
            );
            match self.flow_calculator_result() {
                None => {
                    ui.weak(ui_text::tr!(
                        "case_setup_wizard.enter_an_altitude_and_a_speed"
                    ));
                }
                Some(Err(message)) => {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
                Some(Ok(c)) => {
                    let a = c.atmosphere;
                    let show = |q: Quantity, v: f64| {
                        format!("{} {}", six_significant(units.from_si(q, v)), units.unit(q))
                    };
                    for line in [
                        ui_text::tr!(
                            "case_setup_wizard.atmosphere_model_2",
                            model = a.model.name()
                        ),
                        ui_text::tr!(
                            "case_setup_wizard.temperature_k",
                            temperature_k = six_significant(a.temperature_k)
                        ),
                        ui_text::tr!(
                            "case_setup_wizard.pressure",
                            pressure_pa = show(Quantity::Pressure, a.pressure_pa)
                        ),
                        ui_text::tr!(
                            "case_setup_wizard.density",
                            density_kg_m3 = show(Quantity::Density, a.density_kg_m3)
                        ),
                        ui_text::tr!(
                            "case_setup_wizard.kinematic_viscosity_2",
                            kinematic_viscosity_m2_s =
                                show(Quantity::KinematicViscosity, a.kinematic_viscosity_m2_s)
                        ),
                        ui_text::tr!(
                            "case_setup_wizard.velocity_2",
                            velocity_mps = show(Quantity::Velocity, c.velocity_mps)
                        ),
                        ui_text::tr!(
                            "case_setup_wizard.mach_number",
                            mach = six_significant(c.mach)
                        ),
                        ui_text::tr!(
                            "case_setup_wizard.reynolds_number",
                            reynolds = six_significant(c.reynolds)
                        ),
                    ] {
                        ui.label(line);
                    }
                    // ADV-02: the stagnation temperature against the visible limit. The case's
                    // own warning, when it shows, is not repeated here.
                    let t0 = stagnation_temperature_k(c.mach, a.temperature_k, GAMMA_AIR);
                    ui.label(ui_text::tr!(
                        "case_setup_wizard.stagnation_temperature_k_nonequilibrium",
                        t0 = format!("{:.0}", t0),
                        NONEQUILIBRIUM_LIMIT_K = format!("{:.0}", NONEQUILIBRIUM_LIMIT_K)
                    ));
                    if self.wizard.nonequilibrium_warning().is_none() {
                        if let Some(warning) =
                            nonequilibrium_warning(c.mach, a.temperature_k, GAMMA_AIR, AIR_CP)
                        {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!("{NONEQUILIBRIUM_PREFIX}{warning}"),
                            );
                        }
                    }
                    if c.mach > case_writer::atmosphere::INCOMPRESSIBLE_MACH_LIMIT {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            ui_text::tr!("case_setup_wizard.mach_is_above_0_3_the"),
                        );
                    }
                    if ui
                        .button(ui_text::tr!("case_setup_wizard.use_these_values"))
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.copy_this_speed_viscosity_and_density"
                        ))
                        .clicked()
                    {
                        self.wizard.inlet_velocity_text =
                            six_significant(units.from_si(Quantity::Velocity, c.velocity_mps));
                        self.wizard.kinematic_viscosity_text = six_significant(
                            units.from_si(Quantity::KinematicViscosity, a.kinematic_viscosity_m2_s),
                        );
                        self.wizard.freestream_density_text =
                            six_significant(units.from_si(Quantity::Density, a.density_kg_m3));
                        self.commit_requested = true;
                    }
                }
            }
        });
    }

    /// The calculator's result: `None` until altitude and speed are both typed.
    pub fn flow_calculator_result(&self) -> Option<Result<FlowCondition, String>> {
        let units = self.wizard.unit_system;
        let calc = &self.flow_calculator;
        let (altitude, value) = (calc.altitude_text.trim(), calc.value_text.trim());
        if altitude.is_empty() || value.is_empty() {
            return None;
        }
        let number = |text: &str, what: &str| {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    ui_text::tr!("case_setup_wizard.is_not_a_number_enter_a", what = what)
                })
        };
        let input = calc.speed_input.unwrap_or(SpeedInput::Mach);
        Some((|| {
            let altitude_m = units.to_si(
                Quantity::Length,
                number(altitude, ui_text::tr!("case_setup_wizard.altitude_2"))?,
            );
            let mut value = number(value, input.label())?;
            if input == SpeedInput::Velocity {
                value = units.to_si(Quantity::Velocity, value);
            }
            let length_text = calc.reference_length_text.trim();
            let length_m = if length_text.is_empty() {
                1.0
            } else {
                units.to_si(
                    Quantity::Length,
                    number(
                        length_text,
                        ui_text::tr!("case_setup_wizard.reference_length"),
                    )?,
                )
            };
            flow_condition_in(calc.model, altitude_m, input, value, length_m)
        })())
    }

    fn render_force_monitoring(&mut self, ui: &mut egui::Ui, errors: &[FieldError]) {
        if ui
            .checkbox(&mut self.wizard.force_monitoring, FORCE_MONITORING_LABEL)
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.write_the_force_and_moment_on"
            ))
            .changed()
        {
            self.commit_requested = true;
        }
        if let Some(error) = self
            .visible_error(errors, &ErrorLocation::ForceMonitoring, true)
            .map(str::to_string)
        {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if !self.wizard.force_monitoring {
            return;
        }
        let unit = self
            .length_unit
            .map(LengthUnit::label)
            .unwrap_or(ui_text::tr!("case_setup_wizard.no_project_unit"));
        let labels = [
            (
                FieldId::MomentCentreX,
                ui_text::tr!("case_setup_wizard.moment_centre_x", unit = unit),
            ),
            (
                FieldId::MomentCentreY,
                ui_text::tr!("case_setup_wizard.moment_centre_y", unit = unit),
            ),
            (
                FieldId::MomentCentreZ,
                ui_text::tr!("case_setup_wizard.moment_centre_z", unit = unit),
            ),
            (
                FieldId::FreestreamDensity,
                ui_text::tr!(
                    "case_setup_wizard.freestream_density",
                    unit_of = self
                        .wizard
                        .unit_of(FieldId::FreestreamDensity)
                        .unwrap_or("")
                ),
            ),
            (
                FieldId::ReferenceLength,
                ui_text::tr!("case_setup_wizard.reference_length_2", unit = unit),
            ),
            (
                FieldId::ReferenceArea,
                ui_text::tr!("case_setup_wizard.reference_area_2", unit = unit),
            ),
            (
                FieldId::DragDirection,
                ui_text::tr!("case_setup_wizard.drag_direction_x_y_z").to_string(),
            ),
            (
                FieldId::LiftDirection,
                ui_text::tr!("case_setup_wizard.lift_direction_x_y_z").to_string(),
            ),
            (
                FieldId::ReferencePressure,
                ui_text::tr!(
                    "case_setup_wizard.reference_pressure_blank_0",
                    unit_of = self
                        .wizard
                        .unit_of(FieldId::ReferencePressure)
                        .unwrap_or("")
                ),
            ),
        ];
        egui::Frame::group(ui.style()).show(ui, |ui| {
            for (id, label) in labels {
                if id == FieldId::DragDirection {
                    self.render_force_axes_toggle(ui);
                }
                if matches!(id, FieldId::DragDirection | FieldId::LiftDirection)
                    && self.wizard.force_axes_follow_inflow()
                {
                    continue;
                }
                let location = ErrorLocation::Field(id);
                let focus = self.take_focus(errors, &location);
                let typed = !self.text_of(id).trim().is_empty();
                let error = self
                    .visible_error(errors, &location, typed)
                    .map(str::to_string);
                self.commit_requested |= text_field(
                    ui,
                    &label,
                    self.text_of_mut(id),
                    field_id(id),
                    error.as_deref(),
                    focus,
                    field_help(id),
                );
            }
            ui.weak(ui_text::tr!(
                "case_setup_wizard.pitch_axis_lift_x_drag",
                pitch_axis_text = self.pitch_axis_text()
            ));
        });
    }

    /// PHY-26: the "Force axes follow the inflow (alpha, beta)" checkbox. While it is on, the
    /// drag and lift directions are not typed: the wind axes of the angle of attack and sideslip
    /// are shown as text instead.
    fn render_force_axes_toggle(&mut self, ui: &mut egui::Ui) {
        let mut follow = self.wizard.force_axes_follow_inflow();
        if ui
            .checkbox(&mut follow, FORCE_AXES_FOLLOW_LABEL)
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.take_the_drag_and_lift_directions"
            ))
            .changed()
        {
            self.wizard.force_axes_typed = !follow;
            self.commit_requested = true;
        }
        if follow {
            let (drag, lift, _) = self.wizard.computed_force_axes();
            ui.weak(ui_text::tr!(
                "case_setup_wizard.drag_direction",
                drag = vector_display(drag)
            ));
            ui.weak(ui_text::tr!(
                "case_setup_wizard.lift_direction",
                lift = vector_display(lift)
            ));
        }
    }

    /// The pitch axis the current drag and lift directions give (lift × drag, unit length), or
    /// "—" while either is missing or invalid.
    fn pitch_axis_text(&self) -> String {
        if self.wizard.force_axes_follow_inflow() {
            return vector_display(self.wizard.computed_force_axes().2);
        }
        let parse = |text: &str| {
            case_writer::wizard_state::parse_vector(text)
                .filter(|v| {
                    v.iter().map(|c| c * c).sum::<f64>().sqrt()
                        >= case_writer::wizard_state::MIN_DIRECTION_LENGTH
                })
                .map(case_writer::wizard_state::unit_vector)
        };
        match (
            parse(&self.wizard.drag_direction_text),
            parse(&self.wizard.lift_direction_text),
        ) {
            (Some(drag), Some(lift))
                if case_writer::wizard_state::dot(drag, lift).abs()
                    <= case_writer::wizard_state::PERPENDICULAR_TOLERANCE =>
            {
                vector_display(case_writer::wizard_state::unit_vector(
                    case_writer::wizard_state::cross(lift, drag),
                ))
            }
            _ => "—".to_string(),
        }
    }

    fn render_numerics_step(&mut self, ui: &mut egui::Ui) {
        let errors = WizardStep::Numerics.errors(&self.wizard, self.length_unit);
        // PHY-18: Robust / Balanced / Accurate fill the three scheme fields; editing any of
        // them afterwards shows Custom.
        let family = self
            .wizard
            .solver_family
            .unwrap_or(SolverFamily::SteadyIncompressibleRans);
        let current = self.wizard.schemes.preset(family);
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.numerical_schemes"))
            .default_open(true)
            .show_remembered(ui, "case_setup/schemes", |ui| {
                let label = ui.label(ui_text::tr!("case_setup_wizard.scheme_preset"));
                let mut picked = None;
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_source("case_setup_scheme_preset")
                        .selected_text(
                            current
                                .map(|p| p.label())
                                .unwrap_or(ui_text::tr!("case_setup_wizard.custom")),
                        )
                        .show_ui(ui, |ui| {
                            for preset in SchemePreset::ALL {
                                if crate::widgets::selectable::selectable_label(
                                    ui,
                                    current == Some(preset),
                                    preset.label(),
                                )
                                .on_hover_text(crate::option_hints::scheme_preset(preset))
                                .clicked()
                                {
                                    picked = Some(preset);
                                }
                            }
                        })
                        .response
                        .on_hover_text(ui_text::tr!(
                            "case_setup_wizard.a_set_of_numerical_schemes_pick"
                        ))
                        .labelled_by(label.id);
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "case.scheme_preset");
                });
                ui.label(current.map(|p| p.description()).unwrap_or(ui_text::tr!(
                    "case_setup_wizard.custom_schemes_your_own_entries_below"
                )));
                if let Some(preset) = picked.filter(|p| Some(*p) != current) {
                    self.wizard.schemes.apply_preset(preset, family);
                    self.commit_requested = true;
                }
                // UIX-37 / A.3: custom scheme entries are advanced options, hidden until the toggle is
                // on. They stay in view while the schemes are already custom or one has a problem.
                ui.checkbox(
                    &mut self.options_view.show_advanced,
                    ui_text::tr!("case_setup_wizard.show_advanced_options_custom_schemes"),
                )
                .on_hover_text(ui_text::tr!(
                    "case_setup_wizard.also_show_the_custom_divergence_gradient"
                ));
                let scheme_problem = [
                    FieldId::DivScheme,
                    FieldId::GradScheme,
                    FieldId::LaplacianScheme,
                ]
                .iter()
                .any(|id| {
                    self.visible_error(&errors, &ErrorLocation::Field(*id), true)
                        .is_some_and(|m| !m.is_empty())
                });
                let show_schemes =
                    self.options_view.show_advanced || current.is_none() || scheme_problem;
                for (id, label) in [
                    (
                        FieldId::DivScheme,
                        ui_text::tr!("case_setup_wizard.divergence_scheme"),
                    ),
                    (
                        FieldId::GradScheme,
                        ui_text::tr!("case_setup_wizard.gradient_scheme"),
                    ),
                    (
                        FieldId::LaplacianScheme,
                        ui_text::tr!("case_setup_wizard.laplacian_scheme"),
                    ),
                ]
                .into_iter()
                .filter(|_| show_schemes)
                {
                    let location = ErrorLocation::Field(id);
                    let focus = self.take_focus(&errors, &location);
                    let error = self
                        .visible_error(&errors, &location, true)
                        .map(str::to_string);
                    self.commit_requested |= text_field(
                        ui,
                        label,
                        self.text_of_mut(id),
                        field_id(id),
                        error.as_deref(),
                        focus,
                        field_help(id),
                    );
                }
                if ui
                    .button(ui_text::tr!("case_setup_wizard.reset_to_defaults"))
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.put_the_numerical_schemes_back_to"
                    ))
                    .clicked()
                {
                    self.wizard.schemes = SchemeDefaults::default();
                    self.commit_requested = true;
                }
            });

        // PHY-07: the steady run's iteration count, convergence targets and relaxation.
        // PHY-10: a transient run's end time, time step, Courant limit and write interval.
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.solver_controls")).default_open(true).show_remembered(ui, "case_setup/solver_controls", |ui| {
        let transient = self.wizard.family().is_transient();
        let adjusts = self.wizard.family().adjusts_time_step();
        let control_fields: &[(FieldId, ui_text::Text)] = if transient {
            &TRANSIENT_CONTROL_FIELDS
        } else {
            &SOLVER_CONTROL_FIELDS
        };
        for &(id, label) in control_fields
            .iter()
            .filter(|(id, _)| adjusts || *id != FieldId::MaxCourant)
        {
            let location = ErrorLocation::Field(id);
            let focus = self.take_focus(&errors, &location);
            let error = self
                .visible_error(&errors, &location, true)
                .map(str::to_string);
            self.commit_requested |= text_field(
                ui,
                label.get(),
                self.text_of_mut(id),
                field_id(id),
                error.as_deref(),
                focus,
                field_help(id),
            );
        }
        if transient && !adjusts {
            ui.label(ui_text::tr!("case_setup_wizard.every_step_is_the_time_step"));
        } else if transient {
            if self.wizard.family().is_scale_resolving() {
                // PHY-03: the Courant number is the target an LES or DES time step is set from.
                ui.label(
                    ui_text::tr!("case_setup_wizard.the_time_step_follows_the_courant"),
                );
            } else {
                self.commit_requested |= ui
                .checkbox(
                    &mut self.wizard.controls.adjust_time_step,
                    ADJUST_TIME_STEP_LABEL,
                )
                .on_hover_text(
                    ui_text::tr!("case_setup_wizard.lets_the_solver_grow_or_shrink"),
                )
                .changed();
            }
            // PHY-06: the time scheme.
            let current = self.wizard.controls.time_scheme;
            let mut picked = None;
            ui.horizontal(|ui| {
                let label = ui.label(TIME_SCHEME_LABEL);
                egui::ComboBox::from_id_source("case_setup_time_scheme")
                    .selected_text(current.label())
                    .show_ui(ui, |ui| {
                        for scheme in TimeScheme::ALL {
                            if crate::widgets::selectable::selectable_label(
                                ui,
                                current == scheme,
                                scheme.label(),
                            ).on_hover_text(crate::option_hints::time_scheme(scheme))
                            .clicked()
                            {
                                picked = Some(scheme);
                            }
                        }
                    })
                    .response
                    .on_hover_text(
                        ui_text::tr!("case_setup_wizard.how_the_solver_marches_in_time"),
                    )
                    .labelled_by(label.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "case.time_scheme");
            });
            if let Some(scheme) = picked {
                self.wizard.controls.time_scheme = scheme;
                self.commit_requested = true;
            }
        } else {
            self.commit_requested |= ui
                .horizontal(|ui| {
                    let changed = ui
                        .checkbox(
                            &mut self.wizard.controls.simplec,
                            ui_text::tr!("case_setup_wizard.use_simplec_consistent_pressure_velocity"),
                        )
                        .on_hover_text(ui_text::tr!("case_setup_wizard.simplec_takes_larger_relaxation_steps_for"))
                        .changed();
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "case.simplec");
                    changed
                })
                .inner;
        }
        if ui
            .button(ui_text::tr!("case_setup_wizard.reset_solver_controls"))
            .on_hover_text(ui_text::tr!("case_setup_wizard.put_the_iteration_count_targets_and"))
            .clicked()
        {
            self.wizard.controls = SolverControls {
                angle_of_attack_text: self.wizard.controls.angle_of_attack_text.clone(),
                sideslip_text: self.wizard.controls.sideslip_text.clone(),
                ..SolverControls::default()
            };
            self.commit_requested = true;
        }
        });

        // PHY-19: the linear solvers and tolerances.
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.linear_solvers_label"))
            .default_open(true)
            .show_remembered(ui, "case_setup/linear_solvers", |ui| {
                let label = ui.label(LINEAR_SOLVERS_LABEL);
                let preset = &mut self.wizard.linear_solvers;
                let mut selected = false;
                egui::ComboBox::from_id_source("case_setup_linear_solvers")
                    .selected_text(preset.label())
                    .show_ui(ui, |ui| {
                        for candidate in case_writer::linear_solvers::LinearSolverPreset::ALL {
                            selected |= crate::widgets::selectable::selectable_value(
                                ui,
                                preset,
                                candidate,
                                candidate.label(),
                            )
                            .on_hover_text(crate::option_hints::linear_solvers(candidate))
                            .changed();
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.the_linear_solvers_and_tolerances_written"
                    ))
                    .labelled_by(label.id);
                self.commit_requested |= selected;
                ui.weak(self.wizard.linear_solvers.description());
            });

        // PHY-17: how the flow fields start.
        egui::CollapsingHeader::new(ui_text::tr!("case_setup_wizard.initial_conditions_label"))
            .default_open(true)
            .show_remembered(ui, "case_setup/initial_conditions", |ui| {
                let label = ui.label(INITIAL_CONDITIONS_LABEL);
                let initial = &mut self.wizard.initial_condition;
                let mut selected = false;
                egui::ComboBox::from_id_source("case_setup_initial_conditions")
                    .selected_text(initial.label())
                    .show_ui(ui, |ui| {
                        for candidate in case_writer::initial_conditions::InitialCondition::ALL {
                            selected |= crate::widgets::selectable::selectable_value(
                                ui,
                                initial,
                                candidate,
                                candidate.label(),
                            )
                            .on_hover_text(crate::option_hints::initial_condition(candidate))
                            .changed();
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.how_the_fields_start_uniform_values"
                    ))
                    .labelled_by(label.id);
                self.commit_requested |= selected;
                match self.wizard.initial_condition {
                    InitialCondition::Uniform => {}
                    InitialCondition::PotentialFlow => {
                        ui.weak(POTENTIAL_FLOW_NOTE);
                    }
                    InitialCondition::MapFromPrevious => {
                        ui.weak(MAP_NOTE);
                        ui.horizontal(|ui| {
                            let name = self
                                .wizard
                                .map_source
                                .as_deref()
                                .and_then(|p| p.file_name())
                                .map(|n| n.to_string_lossy().into_owned());
                            ui.label(match &name {
                                Some(n) => ui_text::tr!("case_setup_wizard.map_from", n = n),
                                None => {
                                    ui_text::tr!("case_setup_wizard.map_from_no_case_chosen_yet")
                                        .to_string()
                                }
                            });
                            let button =
                                ui.button(CHOOSE_MAP_SOURCE_LABEL)
                                    .on_hover_text(ui_text::tr!(
                                        "case_setup_wizard.pick_the_finished_case_whose_result"
                                    ));
                            let location = ErrorLocation::InitialConditions;
                            if self.take_focus(&errors, &location) {
                                button.request_focus();
                                button.scroll_to_me(Some(egui::Align::Center));
                            }
                            if button.clicked() {
                                self.map_source_request = true;
                            }
                        });
                        if let Some(error) = self
                            .visible_error(&errors, &ErrorLocation::InitialConditions, true)
                            .map(str::to_string)
                        {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    }
                }
            });
    }

    /// PHY-17: the previous case the user picked to map from (Choose previous case).
    pub fn set_map_source(&mut self, dir: std::path::PathBuf) {
        self.wizard.map_source = Some(dir);
        self.commit_requested = true;
    }

    /// BAS-09: the project's one unit system. Switching converts every typed value into the
    /// new units; OpenFOAM always receives SI.
    fn render_unit_system_switch(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(ui_text::tr!("case_setup_wizard.unit_system"));
            let current = self.wizard.unit_system;
            for system in UnitSystem::ALL {
                let response =
                    ui.radio(current == system, system.label())
                        .on_hover_text(match system {
                            UnitSystem::Si => ui_text::tr!("case_setup_wizard.m_s_m_m_2_s"),
                            UnitSystem::Imperial => {
                                ui_text::tr!("case_setup_wizard.ft_s_ft_ft_2_s")
                            }
                        });
                if response.clicked() && current != system {
                    self.wizard.set_unit_system(system);
                    self.commit_requested = true;
                }
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "case.unit_system");
        });
    }

    /// The hint shown under a field still holding its declared default (TOR-03-IKDRVS2).
    fn default_hint(&self, id: FieldId) -> Option<String> {
        let text = self.text_of(id).trim();
        match id {
            FieldId::KinematicViscosity
                if text == self.wizard.kinematic_viscosity_default_text_shown() =>
            {
                Some(ui_text::tr!("case_setup_wizard.default_air_at_20_c").to_string())
            }
            FieldId::FreestreamTemperature
                if text == case_writer::wizard_state::ISA_SEA_LEVEL_TEMPERATURE_TEXT =>
            {
                Some(ui_text::tr!("case_setup_wizard.default_isa_sea_level").to_string())
            }
            FieldId::TurbulenceLengthScale => {
                let chord = self.chord_m?;
                (Some(text.to_string()) == self.wizard.length_scale_default_text_shown(Some(chord)))
                    .then(|| {
                        ui_text::tr!(
                            "case_setup_wizard.default_0_07_chord_m",
                            chord = case_writer::wizard_state::default_text(chord)
                        )
                    })
            }
            _ => None,
        }
    }

    fn text_of(&self, id: FieldId) -> &str {
        self.wizard.field_text(id)
    }

    fn text_of_mut(&mut self, id: FieldId) -> &mut String {
        self.wizard.field_text_mut(id)
    }

    /// TOR-03-sQ3UyPe: the review step's "Write case" button, disabled until every step's fields
    /// validate — checked against all of them, not just the currently visible step.
    fn render_review_step(&mut self, ui: &mut egui::Ui) -> bool {
        crate::widgets::shell::card(ui, Some(ui_text::tr!("case_setup_wizard.patches")), |ui| {
            for assignment in &self.wizard.patch_roles {
                let role = match (assignment.constraint_type(), assignment.role) {
                    (Some(constraint), _) => constraint.to_string(),
                    (None, Some(role)) => role.label().to_string(),
                    (None, None) => ui_text::tr!("case_setup_wizard.not_assigned").to_string(),
                };
                ui.label(format!("{} — {role}", assignment.patch_name));
            }
        });
        ui.add_space(8.0);
        crate::widgets::shell::card(
            ui,
            Some(ui_text::tr!("case_setup_wizard.flow_conditions")),
            |ui| {
                for (id, label, unit) in [
                    (
                        FieldId::InletVelocity,
                        ui_text::tr!("case_setup_wizard.inlet_velocity_2"),
                        "",
                    ),
                    (
                        FieldId::TurbulenceIntensity,
                        ui_text::tr!("case_setup_wizard.turbulence_intensity_2"),
                        "%",
                    ),
                    (
                        FieldId::TurbulenceLengthScale,
                        ui_text::tr!("case_setup_wizard.turbulence_length_scale_2"),
                        "",
                    ),
                    (
                        FieldId::KinematicViscosity,
                        ui_text::tr!("case_setup_wizard.kinematic_viscosity_3"),
                        "",
                    ),
                    (
                        FieldId::FreestreamTemperature,
                        ui_text::tr!("case_setup_wizard.freestream_temperature"),
                        "K",
                    ),
                    (
                        FieldId::FreestreamPressure,
                        ui_text::tr!("case_setup_wizard.freestream_pressure"),
                        "",
                    ),
                    (
                        FieldId::Gravity,
                        ui_text::tr!("case_setup_wizard.gravity"),
                        "m/s^2",
                    ),
                    (
                        FieldId::WallTemperature,
                        ui_text::tr!("case_setup_wizard.wall_temperature"),
                        "K",
                    ),
                    (
                        FieldId::WallEmissivity,
                        ui_text::tr!("case_setup_wizard.wall_emissivity"),
                        "",
                    ),
                    (
                        FieldId::SurroundingsTemperature,
                        ui_text::tr!("case_setup_wizard.surroundings_temperature"),
                        "K",
                    ),
                    (
                        FieldId::FuelMassFraction,
                        ui_text::tr!("case_setup_wizard.fuel_mass_fraction"),
                        "",
                    ),
                    (
                        FieldId::IgnitionTemperature,
                        ui_text::tr!("case_setup_wizard.ignition_temperature"),
                        "K",
                    ),
                    (
                        FieldId::AngleOfAttack,
                        ui_text::tr!("case_setup_wizard.angle_of_attack"),
                        "deg",
                    ),
                    (
                        FieldId::Sideslip,
                        ui_text::tr!("case_setup_wizard.sideslip_angle"),
                        "deg",
                    ),
                ] {
                    // Gravity and the wall temperature belong to a buoyant family only.
                    if (id == FieldId::Gravity && !self.wizard.family().uses_gravity())
                        || (id == FieldId::WallTemperature
                            && !self.wizard.family().is_buoyant()
                            && !(self.wizard.has_wall_thermal_choice()
                                && self.wizard.wall_thermal == WallThermalKind::Isothermal))
                        || (matches!(
                            id,
                            FieldId::WallEmissivity | FieldId::SurroundingsTemperature
                        ) && !(self.wizard.has_wall_thermal_choice()
                            && self.wizard.wall_thermal == WallThermalKind::RadiativeEquilibrium))
                        || (id == FieldId::KinematicViscosity
                            && self.wizard.family().has_fixed_fluid())
                        || (matches!(id, FieldId::FuelMassFraction | FieldId::IgnitionTemperature)
                            && !self.wizard.family().is_reacting())
                    {
                        continue;
                    }
                    // A laminar family has no turbulence inputs; an LES case only the ones it uses.
                    if (!self.wizard.uses_turbulence_intensity()
                        && id == FieldId::TurbulenceIntensity)
                        || (!self.wizard.uses_turbulence_length_scale()
                            && id == FieldId::TurbulenceLengthScale)
                    {
                        continue;
                    }
                    // PHY-10: the freestream state only for a compressible family.
                    if matches!(
                        id,
                        FieldId::FreestreamTemperature | FieldId::FreestreamPressure
                    ) && !self.wizard.family().is_compressible()
                    {
                        continue;
                    }
                    let unit = self.wizard.unit_of(id).unwrap_or(unit);
                    let text = self.text_of(id).trim();
                    let text = if text.is_empty() { "—" } else { text };
                    ui.label(format!("{label}: {text} {unit}"));
                }
            },
        );
        ui.add_space(8.0);
        crate::widgets::shell::card(
            ui,
            Some(ui_text::tr!("case_setup_wizard.model_and_outputs")),
            |ui| {
                ui.label(if self.wizard.family().is_laminar() {
                    ui_text::tr!("case_setup_wizard.turbulence_model_none_laminar").to_string()
                } else if self.wizard.family().is_des() {
                    ui_text::tr!(
                        "case_setup_wizard.des_model_averaging_from_s_inflow",
                        turbulence_model = self.wizard.schemes.turbulence_model.name(),
                        suffix = self.wizard.des.variant.suffix(),
                        t = match self.wizard.les.averaging_start_text.trim() {
                            "" => "—",
                            t => t,
                        },
                        label = self.wizard.les.inflow.label()
                    )
                } else if self.wizard.family().is_les() {
                    ui_text::tr!(
                        "case_setup_wizard.les_model_filter_width_averaging_from",
                        sgs_model = self.wizard.les.sgs_model.name(),
                        delta = self.wizard.les.delta.name(),
                        t = match self.wizard.les.averaging_start_text.trim() {
                            "" => "—",
                            t => t,
                        },
                        label = self.wizard.les.inflow.label()
                    )
                } else {
                    ui_text::tr!(
                        "case_setup_wizard.turbulence_model_2",
                        turbulence_model = self.wizard.schemes.turbulence_model.name()
                    )
                });
                for line in self.force_monitoring_review_lines() {
                    ui.label(line);
                }
                ui.label(self.function_objects_review_line());
            },
        );
        ui.add_space(8.0);
        crate::widgets::shell::card(
            ui,
            Some(ui_text::tr!("case_setup_wizard.solver_controls")),
            |ui| {
                let transient = self.wizard.family().is_transient();
                let control_fields: &[(FieldId, ui_text::Text)] = if transient {
                    &TRANSIENT_CONTROL_FIELDS
                } else {
                    &SOLVER_CONTROL_FIELDS
                };
                let adjusts = self.wizard.family().adjusts_time_step();
                for &(id, label) in control_fields
                    .iter()
                    .filter(|(id, _)| adjusts || *id != FieldId::MaxCourant)
                {
                    let text = self.text_of(id).trim();
                    ui.label(format!(
                        "{label}: {}",
                        if text.is_empty() { "—" } else { text }
                    ));
                }
                let (name, on) = if transient {
                    (
                        ui_text::tr!("case_setup_wizard.adjustable_time_step"),
                        self.wizard.controls.adjust_time_step,
                    )
                } else {
                    ("SIMPLEC", self.wizard.controls.simplec)
                };
                ui.label(format!("{name}: {}", if on { "on" } else { "off" }));
                if transient {
                    ui.label(format!(
                        "{TIME_SCHEME_LABEL}: {}",
                        self.wizard.controls.time_scheme.label()
                    ));
                }
            },
        );
        ui.add_space(8.0);
        ui.separator();
        use crate::screens::raw_file_editor::RawEditAction;
        // UIX-37: manual dictionary edits are advanced options, hidden until the toggle is on.
        // Edits already saved keep the editor in view so they cannot be forgotten.
        ui.checkbox(
            &mut self.options_view.show_advanced,
            ui_text::tr!("case_setup_wizard.show_advanced_options_manual_dictionary"),
        )
        .on_hover_text(ui_text::tr!(
            "case_setup_wizard.also_show_the_editor_for_the"
        ));
        let raw_action = if self.options_view.show_advanced || !self.wizard.raw_overrides.is_empty()
        {
            self.raw_editor.ui(ui, &self.wizard, self.length_unit)
        } else {
            RawEditAction::None
        };
        match raw_action {
            RawEditAction::None => {}
            RawEditAction::Save { path, text } => {
                tracing::info!("case setup: saved a raw edit of {path}");
                self.wizard.raw_overrides.insert(path, text);
                self.commit_requested = true;
            }
            RawEditAction::Revert { path } => {
                tracing::info!("case setup: reverted the raw edit of {path}");
                self.wizard.raw_overrides.remove(&path);
                self.commit_requested = true;
            }
        }

        let errors = self.wizard.all_errors(self.length_unit);
        let all_valid = errors.is_empty();
        if !all_valid {
            ui.colored_label(
                ui.visuals().error_fg_color,
                ui_text::tr!("case_setup_wizard.solve_is_unavailable_until_every_step"),
            );
            for error in &errors {
                ui.colored_label(ui.visuals().error_fg_color, &error.message);
            }
        }
        // An unavailable Solve is a plain button: egui fades a disabled accent fill below the
        // contrast the label needs.
        let solve_button = if all_valid {
            crate::widgets::shell::primary_button(ui, ui_text::tr!("case_setup_wizard.solve"))
        } else {
            egui::Button::new(ui_text::tr!("case_setup_wizard.solve"))
        };
        let solve = crate::widgets::skippable::add_enabled_skippable(ui, all_valid, solve_button)
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.write_the_case_and_start_the"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "case_setup_wizard.fix_the_fields_marked_with_a"
            ));
        self.solve_button_id = Some(solve.id);
        solve.clicked() && all_valid
    }

    /// TOR-03-U7VCOFp / TOR-03-vR41Xtr / TOR-03-M4puXO2 / TOR-03-CalFuzr / TOR-03-PgMEjaV: the
    /// Review step's force and moment lines — "Force and moment monitoring: off", or every value
    /// the force function objects will be written with, with its unit: the moment centre and
    /// reference lengths in the project's unit (as entered), the density, the freestream speed
    /// (the inlet speed), the PRJ-09 reference pressure, and the unit drag and lift directions
    /// with the derived pitch axis.
    pub fn force_monitoring_review_lines(&self) -> Vec<String> {
        if !self.wizard.force_monitoring {
            return vec![
                ui_text::tr!("case_setup_wizard.force_and_moment_monitoring_off").to_string(),
            ];
        }
        let unit = self.length_unit.map(LengthUnit::label).unwrap_or("—");
        let shown = |text: &str| -> String {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".to_string())
        };
        let w = &self.wizard;
        let centre: Vec<String> = w.moment_centre_text.iter().map(|t| shown(t)).collect();
        let refs = w.force_references(self.length_unit).ok().flatten();
        let direction = |v: Option<[f64; 3]>| v.map(vector_display).unwrap_or_else(|| "—".into());
        vec![
            ui_text::tr!("case_setup_wizard.force_and_moment_monitoring_on").to_string(),
            ui_text::tr!(
                "case_setup_wizard.moment_centre",
                centre = centre.join(", "),
                unit = unit
            ),
            ui_text::tr!(
                "case_setup_wizard.freestream_density_2",
                freestream_density_text = shown(&w.freestream_density_text),
                unit_of = w.unit_of(FieldId::FreestreamDensity).unwrap_or("")
            ),
            ui_text::tr!(
                "case_setup_wizard.reference_length_3",
                reference_length_text = shown(&w.reference_length_text),
                unit = unit
            ),
            ui_text::tr!(
                "case_setup_wizard.reference_area_2_2",
                reference_area_text = shown(&w.reference_area_text),
                unit = unit
            ),
            ui_text::tr!(
                "case_setup_wizard.freestream_speed_the_inlet_speed",
                inlet_velocity_text = shown(&w.inlet_velocity_text),
                unit_of = w.unit_of(FieldId::InletVelocity).unwrap_or("")
            ),
            ui_text::tr!(
                "case_setup_wizard.reference_pressure",
                reference_pressure_text = if w.reference_pressure_text.trim().is_empty() {
                    "0".to_string()
                } else {
                    shown(&w.reference_pressure_text)
                },
                unit_of = w.unit_of(FieldId::ReferencePressure).unwrap_or("")
            ),
            ui_text::tr!(
                "case_setup_wizard.drag_direction_2",
                drag_dir = direction(refs.map(|r| r.drag_dir))
            ),
            ui_text::tr!(
                "case_setup_wizard.lift_direction_2",
                lift_dir = direction(refs.map(|r| r.lift_dir))
            ),
            ui_text::tr!(
                "case_setup_wizard.pitch_axis_as_lift_x_drag",
                pitch_axis = direction(refs.map(|r| r.pitch_axis))
            ),
        ]
    }

    /// Renders the current step and the Back/Next navigation; returns `true` once "Write case" is
    /// clicked on the Review step with everything valid.
    pub fn render_populated_state(&mut self, ui: &mut egui::Ui) -> bool {
        let names: Vec<&str> = STEPS.iter().map(|s| s.label()).collect();
        if let Some(step) = crate::widgets::shell::stepper(ui, &names, self.step_index) {
            // F26: a finished step's pill goes back to it, as Back does step by step.
            self.error_slots.get_mut().clear();
            self.commit_requested = true;
            self.step_index = step;
            self.show_step_errors = false;
        }
        ui.add_space(8.0);

        if self.current_step() == WizardStep::PatchRoles {
            self.render_family_change(ui);
        }
        match self.current_step() {
            WizardStep::PatchRoles => crate::widgets::shell::card(
                ui,
                Some(ui_text::tr!("case_setup_wizard.patch_roles_2")),
                |ui| self.render_patch_roles_step(ui),
            ),
            WizardStep::BoundaryConditions => crate::widgets::shell::card(
                ui,
                Some(ui_text::tr!("case_setup_wizard.boundary_conditions_2")),
                |ui| self.render_boundary_conditions_step(ui),
            ),
            WizardStep::Numerics => crate::widgets::shell::card(
                ui,
                Some(ui_text::tr!("case_setup_wizard.numerics")),
                |ui| self.render_numerics_step(ui),
            ),
            WizardStep::Review => {
                let solve_clicked = self.render_review_step(ui);
                ui.add_space(6.0);
                if ui
                    .button(ui_text::tr!("case_setup_wizard.back"))
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.go_back_to_the_previous_step"
                    ))
                    .clicked()
                {
                    self.go_back();
                }
                return solve_clicked;
            }
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if self.step_index > 0
                && ui
                    .button(ui_text::tr!("case_setup_wizard.back"))
                    .on_hover_text(ui_text::tr!(
                        "case_setup_wizard.go_back_to_the_previous_step"
                    ))
                    .clicked()
            {
                self.go_back();
            }
            if ui
                .add(crate::widgets::shell::primary_button(
                    ui,
                    ui_text::tr!("case_setup_wizard.next"),
                ))
                .on_hover_text(ui_text::tr!("case_setup_wizard.check_this_step_and_go_to"))
                .clicked()
            {
                self.try_advance();
            }
        });
        false
    }

    fn go_back(&mut self) {
        self.error_slots.get_mut().clear();
        self.commit_requested = true;
        self.step_index -= 1;
        self.show_step_errors = false;
    }

    /// Blocks "Next" while this step has an invalid field; leaving the Boundary Conditions step
    /// also re-checks the patch roles, since a patch's role is its boundary-condition field
    /// (TOR-03-uvQrkP0 — e.g. a patch the mesh gained after roles were assigned). The wizard
    /// shows the first invalid step with its errors beside their fields and moves focus to the
    /// first one. Nothing is written. Other earlier-step problems are caught by the Review
    /// step's disabled "Write case" (TOR-03-sQ3UyPe).
    fn try_advance(&mut self) {
        self.error_slots.get_mut().clear();
        self.commit_requested = true;
        let first_checked = match self.current_step() {
            WizardStep::BoundaryConditions => 0,
            _ => self.step_index,
        };
        let checked = STEPS
            .iter()
            .enumerate()
            .take(self.step_index + 1)
            .skip(first_checked);
        for (index, step) in checked {
            if !step.errors(&self.wizard, self.length_unit).is_empty() {
                self.step_index = index;
                self.show_step_errors = true;
                self.needs_focus = true;
                return;
            }
        }
        self.show_step_errors = false;
        self.needs_focus = false;
        if self.step_index + 1 < STEPS.len() {
            self.step_index += 1;
        }
    }
}

/// PHY-14: the condition-type control for one field of one patch: "Default (<type>)" — the
/// role's type — then only the types valid for that field. Labelled "<field> for <patch>".
/// Returns whether the choice changed.
fn render_condition_choice(
    ui: &mut egui::Ui,
    assignment: &mut PatchAssignment,
    field: BoundaryField,
    family: SolverFamily,
) -> bool {
    let default_text = match assignment.role {
        Some(role) => ui_text::tr!(
            "case_setup_wizard.default",
            keyword = field.role_default(role).keyword()
        ),
        None => ui_text::tr!("case_setup_wizard.default_choose_a_role").to_string(),
    };
    let selected_text = match assignment.chosen_condition(field) {
        Some(c) => c.keyword().to_string(),
        None => default_text.clone(),
    };
    let label = ui_text::tr!(
        "case_setup_wizard.for",
        label = field.label(),
        patch_name = assignment.patch_name
    );
    let assignment_role = assignment.role;
    let choice = assignment.chosen_condition_mut(field);
    let mut changed = false;
    egui::ComboBox::from_id_source(("patch_condition", field.file(), label.clone()))
        .selected_text(selected_text)
        .show_ui(ui, |ui| {
            changed |= crate::widgets::selectable::selectable_value(ui, choice, None, default_text)
                .on_hover_text(ui_text::tr!(
                    "case_setup_wizard.use_the_condition_that_the_patch"
                ))
                .changed();
            for condition in field.valid_conditions(family) {
                // ADV-16: only a wall can move with the freestream.
                if *condition == case_writer::wizard_state::FieldCondition::MovingGround
                    && assignment_role != Some(PatchRole::Wall)
                {
                    continue;
                }
                changed |= crate::widgets::selectable::selectable_value(
                    ui,
                    choice,
                    Some(*condition),
                    condition.keyword(),
                )
                .on_hover_text(crate::option_hints::field_condition(*condition))
                .changed();
            }
        })
        .response
        .on_hover_text(ui_text::tr!(
            "case_setup_wizard.the_boundary_condition_for",
            label = label
        ))
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &label));
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use geometry::patch::Patch;
    use std::path::PathBuf;

    const SCREEN: egui::Vec2 = egui::vec2(1024.0, 768.0);

    fn unique_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-case-setup-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// A case as the Mesh Workspace leaves it once the mesh passed the quality gate: the real
    /// `meshing::case_writer` dicts (controlDict included) plus the stub backend's real
    /// `constant/polyMesh` fixture (one `domain` patch, `type patch`).
    fn meshed_case_dir(label: &str) -> PathBuf {
        let dir = unique_dir(label);
        meshing::case_writer::write_case(
            &dir,
            &geometry::mesh::TriangleMesh {
                vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                triangles: vec![[0, 1, 2]],
            },
            meshing::case_writer::LengthUnit::Metre,
            &geometry::domain::DomainBox {
                upstream_chords: 1.0,
                downstream_chords: 1.0,
                ..Default::default()
            },
            &[],
            &PatchSet::default(),
            [-0.5, 0.5, 0.0],
            &meshing::resolution_defaults::default_settings(
                &geometry::mesh::TriangleMesh {
                    vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                    triangles: vec![[0, 1, 2]],
                },
                &PatchSet::default(),
            ),
        )
        .expect("meshing case files");
        for (relative, text) in stub_backend::fixtures::block_row_polymesh_files(2) {
            let path = dir.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    fn files_under(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    out.extend(files_under(&path));
                } else {
                    out.push(path);
                }
            }
        }
        out.sort();
        out
    }

    fn geometry_patches(names: &[&str]) -> PatchSet {
        PatchSet {
            patches: names
                .iter()
                .map(|n| Patch {
                    name: n.to_string(),
                    face_indices: vec![0],
                    kind: Default::default(),
                })
                .collect(),
        }
    }

    fn mesh(names: &[(&str, &str)]) -> Vec<MeshPatch> {
        names
            .iter()
            .map(|(n, t)| MeshPatch {
                name: n.to_string(),
                patch_type: Some(t.to_string()),
            })
            .collect()
    }

    fn fill_valid_values(wizard: &mut CaseSetupWizard) {
        wizard.wizard.inlet_velocity_text = "20".into();
        wizard.wizard.turbulence_intensity_text = "5".into();
        wizard.wizard.turbulence_length_scale_text = "0.01".into();
        wizard.wizard.kinematic_viscosity_text = "1.5e-5".into();
    }

    fn raw_input_sized(events: Vec<egui::Event>, size: egui::Vec2) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        }
    }

    /// The test's view of the S-03 tab, laid out exactly as `gui.rs` does it: the body in the
    /// central panel's vertical ScrollArea.
    struct Harness {
        ctx: egui::Context,
        wizard: CaseSetupWizard,
        case_dir: PathBuf,
        geometry: PatchSet,
        /// The chord the app passes from `GeometryWorkspace::chord_meters()`.
        chord_m: Option<f64>,
        /// The window size (the 1024 x 768 floor unless a test needs every field visible at
        /// once).
        size: egui::Vec2,
    }

    impl Harness {
        fn new(wizard: CaseSetupWizard, case_dir: PathBuf) -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            Self {
                ctx,
                wizard,
                case_dir,
                geometry: PatchSet::default(),
                chord_m: None,
                size: SCREEN,
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            let Self {
                ctx,
                wizard,
                case_dir,
                geometry,
                chord_m,
                size,
            } = self;
            ctx.run(raw_input_sized(events, *size), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            wizard.render_screen(ui, case_dir, geometry, *chord_m)
                        });
                });
            })
        }

        /// Two idle frames (grids lay out on their first frame and paint from the second).
        fn settle(&mut self) -> egui::FullOutput {
            self.frame(vec![]);
            self.frame(vec![])
        }

        fn click_at(&mut self, pos: egui::Pos2) -> egui::FullOutput {
            // The pointer arrives from one pixel away: a first move onto an unplaced pointer is
            // not a movement to egui, which would then show the button's tooltip at once (and a
            // tooltip under the pointer swallows the press).
            self.frame(vec![egui::Event::PointerMoved(pos + egui::vec2(1.0, 1.0))]);
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![pointer(pos, true)]);
            self.frame(vec![pointer(pos, false)]);
            self.settle()
        }

        /// Clicks the on-screen text `label` in the latest frame, then settles.
        fn click_text(&mut self, label: &str) -> egui::FullOutput {
            let output = self.settle();
            self.click_at(rect_of(&output, label).center())
        }

        /// Clicks the text field `id` and types `text` into it.
        fn type_into(&mut self, id: egui::Id, text: &str) -> egui::FullOutput {
            self.settle();
            let rect = self.ctx.read_response(id).expect("field on screen").rect;
            self.click_at(rect.center());
            self.frame(vec![egui::Event::Text(text.to_string())]);
            self.settle()
        }

        fn focused(&self) -> Option<egui::Id> {
            self.ctx.memory(|m| m.focused())
        }
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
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

    /// The rect of the last painted text exactly equal to `text` (popups paint last).
    fn rect_of(output: &egui::FullOutput, text: &str) -> egui::Rect {
        texts(output)
            .into_iter()
            .rev()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("{text:?} is not on screen: {:?}", text_list(output)))
            .1
    }

    /// The accesskit node of the button named `name`.
    fn button_node<'a>(output: &'a egui::FullOutput, name: &str) -> &'a egui::accesskit::Node {
        let update = output
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("accesskit tree");
        &update
            .nodes
            .iter()
            .find(|(_, n)| n.role() == egui::accesskit::Role::Button && n.name() == Some(name))
            .unwrap_or_else(|| panic!("no {name:?} button"))
            .1
    }

    /// The names of the labels a widget's accesskit node is labelled by.
    fn label_names(output: &egui::FullOutput, id: egui::Id) -> Vec<String> {
        let update = output.platform_output.accesskit_update.as_ref().unwrap();
        let node_id = egui::accesskit::NodeId::from(id.value());
        let node = &update
            .nodes
            .iter()
            .find(|(n, _)| *n == node_id)
            .expect("widget node")
            .1;
        node.labelled_by()
            .iter()
            .filter_map(|label| {
                update
                    .nodes
                    .iter()
                    .find(|(n, _)| n == label)
                    .and_then(|(_, n)| n.name().map(str::to_string))
            })
            .collect()
    }

    // ---- TOR-03-gpGbgWg -----------------------------------------------------------------

    /// TOR-03-gpGbgWg: Given S-03 has no solver family chosen, When the user opens the wizard,
    /// Then it displays "Choose a solver family to begin." And a solver-family selector is
    /// visible — and usable: choosing the family in it starts the wizard on step 1 with one
    /// role row per mesh patch.
    #[test]
    fn test_tor_03_gpgbgwg_empty_state_shows_prompt_and_family_selector() {
        let dir = unique_dir("empty");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.geometry = geometry_patches(&["wing"]);
        assert_eq!(h.wizard.wizard.solver_family, None);

        let output = h.settle();

        let shown = text_list(&output);
        assert!(shown.contains(&"Choose a solver family to begin.".to_string()));
        assert!(shown.contains(&"Select a solver family".to_string()));
        let update = output.platform_output.accesskit_update.as_ref().unwrap();
        let (_, selector) = update
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == egui::accesskit::Role::ComboBox)
            .find(|(_, n)| {
                n.labelled_by().iter().any(|l| {
                    update
                        .nodes
                        .iter()
                        .any(|(id, m)| id == l && m.name() == Some("Solver family"))
                })
            })
            .expect("solver-family selector node");
        assert!(!selector.is_disabled());
        let selector_labels: Vec<Option<&str>> = selector
            .labelled_by()
            .iter()
            .map(|l| {
                update
                    .nodes
                    .iter()
                    .find(|(id, _)| id == l)
                    .and_then(|(_, n)| n.name())
            })
            .collect();
        assert_eq!(selector_labels, vec![Some("Solver family")]);

        h.click_text("Select a solver family");
        let output = h.click_text("Steady incompressible RANS (simpleFoam)");

        assert_eq!(h.wizard.state, ScreenState::Populated);
        assert_eq!(
            h.wizard.wizard.solver_family,
            Some(SolverFamily::SteadyIncompressibleRans)
        );
        assert!(text_list(&output).contains(&"1  Patch Roles".to_string()));
        let rows: Vec<&str> = h
            .wizard
            .wizard
            .patch_roles
            .iter()
            .map(|p| p.patch_name.as_str())
            .collect();
        assert_eq!(
            rows,
            vec![
                "wing",
                "domainInlet",
                "domainOutlet",
                "domainYMin",
                "domainYMax",
                "domainZMin",
                "domainZMax"
            ]
        );
        // GEO-08: the domain faces start with the role their position implies; the geometry's
        // own patch starts with the role of its type on the Geometry Workspace (a wall).
        let roles: Vec<Option<PatchRole>> =
            h.wizard.wizard.patch_roles.iter().map(|p| p.role).collect();
        assert_eq!(
            roles,
            vec![
                Some(PatchRole::Wall),
                Some(PatchRole::Inlet),
                Some(PatchRole::Outlet),
                Some(PatchRole::Freestream),
                Some(PatchRole::Freestream),
                Some(PatchRole::Freestream),
                Some(PatchRole::Freestream)
            ]
        );
    }

    /// ADV-13: a steady compressible case at Mach 0.1 shows the low-Mach warning, the
    /// preconditioning guidance and an offer of simpleFoam; clicking the offer switches the
    /// family and the physics answer, and the warning goes.
    #[test]
    fn test_adv_13_mach_0_1_compressible_case_offers_simple_foam() {
        let dir = unique_dir("adv13-low-mach");
        use case_writer::physics::{PhysicsChoice, PhysicsType, TimeTreatment, TurbulenceApproach};
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.geometry = geometry_patches(&["wing"]);
        h.size = egui::vec2(1600.0, 4000.0);
        h.wizard.wizard.physics = Some(PhysicsChoice {
            physics: PhysicsType::Compressible,
            time: TimeTreatment::Steady,
            turbulence: TurbulenceApproach::Rans,
        });
        h.settle();
        h.click_text("Select a solver family");
        h.click_text("Steady compressible RANS (rhoSimpleFoam)");
        // Mach 0.1 at the ISA sea-level freestream the family prefills (a = 340.3 m/s).
        h.wizard.wizard.inlet_velocity_text = "34.03".into();
        h.wizard.wizard.turbulence_intensity_text = "1".into();
        h.wizard.wizard.turbulence_length_scale_text = "0.01".into();
        h.wizard.wizard.kinematic_viscosity_text = "1.5e-5".into();
        h.wizard.step_index = 1;
        let shown = text_list(&h.settle());
        let warning = shown
            .iter()
            .find(|t| t.starts_with("Low Mach number: The freestream is at Mach 0.100"))
            .unwrap_or_else(|| panic!("no low-Mach warning in {shown:?}"));
        assert!(warning.contains("simpleFoam solves the same flow faster"));
        assert!(shown.contains(&case_writer::wizard_state::LOW_MACH_GUIDANCE.to_string()));
        h.click_text("Use simpleFoam instead");
        assert_eq!(
            h.wizard.wizard.solver_family,
            Some(SolverFamily::SteadyIncompressibleRans)
        );
        assert_eq!(
            h.wizard.wizard.physics.unwrap().physics,
            PhysicsType::Incompressible
        );
        let shown = text_list(&h.settle());
        assert!(!shown.iter().any(|t| t.starts_with("Low Mach number")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-02: in the flow calculator Mach 12 at 30 km shows exactly one nonequilibrium
    /// warning, naming the limit; Mach 2 shows none. A compressible case set to Mach 12 also
    /// shows exactly one.
    #[test]
    fn test_adv_02_mach_12_at_30_km_shows_one_warning_and_mach_2_none() {
        let dir = unique_dir("adv02");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.geometry = geometry_patches(&["wing"]);
        h.size = egui::vec2(1600.0, 4000.0);
        h.wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &[MeshPatch {
                name: "wing".to_string(),
                patch_type: Some("wall".to_string()),
            }],
        );
        h.wizard.step_index = 1;
        h.settle();
        h.click_text("Flow condition calculator");
        h.wizard.flow_calculator.altitude_text = "30000".into();
        h.wizard.flow_calculator.value_text = "12".into();
        h.wizard.flow_calculator.reference_length_text = "1".into();
        let count = |h: &mut Harness| {
            text_list(&h.settle())
                .iter()
                .filter(|t| t.starts_with(NONEQUILIBRIUM_PREFIX.get()))
                .count()
        };
        assert_eq!(count(&mut h), 1);
        let shown = text_list(&h.settle());
        assert!(
            shown
                .iter()
                .any(|t| t.contains("6750 K") && t.contains("2000 K")),
            "{shown:?}"
        );
        h.wizard.flow_calculator.value_text = "2".into();
        assert_eq!(count(&mut h), 0);

        // A compressible case at Mach 12 at the 30 km freestream (226.51 K): one warning,
        // also with the calculator showing the same condition.
        h.wizard.wizard.solver_family = Some(SolverFamily::SteadyCompressibleRans);
        h.wizard.wizard.physics = Some(SolverFamily::SteadyCompressibleRans.physics_answers());
        h.wizard.wizard.freestream_temperature_text = "226.51".into();
        h.wizard.wizard.freestream_pressure_text = "1197".into();
        h.wizard.wizard.inlet_velocity_text = "3620".into();
        h.wizard.flow_calculator.value_text = "12".into();
        assert_eq!(count(&mut h), 1);
        h.wizard.wizard.inlet_velocity_text = "603".into();
        h.wizard.flow_calculator.value_text = "2".into();
        assert_eq!(count(&mut h), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-15: a stalled airfoil (18 degrees) with the steady solver shows one warning; its
    /// offer switches to the time-accurate family and the warning goes.
    #[test]
    fn test_adv_15_stalled_airfoil_warns_and_offers_the_transient_solver() {
        let dir = unique_dir("adv15");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.geometry = geometry_patches(&["airfoil"]);
        h.size = egui::vec2(1600.0, 4000.0);
        h.wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &[MeshPatch {
                name: "airfoil".to_string(),
                patch_type: Some("wall".to_string()),
            }],
        );
        h.wizard.wizard.controls.angle_of_attack_text = "18".into();
        h.wizard.step_index = 1;
        let count = |shown: &[String]| {
            shown
                .iter()
                .filter(|t| t.starts_with("Separated flow:"))
                .count()
        };
        let shown = text_list(&h.settle());
        assert_eq!(count(&shown), 1, "{shown:?}");
        assert!(shown.iter().any(|t| t.contains("may not converge")));
        h.click_text("Use pimpleFoam instead");
        assert_eq!(
            h.wizard.wizard.solver_family,
            Some(SolverFamily::TransientIncompressibleRans)
        );
        assert_eq!(count(&text_list(&h.settle())), 0);
        h.wizard.wizard.solver_family = Some(SolverFamily::SteadyIncompressibleRans);
        h.wizard.wizard.controls.angle_of_attack_text = "4".into();
        assert_eq!(count(&text_list(&h.settle())), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-05: the wall thermal choice on the Boundary Conditions step shows the inputs of the
    /// chosen type.
    #[test]
    fn test_adv_05_wall_thermal_choice_on_the_boundary_conditions_step() {
        let dir = unique_dir("adv05");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.geometry = geometry_patches(&["wing"]);
        h.size = egui::vec2(1600.0, 4000.0);
        h.wizard.start(
            SolverFamily::SteadyCompressibleRans,
            &[MeshPatch {
                name: "wing".to_string(),
                patch_type: Some("wall".to_string()),
            }],
        );
        h.wizard.step_index = 1;
        h.settle();
        h.click_text(WallThermalKind::Adiabatic.label());
        h.click_text(WallThermalKind::RadiativeEquilibrium.label());
        assert_eq!(
            h.wizard.wizard.wall_thermal,
            WallThermalKind::RadiativeEquilibrium
        );
        let shown = text_list(&h.settle());
        assert!(shown.iter().any(|t| t.starts_with("Wall emissivity")));
        assert!(shown
            .iter()
            .any(|t| t.starts_with("Surroundings temperature")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-10: the selector offers every family Case Setup writes; a transient compressible
    /// family asks for the freestream temperature and pressure (prefilled at ISA sea level) on
    /// the Boundary Conditions step and for the time controls instead of the iteration count,
    /// residual targets and relaxation on the Numerics step. A steady incompressible family
    /// shows neither.
    #[test]
    fn test_phy_10_family_selector_and_family_controls() {
        let dir = unique_dir("phy10-family");
        use case_writer::physics::{PhysicsChoice, PhysicsType, TimeTreatment, TurbulenceApproach};
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.geometry = geometry_patches(&["wing"]);
        h.size = egui::vec2(1600.0, 4000.0);
        // UIX-03: the selector offers the family the Physics answers call for.
        h.wizard.wizard.physics = Some(PhysicsChoice {
            physics: PhysicsType::Compressible,
            time: TimeTreatment::Transient,
            turbulence: TurbulenceApproach::Rans,
        });
        h.settle();
        let output = h.click_text("Select a solver family");
        let shown = text_list(&output);
        assert!(shown.contains(&SolverFamily::TransientCompressibleRans.label().to_string()));
        assert!(!shown.contains(&SolverFamily::SteadyIncompressibleRans.label().to_string()));
        h.click_text("Transient compressible RANS (rhoPimpleFoam)");
        assert_eq!(
            h.wizard.wizard.solver_family,
            Some(SolverFamily::TransientCompressibleRans)
        );
        assert_eq!(h.wizard.wizard.freestream_temperature_text, "288.15");
        assert_eq!(h.wizard.wizard.freestream_pressure_text, "101325");
        h.wizard.step_index = 1;
        let shown = text_list(&h.settle());
        assert!(
            shown.contains(&"Freestream temperature (K)".to_string()),
            "{shown:?}"
        );
        assert!(shown.contains(&"Freestream pressure, absolute (Pa)".to_string()));
        assert!(shown.contains(&"Default: ISA sea level".to_string()));
        h.wizard.step_index = 2;
        let shown = text_list(&h.settle());
        for label in [
            "End time (s)",
            "Time step (s)",
            "Maximum Courant number",
            "Write interval (s)",
            ADJUST_TIME_STEP_LABEL.get(),
            TIME_SCHEME_LABEL.get(),
        ] {
            assert!(shown.contains(&label.to_string()), "{label}: {shown:?}");
        }
        assert!(!shown.contains(&"Number of iterations".to_string()));

        let mut h = Harness::new(CaseSetupWizard::default(), dir);
        h.geometry = geometry_patches(&["wing"]);
        h.size = egui::vec2(1600.0, 4000.0);
        h.settle();
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.wizard.step_index = 1;
        let shown = text_list(&h.settle());
        assert!(!shown
            .iter()
            .any(|t| t.starts_with("Freestream temperature")));
        h.wizard.step_index = 2;
        let shown = text_list(&h.settle());
        assert!(shown.contains(&"Number of iterations".to_string()));
        assert!(!shown.contains(&"End time (s)".to_string()));
    }

    // ---- TOR-03-tJKl1WO -----------------------------------------------------------------

    /// TOR-03-tJKl1WO: Given the wizard is on the boundary-conditions step, When the user leaves
    /// "Inlet velocity" empty and clicks "Next", Then the field shows "Inlet velocity is
    /// required. Enter a value in m/s." (directly beneath it), And focus moves to the Inlet
    /// velocity field.
    #[test]
    fn test_tor_03_tjkl1wo_empty_inlet_velocity_next_shows_message_and_focuses_field() {
        let dir = unique_dir("tjkl1wo");
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("inlet", "patch"), ("outlet", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Inlet);
        wizard.wizard.patch_roles[1].role = Some(PatchRole::Outlet);
        let mut h = Harness::new(wizard, dir);
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        h.type_into(field_id(FieldId::TurbulenceLengthScale), "0.01");
        // Kinematic viscosity keeps its prefilled declared default.
        assert!(h.wizard.wizard.inlet_velocity_text.is_empty());

        let output = h.click_text("Next");

        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        let message = "Inlet velocity is required. Enter a value in m/s.";
        let message_rect = rect_of(&output, message);
        let field_rect = h.ctx.read_response(inlet_velocity_field_id()).unwrap().rect;
        assert!(
            message_rect.top() >= field_rect.bottom() - 1.0
                && message_rect.top() - field_rect.bottom() < 20.0,
            "the message sits directly beneath the field: {message_rect:?} vs {field_rect:?}"
        );
        assert_eq!(h.focused(), Some(inlet_velocity_field_id()));
    }

    /// BAS-09: on the Boundary Conditions step, clicking "Imperial" converts the typed inlet
    /// velocity to ft/s and every dimensional label shows the Imperial unit; "SI" converts back.
    #[test]
    fn test_bas_09_unit_system_switch_converts_and_relabels() {
        let dir = unique_dir("bas09");
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("inlet", "patch"), ("outlet", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Inlet);
        wizard.wizard.patch_roles[1].role = Some(PatchRole::Outlet);
        let mut h = Harness::new(wizard, dir);
        h.click_text("Next");
        h.type_into(field_id(FieldId::InletVelocity), "20");
        h.click_text("Imperial");
        assert_eq!(h.wizard.wizard.unit_system, UnitSystem::Imperial);
        let ft_s: f64 = h.wizard.wizard.inlet_velocity_text.parse().unwrap();
        assert!(
            ((ft_s - 65.616_797_9) / 65.616_797_9).abs() < 1e-5,
            "{ft_s}"
        );
        let shown = text_list(&h.settle());
        for label in [
            "Inlet velocity (ft/s)",
            "Turbulence length scale (ft)",
            "Kinematic viscosity (ft^2/s)",
        ] {
            assert!(shown.iter().any(|t| t == label), "{label} not in {shown:?}");
        }
        h.click_text("SI");
        let m_s: f64 = h.wizard.wizard.inlet_velocity_text.parse().unwrap();
        assert!(((m_s - 20.0) / 20.0).abs() < 1e-9, "{m_s}");
    }

    // ---- PHY-05 ------------------------------------------------------------------------

    /// PHY-05: the Boundary Conditions step asks for the wall treatment. Picking "Resolve the
    /// wall" with k-epsilon is refused on Next with the fix next to the control; with
    /// Spalart-Allmaras (now offered) the step accepts it.
    #[test]
    fn test_phy_05_wall_treatment_and_spalart_allmaras_on_the_boundary_conditions_step() {
        let dir = unique_dir("phy05");
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("inlet", "patch"), ("outlet", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Inlet);
        wizard.wizard.patch_roles[1].role = Some(PatchRole::Outlet);
        let mut h = Harness::new(wizard, dir);
        h.size = egui::vec2(1024.0, 2400.0);
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        h.type_into(field_id(FieldId::InletVelocity), "20");
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        h.type_into(field_id(FieldId::TurbulenceLengthScale), "0.01");

        h.click_text(WallTreatment::WallFunctions.label());
        h.click_text(WallTreatment::ResolveWall.label());
        assert_eq!(h.wizard.wizard.wall_treatment, WallTreatment::ResolveWall);
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        assert!(
            text_list(&output)
                .iter()
                .any(|t| t.starts_with("k-epsilon cannot resolve the wall")),
            "the refusal is shown next to the control"
        );

        h.click_text("kEpsilon");
        h.click_text("SpalartAllmaras");
        assert_eq!(
            h.wizard.wizard.schemes.turbulence_model,
            TurbulenceModel::SpalartAllmaras
        );
        h.click_text("Next");
        assert_ne!(h.wizard.current_step(), WizardStep::BoundaryConditions);
    }

    // ---- PHY-14 ------------------------------------------------------------------------

    /// PHY-14: each patch row has a Velocity (U) and a Pressure (p) condition control. The
    /// pressure list offers only pressure types (no noSlip), the velocity list only velocity
    /// types (no totalPressure); picking one is what the wizard holds.
    #[test]
    fn test_phy_14_condition_type_per_field_offers_only_that_fields_types() {
        let dir = unique_dir("phy14");
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("outlet", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Outlet);
        let mut h = Harness::new(wizard, dir);
        let output = h.settle();
        let shown = text_list(&output);
        assert!(shown.contains(&"Velocity (U)".to_string()));
        assert!(shown.contains(&"Pressure (p)".to_string()));
        assert!(
            shown.contains(&"Default (zeroGradient)".to_string()),
            "U on an outlet"
        );
        assert!(
            shown.contains(&"Default (fixedValue)".to_string()),
            "p on an outlet"
        );

        // The pressure list.
        let p_rect = rect_of(&output, "Default (fixedValue)");
        let listed = text_list(&h.click_at(p_rect.center()));
        assert!(listed.contains(&"totalPressure".to_string()));
        assert!(listed.contains(&"freestreamPressure".to_string()));
        for velocity_only in [
            "noSlip",
            "slip",
            "pressureInletOutletVelocity",
            "freestreamVelocity",
        ] {
            assert!(
                !listed.contains(&velocity_only.to_string()),
                "{velocity_only} offered for p"
            );
        }
        h.click_text("totalPressure");
        assert_eq!(
            h.wizard.wizard.patch_roles[0].pressure_condition,
            Some(case_writer::wizard_state::FieldCondition::TotalPressure)
        );

        // The velocity list.
        let output = h.settle();
        let listed = text_list(&h.click_at(rect_of(&output, "Default (zeroGradient)").center()));
        assert!(listed.contains(&"noSlip".to_string()));
        for pressure_only in ["totalPressure", "freestreamPressure"] {
            let count = listed
                .iter()
                .filter(|t| t.as_str() == pressure_only)
                .count();
            // totalPressure is still the p control's selected text, once; never in the U list.
            assert!(
                count <= usize::from(pressure_only == "totalPressure"),
                "{pressure_only} offered for U"
            );
        }
    }

    // ---- PHY-07 / PHY-16 ---------------------------------------------------------------

    /// UIX-37 / A.3: custom scheme entries are advanced options. On a preset they stay hidden
    /// until "Show advanced options (custom schemes)" is on; once the schemes are custom they
    /// stay in view so the edit cannot be forgotten.
    #[test]
    fn test_uix_37_custom_scheme_entries_are_advanced_options() {
        let dir = unique_dir("uix37schemes");
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("domain", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Freestream);
        fill_valid_values(&mut wizard);
        let mut h = Harness::new(wizard, dir);
        h.click_text("Next");
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
        let family = SolverFamily::SteadyIncompressibleRans;
        assert!(h.wizard.wizard.schemes.preset(family).is_some());
        let shown = text_list(&h.settle());
        assert!(shown.contains(&"Scheme preset".to_string()));
        assert!(
            !shown.contains(&"Divergence scheme".to_string()),
            "{shown:?}"
        );
        let shown = text_list(&h.click_text("Show advanced options (custom schemes)"));
        assert!(
            shown.contains(&"Divergence scheme".to_string()),
            "{shown:?}"
        );
        assert!(shown.contains(&"Laplacian scheme".to_string()));
        // Schemes that are already custom stay in view with the toggle off.
        h.wizard.options_view.show_advanced = false;
        h.wizard.wizard.schemes.div_scheme = "Gauss midPoint".to_string();
        let shown = text_list(&h.settle());
        assert!(
            shown.contains(&"Divergence scheme".to_string()),
            "{shown:?}"
        );
    }

    /// PHY-07: the Numerics step shows the solver controls prefilled with their declared
    /// defaults; an out-of-range relaxation factor blocks Next with its message under the field
    /// and focus on it; the corrected value is what the wizard holds.
    #[test]
    fn test_phy_07_numerics_step_solver_controls_validate_and_focus() {
        let dir = unique_dir("phy07");
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("domain", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Freestream);
        fill_valid_values(&mut wizard);
        let mut h = Harness::new(wizard, dir);
        h.click_text("Next");
        // PHY-16: the flow angles sit on the Boundary Conditions step, prefilled with 0.
        let shown = text_list(&h.settle());
        assert!(
            shown.contains(&"Angle of attack (deg)".to_string()),
            "{shown:?}"
        );
        assert!(shown.contains(&"Sideslip angle (deg)".to_string()));
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
        let shown = text_list(&h.settle());
        for (_, label) in SOLVER_CONTROL_FIELDS {
            assert!(
                shown.contains(&label.to_string()),
                "{label} missing: {shown:?}"
            );
        }
        assert_eq!(h.wizard.wizard.controls.iterations_text, "1000");

        h.wizard.wizard.controls.relaxation_u_text.clear();
        h.type_into(field_id(FieldId::RelaxationU), "1.5");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
        let message = "Relaxation factor for U must be at most 1. Enter a value such as 0.7.";
        assert!(text_list(&output).contains(&message.to_string()));
        assert_eq!(h.focused(), Some(field_id(FieldId::RelaxationU)));

        h.wizard.wizard.controls.relaxation_u_text.clear();
        h.type_into(field_id(FieldId::RelaxationU), "0.9");
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        assert_eq!(h.wizard.wizard.controls.relaxation_u_text, "0.9");
    }

    // ---- TOR-03-sQ3UyPe -----------------------------------------------------------------

    /// TOR-03-sQ3UyPe: Given the wizard has one invalid field on an earlier step (inlet velocity
    /// emptied — arranged directly, since "Next" itself never lets an invalid step be left),
    /// When the user navigates to the final step, Then "Write case" stays disabled (accesskit) and
    /// clicking it writes nothing, And it becomes enabled only once every required field
    /// validates — after going Back, typing the value, and returning.
    #[test]
    fn test_tor_03_sq3uype_solve_disabled_until_every_step_validates() {
        let dir = meshed_case_dir("sq3uype");
        let before = files_under(&dir);
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("domain", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Freestream);
        fill_valid_values(&mut wizard);
        wizard.step_index = 2; // Numerics
        wizard.wizard.inlet_velocity_text.clear(); // the earlier step's invalid field
        let mut h = Harness::new(wizard, dir.clone());

        let output = h.click_text("Next");

        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        assert!(button_node(&output, "Write case").is_disabled());
        assert!(text_list(&output)
            .contains(&"Inlet velocity is required. Enter a value in m/s.".to_string()));
        h.click_text("Write case");
        assert!(!h.wizard.solved);
        assert_eq!(files_under(&dir), before, "a disabled Solve writes nothing");

        h.click_text("Back");
        h.click_text("Back");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        h.type_into(inlet_velocity_field_id(), "20");
        h.click_text("Next");
        let output = h.click_text("Next");

        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        assert!(!button_node(&output, "Write case").is_disabled());
        h.click_text("Write case");
        assert!(h.wizard.solved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- TOR-03-uvQrkP0 -----------------------------------------------------------------

    /// TOR-03-uvQrkP0: Given a case with one boundary patch ("inlet") missing its required
    /// Role, When the user attempts to proceed past the boundary-conditions step, Then the
    /// wizard returns to that patch's row and displays the patch name and the field name
    /// beside it, with focus on the row's role control, And no case file is written.
    #[test]
    fn test_tor_03_uvqrkp0_missing_patch_role_blocks_next_names_patch_and_field() {
        let dir = meshed_case_dir("uvqrkp0");
        let before = files_under(&dir);
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("inlet", "patch"), ("outlet", "patch")]),
        );
        wizard.wizard.patch_roles[1].role = Some(PatchRole::Outlet);
        fill_valid_values(&mut wizard);
        wizard.step_index = 1; // Boundary Conditions; "inlet" has no role
        let mut h = Harness::new(wizard, dir.clone());

        let output = h.click_text("Next");

        let message =
            "Patch 'inlet' is missing a required field: Role. Choose Inlet, Outlet, Wall, or Freestream.";
        assert_eq!(h.wizard.current_step(), WizardStep::PatchRoles);
        let message_rect = rect_of(&output, message);
        let row_rect = rect_of(&output, "inlet");
        assert!(
            message_rect.center().y > row_rect.top() && message_rect.center().y < row_rect.bottom(),
            "the message is on the 'inlet' row: {message_rect:?} vs {row_rect:?}"
        );
        assert_eq!(h.focused(), h.wizard.patch_role_control_id("inlet"));
        assert!(h.focused().is_some());

        // Still blocked on the Patch Roles step itself; nothing is ever written.
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::PatchRoles);
        assert!(text_list(&output).contains(&message.to_string()));
        assert_eq!(files_under(&dir), before, "no case file written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- TOR-03-2PuprqL -----------------------------------------------------------------

    /// TOR-03-2PuprqL: Given a mesh that has passed the quality gate (real meshing dicts + the
    /// stub backend's real polyMesh, one `domain` patch), When the user completes the wizard
    /// for a steady incompressible RANS case through the UI and clicks "Write case", Then the case
    /// directory has the controlDict, fvSchemes, fvSolution, and boundary-condition files, each
    /// field file covering every mesh patch, And the screen confirms no manual edit is needed.
    /// (Per-file keyword completeness: `case_writer::dict_writer::tests::
    /// test_tor_03_2puprql_written_case_is_complete_for_each_turbulence_model`; a real
    /// simpleFoam run is the nightly WSL2 gate.)
    #[test]
    fn test_tor_03_2puprql_completing_wizard_and_solve_writes_runnable_case() {
        let dir = meshed_case_dir("2puprql");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.geometry = geometry_patches(&["wing"]);

        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        // Seeded from the real mesh, not the geometry patch list.
        assert_eq!(h.wizard.wizard.patch_roles.len(), 1);
        assert_eq!(h.wizard.wizard.patch_roles[0].patch_name, "domain");
        h.click_text("—");
        h.click_text("Freestream");
        h.click_text("Next");
        h.type_into(inlet_velocity_field_id(), "20");
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        h.type_into(field_id(FieldId::TurbulenceLengthScale), "0.01");
        // Kinematic viscosity keeps its prefilled declared default.
        h.click_text("Next");
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        let output = h.click_text("Write case");

        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        assert!(text_list(&output)
            .contains(&"Case written — no manual dictionary edit required.".to_string()));
        for file in [
            "system/controlDict",
            "system/fvSchemes",
            "system/fvSolution",
            "constant/transportProperties",
            "constant/turbulenceProperties",
            "constant/physicalProperties",
            "constant/momentumTransport",
        ] {
            assert!(dir.join(file).is_file(), "{file}");
        }
        for field in ["U", "p", "k", "epsilon", "nut"] {
            let text = std::fs::read_to_string(dir.join("0").join(field)).unwrap();
            assert!(
                text.contains("\n    domain\n    {\n"),
                "0/{field} has no entry for mesh patch 'domain'"
            );
        }
        let u = std::fs::read_to_string(dir.join("0/U")).unwrap();
        assert!(u.contains("type freestreamVelocity;"));
        assert!(u.contains("freestreamValue uniform (20 0 0);"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PHY-22: on the Review step the user previews each generated file, edits its raw text;
    /// a syntax error blocks the save and shows its line; a valid edit is saved, recorded in the
    /// change history, and written by Solve in place of the generated file.
    #[test]
    fn test_phy22_preview_raw_edit_syntax_error_blocks_save() {
        let dir = meshed_case_dir("phy22");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.size = egui::vec2(1024.0, 3200.0);
        h.geometry = geometry_patches(&["wing"]);
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("—");
        h.click_text("Freestream");
        h.click_text("Next");
        h.type_into(inlet_velocity_field_id(), "20");
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        h.type_into(field_id(FieldId::TurbulenceLengthScale), "0.01");
        h.click_text("Next");
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        h.wizard.take_all_history();

        // UIX-37: the editor is an advanced option, hidden until the toggle is on.
        assert!(!text_list(&h.settle()).contains(&"Generated files (preview and edit)".to_string()));
        h.click_text("Show advanced options (manual dictionary edits)");
        h.click_text("Generated files (preview and edit)");
        let output = h.click_text("system/fvSchemes");
        assert!(text_list(&output).contains(&"Raw text of system/fvSchemes".to_string()));
        let generated = h.wizard.raw_editor.text.clone();
        assert!(generated.contains("ddtSchemes"), "{generated}");

        // A missing ';' (as typed in the editor) blocks the save and names the line.
        let line = generated
            .lines()
            .position(|l| l.contains("steadyState;"))
            .expect("ddt line")
            + 1;
        h.wizard.raw_editor.text = generated.replacen("steadyState;", "steadyState", 1);
        let output = h.click_text("Save edit");
        let shown = text_list(&output);
        assert!(
            shown
                .iter()
                .any(|t| t.starts_with(&format!("Not saved: Line {line}: "))),
            "{shown:?}"
        );
        assert!(h.wizard.wizard.raw_overrides.is_empty());

        // Fixed: saved, and Solve writes it.
        let edited = generated.replacen("steadyState;", "steadyState; // by hand", 1);
        h.wizard.raw_editor.text = edited.clone();
        h.click_text("Save edit");
        assert_eq!(
            h.wizard.wizard.raw_overrides.get("system/fvSchemes"),
            Some(&edited)
        );
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        assert_eq!(
            std::fs::read_to_string(dir.join("system/fvSchemes")).unwrap(),
            edited
        );
        let history = h.wizard.take_all_history();
        assert!(
            history
                .iter()
                .any(|e| e.field.as_deref() == Some("Raw edit (system/fvSchemes)")),
            "{history:?}"
        );

        // Back on the Review step (what reopening the case setup does), Revert goes back to
        // the generated text and is recorded too.
        h.wizard.solved = false;
        h.click_text("Revert to generated");
        assert!(h.wizard.wizard.raw_overrides.is_empty());
        h.settle();
        let history = h.wizard.take_all_history();
        assert!(
            history
                .iter()
                .any(|e| e.new_value.as_deref() == Some("generated")),
            "{history:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- TOR-03-IKDRVS2 -----------------------------------------------------------------

    /// TOR-03-IKDRVS2: Given the user has set only the inlet velocity and turbulence intensity
    /// (geometry imported: a 200 mm chord in a millimetre project, so viscosity and length
    /// scale show their visible declared defaults), When the user clicks "Write case" without
    /// changing the scheme defaults, Then the written case uses the wizard's declared default
    /// schemes and turbulence model — plus nu = 1.5e-5 and the 0.07 × chord length scale.
    /// PHY-15: on the Boundary Conditions step, the standard-atmosphere calculator turns
    /// 10 000 m and Mach 0.2 into the table's temperature and density, and "Use these values"
    /// fills Inlet velocity, Kinematic viscosity and Freestream density.
    #[test]
    fn test_phy_15_flow_calculator_fills_the_freestream_fields() {
        let dir = meshed_case_dir("phy15");
        let mut h = Harness::new(CaseSetupWizard::default(), dir);
        h.chord_m = Some(0.2);
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("—");
        h.click_text("Freestream");
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        let output = h.click_text("Flow condition calculator");
        assert!(text_list(&output)
            .contains(&"Enter an altitude and a speed to see the flow condition.".to_string()));
        assert_eq!(h.wizard.flow_calculator.reference_length_text, "0.2");
        h.type_into(egui::Id::new("flow_calculator_altitude"), "10000");
        h.type_into(egui::Id::new("flow_calculator_value"), "0.2");
        let output = h.settle();
        let shown = text_list(&output);
        assert!(
            shown.contains(&"Atmosphere model: 1976 US Standard Atmosphere".to_string()),
            "{shown:?}"
        );
        assert!(
            shown.contains(&"Temperature: 223.252 K".to_string()),
            "{shown:?}"
        );
        assert!(
            shown.iter().any(|t| t.starts_with("Density: 0.4135")),
            "{shown:?}"
        );
        h.click_text("Use these values");
        let v: f64 = h.wizard.wizard.inlet_velocity_text.parse().unwrap();
        assert!((v - 0.2 * 299.532).abs() < 0.01, "{v}");
        let nu: f64 = h.wizard.wizard.kinematic_viscosity_text.parse().unwrap();
        assert!((nu - 3.5251e-5).abs() / 3.5251e-5 < 0.002, "{nu}");
        let rho: f64 = h.wizard.wizard.freestream_density_text.parse().unwrap();
        assert!((rho - 0.41351).abs() < 0.0005, "{rho}");
    }

    /// MIL-10: the calculator names its atmosphere model, and the hot atmosphere at 5 000 m shows
    /// the MIL-HDBK-310 table temperature (4 km 17 degC and 6 km 6 degC: 284.65 K) within 0.5 K.
    #[test]
    fn test_mil_10_flow_calculator_names_the_model_and_offers_the_hot_atmosphere() {
        let mut w = CaseSetupWizard::default();
        w.flow_calculator.altitude_text = "5000".into();
        w.flow_calculator.value_text = "0.5".into();
        let standard = w.flow_calculator_result().unwrap().unwrap().atmosphere;
        assert_eq!(standard.model, AtmosphereModel::Standard);
        assert!(standard
            .model
            .name()
            .contains("1976 US Standard Atmosphere"));
        w.flow_calculator.model = AtmosphereModel::Hot;
        let hot = w.flow_calculator_result().unwrap().unwrap().atmosphere;
        assert_eq!(hot.model, AtmosphereModel::Hot);
        assert!(hot.model.name().contains("MIL-HDBK-310 hot"));
        assert!((hot.temperature_k - 284.65).abs() < 0.5, "{hot:?}");
        assert!(hot.temperature_k > standard.temperature_k + 20.0);
        w.flow_calculator.altitude_text = "90000".into();
        let e = w.flow_calculator_result().unwrap().unwrap_err();
        assert!(
            e.contains("80000 m") && e.contains("Enter an altitude"),
            "{e}"
        );
    }

    /// PHY-15: an out-of-range altitude shows the range and the fix next to the calculator.
    #[test]
    fn test_phy_15_flow_calculator_error_names_the_range() {
        let mut w = CaseSetupWizard::default();
        w.flow_calculator.altitude_text = "100000".into();
        w.flow_calculator.value_text = "0.5".into();
        let e = w.flow_calculator_result().unwrap().unwrap_err();
        assert!(
            e.contains("86000 m") && e.contains("Enter an altitude"),
            "{e}"
        );
        w.flow_calculator.altitude_text = "abc".into();
        assert!(w.flow_calculator_result().unwrap().is_err());
    }

    /// PHY-18: the Numerics step's scheme preset starts at Robust (the defaults), picking
    /// Balanced fills the three scheme fields, an edit shows Custom, and Solve writes the
    /// preset's schemes into fvSchemes.
    #[test]
    fn test_phy_18_scheme_preset_fills_fields_and_solve_writes_them() {
        let dir = meshed_case_dir("phy18");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.chord_m = Some(0.2);
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("—");
        h.click_text("Freestream");
        h.click_text("Next");
        h.type_into(inlet_velocity_field_id(), "20");
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
        let shown = text_list(&output);
        assert!(shown.contains(&"Robust".to_string()), "{shown:?}");
        assert!(shown.contains(&SchemePreset::Robust.description().to_string()));

        h.click_text("Robust");
        let output = h.click_text("Balanced");
        let (div, grad, laplacian) =
            SchemePreset::Balanced.schemes(SolverFamily::SteadyIncompressibleRans);
        assert_eq!(h.wizard.wizard.schemes.div_scheme, div);
        assert_eq!(h.wizard.wizard.schemes.grad_scheme, grad);
        assert_eq!(h.wizard.wizard.schemes.laplacian_scheme, laplacian);
        assert!(text_list(&output).contains(&SchemePreset::Balanced.description().to_string()));

        h.click_text("Next");
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        let fv_schemes = std::fs::read_to_string(dir.join("system/fvSchemes")).unwrap();
        assert!(
            fv_schemes.contains("div(phi,U) bounded Gauss linearUpwind grad(U);"),
            "{fv_schemes}"
        );
        assert!(fv_schemes.contains("default cellLimited Gauss linear 1;"));
        assert!(fv_schemes.contains("default Gauss linear limited corrected 0.5;"));
        case_writer::dict_syntax::check(&fv_schemes).expect("valid dictionary");
    }

    /// PHY-17: on the Numerics step, a mapped start with no previous case refuses Next with the
    /// fix next to the choice; with one chosen, Solve writes the marker the run maps from. A
    /// potential-flow start writes what potentialFoam reads.
    /// PHY-13 — Given a started case, When another solver family is picked, Then the screen
    /// lists the settings removed and added and the case files that change, and nothing changes
    /// until Apply; Cancel (and Escape) leave the case exactly as it was.
    #[test]
    fn test_phy_13_family_change_shows_the_changes_and_cancel_keeps_the_case() {
        let dir = meshed_case_dir("phy13");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.chord_m = Some(0.2);
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("—");
        h.click_text("Freestream");
        let before = h.wizard.wizard.clone();

        h.click_text("Steady incompressible RANS (simpleFoam)");
        let output = h.click_text("Transient incompressible laminar (icoFoam)");
        let shown = text_list(&output);
        assert!(
            shown
                .iter()
                .any(|t| t.starts_with("Change the solver family from")),
            "{shown:?}"
        );
        for row in ["  Turbulence intensity (%)", "  Number of iterations"] {
            assert!(shown.contains(&row.to_string()), "{row}: {shown:?}");
        }
        assert!(
            shown
                .iter()
                .any(|t| t.starts_with("  End time (s) (starts at")),
            "{shown:?}"
        );
        assert_eq!(
            h.wizard.wizard, before,
            "choosing a family changes nothing yet"
        );

        let output = h.click_text("Cancel");
        assert_eq!(h.wizard.wizard, before, "Cancel keeps the case");
        assert!(h.wizard.family_change.is_none());
        assert!(!text_list(&output)
            .iter()
            .any(|t| t.starts_with("Change the solver family from")));

        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("Transient incompressible laminar (icoFoam)");
        h.click_text("Apply change");
        assert_eq!(
            h.wizard.wizard.family(),
            SolverFamily::TransientIncompressibleLaminar
        );
        assert_eq!(
            h.wizard.wizard.physics,
            Some(SolverFamily::TransientIncompressibleLaminar.physics_answers())
        );
        assert_eq!(h.wizard.wizard.patch_roles, before.patch_roles);
    }

    #[test]
    fn test_phy_17_initial_conditions_on_the_numerics_step() {
        let dir = meshed_case_dir("phy17");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.chord_m = Some(0.2);
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("—");
        h.click_text("Freestream");
        h.click_text("Next");
        h.type_into(inlet_velocity_field_id(), "20");
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
        h.click_text(InitialCondition::Uniform.label());
        let output = h.click_text(InitialCondition::MapFromPrevious.label());
        assert!(text_list(&output).contains(&"Map from: no case chosen yet".to_string()));
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics, "refused");
        assert!(
            text_list(&output)
                .iter()
                .any(|t| t.starts_with("There is no previous case to map from.")),
            "{:?}",
            text_list(&output)
        );
        h.click_text(CHOOSE_MAP_SOURCE_LABEL.get());
        assert!(std::mem::take(&mut h.wizard.map_source_request));
        let coarse = dir.with_file_name("phy17-coarse");
        h.wizard.set_map_source(coarse.clone());
        let output = h.click_text("Next");
        assert_eq!(
            h.wizard.current_step(),
            WizardStep::Review,
            "{:?}",
            text_list(&output)
        );
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        assert_eq!(
            case_writer::initial_conditions::from_case(&dir),
            (InitialCondition::MapFromPrevious, Some(coarse))
        );
    }

    /// PHY-19: the Numerics step offers the linear-solver presets (Standard first, with its
    /// description); picking Krylov and solving writes PCG/PBiCGStab into fvSolution.
    #[test]
    fn test_phy_19_linear_solver_preset_on_the_numerics_step() {
        use case_writer::linear_solvers::LinearSolverPreset;
        let dir = meshed_case_dir("phy19");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.chord_m = Some(0.2);
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("—");
        h.click_text("Freestream");
        h.click_text("Next");
        h.type_into(inlet_velocity_field_id(), "20");
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
        assert!(
            text_list(&output).contains(&LinearSolverPreset::Standard.description().to_string())
        );
        h.click_text(LinearSolverPreset::Standard.label());
        h.click_text(LinearSolverPreset::Krylov.label());
        assert_eq!(h.wizard.wizard.linear_solvers, LinearSolverPreset::Krylov);
        h.click_text("Next");
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        let solution = std::fs::read_to_string(dir.join("system/fvSolution")).unwrap();
        assert!(solution.contains("solver PCG;"), "{solution}");
        assert!(solution.contains("solver PBiCGStab;"));
    }

    /// PHY-18: editing a scheme field after picking a preset shows Custom.
    #[test]
    fn test_phy_18_editing_a_scheme_shows_custom() {
        let mut schemes = SchemeDefaults::default();
        let family = SolverFamily::SteadyIncompressibleRans;
        schemes.apply_preset(SchemePreset::Accurate, family);
        assert_eq!(schemes.preset(family), Some(SchemePreset::Accurate));
        schemes.div_scheme = "Gauss vanLeer".into();
        assert_eq!(schemes.preset(family), None);
    }

    #[test]
    fn test_tor_03_ikdrvs2_solve_with_untouched_defaults_writes_declared_defaults() {
        use case_writer::wizard_state::{
            AIR_20C_KINEMATIC_VISCOSITY_M2PS, LENGTH_SCALE_CHORD_FRACTION,
        };
        let geometry = crate::screens::geometry_workspace::GeometryWorkspace {
            project: Some(crate::project::Project {
                name: "wing".to_string(),
                units: crate::project::Units::Millimeters,
            }),
            imported_mesh: Some(geometry::mesh::TriangleMesh {
                vertices: vec![[0.0, 0.0, 0.0], [200.0, 0.0, 0.0], [0.0, 20.0, 0.0]],
                triangles: vec![[0, 1, 2]],
            }),
            ..Default::default()
        };
        let chord_m = geometry.chord_meters().expect("chord known");
        assert!((chord_m - 0.2).abs() < 1e-9);

        let dir = meshed_case_dir("ikdrvs2");
        let mut h = Harness::new(CaseSetupWizard::default(), dir.clone());
        h.chord_m = Some(chord_m);
        h.click_text("Select a solver family");
        h.click_text("Steady incompressible RANS (simpleFoam)");
        h.click_text("—");
        h.click_text("Freestream");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        let shown = text_list(&output);
        assert!(
            shown.contains(&"Default: air at 20 °C".to_string()),
            "{shown:?}"
        );
        assert!(shown.contains(&"Default: 0.07 × chord (0.2 m)".to_string()));
        assert_eq!(h.wizard.wizard.kinematic_viscosity_text, "0.000015");
        assert_eq!(h.wizard.wizard.turbulence_length_scale_text, "0.014");

        // Only these two are entered; schemes and turbulence model are left untouched.
        h.type_into(inlet_velocity_field_id(), "20");
        h.type_into(field_id(FieldId::TurbulenceIntensity), "5");
        h.click_text("Next");
        h.click_text("Next");
        let output = h.settle();
        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        assert_eq!(h.wizard.wizard.schemes, SchemeDefaults::default());
        assert!(
            !button_node(&output, "Write case").is_disabled(),
            "Solve enabled"
        );
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);

        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let schemes = read("system/fvSchemes");
        assert!(schemes.contains("div(phi,U) bounded Gauss upwind;"));
        assert!(schemes.contains("gradSchemes\n{\n    default Gauss linear;"));
        assert!(schemes.contains("laplacianSchemes\n{\n    default Gauss linear corrected;"));
        assert!(read("system/fvSolution").contains("\n    epsilon\n    {\n"));
        assert!(read("constant/turbulenceProperties").contains("RASModel kEpsilon;"));
        assert!(read("constant/momentumTransport").contains("model kEpsilon;"));
        for file in [
            "constant/transportProperties",
            "constant/physicalProperties",
        ] {
            assert!(
                read(file).contains("nu [0 2 -1 0 0 0 0] 0.000015;"),
                "{file}"
            );
        }
        assert_eq!(AIR_20C_KINEMATIC_VISCOSITY_M2PS, 1.5e-5);

        // Inflow values derived from the defaulted length scale L = 0.07 × 0.2 m.
        let internal = |f: &str| -> f64 {
            read(f)
                .lines()
                .find_map(|l| l.strip_prefix("internalField uniform "))
                .unwrap()
                .trim_end_matches(';')
                .parse()
                .unwrap()
        };
        let l = LENGTH_SCALE_CHORD_FRACTION * 0.2;
        let k = 1.5 * (20.0_f64 * 0.05).powi(2);
        let epsilon = 0.09_f64.powf(0.75) * k.powf(1.5) / l;
        assert!((internal("0/k") - k).abs() / k < 1e-9);
        assert!((internal("0/epsilon") - epsilon).abs() / epsilon < 1e-9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-03-IKDRVS2 counterpart: with no geometry chord, the length scale is NOT defaulted —
    /// it stays empty and required (an explicit missing input).
    #[test]
    fn test_tor_03_ikdrvs2_no_chord_leaves_length_scale_required() {
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("domain", "patch")]),
        );
        assert_eq!(wizard.wizard.turbulence_length_scale_text, "");
        assert_eq!(wizard.wizard.kinematic_viscosity_text, "0.000015");
        assert_eq!(wizard.wizard.inlet_velocity_text, "");
        assert_eq!(wizard.wizard.turbulence_intensity_text, "");
        assert!(wizard
            .wizard
            .boundary_condition_errors(None)
            .iter()
            .any(|e| e.message == "Turbulence length scale is required. Enter a value in m."));
    }

    // ---- UX Baseline: Forms / Error state ----------------------------------------------

    /// UX Baseline Forms: every field is programmatically labelled, and invalid numeric
    /// text is kept as typed (never erased) with an inline "Enter a number" error beside it.
    #[test]
    fn test_fields_labelled_and_invalid_number_kept_with_inline_error() {
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("domain", "patch")]),
        );
        wizard.step_index = 1;
        let mut h = Harness::new(wizard, unique_dir("forms"));
        let output = h.settle();
        for (id, label) in [
            (FieldId::InletVelocity, "Inlet velocity (m/s)"),
            (FieldId::TurbulenceIntensity, "Turbulence intensity (%)"),
            (
                FieldId::TurbulenceLengthScale,
                "Turbulence length scale (m)",
            ),
            (FieldId::KinematicViscosity, "Kinematic viscosity (m^2/s)"),
        ] {
            assert_eq!(label_names(&output, field_id(id)), vec![label.to_string()]);
        }
        assert!(
            !text_list(&output)
                .contains(&"Inlet velocity is required. Enter a value in m/s.".to_string()),
            "a required-field error waits for Next"
        );

        let output = h.type_into(inlet_velocity_field_id(), "abc");

        assert_eq!(h.wizard.wizard.inlet_velocity_text, "abc", "never erased");
        assert!(text_list(&output).contains(
            &"Inlet velocity must be a number. Enter a number in m/s, e.g. 10.".to_string()
        ));
    }

    /// The patch-role controls are labelled by their patch name.
    #[test]
    fn test_patch_role_control_labelled_by_patch_name() {
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("inlet", "patch")]),
        );
        let mut h = Harness::new(wizard, unique_dir("role-label"));
        let output = h.settle();
        let id = h.wizard.patch_role_control_id("inlet").unwrap();
        assert_eq!(label_names(&output, id), vec!["inlet".to_string()]);
    }

    /// A failed case write is not discarded: the Error state names the problem and the next
    /// action, and Retry returns to the wizard.
    #[test]
    fn test_failed_case_write_shows_problem_and_next_action() {
        let dir = unique_dir("no-mesh"); // no controlDict: the mesh was never generated
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("domain", "patch")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Freestream);
        fill_valid_values(&mut wizard);
        wizard.step_index = 3;
        let mut h = Harness::new(wizard, dir.clone());

        let output = h.click_text("Write case");

        assert_eq!(h.wizard.state, ScreenState::Error);
        let shown = text_list(&output);
        assert!(shown.contains(&"Could not set up the case.".to_string()));
        assert!(shown.contains(
            &"The case has no system/controlDict. Generate the mesh on the Mesh Workspace \
              first, then click Write case again."
                .to_string()
        ));
        h.click_text("Retry");
        assert_eq!(h.wizard.state, ScreenState::Populated);
        assert!(!dir.exists(), "nothing written");
    }

    // ---- TOR-06-euXu5ZG: recording committed edits ---------------------------------------

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// TOR-06-euXu5ZG (the wizard's half): choosing a patch role records one field edit that
    /// defines the patch; typing into a field records nothing per keystroke, and pressing Enter
    /// records exactly one edit (field, old value, new value, timestamp) that references the
    /// inflow patch it is applied to (the dependency TOR-06-XJQfbcf detects).
    #[test]
    fn test_tor_06_euxu5zg_wizard_records_committed_edits_not_keystrokes() {
        let mut wizard = CaseSetupWizard::default();
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("inlet", "patch")]),
        );
        let mut h = Harness::new(wizard, unique_dir("record"));
        assert!(
            h.wizard.take_pending_history().is_empty(),
            "start is no edit"
        );

        h.click_text("—");
        h.click_text("Inlet");
        let role = h.wizard.take_pending_history();
        assert_eq!(role.len(), 1);
        assert_eq!(role[0].field.as_deref(), Some("Patch role (inlet)"));
        assert_eq!(role[0].old_value.as_deref(), Some("Unassigned"));
        assert_eq!(role[0].new_value.as_deref(), Some("Inlet"));
        assert_eq!(role[0].patch_created.as_deref(), Some("inlet"));

        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        h.type_into(inlet_velocity_field_id(), "2");
        h.frame(vec![egui::Event::Text("0".to_string())]);
        h.settle();
        assert_eq!(h.wizard.wizard.inlet_velocity_text, "20");
        assert!(
            h.wizard.take_pending_history().is_empty(),
            "nothing is recorded while the field is still being edited"
        );

        h.frame(vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
        h.settle();
        let edits = h.wizard.take_pending_history();
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(edits[0].kind, "field_edit");
        assert_eq!(edits[0].field.as_deref(), Some("Inlet velocity (m/s)"));
        assert_eq!(edits[0].old_value.as_deref(), Some(""));
        assert_eq!(edits[0].new_value.as_deref(), Some("20"));
        assert_eq!(edits[0].patch_referenced.as_deref(), Some("inlet"));
        assert_eq!(edits[0].timestamp.len(), "2026-01-01T00:00:00Z".len());
        assert!(h.focused().is_none(), "Enter completed the edit");
    }

    // ---- Force and moment references (Epic KkBQccl) -----------------------------------------

    /// A window tall enough to show every Boundary Conditions field with monitoring on.
    const TALL: egui::Vec2 = egui::vec2(1024.0, 1600.0);

    /// A wizard on the Boundary Conditions step of a project in `unit`, whose mesh has an
    /// inlet and the Wall patch "wing", with the physical inputs filled.
    fn wing_wizard(label: &str, unit: LengthUnit) -> Harness {
        let dir = meshed_case_dir(label);
        let mut wizard = CaseSetupWizard {
            length_unit: Some(unit),
            ..CaseSetupWizard::default()
        };
        wizard.start(
            SolverFamily::SteadyIncompressibleRans,
            &mesh(&[("inlet", "patch"), ("wing", "wall")]),
        );
        wizard.wizard.patch_roles[0].role = Some(PatchRole::Inlet);
        wizard.wizard.patch_roles[1].role = Some(PatchRole::Wall);
        fill_valid_values(&mut wizard);
        // These tests type the drag and lift directions (PHY-26's option is off for them).
        wizard.wizard.force_axes_typed = true;
        wizard.step_index = 1;
        let mut h = Harness::new(wizard, dir);
        h.size = TALL;
        h
    }

    /// PHY-26: a new case has "Force axes follow the inflow (alpha, beta)" on, which shows the
    /// computed drag and lift directions as text and hides the typed fields; unchecking it shows
    /// the typed fields, checking it again hides them, and each toggle is committed.
    #[test]
    fn test_phy_26_checkbox_shows_computed_axes_or_the_typed_fields() {
        let mut h = wing_wizard("phy26-checkbox", LengthUnit::Millimetre);
        h.wizard.wizard.force_axes_typed = false;
        h.wizard.wizard.controls.angle_of_attack_text = "30".into();
        h.wizard.wizard.force_monitoring = true;
        let shown = text_list(&h.settle());
        assert!(
            shown.contains(&FORCE_AXES_FOLLOW_LABEL.to_string()),
            "{shown:?}"
        );
        assert!(
            shown
                .iter()
                .any(|t| t.starts_with("Drag direction: (0.866")),
            "{shown:?}"
        );
        assert!(!shown.contains(&"Drag direction (x, y, z)".to_string()));
        h.click_text(FORCE_AXES_FOLLOW_LABEL.get());
        assert!(h.wizard.wizard.force_axes_typed);
        let shown = text_list(&h.settle());
        assert!(
            shown.contains(&"Drag direction (x, y, z)".to_string()),
            "{shown:?}"
        );
        assert!(shown.contains(&"Lift direction (x, y, z)".to_string()));
        h.click_text(FORCE_AXES_FOLLOW_LABEL.get());
        assert!(h.wizard.wizard.force_axes_follow_inflow());
    }

    /// Types every monitoring input except those in `skip`, as a user would.
    fn type_references(h: &mut Harness, skip: &[FieldId], lift: &str, density: &str) {
        for (id, text) in [
            (FieldId::MomentCentreX, "250"),
            (FieldId::MomentCentreY, "0"),
            (FieldId::MomentCentreZ, "50"),
            (FieldId::FreestreamDensity, density),
            (FieldId::ReferenceLength, "1000"),
            (FieldId::ReferenceArea, "200000"),
            (FieldId::DragDirection, "(1, 0, 0)"),
            (FieldId::LiftDirection, lift),
        ] {
            if !skip.contains(&id) {
                h.type_into(field_id(id), text);
            }
        }
    }

    /// TOR-03-U7VCOFp — Given a case whose mesh has the Wall patch "wing", When the user opens
    /// the Boundary Conditions step, Then "Monitor forces and moments" is unchecked and none of
    /// its fields is shown; When only inlet velocity and intensity (with the declared defaults)
    /// are set and the Review step is reached, Then it states "Force and moment monitoring:
    /// off" And "Write case" is enabled; When "Write case" is clicked, Then the written controlDict has
    /// no forces and no forceCoeffs function object.
    #[test]
    fn test_tor_03_u7vcofp_checkbox_unchecked_review_off_solve_enabled_no_force_objects() {
        let mut h = wing_wizard("u7vcofp", LengthUnit::Millimetre);
        let output = h.settle();
        assert!(!h.wizard.wizard.force_monitoring);
        assert!(text_list(&output).contains(&FORCE_MONITORING_LABEL.to_string()));
        assert!(
            !text_list(&output)
                .iter()
                .any(|t| t.starts_with("Moment centre") || t.starts_with("Freestream density")),
            "no monitoring field while unchecked: {:?}",
            text_list(&output)
        );
        h.click_text("Next");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        assert!(text_list(&output).contains(&"Force and moment monitoring: off".to_string()));
        let solve = h.wizard.solve_button_id.unwrap();
        assert!(h.ctx.read_response(solve).unwrap().enabled());
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        let control = std::fs::read_to_string(h.case_dir.join("system/controlDict")).unwrap();
        assert!(!control.contains("type            forces;"), "{control}");
        assert!(
            !control.contains("type            forceCoeffs;"),
            "{control}"
        );
    }

    /// PHY-21 — Given a millimetre project whose mesh has the Wall patch "wing", When the user
    /// opens the Boundary Conditions step, Then the function-object list shows every choice
    /// unchecked; When Probes is checked, Then "Next" with no points names the problem and the
    /// fix; When a point is typed and residuals, field averaging and surface sampling are
    /// checked and Solve is clicked, Then each is in controlDict (PHY-21.1) and the Review step
    /// lists them.
    #[test]
    fn test_phy_21_pick_function_objects_from_the_list_and_solve() {
        let mut h = wing_wizard("phy21", LengthUnit::Millimetre);
        let output = h.settle();
        let texts = text_list(&output);
        // UIX-37: the advanced function objects stay hidden until the toggle is on.
        for label in [FIELD_AVERAGE_LABEL, SURFACE_SAMPLING_LABEL] {
            assert!(
                !texts.contains(&label.to_string()),
                "{label} shown by default"
            );
        }
        let output = h.click_text("Show advanced options (more function objects)");
        let texts = text_list(&output);
        for label in [
            FUNCTION_OBJECTS_HEADING,
            PROBES_LABEL,
            RESIDUALS_LABEL,
            FIELD_AVERAGE_LABEL,
            SURFACE_SAMPLING_LABEL,
            FIELD_MIN_MAX_LABEL,
            SURFACE_AVERAGES_LABEL,
        ] {
            assert!(texts.contains(&label.to_string()), "{label}: {texts:?}");
        }
        assert_eq!(
            h.wizard.wizard.function_objects,
            case_writer::wizard_state::FunctionObjectChoices::default()
        );
        h.click_text(PROBES_LABEL.get());
        assert!(h.wizard.wizard.function_objects.probes);
        let output = h.click_text("Next");
        assert!(
            text_list(&output)
                .iter()
                .any(|t| t.starts_with("Probe locations are required while Probes is selected")),
            "{:?}",
            text_list(&output)
        );
        h.type_into(
            field_id(FieldId::ProbeLocations),
            "(500, 0, 0); (1000, 0, 100)",
        );
        h.click_text(RESIDUALS_LABEL.get());
        h.click_text(FIELD_AVERAGE_LABEL.get());
        h.click_text(SURFACE_SAMPLING_LABEL.get());
        h.click_text(FIELD_MIN_MAX_LABEL.get());
        h.click_text("Next");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        assert!(
            text_list(&output).contains(
                &"Function objects: probes (2 points), residuals, field averaging, surface \
                  sampling, field minimum and maximum"
                    .to_string()
            ),
            "{:?}",
            text_list(&output)
        );
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        let control = std::fs::read_to_string(h.case_dir.join("system/controlDict")).unwrap();
        for line in [
            "type            probes;",
            "(0.5 0 0)",
            "(1 0 0.1)",
            "type            solverInfo;",
            "type            fieldAverage;",
            "type            surfaces;",
            "patches (wing);",
            "type            fieldMinMax;",
        ] {
            assert!(control.contains(line), "{line} missing: {control}");
        }
    }

    /// TOR-03-N4s1gMg — Given a millimetre project whose mesh has the Wall patch "wing", When
    /// the user checks "Monitor forces and moments", Then every monitoring field is shown empty;
    /// When every one but "Moment centre" Z is filled and "Next" is clicked, Then it shows
    /// "Moment centre Z is required. Enter a value in mm.", focus moves to that field, and
    /// "Write case" stays disabled.
    #[test]
    fn test_tor_03_n4s1gmg_check_shows_empty_fields_missing_z_message_and_focus() {
        let mut h = wing_wizard("n4s1gmg", LengthUnit::Millimetre);
        let output = h.click_text(FORCE_MONITORING_LABEL.get());
        assert!(h.wizard.wizard.force_monitoring);
        for label in [
            "Moment centre X (mm)",
            "Moment centre Y (mm)",
            "Moment centre Z (mm)",
            "Freestream density (kg/m^3)",
            "Reference length (mm)",
            "Reference area (mm^2)",
            "Drag direction (x, y, z)",
            "Lift direction (x, y, z)",
        ] {
            assert!(text_list(&output).contains(&label.to_string()), "{label}");
        }
        for id in [
            FieldId::MomentCentreX,
            FieldId::MomentCentreY,
            FieldId::MomentCentreZ,
            FieldId::FreestreamDensity,
            FieldId::ReferenceLength,
            FieldId::ReferenceArea,
            FieldId::DragDirection,
            FieldId::LiftDirection,
        ] {
            assert!(h.wizard.text_of(id).is_empty(), "{id:?} is not empty");
            assert!(h.ctx.read_response(field_id(id)).is_some(), "{id:?} shown");
        }
        type_references(&mut h, &[FieldId::MomentCentreZ], "(0, 0, 1)", "1.225");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        assert!(text_list(&output)
            .contains(&"Moment centre Z is required. Enter a value in mm.".to_string()));
        assert_eq!(h.focused(), Some(field_id(FieldId::MomentCentreZ)));
        assert!(
            !h.wizard.wizard.all_errors(h.wizard.length_unit).is_empty(),
            "Solve disabled"
        );
    }

    /// TOR-03-Wd0rSt2 — Given monitoring on and every other input valid, When "Freestream
    /// density" is 0 and "Next" is clicked, Then the field shows "Freestream density must be
    /// greater than 0. Enter a value in kg/m^3.", focus moves to it, and Solve stays disabled.
    #[test]
    fn test_tor_03_wd0rst2_density_zero_message_focus_solve_disabled() {
        let mut h = wing_wizard("wd0rst2", LengthUnit::Millimetre);
        h.click_text(FORCE_MONITORING_LABEL.get());
        type_references(&mut h, &[], "(0, 0, 1)", "0");
        let output = h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::BoundaryConditions);
        assert!(text_list(&output).contains(
            &"Freestream density must be greater than 0. Enter a value in kg/m^3.".to_string()
        ));
        assert_eq!(h.focused(), Some(field_id(FieldId::FreestreamDensity)));
        assert!(!h.wizard.wizard.all_errors(h.wizard.length_unit).is_empty());
    }

    /// TOR-03-hwXMIep — with drag (1, 0, 0): lift (0, 0, 0) → "Lift direction cannot be zero. …"
    /// with focus there; lift (0, 0, 0.00000001) → accepted (Numerics). Then back, drag
    /// (0, 0, 0) → "Drag direction cannot be zero. …" with focus there; drag (0.00000001, 0, 0)
    /// → accepted.
    #[test]
    fn test_tor_03_hwxmiep_zero_directions_refused_tiny_accepted() {
        let mut h = wing_wizard("hwxmiep", LengthUnit::Millimetre);
        h.click_text(FORCE_MONITORING_LABEL.get());
        type_references(&mut h, &[], "(0, 0, 0)", "1.225");
        let output = h.click_text("Next");
        assert!(text_list(&output).contains(
            &"Lift direction cannot be zero. Enter a direction at 90 degrees to the drag direction."
                .to_string()
        ));
        assert_eq!(h.focused(), Some(field_id(FieldId::LiftDirection)));
        h.wizard.wizard.lift_direction_text = "(0, 0, 0.00000001)".into();
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);

        h.click_text("Back");
        h.wizard.wizard.drag_direction_text = "(0, 0, 0)".into();
        let output = h.click_text("Next");
        assert!(text_list(&output).contains(
            &"Drag direction cannot be zero. Enter the direction of the freestream flow."
                .to_string()
        ));
        assert_eq!(h.focused(), Some(field_id(FieldId::DragDirection)));
        h.wizard.wizard.drag_direction_text = "(0.00000001, 0, 0)".into();
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
    }

    /// TOR-03-96e74mF — with drag (1, 0, 0): lift (0.5, 0, 1) → "Lift direction must be
    /// perpendicular to the drag direction. …" with focus there; lift (0.0000005, 0, 1) →
    /// accepted (Numerics).
    #[test]
    fn test_tor_03_96e74mf_non_perpendicular_lift_refused_within_tolerance_accepted() {
        let mut h = wing_wizard("96e74mf", LengthUnit::Millimetre);
        h.click_text(FORCE_MONITORING_LABEL.get());
        type_references(&mut h, &[], "(0.5, 0, 1)", "1.225");
        let output = h.click_text("Next");
        assert!(text_list(&output).contains(
            &"Lift direction must be perpendicular to the drag direction. Enter a direction at \
              90 degrees to it."
                .to_string()
        ));
        assert_eq!(h.focused(), Some(field_id(FieldId::LiftDirection)));
        h.wizard.wizard.lift_direction_text = "(0.0000005, 0, 1)".into();
        h.click_text("Next");
        assert_eq!(h.wizard.current_step(), WizardStep::Numerics);
    }

    /// The millimetre wing case of TOR-03-vR41Xtr / M4puXO2 / CalFuzr / PgMEjaV, completed with
    /// "Write case": monitoring on, moment centre (250, 0, 50) mm, density 1.225, lRef 1000 mm,
    /// Aref 200000 mm², drag (2, 0, 0), lift (0, 0, 1), inlet 20 m/s. Returns the Review step's
    /// painted texts and the written controlDict.
    fn solved_mm_wing_case(label: &str) -> (Vec<String>, String) {
        let mut h = wing_wizard(label, LengthUnit::Millimetre);
        h.click_text(FORCE_MONITORING_LABEL.get());
        type_references(&mut h, &[FieldId::DragDirection], "(0, 0, 1)", "1.225");
        h.type_into(field_id(FieldId::DragDirection), "(2, 0, 0)");
        h.click_text("Next");
        let review = text_list(&h.click_text("Next"));
        assert_eq!(h.wizard.current_step(), WizardStep::Review);
        h.click_text("Write case");
        assert!(h.wizard.solved, "{:?}", h.wizard.error_messages);
        let control = std::fs::read_to_string(h.case_dir.join("system/controlDict")).unwrap();
        (review, control)
    }

    fn block<'a>(control: &'a str, name: &str) -> &'a str {
        let at = control
            .find(&format!("    {name}\n"))
            .unwrap_or_else(|| panic!("{name} missing: {control}"));
        let rest = &control[at..];
        &rest[..rest.find("\n    }\n").unwrap()]
    }

    /// TOR-03-vR41Xtr — the Review step showed the moment centre as (250, 0, 50) mm, And the
    /// "wing" forces and the forceCoeffs function objects each have `CofR (0.25 0 0.05)`.
    #[test]
    fn test_tor_03_vr41xtr_review_shows_mm_and_controldict_has_metres() {
        let (review, control) = solved_mm_wing_case("vr41xtr");
        assert!(
            review.contains(&"Moment centre: (250, 0, 50) mm".to_string()),
            "{review:?}"
        );
        for name in ["wing_forces", "forceCoeffs1"] {
            assert!(block(&control, name).contains("CofR            (0.25 0 0.05);"));
        }
    }

    /// TOR-03-M4puXO2 — the Review step showed reference length 1000 mm, reference area
    /// 200000 mm^2, and freestream speed 20 m/s (the inlet speed), And forceCoeffs has lRef 1,
    /// Aref 0.2, and magUInf 20.
    #[test]
    fn test_tor_03_m4puxo2_review_and_force_coeffs_values() {
        let (review, control) = solved_mm_wing_case("m4puxo2");
        for line in [
            "Reference length: 1000 mm",
            "Reference area: 200000 mm^2",
            "Freestream speed: 20 m/s (the inlet speed)",
        ] {
            assert!(review.contains(&line.to_string()), "{line}: {review:?}");
        }
        let coeffs = block(&control, "forceCoeffs1");
        for line in [
            "lRef            1;",
            "Aref            0.2;",
            "magUInf         20;",
        ] {
            assert!(coeffs.contains(line), "{line}: {coeffs}");
        }
    }

    /// TOR-03-CalFuzr — the Review step showed the freestream density as 1.225 kg/m^3, And the
    /// "wing" forces and forceCoeffs function objects each have "rho rhoInf;" and
    /// "rhoInf 1.225;".
    #[test]
    fn test_tor_03_calfuzr_review_and_rho_entries() {
        let (review, control) = solved_mm_wing_case("calfuzr");
        assert!(review.contains(&"Freestream density: 1.225 kg/m^3".to_string()));
        for name in ["wing_forces", "forceCoeffs1"] {
            let b = block(&control, name);
            assert!(b.contains("rho             rhoInf;"), "{name}: {b}");
            assert!(b.contains("rhoInf          1.225;"), "{name}: {b}");
        }
    }

    /// TOR-03-PgMEjaV — drag (2, 0, 0) and lift (0, 0, 1): the Review step showed drag
    /// direction (1, 0, 0), lift direction (0, 0, 1), and pitch axis (0, 1, 0) as lift x drag,
    /// And forceCoeffs has dragDir (1 0 0), liftDir (0 0 1), pitchAxis (0 1 0). (The coefficient
    /// output header on both OpenFOAM versions is the real-solver test in `gui/tests.rs`.)
    #[test]
    fn test_tor_03_pgmejav_review_shows_derived_pitch() {
        let (review, control) = solved_mm_wing_case("pgmejav");
        for line in [
            "Drag direction: (1, 0, 0)",
            "Lift direction: (0, 0, 1)",
            "Pitch axis: (0, 1, 0) as lift x drag",
        ] {
            assert!(review.contains(&line.to_string()), "{line}: {review:?}");
        }
        let coeffs = block(&control, "forceCoeffs1");
        for line in [
            "dragDir         (1 0 0);",
            "liftDir         (0 0 1);",
            "pitchAxis       (0 1 0);",
        ] {
            assert!(coeffs.contains(line), "{line}: {coeffs}");
        }
    }

    /// TOR-01-g7DEJr1 (GEO-08): Case Setup starts each geometry patch with the role its type
    /// implies — wall, inlet, outlet — and leaves a symmetry patch to the mesh's constraint type;
    /// the seeded roles are not recorded as edits.
    #[test]
    fn test_tor_01_g7dejr1_geometry_patch_types_seed_the_roles() {
        use geometry::patch::PatchKind;
        let mut geometry = PatchSet::default();
        for (name, kind) in [
            ("wing", PatchKind::Wall),
            ("inflow", PatchKind::Inlet),
            ("outflow", PatchKind::Outlet),
            ("mirror", PatchKind::Symmetry),
        ] {
            geometry.name_patch(&[0], name);
            geometry.patches.last_mut().unwrap().kind = kind;
        }
        let patches: Vec<MeshPatch> = geometry
            .patches
            .iter()
            .map(|p| MeshPatch {
                name: p.name.clone(),
                patch_type: Some(p.kind.openfoam_type().to_string()),
            })
            .collect();
        let mut wizard = CaseSetupWizard::default();
        wizard.start_with_geometry(SolverFamily::SteadyIncompressibleRans, &patches, &geometry);
        let roles: Vec<_> = wizard.wizard.patch_roles.iter().map(|p| p.role).collect();
        assert_eq!(
            roles,
            vec![
                Some(PatchRole::Wall),
                Some(PatchRole::Inlet),
                Some(PatchRole::Outlet),
                None
            ]
        );
        assert_eq!(
            wizard.wizard.patch_roles[3].constraint_type(),
            Some("symmetry")
        );
        assert!(
            wizard.take_pending_history().is_empty(),
            "seeded, not edited"
        );
    }
}

/// PHY-01: the physics wizard's starting answers.
pub const DEFAULT_PHYSICS: case_writer::physics::PhysicsChoice =
    case_writer::physics::PhysicsChoice {
        physics: case_writer::physics::PhysicsType::Incompressible,
        time: case_writer::physics::TimeTreatment::Steady,
        turbulence: case_writer::physics::TurbulenceApproach::Rans,
    };
/// UIX-03: what the empty Case Setup screen says when no solver family of the wizard fits the
/// Physics answers: the problem and what to choose instead.
pub fn no_family_message(physics: case_writer::physics::PhysicsChoice) -> String {
    ui_text::tr!(
        "case_setup_wizard.the_case_setup_wizard_has_no",
        label = physics.physics.label(),
        label2 = physics.time.label(),
        label3 = physics.turbulence.label()
    )
}

/// PHY-01: the physics wizard's heading.
pub const PHYSICS_HEADING: ui_text::Text = ui_text::text!("case_setup_wizard.physics_heading");

/// PHY-01: the solver line for `choice`: both distributions' solvers and the simulation type,
/// whether ORION writes such a case yet, or why the combination is not valid (`Err`).
pub fn physics_summary(choice: case_writer::physics::PhysicsChoice) -> Result<Vec<String>, String> {
    let s = case_writer::physics::solver_for(choice)?;
    let mut lines = vec![ui_text::tr!(
        "case_setup_wizard.solver_openfoam_v2406_foamrun_solver",
        v2406 = s.v2406,
        of11_module = s.of11_module,
        simulation_type = s.simulation_type
    )];
    if let Some(note) = s.note {
        lines.push(note.to_string());
    }
    lines.push(if s.orion_writes {
        ui_text::tr!("case_setup_wizard.orion_writes_this_case_choose_the").to_string()
    } else {
        ui_text::tr!("case_setup_wizard.orion_does_not_write_this_kind").to_string()
    });
    Ok(lines)
}

/// PHY-01: the physics wizard: physics type, time treatment and turbulence approach, and the
/// solver they give.
fn render_physics_wizard(
    ui: &mut egui::Ui,
    choice: &mut case_writer::physics::PhysicsChoice,
    help: &mut HelpMeChoose,
) {
    use case_writer::physics::{PhysicsType, TimeTreatment, TurbulenceApproach};
    ui.strong(PHYSICS_HEADING);
    egui::Grid::new("case_setup_physics_grid").show(ui, |ui| {
        let l = ui.label(ui_text::tr!("case_setup_wizard.physics_type"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_source("case_setup_physics_type")
                .selected_text(choice.physics.label())
                .show_ui(ui, |ui| {
                    for p in PhysicsType::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut choice.physics,
                            p,
                            p.label(),
                        )
                        .on_hover_text(crate::option_hints::physics_type(p));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "case_setup_wizard.what_is_being_modelled_incompressible"
                ))
                .labelled_by(l.id);
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "case.physics_type");
        });
        ui.end_row();
        let l = ui.label(ui_text::tr!("case_setup_wizard.time_treatment"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_source("case_setup_time_treatment")
                .selected_text(choice.time.label())
                .show_ui(ui, |ui| {
                    for t in TimeTreatment::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut choice.time,
                            t,
                            t.label(),
                        )
                        .on_hover_text(crate::option_hints::time_treatment(t));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "case_setup_wizard.steady_iterate_to_a_solution_or"
                ))
                .labelled_by(l.id);
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "case.time_treatment");
        });
        ui.end_row();
        let l = ui.label(ui_text::tr!("case_setup_wizard.turbulence"));
        egui::ComboBox::from_id_source("case_setup_turbulence_approach")
            .selected_text(choice.turbulence.label())
            .show_ui(ui, |ui| {
                for t in TurbulenceApproach::ALL {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut choice.turbulence,
                        t,
                        t.label(),
                    )
                    .on_hover_text(crate::option_hints::turbulence_approach(t));
                }
            })
            .response
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.how_turbulence_is_modelled_rans_les"
            ))
            .labelled_by(l.id);
        ui.end_row();
    });
    match physics_summary(*choice) {
        Ok(lines) => {
            for line in lines {
                ui.label(line);
            }
        }
        Err(reason) => {
            ui.colored_label(ui.visuals().error_fg_color, reason);
        }
    }
    if tool_button::action_button(ui, Icon::Help, HELP_ME_CHOOSE_LABEL.get())
        .on_hover_text(ui_text::tr!(
            "case_setup_wizard.answer_five_questions_and_get_a"
        ))
        .clicked()
    {
        help.open = !help.open;
    }
    if help.open {
        help.render(ui, choice);
    }
}

/// PHY-11: the button that starts Help Me Choose.
pub const HELP_ME_CHOOSE_LABEL: ui_text::Text =
    ui_text::text!("case_setup_wizard.help_me_choose_label");
pub const RECOMMEND_LABEL: ui_text::Text = ui_text::text!("case_setup_wizard.recommend_label");
pub const ACCEPT_LABEL: ui_text::Text = ui_text::text!("case_setup_wizard.accept_label");

/// PHY-11 / PHY-12: Help Me Choose: five questions, a recommendation with its reasons, and
/// Accept, which fills the Physics answers (each still changeable). Changing an answer and
/// pressing Recommend again gives a new recommendation.
pub struct HelpMeChoose {
    pub open: bool,
    pub answers: case_writer::physics::HelpAnswers,
    pub recommendation: Option<case_writer::physics::Recommendation>,
    pub accepted: bool,
}

impl Default for HelpMeChoose {
    fn default() -> Self {
        use case_writer::physics::*;
        HelpMeChoose {
            open: false,
            answers: HelpAnswers {
                speed: FlowSpeed::LowSpeed,
                geometry: FlowGeometry::ExternalBody,
                behaviour: Behaviour::Steady,
                goal: Goal::Forces,
                compute: Compute::Desktop,
            },
            recommendation: None,
            accepted: false,
        }
    }
}

fn help_combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    id: &str,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let before = *value;
    let l = ui.label(label);
    let selected = options
        .iter()
        .find(|(o, _)| *o == *value)
        .map_or("", |(_, t)| *t);
    egui::ComboBox::from_id_source(id)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (o, t) in options {
                crate::widgets::selectable::selectable_value(ui, value, *o, *t).on_hover_text(
                    ui_text::tr!("case_setup_wizard.answer_with", label = label, t = t),
                );
            }
        })
        .response
        .on_hover_text(ui_text::tr!("case_setup_wizard.choose_one", label = label))
        .labelled_by(l.id);
    ui.end_row();
    *value != before
}

impl HelpMeChoose {
    /// Recommend: works out the recommendation for the current answers.
    pub fn recommend(&mut self) {
        self.recommendation = Some(case_writer::physics::recommend(self.answers));
        self.accepted = false;
    }

    /// Accept: fills the Physics answers from the recommendation.
    pub fn accept(&mut self, choice: &mut case_writer::physics::PhysicsChoice) {
        if let Some(r) = &self.recommendation {
            *choice = r.choice;
            self.accepted = true;
        }
    }

    fn render(&mut self, ui: &mut egui::Ui, choice: &mut case_writer::physics::PhysicsChoice) {
        use case_writer::physics::*;
        let mut changed = false;
        egui::Grid::new("help_me_choose_grid").show(ui, |ui| {
            let a = &mut self.answers;
            changed |= help_combo(
                ui,
                ui_text::tr!("case_setup_wizard.flow_speed"),
                "help_speed",
                &mut a.speed,
                &[
                    (
                        FlowSpeed::Creeping,
                        ui_text::tr!("case_setup_wizard.very_slow_or_tiny_re_below"),
                    ),
                    (
                        FlowSpeed::LowSpeed,
                        ui_text::tr!("case_setup_wizard.below_mach_0_3"),
                    ),
                    (
                        FlowSpeed::Transonic,
                        ui_text::tr!("case_setup_wizard.mach_0_3_to_1_2"),
                    ),
                    (
                        FlowSpeed::Supersonic,
                        ui_text::tr!("case_setup_wizard.mach_1_2_to_5"),
                    ),
                    (
                        FlowSpeed::Hypersonic,
                        ui_text::tr!("case_setup_wizard.mach_5_and_above"),
                    ),
                ],
            );
            changed |= help_combo(
                ui,
                ui_text::tr!("case_setup_wizard.geometry"),
                "help_geometry",
                &mut a.geometry,
                &[
                    (
                        FlowGeometry::ExternalBody,
                        ui_text::tr!("case_setup_wizard.flow_around_a_body"),
                    ),
                    (
                        FlowGeometry::Internal,
                        ui_text::tr!("case_setup_wizard.flow_inside_a_duct_intake_or"),
                    ),
                    (
                        FlowGeometry::FreeSurface,
                        ui_text::tr!("case_setup_wizard.a_free_surface_liquid_and_gas"),
                    ),
                    (
                        FlowGeometry::Combustor,
                        ui_text::tr!("case_setup_wizard.burning_fuel"),
                    ),
                    (
                        FlowGeometry::ParticleLaden,
                        ui_text::tr!("case_setup_wizard.particles_or_droplets_in_the_flow"),
                    ),
                ],
            );
            changed |= help_combo(
                ui,
                ui_text::tr!("case_setup_wizard.steady_or_unsteady"),
                "help_behaviour",
                &mut a.behaviour,
                &[
                    (
                        Behaviour::Steady,
                        ui_text::tr!("case_setup_wizard.it_settles_attached_flow_cruise"),
                    ),
                    (
                        Behaviour::Unsteady,
                        ui_text::tr!("case_setup_wizard.it_keeps_changing_shedding_separation"),
                    ),
                ],
            );
            changed |= help_combo(
                ui,
                ui_text::tr!("case_setup_wizard.what_you_want_to_learn"),
                "help_goal",
                &mut a.goal,
                &[
                    (
                        Goal::Forces,
                        ui_text::tr!("case_setup_wizard.forces_and_moments"),
                    ),
                    (
                        Goal::Pressures,
                        ui_text::tr!("case_setup_wizard.surface_pressures_and_flow_patterns"),
                    ),
                    (
                        Goal::UnsteadyLoads,
                        ui_text::tr!("case_setup_wizard.unsteady_loads_buffet_or_noise"),
                    ),
                    (
                        Goal::HeatTransfer,
                        ui_text::tr!("case_setup_wizard.heat_transfer_and_temperatures"),
                    ),
                ],
            );
            changed |= help_combo(
                ui,
                ui_text::tr!("case_setup_wizard.compute_available"),
                "help_compute",
                &mut a.compute,
                &[
                    (
                        Compute::Desktop,
                        ui_text::tr!("case_setup_wizard.a_desktop_up_to_8_cores"),
                    ),
                    (
                        Compute::Workstation,
                        ui_text::tr!("case_setup_wizard.a_workstation_16_to_64_cores"),
                    ),
                    (
                        Compute::Cluster,
                        ui_text::tr!("case_setup_wizard.a_cluster_hundreds_of_cores"),
                    ),
                ],
            );
        });
        if changed {
            self.recommendation = None;
            self.accepted = false;
        }
        if ui
            .button(RECOMMEND_LABEL)
            .on_hover_text(ui_text::tr!(
                "case_setup_wizard.suggest_a_solver_and_setup_from"
            ))
            .clicked()
        {
            self.recommend();
        }
        if let Some(r) = &self.recommendation {
            let solver = solver_for(r.choice).map(|s| s.v2406).unwrap_or("");
            ui.strong(ui_text::tr!(
                "case_setup_wizard.recommended",
                label = r.choice.physics.label(),
                label2 = r.choice.time.label(),
                label3 = r.choice.turbulence.label(),
                solver = solver
            ));
            for reason in &r.reasons {
                ui.label(format!("• {reason}"));
            }
            if self.accepted {
                ui.label(ui_text::tr!(
                    "case_setup_wizard.accepted_the_physics_answers_above_are"
                ));
            } else if ui
                .button(ACCEPT_LABEL)
                .on_hover_text(ui_text::tr!(
                    "case_setup_wizard.fill_in_the_physics_answers_with"
                ))
                .clicked()
            {
                self.accept(choice);
            }
        }
    }
}

#[cfg(test)]
mod physics_wizard_tests {
    use super::*;
    use case_writer::physics::{PhysicsChoice, PhysicsType, TimeTreatment, TurbulenceApproach};

    /// PHY-01: the wizard's line for the default answers names simpleFoam and the OpenFOAM 11
    /// module and says ORION writes it; a compressible transient LES names rhoPimpleFoam and
    /// says ORION does not write it yet; a steady LES gives the reason and the fix.
    #[test]
    fn test_phy_01_wizard_summary_names_the_solver_or_the_fix() {
        let lines = physics_summary(DEFAULT_PHYSICS).unwrap();
        assert_eq!(
            lines[0],
            "Solver: simpleFoam (OpenFOAM v2406), foamRun -solver incompressibleFluid \
             (OpenFOAM 11); simulationType RAS."
        );
        assert!(lines[1].starts_with("ORION writes this case"));
        let les = PhysicsChoice {
            physics: PhysicsType::Compressible,
            time: TimeTreatment::Transient,
            turbulence: TurbulenceApproach::Les,
        };
        let lines = physics_summary(les).unwrap();
        assert!(lines[0].starts_with("Solver: rhoPimpleFoam"));
        assert!(lines[0].ends_with("simulationType LES."));
        assert!(lines[1].starts_with("ORION does not write this kind of case yet"));
        let steady_les = PhysicsChoice {
            time: TimeTreatment::Steady,
            ..les
        };
        assert!(physics_summary(steady_les)
            .unwrap_err()
            .contains("Choose Transient"));
    }
}

#[cfg(test)]
mod help_me_choose_tests {
    use super::*;
    use case_writer::physics::*;

    /// PHY-12: Accept fills every Physics answer from the recommendation; each can then be
    /// changed; changing a question and pressing Recommend again gives a new recommendation.
    #[test]
    fn test_phy_12_accept_fills_the_answers_and_they_stay_changeable() {
        let mut help = HelpMeChoose::default();
        let mut choice = DEFAULT_PHYSICS;
        help.answers.speed = FlowSpeed::Transonic;
        help.answers.behaviour = Behaviour::Unsteady;
        help.answers.goal = Goal::UnsteadyLoads;
        help.answers.compute = Compute::Cluster;
        help.recommend();
        help.accept(&mut choice);
        assert_eq!(
            choice,
            PhysicsChoice {
                physics: PhysicsType::Compressible,
                time: TimeTreatment::Transient,
                turbulence: TurbulenceApproach::Des,
            }
        );
        assert!(help.accepted);
        choice.turbulence = TurbulenceApproach::Rans;
        assert!(physics_summary(choice).unwrap()[0].starts_with("Solver: rhoPimpleFoam"));
        help.answers.speed = FlowSpeed::Hypersonic;
        help.recommend();
        assert!(!help.accepted);
        help.accept(&mut choice);
        assert_eq!(choice.physics, PhysicsType::Hypersonic);
    }
}

#[cfg(test)]
mod chemistry_import_tests {
    use super::*;
    use case_writer::reacting_chemistry::{REACTIONS_BODY, THERMO_BODY};

    fn write(name: &str, text: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-adv34-ui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    /// ADV-34: importing the two files sets the chemistry, records it in the change history and
    /// sends a solved case back to Solve.
    #[test]
    fn test_adv_34_import_sets_the_chemistry_and_records_the_change() {
        let mut wizard = CaseSetupWizard {
            solved: true,
            ..Default::default()
        };
        let r = write("reactions", REACTIONS_BODY);
        let t = write("thermo.compressibleGas", THERMO_BODY);
        wizard.import_chemistry_from(&r, &t);
        let c = wizard.wizard.imported_chemistry.as_ref().expect("imported");
        assert_eq!(c.species.len(), 5);
        assert!(!wizard.solved, "Solve writes the case again");
        let entries = wizard.take_pending_history();
        let entry = entries
            .iter()
            .find(|e| e.field.as_deref() == Some("Chemistry"))
            .unwrap();
        assert_eq!(entry.old_value.as_deref(), Some("built-in"));
        assert!(entry.new_value.as_deref().unwrap().contains("5 species"));
        assert!(matches!(wizard.chemistry_note, Some(Ok(_))));
        // Back to the built-in chemistry.
        wizard.set_chemistry(None, "built-in chemistry");
        assert!(wizard.wizard.imported_chemistry.is_none());
    }

    /// ADV-34: a bad file keeps the chemistry as it was and says what to fix, next to the button.
    #[test]
    fn test_adv_34_a_bad_import_keeps_the_chemistry_and_names_the_fix() {
        let mut wizard = CaseSetupWizard::default();
        let r = write(
            "bad-reactions",
            "species ( O2 N2 XX );\nreactions { a { } }",
        );
        let t = write("bad-thermo", THERMO_BODY);
        wizard.import_chemistry_from(&r, &t);
        assert!(wizard.wizard.imported_chemistry.is_none());
        let Some(Err(e)) = &wizard.chemistry_note else {
            panic!("an error is shown");
        };
        assert!(
            e.contains("bad-reactions") && e.contains("import again"),
            "{e}"
        );
        let missing = std::path::Path::new("/no/such/reactions");
        wizard.import_chemistry_from(missing, &t);
        let Some(Err(e)) = &wizard.chemistry_note else {
            panic!("an error is shown");
        };
        assert!(e.contains("Choose a file you can open"), "{e}");
    }
}
