//! The History & Trust screen's Credibility Record card (Epic KbcEj8T): all four items
//! for a run — a missing one marked "Not Done" — the library reference each basis cites, and
//! "Attach to Report". Composes the S-06 wireframe's `Card`/`Table` and `Toast` regions.
//! TOR-07-96GojK7 / TOR-07-vX3k9qZ / TOR-07-6iiNBJ9.

use crate::widgets::error_banner::ErrorBanner;
use numerical_trust::assumptions::{self, SetupFacts};
use numerical_trust::credibility::{
    build_record_with, CredibilityRecord, CredibilityStore, ItemStatus, RunBases,
};
use numerical_trust::criteria::{
    measured_coefficients, parse_criterion, CriterionField, Measured, Quantity, ToleranceUnit,
};
use numerical_trust::reference_library::LIBRARY;
use numerical_trust::study::StudyStore;
use run_control::history::{RunHistory, RunStatusRecord};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CredibilityState {
    Loading,
    Empty,
    Error,
    Populated,
}

pub const EMPTY_TEXT: ui_text::Text = ui_text::text!("credibility_record.empty_text");
/// MIL-02: the acceptability section's heading and form labels.
pub const ACCEPTABILITY_HEADING: ui_text::Text =
    ui_text::text!("credibility_record.acceptability_heading");
pub const INTENDED_USE_LABEL: ui_text::Text =
    ui_text::text!("credibility_record.intended_use_label");
pub const REFERENCE_LABEL: ui_text::Text = ui_text::text!("credibility_record.reference_label");
pub const TOLERANCE_LABEL: ui_text::Text = ui_text::text!("credibility_record.tolerance_label");
pub const ADD_CRITERION_LABEL: ui_text::Text =
    ui_text::text!("credibility_record.add_criterion_label");
/// MIL-05: the label of the register's entry field.
pub const ADD_ASSUMPTION_LABEL: ui_text::Text =
    ui_text::text!("credibility_record.add_assumption_label");
pub const COMPLIANCE_HEADING: ui_text::Text =
    ui_text::text!("credibility_record.compliance_heading");
pub const VV_EXPORT_LABEL: ui_text::Text = ui_text::text!("credibility_record.vv_export_label");
pub const FAA_EXPORT_LABEL: ui_text::Text = ui_text::text!("credibility_record.faa_export_label");
pub const EVIDENCE_EXPORT_LABEL: ui_text::Text =
    ui_text::text!("credibility_record.evidence_export_label");
pub const AUTHOR_LABEL: ui_text::Text = ui_text::text!("credibility_record.author_label");
pub const ATTACHED_TOAST: ui_text::Text = ui_text::text!("credibility_record.attached_toast");
const TOAST_SECONDS: f64 = 4.0;

#[derive(Default)]
pub struct CredibilityPanel {
    project_dir: PathBuf,
    project_name: String,
    /// Whether the card is shown ("View Credibility Record").
    pub visible: bool,
    pub state_override: Option<CredibilityState>,
    runs: RunHistory,
    store: CredibilityStore,
    pub selected_run: Option<String>,
    pub record: Option<CredibilityRecord>,
    pub error: Option<ErrorBanner>,
    /// Set by "Attach to Report"; the app moves it into the Post-Processing report.
    pub attach_request: Option<Vec<String>>,
    /// The toast's text and the time (egui seconds) it was shown.
    pub toast: Option<(String, f64)>,
    /// TOR-06-7j3FtMm: set by the app while the mesh is out of date (what
    /// `OutOfDate::flag_detail` says): the record is then marked as built on an out-of-date
    /// mesh in its card and in its report lines.
    pub out_of_date_mesh: Option<String>,
    /// MIL-05: what Case Setup and the mesh say, set by the app; the register's entries from
    /// the setup are written from it.
    pub setup_facts: SetupFacts,
    /// MIL-05: the "Add assumption" field's text.
    pub new_assumption: String,
    /// MIL-05: why the last added entry was refused, shown next to the field.
    pub assumption_error: Option<String>,
    /// MIL-02: the selected run's settled force coefficients (read on rebuild).
    pub measured: Option<Measured>,
    /// MIL-02: the "Add criterion" form.
    pub criterion_form: CriterionForm,
    /// MIL-02: the intended-use field's text, saved when it loses focus.
    pub intended_use_text: String,
    /// MIL-01: the author's name field, saved when it loses focus.
    pub author_text: String,
    /// FAA-01: the compliance claim form for the selected run.
    pub compliance_form: numerical_trust::compliance::ComplianceLink,
    /// FAA-01: why the claim was refused or could not be saved, next to the form.
    pub compliance_error: Option<String>,
    /// MIL-01: "Export V&V report…" was pressed; the app asks where to save.
    pub vv_export_request: bool,
    /// MIL-01: what the last export did, or why it failed.
    pub vv_note: Option<Result<String, String>>,
    /// MIL-06: "Export evidence package…" was pressed; the app asks for the folder.
    pub evidence_export_request: bool,
    /// FAA-04: "Export FAA report…" was pressed.
    pub faa_export_request: bool,
    /// NUM-09: the selected run's coefficients with their numerical uncertainty, read on
    /// rebuild (mesh part from the covering study, iteration part from the history).
    pub analysis: Vec<String>,
    /// MIL-04: the measured data set loaded in Study Results, set by the app; the reports cite
    /// it with its pedigree and mark a missing one.
    pub measured_data: Option<crate::measured_data::MeasuredTable>,
    /// NUM-15: the checkMesh rows of the project's mesh, set by the app; `None` until the mesh
    /// was checked.
    pub mesh_checks: Option<Vec<meshing::quality_parser::QualityCheck>>,
}

/// MIL-02: the "Add criterion" form's fields and its last errors (each next to its field).
pub struct CriterionForm {
    pub quantity: Quantity,
    pub reference: String,
    pub tolerance: String,
    pub unit: ToleranceUnit,
    pub errors: Vec<(CriterionField, String)>,
    pub save_error: Option<String>,
}

impl Default for CriterionForm {
    fn default() -> Self {
        Self {
            quantity: Quantity::Cd,
            reference: String::new(),
            tolerance: String::new(),
            unit: ToleranceUnit::PercentOfReference,
            errors: Vec::new(),
            save_error: None,
        }
    }
}

impl CredibilityPanel {
    /// Reads the project's run history (`<project>.runs.json`) and recorded bases
    /// (`<project>.credibility.json`), selects the latest converged run (else the latest run),
    /// and builds its record. Synchronous local reads, like the Change History region.
    pub fn open(
        &mut self,
        project_dir: &Path,
        project_name: &str,
        studies: &StudyStore,
        base_case: &Path,
    ) {
        self.project_dir = project_dir.to_path_buf();
        self.project_name = project_name.to_string();
        self.state_override = Some(CredibilityState::Loading);
        self.error = None;
        let runs_path = project_dir.join(format!("{project_name}.runs.json"));
        let runs = if runs_path.exists() {
            RunHistory::load(&runs_path)
        } else {
            Ok(RunHistory::default())
        };
        let store = CredibilityStore::load(project_dir, project_name);
        match (runs, store) {
            (Ok(runs), Ok(store)) => {
                self.runs = runs;
                self.store = store;
                self.intended_use_text = self.store.acceptability.intended_use.clone();
                self.author_text = self.store.author.clone();
                self.selected_run = self
                    .runs
                    .records
                    .iter()
                    .rev()
                    .find(|r| r.status == RunStatusRecord::Converged)
                    .or_else(|| self.runs.records.last())
                    .map(|r| r.id.clone());
                self.state_override = None;
                self.rebuild(studies, base_case);
            }
            _ => {
                self.state_override = None;
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!("credibility_record.could_not_load_the_credibility_record"),
                    ui_text::tr!("credibility_record.open_the_project_folder_to_check"),
                    ui_text::tr!("credibility_record.retry"),
                ));
            }
        }
    }

    pub fn state(&self) -> CredibilityState {
        if let Some(s) = self.state_override {
            return s;
        }
        if self.error.is_some() {
            CredibilityState::Error
        } else if self.record.is_none() {
            CredibilityState::Empty
        } else {
            CredibilityState::Populated
        }
    }

    pub fn bases(&self) -> RunBases {
        self.selected_run
            .as_deref()
            .map(|id| self.store.bases_for(id))
            .unwrap_or_default()
    }

    /// TOR-06-7j3FtMm: marks (or, with `None`, un-marks) the shown record as built on an
    /// out-of-date mesh.
    pub fn set_out_of_date_mesh(&mut self, detail: Option<String>) {
        if let Some(record) = &mut self.record {
            record.out_of_date_mesh.clone_from(&detail);
        }
        self.out_of_date_mesh = detail;
    }

    /// TOR-07-96GojK7: rebuilds the four-item record for the selected run.
    pub fn rebuild(&mut self, studies: &StudyStore, base_case: &Path) {
        self.record = None;
        let Some(run) = self
            .selected_run
            .as_deref()
            .and_then(|id| self.runs.records.iter().find(|r| r.id == id))
        else {
            return;
        };
        // Issue #40: only a study that covers this run counts for its mesh convergence; else
        // the item says why none does.
        let study = studies.mesh_study_for_run(base_case, &run.id);
        // MIL-02: the run's own case folder (older histories have none: the base case).
        let case_dir = run.case_dir.as_deref().unwrap_or(base_case);
        self.measured = measured_coefficients(case_dir);
        self.analysis = crate::vv_inputs::analysis_lines(
            case_dir,
            self.measured.as_ref(),
            match study {
                numerical_trust::study::MeshStudy::Covers(s) => Some(s),
                _ => None,
            },
        );
        let evidence = self.evidence();
        match build_record_with(run, study, &self.bases(), &evidence) {
            Ok(record) => {
                self.record = Some(
                    record
                        .with_out_of_date_mesh(self.out_of_date_mesh.clone())
                        .with_assumptions(self.assumptions()),
                );
                self.refresh_acceptability();
                self.load_compliance();
                self.error = None;
            }
            Err(e) => {
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "credibility_record.could_not_build_the_credibility_record",
                        e = e
                    ),
                    ui_text::tr!("credibility_record.choose_the_code_verification_and"),
                    ui_text::tr!("credibility_record.clear_bases"),
                ));
            }
        }
    }

    /// NUM-15: what the app holds for the selected run beyond the run history: the mesh's
    /// checkMesh rows, the coefficients' uncertainty lines, and the measured-data set.
    fn evidence(&self) -> numerical_trust::credibility::RunEvidence {
        numerical_trust::credibility::RunEvidence {
            mesh_checks: self.mesh_checks.clone(),
            uncertainty: self.analysis.clone(),
            measured_comparison: self
                .measured_data
                .as_ref()
                .map(|t| (t.file_name.clone(), t.rows.len())),
        }
    }

    /// NUM-15: the mesh's checks (or the measured data) changed; the shown record's items follow.
    pub fn refresh_evidence(&mut self) {
        use numerical_trust::credibility::{
            comparison_status, mesh_checks_status, uncertainty_status, ItemKind,
        };
        let evidence = self.evidence();
        if let Some(record) = &mut self.record {
            for item in &mut record.items {
                match item.kind {
                    ItemKind::MeshChecks => {
                        item.status = mesh_checks_status(evidence.mesh_checks.as_deref());
                    }
                    ItemKind::Uncertainty => {
                        item.status = uncertainty_status(&evidence.uncertainty);
                    }
                    ItemKind::ValidationComparison => {
                        item.status = comparison_status(evidence.measured_comparison.as_ref());
                    }
                    _ => {}
                }
            }
        }
    }

    /// NUM-15: sets the mesh's checks, refreshing the record when they changed.
    pub fn set_mesh_checks(&mut self, checks: Option<Vec<meshing::quality_parser::QualityCheck>>) {
        if self.mesh_checks != checks {
            self.mesh_checks = checks;
            self.refresh_evidence();
        }
    }

    /// NUM-15: sets the measured-data set the result is compared with, refreshing the record
    /// when it changed.
    pub fn set_measured_data(&mut self, table: Option<crate::measured_data::MeasuredTable>) {
        if self.measured_data != table {
            self.measured_data = table;
            self.refresh_evidence();
        }
    }

    /// FAA-01: the selected run's claim goes into the form and the shown record.
    fn load_compliance(&mut self) {
        self.compliance_error = None;
        self.compliance_form = self
            .selected_run
            .as_deref()
            .and_then(|id| self.store.compliance.get(id))
            .cloned()
            .unwrap_or_default();
        self.refresh_compliance();
    }

    fn refresh_compliance(&mut self) {
        let lines = self
            .selected_run
            .as_deref()
            .and_then(|id| self.store.compliance.get(id))
            .map(|l| l.lines())
            .unwrap_or_default();
        if let Some(record) = &mut self.record {
            record.compliance = Some(lines);
        }
    }

    /// FAA-01: links the selected run to the claim in the form. A claim missing its section,
    /// plan item or statement is refused by name.
    pub fn save_compliance(&mut self) -> bool {
        let Some(id) = self.selected_run.clone() else {
            return false;
        };
        if let Some(problem) = self.compliance_form.problem() {
            self.compliance_error = Some(problem);
            return false;
        }
        let before = self
            .store
            .compliance
            .insert(id.clone(), self.compliance_form.clone());
        if let Err(e) = self.store.save(&self.project_dir, &self.project_name) {
            match before {
                Some(b) => self.store.compliance.insert(id, b),
                None => self.store.compliance.remove(&id),
            };
            self.compliance_error = Some(ui_text::tr!(
                "credibility_record.could_not_save_the_compliance_claim",
                e = e
            ));
            return false;
        }
        self.compliance_error = None;
        self.refresh_compliance();
        true
    }

    /// FAA-01: removes the selected run's claim, so its outputs show none.
    pub fn clear_compliance(&mut self) {
        let Some(id) = self.selected_run.clone() else {
            return;
        };
        if let Some(before) = self.store.compliance.remove(&id) {
            if let Err(e) = self.store.save(&self.project_dir, &self.project_name) {
                self.store.compliance.insert(id, before);
                self.compliance_error = Some(ui_text::tr!(
                    "credibility_record.could_not_remove_the_compliance_claim",
                    e = e
                ));
                return;
            }
        }
        self.compliance_form = Default::default();
        self.compliance_error = None;
        self.refresh_compliance();
    }

    /// MIL-01: sets the author the V&V report names.
    pub fn set_author(&mut self, text: &str) -> bool {
        let before = self.store.author.clone();
        if before == text.trim() {
            return true;
        }
        self.store.author = text.trim().to_string();
        match self.store.save(&self.project_dir, &self.project_name) {
            Ok(()) => true,
            Err(e) => {
                self.store.author = before;
                self.vv_note = Some(Err(ui_text::tr!(
                    "credibility_record.could_not_save_the_author_check",
                    e = e
                )));
                false
            }
        }
    }

    /// MIL-01: the V&V report of the selected run, or `None` with no run or record.
    pub fn vv_report_text(&self, base_case: &Path, now: &str) -> Option<String> {
        let record = self.record.as_ref()?;
        let run = self
            .selected_run
            .as_deref()
            .and_then(|id| self.runs.records.iter().find(|r| r.id == id))?;
        let case_dir = run.case_dir.as_deref().unwrap_or(base_case);
        let mut inputs = crate::vv_inputs::gather(
            run,
            case_dir,
            record,
            &self.store,
            self.measured.as_ref(),
            &self.analysis,
            now,
        );
        if let Some(table) = &self.measured_data {
            crate::vv_inputs::add_measured_data(&mut inputs, table);
        }
        Some(numerical_trust::vv_report::render(&inputs))
    }

    /// FAA-04: the validation and analysis report of the selected run, made from the same data
    /// as the V&V report.
    pub fn faa_report_text(&self, base_case: &Path, now: &str) -> Option<String> {
        let record = self.record.as_ref()?;
        let run = self
            .selected_run
            .as_deref()
            .and_then(|id| self.runs.records.iter().find(|r| r.id == id))?;
        let case_dir = run.case_dir.as_deref().unwrap_or(base_case);
        let mut vv = crate::vv_inputs::gather(
            run,
            case_dir,
            record,
            &self.store,
            self.measured.as_ref(),
            &self.analysis,
            now,
        );
        if let Some(table) = &self.measured_data {
            crate::vv_inputs::add_measured_data(&mut vv, table);
        }
        let bases = self.store.bases_for(&run.id);
        let basis = bases
            .validation
            .as_deref()
            .and_then(numerical_trust::reference_library::find)
            .map(numerical_trust::credibility::reference_text);
        let ranges = {
            let file = self
                .project_dir
                .join(format!("{}.validation.json", self.project_name));
            std::fs::read(file)
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .map(|v| {
                    vec![ui_text::tr!(
                        "credibility_record.validation_ranges_of_the_study",
                        v = v
                    )]
                })
                .unwrap_or_default()
        };
        let mut ranges = ranges;
        if let Some(table) = &self.measured_data {
            ranges.extend(table.pedigree_report_lines());
        }
        let inputs = crate::vv_inputs::faa_inputs(&vv, basis, ranges, &self.analysis);
        Some(numerical_trust::faa_report::render(&inputs))
    }

    /// FAA-04: writes the validation and analysis report to `path`, noting what happened.
    pub fn export_faa_report_to(&mut self, path: &Path, base_case: &Path, now: &str) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned()) // path-ok: a file name
            .unwrap_or_default();
        self.vv_note = Some(match self.faa_report_text(base_case, now) {
            None => Err(
                ui_text::tr!("credibility_record.there_is_no_credibility_record_to").to_string(),
            ),
            Some(text) => match project_store::atomic_write::atomic_write(path, text.as_bytes()) {
                Ok(()) => Ok(ui_text::tr!(
                    "credibility_record.exported_the_validation_and_analysis",
                    name = name
                )),
                Err(e) => Err(ui_text::tr!(
                    "credibility_record.could_not_write_choose_a_folder",
                    name = name,
                    e = e
                )),
            },
        });
    }

    /// MIL-06: writes the selected run's evidence package into the new folder `dest`.
    pub fn export_evidence_to(
        &mut self,
        dest: &Path,
        base_case: &Path,
        marking: &project_store::marking::HandlingMarking,
        now: &str,
    ) {
        let folder = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
            .unwrap_or_default();
        let (Some(record), Some(run), Some(vv_report)) = (
            self.record.as_ref(),
            self.selected_run
                .as_deref()
                .and_then(|id| self.runs.records.iter().find(|r| r.id == id)),
            self.vv_report_text(base_case, now),
        ) else {
            self.vv_note = Some(Err(ui_text::tr!(
                "credibility_record.there_is_no_credibility_record_to_2"
            )
            .to_string()));
            return;
        };
        let compliance = self
            .store
            .compliance
            .get(&run.id)
            .map(|l| l.lines())
            .unwrap_or_default();
        let lines = record.report_lines();
        let faa_report = self.faa_report_text(base_case, now).unwrap_or_default();
        let inputs = crate::evidence_package::PackageInputs {
            project_dir: &self.project_dir,
            project_name: &self.project_name,
            case_dir: run.case_dir.as_deref().unwrap_or(base_case),
            run_id: &run.id,
            run_log: run.log_path.as_deref(),
            credibility_lines: &lines,
            vv_report: &vv_report,
            faa_report: &faa_report,
            compliance: &compliance,
            now,
            marking,
        };
        self.vv_note = Some(
            match crate::evidence_package::export_package(&inputs, dest) {
                Ok(report) => Ok(report.summary(&folder)),
                Err(e) => Err(e.to_string()),
            },
        );
    }

    /// MIL-01: writes the V&V report to `path`, noting what happened.
    pub fn export_vv_report_to(&mut self, path: &Path, base_case: &Path, now: &str) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.vv_note = Some(match self.vv_report_text(base_case, now) {
            None => Err(
                ui_text::tr!("credibility_record.there_is_no_credibility_record_to").to_string(),
            ),
            Some(text) => match project_store::atomic_write::atomic_write(path, text.as_bytes()) {
                Ok(()) => Ok(ui_text::tr!(
                    "credibility_record.exported_the_v_v_report_to",
                    name = name
                )),
                Err(e) => Err(ui_text::tr!(
                    "credibility_record.could_not_write_choose_a_folder",
                    name = name,
                    e = e
                )),
            },
        });
    }

    /// MIL-02: puts the intended use and each criterion's outcome into the shown record.
    fn refresh_acceptability(&mut self) {
        let lines = self
            .store
            .acceptability
            .report_lines(self.measured.as_ref());
        if let Some(record) = &mut self.record {
            record.acceptability = Some(lines);
        }
    }

    /// MIL-02: saves the store after a change to the acceptability section; on failure puts
    /// `undo` back and says why next to the form.
    fn save_acceptability(&mut self, undo: numerical_trust::criteria::Acceptability) -> bool {
        match self.store.save(&self.project_dir, &self.project_name) {
            Ok(()) => {
                self.criterion_form.save_error = None;
                self.refresh_acceptability();
                true
            }
            Err(e) => {
                self.store.acceptability = undo;
                self.criterion_form.save_error = Some(ui_text::tr!(
                    "credibility_record.could_not_save_the_acceptability_criteria",
                    e = e
                ));
                false
            }
        }
    }

    /// MIL-02: sets the study's intended use.
    pub fn set_intended_use(&mut self, text: &str) -> bool {
        let before = self.store.acceptability.clone();
        if before.intended_use == text.trim() {
            return true;
        }
        self.store.acceptability.intended_use = text.trim().to_string();
        self.save_acceptability(before)
    }

    /// MIL-02: adds the criterion typed into the form; errors go next to their fields.
    pub fn add_criterion(&mut self) -> bool {
        let form = &self.criterion_form;
        match parse_criterion(form.quantity, &form.reference, &form.tolerance, form.unit) {
            Ok(criterion) => {
                let before = self.store.acceptability.clone();
                self.store.acceptability.criteria.push(criterion);
                if self.save_acceptability(before) {
                    self.criterion_form.errors.clear();
                    self.criterion_form.reference.clear();
                    self.criterion_form.tolerance.clear();
                    true
                } else {
                    false
                }
            }
            Err(errors) => {
                self.criterion_form.errors = errors;
                false
            }
        }
    }

    /// MIL-02: removes criterion `index`.
    pub fn remove_criterion(&mut self, index: usize) {
        if index < self.store.acceptability.criteria.len() {
            let before = self.store.acceptability.clone();
            self.store.acceptability.criteria.remove(index);
            self.save_acceptability(before);
        }
    }

    /// MIL-02: the intended use field, each criterion with PASS / FAIL and its measured value,
    /// and the "Add criterion" form (labelled fields, errors next to the field that has them,
    /// focus on the first one).
    fn render_acceptability(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(ACCEPTABILITY_HEADING).strong());
        ui.horizontal(|ui| {
            let label = ui.label(INTENDED_USE_LABEL);
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut self.intended_use_text)
                        .desired_width(420.0)
                        .hint_text(ui_text::tr!("credibility_record.e_g_cruise_drag_of_the")),
                )
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.the_decision_the_results_are_meant"
                ));
            if field.lost_focus() {
                let text = self.intended_use_text.clone();
                self.set_intended_use(&text);
            }
        });
        let results = self.store.acceptability.judge(self.measured.as_ref());
        if results.is_empty() {
            ui.label(ui_text::tr!(
                "credibility_record.no_acceptability_criteria_set_add_one"
            ));
        }
        let error_color = ui.visuals().error_fg_color;
        let mut remove = None;
        for (i, result) in results.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                if result.pass == Some(false) {
                    ui.colored_label(error_color, result.line());
                } else {
                    ui.label(result.line());
                }
                if ui
                    .push_id(("remove_criterion", i), |ui| {
                        ui.small_button(ui_text::tr!("credibility_record.remove"))
                            .on_hover_text(ui_text::tr!(
                                "credibility_record.delete_this_acceptability_criterion"
                            ))
                    })
                    .inner
                    .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.remove_criterion(i);
        }

        let error_for = |field: CriterionField, errors: &[(CriterionField, String)]| {
            errors
                .iter()
                .find(|(f, _)| *f == field)
                .map(|(_, e)| e.clone())
        };
        let mut first_bad = None;
        ui.horizontal_wrapped(|ui| {
            let q_label = ui.label(ui_text::tr!("credibility_record.quantity"));
            egui::ComboBox::from_id_source("criterion_quantity")
                .selected_text(self.criterion_form.quantity.label())
                .show_ui(ui, |ui| {
                    for q in Quantity::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.criterion_form.quantity,
                            q,
                            q.label(),
                        )
                        .on_hover_text(crate::option_hints::criterion_quantity(q));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "credibility_record.the_result_the_criterion_judges"
                ))
                .labelled_by(q_label.id);
            let r_label = ui.label(REFERENCE_LABEL);
            let reference = ui
                .add(
                    egui::TextEdit::singleline(&mut self.criterion_form.reference)
                        .desired_width(80.0),
                )
                .labelled_by(r_label.id)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.the_value_the_result_is_compared"
                ));
            let t_label = ui.label(TOLERANCE_LABEL);
            let tolerance = ui
                .add(
                    egui::TextEdit::singleline(&mut self.criterion_form.tolerance)
                        .desired_width(60.0),
                )
                .labelled_by(t_label.id)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.how_far_the_result_may_differ"
                ));
            let u_label = ui.label(ui_text::tr!("credibility_record.tolerance_unit"));
            egui::ComboBox::from_id_source("criterion_unit")
                .selected_text(self.criterion_form.unit.label())
                .show_ui(ui, |ui| {
                    for u in ToleranceUnit::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.criterion_form.unit,
                            u,
                            u.label(),
                        )
                        .on_hover_text(crate::option_hints::tolerance_unit(u));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "credibility_record.read_the_tolerance_as_a_percentage"
                ))
                .labelled_by(u_label.id);
            let add = ui.button(ADD_CRITERION_LABEL).on_hover_text(ui_text::tr!(
                "credibility_record.record_this_criterion_for_the_intended"
            ));
            if add.clicked() && !self.add_criterion() {
                first_bad = self.criterion_form.errors.first().map(|(f, _)| match f {
                    CriterionField::Reference => reference.id,
                    CriterionField::Tolerance => tolerance.id,
                });
            }
        });
        if let Some(id) = first_bad {
            ui.memory_mut(|m| m.request_focus(id));
        }
        for field in [CriterionField::Reference, CriterionField::Tolerance] {
            if let Some(e) = error_for(field, &self.criterion_form.errors) {
                let name = match field {
                    CriterionField::Reference => REFERENCE_LABEL,
                    CriterionField::Tolerance => TOLERANCE_LABEL,
                };
                ui.colored_label(error_color, format!("{name}: {e}"));
            }
        }
        if let Some(e) = &self.criterion_form.save_error {
            ui.colored_label(error_color, e);
        }
    }

    /// MIL-05: the register: the entries from the setup, then the user's own.
    pub fn assumptions(&self) -> Vec<assumptions::Assumption> {
        assumptions::register(&self.setup_facts, &self.store.user_assumptions)
    }

    /// MIL-05: the app's view of the setup changed; the shown record's register follows.
    pub fn set_setup_facts(&mut self, facts: SetupFacts) {
        if self.setup_facts == facts {
            return;
        }
        self.setup_facts = facts;
        let entries = self.assumptions();
        if let Some(record) = &mut self.record {
            record.assumptions = Some(entries);
        }
    }

    /// MIL-05: adds the user's entry to the register and saves it. An empty entry, or one
    /// already in the register, is refused with the reason next to the field.
    pub fn add_assumption(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            self.assumption_error = Some(
                ui_text::tr!("credibility_record.type_the_assumption_or_limitation_first")
                    .to_string(),
            );
            return false;
        }
        if self.assumptions().iter().any(|a| a.text == text) {
            self.assumption_error =
                Some(ui_text::tr!("credibility_record.that_entry_is_already_in_the").to_string());
            return false;
        }
        self.store.user_assumptions.push(text.to_string());
        if let Err(e) = self.store.save(&self.project_dir, &self.project_name) {
            self.store.user_assumptions.pop();
            self.assumption_error = Some(ui_text::tr!(
                "credibility_record.could_not_save_the_entry_check",
                e = e
            ));
            return false;
        }
        self.assumption_error = None;
        self.new_assumption.clear();
        let entries = self.assumptions();
        if let Some(record) = &mut self.record {
            record.assumptions = Some(entries);
        }
        true
    }

    /// MIL-05: removes the user's entry `index` (of `store.user_assumptions`) and saves.
    pub fn remove_assumption(&mut self, index: usize) {
        if index >= self.store.user_assumptions.len() {
            return;
        }
        let removed = self.store.user_assumptions.remove(index);
        if let Err(e) = self.store.save(&self.project_dir, &self.project_name) {
            self.store.user_assumptions.insert(index, removed);
            self.assumption_error = Some(ui_text::tr!(
                "credibility_record.could_not_remove_the_entry_check",
                e = e
            ));
            return;
        }
        let entries = self.assumptions();
        if let Some(record) = &mut self.record {
            record.assumptions = Some(entries);
        }
    }

    /// MIL-05: the register section: every entry tagged "from setup" or "added", a Remove for
    /// each added one, and the labelled "Add assumption" field.
    fn render_assumptions(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(assumptions::REGISTER_HEADING).strong());
        let entries = self.assumptions();
        if entries.is_empty() {
            ui.label(ui_text::tr!(
                "credibility_record.none_recorded_finish_case_setup_or"
            ));
        }
        let mut remove = None;
        let mut user_index = 0;
        for (i, entry) in entries.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(entry.line());
                if entry.added_by_user {
                    let index = user_index;
                    if ui
                        .push_id(("remove_assumption", i), |ui| {
                            ui.small_button(ui_text::tr!("credibility_record.remove"))
                                .on_hover_text(ui_text::tr!(
                                    "credibility_record.delete_this_assumption_from_the_register"
                                ))
                        })
                        .inner
                        .clicked()
                    {
                        remove = Some(index);
                    }
                }
            });
            if entry.added_by_user {
                user_index += 1;
            }
        }
        if let Some(index) = remove {
            self.remove_assumption(index);
        }
        ui.horizontal(|ui| {
            let label = ui.label(ADD_ASSUMPTION_LABEL);
            let field = ui
                .add(egui::TextEdit::singleline(&mut self.new_assumption).desired_width(320.0))
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.an_assumption_the_results_depend_on"
                ));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let add = ui
                .button(ui_text::tr!("credibility_record.add"))
                .on_hover_text(ui_text::tr!(
                    "credibility_record.add_the_text_to_the_assumptions"
                ));
            if add.clicked() || enter {
                let text = self.new_assumption.clone();
                if !self.add_assumption(&text) {
                    field.request_focus();
                }
            }
        });
        if let Some(error) = &self.assumption_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    /// Records the bases chosen for the selected run and saves them.
    pub fn set_bases(&mut self, bases: RunBases, studies: &StudyStore, base_case: &Path) {
        let Some(id) = self.selected_run.clone() else {
            return;
        };
        self.store.runs.insert(id, bases);
        if let Err(e) = self.store.save(&self.project_dir, &self.project_name) {
            self.error = Some(ErrorBanner::new(
                ui_text::tr!(
                    "credibility_record.could_not_save_the_credibility_record",
                    e = e
                ),
                ui_text::tr!("credibility_record.check_the_project_folder_is_writable"),
                ui_text::tr!("credibility_record.dismiss"),
            ));
            return;
        }
        self.rebuild(studies, base_case);
    }

    /// TOR-07-6iiNBJ9: "Attach to Report" — hands the record's lines to the report.
    pub fn attach_to_report(&mut self, now: f64) {
        if let Some(record) = &self.record {
            let mut lines = record.report_lines();
            if let Some(table) = &self.measured_data {
                lines.extend(table.pedigree_report_lines());
            }
            self.attach_request = Some(lines);
            self.toast = Some((ATTACHED_TOAST.to_string(), now));
        }
    }

    pub fn render(&mut self, ui: &mut egui::Ui, studies: &StudyStore, base_case: &Path) {
        let now = ui.input(|i| i.time);
        ui.horizontal(|ui| {
            let label = if self.visible {
                ui_text::tr!("credibility_record.hide_credibility_record")
            } else {
                ui_text::tr!("credibility_record.view_credibility_record")
            };
            if ui
                .button(label)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.show_or_hide_the_credibility_record"
                ))
                .clicked()
            {
                self.visible = !self.visible;
                if self.visible {
                    let (dir, name) = (self.project_dir.clone(), self.project_name.clone());
                    self.open(&dir, &name, studies, base_case);
                }
            }
            let can_attach = self.visible && self.record.is_some();
            if crate::widgets::skippable::add_enabled_skippable(
                ui,
                can_attach,
                egui::Button::new(ui_text::tr!("credibility_record.attach_to_report")),
            )
            .on_hover_text(ui_text::tr!(
                "credibility_record.add_this_record_to_the_post"
            ))
            .on_disabled_hover_text(ui_text::tr!(
                "credibility_record.view_a_credibility_record_first_then"
            ))
            .clicked()
            {
                self.attach_to_report(now);
            }
        });
        if let Some((text, shown)) = &self.toast {
            if now - shown < TOAST_SECONDS {
                ui.label(text);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(500));
            } else {
                self.toast = None;
            }
        }
        if !self.visible {
            return;
        }

        ui.label(
            egui::RichText::new(ui_text::tr!("credibility_record.credibility_record")).strong(),
        );
        match self.state() {
            CredibilityState::Loading => {
                ui.label(ui_text::tr!(
                    "credibility_record.loading_credibility_record"
                ));
            }
            CredibilityState::Empty => {
                ui.label(EMPTY_TEXT);
            }
            CredibilityState::Error => {
                if let Some(banner) = self.error.clone() {
                    if banner.ui(ui).clicked() {
                        if banner.action_label == "Clear bases" {
                            self.set_bases(RunBases::default(), studies, base_case);
                        } else {
                            let (dir, name) = (self.project_dir.clone(), self.project_name.clone());
                            self.open(&dir, &name, studies, base_case);
                        }
                    }
                }
            }
            CredibilityState::Populated => self.render_populated(ui, studies, base_case),
        }
    }

    fn render_populated(&mut self, ui: &mut egui::Ui, studies: &StudyStore, base_case: &Path) {
        let run_label = ui.label(ui_text::tr!("credibility_record.run"));
        let mut selected = self.selected_run.clone();
        egui::ComboBox::from_id_source("credibility_run")
            .selected_text(selected.clone().unwrap_or_default())
            .show_ui(ui, |ui| {
                for run in self.runs.records.iter().rev() {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut selected,
                        Some(run.id.clone()),
                        &run.id,
                    )
                    .on_hover_text(ui_text::tr!(
                        "credibility_record.show_the_credibility_record_of_this"
                    ));
                }
            })
            .response
            .on_hover_text(ui_text::tr!(
                "credibility_record.the_run_this_record_describes"
            ))
            .labelled_by(run_label.id);
        if selected != self.selected_run {
            self.selected_run = selected;
            self.rebuild(studies, base_case);
        }

        let mut bases = self.bases();
        let before = bases.clone();
        basis_picker(
            ui,
            ui_text::tr!("credibility_record.code_verification_basis"),
            "credibility_code",
            &mut bases.code_verification,
        );
        basis_picker(
            ui,
            ui_text::tr!("credibility_record.validation_basis"),
            "credibility_validation",
            &mut bases.validation,
        );
        if bases != before {
            self.set_bases(bases, studies, base_case);
        }

        let Some(record) = &self.record else {
            return;
        };
        let error_color = ui.visuals().error_fg_color;
        // TOR-06-7j3FtMm: text, not colour only.
        if let Some(detail) = &record.out_of_date_mesh {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                numerical_trust::credibility::flag_line(detail),
            );
        }
        egui::Grid::new("credibility_record_table")
            .striped(true)
            .show(ui, |ui| {
                ui.label(ui_text::tr!("credibility_record.item"));
                ui.label(ui_text::tr!("credibility_record.status"));
                ui.end_row();
                for item in &record.items {
                    ui.label(item.kind.label());
                    match &item.status {
                        ItemStatus::Done(detail) => ui.label(detail),
                        ItemStatus::NotDone | ItemStatus::NotDoneBecause(_) => {
                            ui.colored_label(error_color, item.status.text())
                        }
                    };
                    ui.end_row();
                }
            });
        ui.separator();
        self.render_acceptability(ui);
        ui.separator();
        self.render_assumptions(ui);
        ui.separator();
        self.render_compliance(ui);
    }

    /// FAA-01 and MIL-01: the compliance claim form, the author field, and the V&V export.
    fn render_compliance(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(COMPLIANCE_HEADING).strong());
        let error_color = ui.visuals().error_fg_color;
        let mut first_bad: Option<egui::Response> = None;
        for (label, hint, field, tip) in [
            (
                ui_text::tr!("credibility_record.n_14_cfr_section_and_paragraph"),
                ui_text::tr!("credibility_record.e_g_14_cfr_25_301"),
                0usize,
                ui_text::tr!("credibility_record.the_regulation_this_run_s_result"),
            ),
            (
                ui_text::tr!("credibility_record.means_of_compliance"),
                "analysis",
                1,
                ui_text::tr!("credibility_record.how_compliance_is_shown_such_as"),
            ),
            (
                ui_text::tr!("credibility_record.plan_or_checklist_item"),
                ui_text::tr!("credibility_record.e_g_cp_4_2_wing"),
                2,
                ui_text::tr!("credibility_record.the_plan_entry_this_claim_answers"),
            ),
            (
                ui_text::tr!("credibility_record.statement"),
                ui_text::tr!("credibility_record.what_the_result_shows"),
                3,
                ui_text::tr!("credibility_record.what_the_result_shows_about_the"),
            ),
        ] {
            ui.horizontal(|ui| {
                let l = ui.label(label);
                let text = match field {
                    0 => &mut self.compliance_form.section,
                    1 => &mut self.compliance_form.means,
                    2 => &mut self.compliance_form.plan_item,
                    _ => &mut self.compliance_form.statement,
                };
                let response = ui
                    .add(
                        egui::TextEdit::singleline(text)
                            .desired_width(360.0)
                            .hint_text(hint),
                    )
                    .labelled_by(l.id)
                    .on_hover_text(tip);
                if first_bad.is_none() && field != 1 && text.trim().is_empty() {
                    first_bad = Some(response);
                }
            });
        }
        ui.horizontal(|ui| {
            let link = ui
                .button(ui_text::tr!("credibility_record.link_to_claim"))
                .on_hover_text(ui_text::tr!(
                    "credibility_record.attach_this_compliance_claim_to_the"
                ));
            if link.clicked() && !self.save_compliance() {
                if let Some(r) = first_bad.take() {
                    r.request_focus();
                }
            }
            if ui
                .button(ui_text::tr!("credibility_record.remove_claim"))
                .on_hover_text(ui_text::tr!(
                    "credibility_record.detach_the_compliance_claim_from_the"
                ))
                .clicked()
            {
                self.clear_compliance();
            }
        });
        if let Some(e) = &self.compliance_error {
            ui.colored_label(error_color, e);
        }
        if self.store.compliance.is_empty()
            || self
                .selected_run
                .as_deref()
                .is_none_or(|id| !self.store.compliance.contains_key(id))
        {
            ui.label(ui_text::tr!(
                "credibility_record.this_run_has_no_compliance_claim"
            ));
        }
        ui.horizontal(|ui| {
            let l = ui.label(AUTHOR_LABEL);
            let field = ui
                .add(egui::TextEdit::singleline(&mut self.author_text).desired_width(240.0))
                .labelled_by(l.id)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.your_name_as_it_appears_in"
                ));
            if field.lost_focus() {
                let text = self.author_text.clone();
                self.set_author(&text);
            }
            if ui
                .button(VV_EXPORT_LABEL)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.save_a_verification_and_validation_report"
                ))
                .clicked()
            {
                self.vv_export_request = true;
            }
            if ui
                .button(FAA_EXPORT_LABEL)
                .on_hover_text(ui_text::tr!("credibility_record.save_a_report_of_this_run"))
                .clicked()
            {
                self.faa_export_request = true;
            }
            if ui
                .button(EVIDENCE_EXPORT_LABEL)
                .on_hover_text(ui_text::tr!(
                    "credibility_record.save_this_run_s_evidence_files"
                ))
                .clicked()
            {
                self.evidence_export_request = true;
            }
        });
        match &self.vv_note {
            Some(Ok(t)) => {
                ui.label(t);
            }
            Some(Err(e)) => {
                ui.colored_label(error_color, e);
            }
            None => {}
        }
    }
}

/// A labelled picker over the validation library, with "None" for no recorded basis.
fn basis_picker(ui: &mut egui::Ui, label: &str, id: &str, value: &mut Option<String>) {
    ui.horizontal(|ui| {
        let l = ui.label(label);
        let current = value
            .as_deref()
            .and_then(numerical_trust::reference_library::find)
            .map(|r| r.name.get())
            .unwrap_or(ui_text::tr!("credibility_record.none"));
        egui::ComboBox::from_id_source(id)
            .selected_text(current)
            .show_ui(ui, |ui| {
                crate::widgets::selectable::selectable_value(
                    ui,
                    value,
                    None,
                    ui_text::tr!("credibility_record.none"),
                )
                .on_hover_text(ui_text::tr!("credibility_record.use_no_library_reference"));
                for r in LIBRARY {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        value,
                        Some(r.id.to_string()),
                        r.name,
                    )
                    .on_hover_text(ui_text::tr!(
                        "credibility_record.compare_with_the_reference",
                        r = r.name
                    ));
                }
            })
            .response
            .on_hover_text(ui_text::tr!(
                "credibility_record.choose_the_reference_for_the",
                label = label.to_lowercase()
            ))
            .labelled_by(l.id);
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::screens::convergence_study::tests::{completed_2_to_1_study, unique_dir};
    use numerical_trust::credibility::ItemKind;
    use numerical_trust::study::OutputQuantity;
    use run_control::history::{RunRecord, RunSource};

    pub fn converged_run(id: &str) -> RunRecord {
        RunRecord {
            inputs: None,
            id: id.to_string(),
            started_at: "2026-11-18T10:00:00Z".to_string(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: None,
            locked: false,
            case_dir: None,
            final_iteration: None,
            solver_process: None,
            summary: Default::default(),
        }
    }

    /// A project folder with one converged run and one completed study for `base`.
    pub fn project_with_converged_run(root: &Path, base: &Path) -> StudyStore {
        std::fs::create_dir_all(root).unwrap();
        let runs = RunHistory {
            records: vec![converged_run("run-1")],
        };
        runs.save(&root.join("proj.runs.json")).unwrap();
        let mut studies = StudyStore::default();
        studies.upsert(
            completed_2_to_1_study(base, &[OutputQuantity::Cd]).covering(Some("run-1".into())),
        );
        studies
    }

    fn render_text(panel: &mut CredibilityPanel, studies: &StudyStore, base: &Path) -> String {
        let ctx = egui::Context::default();
        // egui's `Grid` only measures itself on its first frame and paints from the second, so
        // the card is read from the second frame — the first one a person actually sees.
        let mut output = None;
        for _ in 0..2 {
            ctx.begin_frame(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1024.0, 768.0),
                )),
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| panel.render(ui, studies, base));
            output = Some(ctx.end_frame());
        }
        let output = output.unwrap();
        // Every label egui painted this frame, joined — what a person sees on the card.
        let mut text = String::new();
        for shape in output.shapes {
            if let egui::epaint::Shape::Text(t) = shape.shape {
                text.push_str(t.galley.text());
                text.push('\n');
            }
        }
        text
    }

    /// NUM-15: the card lists the mesh checks, the convergence items, the uncertainty and the
    /// validation comparison; each reads Not Done until its evidence arrives (the mesh's
    /// checkMesh rows, a measured-data set), then Done.
    #[test]
    fn test_num_15_card_lists_every_item_and_marks_missing_ones_not_done() {
        let root = unique_dir("cred-num15");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        let text = render_text(&mut panel, &studies, &base);
        for label in ["Mesh checks", "Uncertainty", "Validation comparison"] {
            assert!(text.contains(label), "{label}: {text}");
        }
        let status = |p: &CredibilityPanel, k: ItemKind| {
            p.record.as_ref().unwrap().item(k).status.text().to_string()
        };
        assert!(status(&panel, ItemKind::MeshChecks).starts_with("Not Done"));
        assert!(status(&panel, ItemKind::ValidationComparison).starts_with("Not Done"));

        panel.set_mesh_checks(Some(vec![meshing::quality_parser::QualityCheck {
            name: "Skewness".to_string(),
            passed: true,
            ..Default::default()
        }]));
        panel.set_measured_data(Some(
            crate::measured_data::parse_measured("x,y\n0,1\n1,2\n", "tunnel.csv").unwrap(),
        ));
        assert_eq!(
            status(&panel, ItemKind::MeshChecks),
            "Done — 1 of 1 checks passed"
        );
        assert_eq!(
            status(&panel, ItemKind::ValidationComparison),
            "Done — compared with measured data tunnel.csv (2 rows)"
        );
        // A rebuild keeps the evidence.
        panel.rebuild(&studies, &base);
        assert!(status(&panel, ItemKind::MeshChecks).starts_with("Done"));
        // Clearing the data marks the item Not Done again.
        panel.set_measured_data(None);
        assert!(status(&panel, ItemKind::ValidationComparison).starts_with("Not Done"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// TOR-07-96GojK7: Given a run with mesh convergence and iterative convergence complete,
    /// but no validation basis recorded, When the user opens the Credibility Record for that
    /// run, Then it lists mesh convergence, iterative convergence, code verification basis,
    /// and validation basis, And "validation basis" is marked "Not Done".
    #[test]
    fn test_tor_07_96gojk7_card_lists_four_items_validation_not_done() {
        let root = unique_dir("cred-96gojk7");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        assert_eq!(panel.state(), CredibilityState::Populated);
        let record = panel.record.clone().unwrap();
        assert!(record.item(ItemKind::MeshConvergence).status.is_done());
        assert!(record.item(ItemKind::IterativeConvergence).status.is_done());
        assert_eq!(
            record.item(ItemKind::ValidationBasis).status.text(),
            "Not Done"
        );

        let text = render_text(&mut panel, &studies, &base);
        for label in [
            "Mesh convergence (GCI)",
            "Iterative convergence",
            "Code verification basis",
            "Validation basis",
            "Not Done",
        ] {
            assert!(text.contains(label), "card is missing '{label}':\n{text}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MIL-02 acceptance: a study with 3 criteria, of which 1 is set to fail, shows 2 pass and 1
    /// fail; the record names the failed criterion and its measured value (read from the run's
    /// real-format forceCoeffs file), on the card and in the report lines. Bad input is refused
    /// next to its field.
    #[test]
    fn test_mil_02_three_criteria_one_failing_on_the_card_and_in_the_report() {
        let root = unique_dir("cred-mil02");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let out = base.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&out).unwrap();
        let mut text = String::from("# Time Cm Cd Cl Cl(f) Cl(r)\n");
        for i in 1..=50 {
            text.push_str(&format!("{i} -0.021 0.0312 0.452 0.2 0.25\n"));
        }
        std::fs::write(out.join("forceCoeffs.dat"), text).unwrap();

        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        assert!(panel.set_intended_use("Cruise drag for trade studies"));
        for (q, reference, tolerance, unit) in [
            (Quantity::Cl, "0.45", "2", ToleranceUnit::PercentOfReference),
            (
                Quantity::Cd,
                "0.0300",
                "2",
                ToleranceUnit::PercentOfReference,
            ),
            (Quantity::Cm, "-0.02", "0.005", ToleranceUnit::Absolute),
        ] {
            panel.criterion_form.quantity = q;
            panel.criterion_form.reference = reference.to_string();
            panel.criterion_form.tolerance = tolerance.to_string();
            panel.criterion_form.unit = unit;
            assert!(panel.add_criterion(), "{:?}", panel.criterion_form.errors);
        }
        let lines = panel.record.clone().unwrap().report_lines();
        let summary = "Acceptability criteria: 2 of 3 pass; failed: CD within 2 % of 0.03 \
                       (measured 0.0312).";
        assert!(lines.contains(&summary.to_string()), "{lines:?}");
        assert!(lines.contains(&"Intended use: Cruise drag for trade studies".to_string()));
        let card = render_text(&mut panel, &studies, &base);
        assert!(
            card.contains("FAIL — CD within 2 % of 0.03: measured 0.0312"),
            "{card}"
        );
        assert_eq!(card.matches("PASS — ").count(), 2, "{card}");

        // Saved with the project.
        let mut again = CredibilityPanel::default();
        again.open(&root, "proj", &studies, &base);
        assert_eq!(again.intended_use_text, "Cruise drag for trade studies");
        assert!(again
            .record
            .unwrap()
            .report_lines()
            .contains(&summary.to_string()));

        // A bad reference and tolerance are named next to their fields; nothing is added.
        panel.criterion_form.reference = "abc".to_string();
        panel.criterion_form.tolerance = "0".to_string();
        assert!(!panel.add_criterion());
        assert_eq!(panel.criterion_form.errors.len(), 2);
        let card = render_text(&mut panel, &studies, &base);
        assert!(
            card.contains("Reference value: Enter the reference value"),
            "{card}"
        );
        assert!(card.contains("Tolerance: Enter the tolerance"), "{card}");
        assert_eq!(panel.store.acceptability.criteria.len(), 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MIL-01 and FAA-01: for the converged run with its mesh study, the exported V&V report
    /// has a section for each of the eight items (an item with no data reads "Not provided."),
    /// and a run linked to 14 CFR 25.301(b) shows the section, the plan item and the statement
    /// in the credibility record and the V&V report; a run with no link shows no claim. The link
    /// is saved with the project; a half-filled link is refused next to the form.
    #[test]
    fn test_mil_01_and_faa_01_report_has_every_item_and_the_compliance_claim() {
        let root = unique_dir("cred-mil01");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;

        // No link: no claim anywhere.
        let none = panel.vv_report_text(&base, "2026-12-17T08:00:00Z").unwrap();
        for (i, item) in numerical_trust::vv_report::ITEMS.iter().enumerate() {
            assert!(none.contains(&format!("## {}. {item}", i + 1)), "{item}");
        }
        assert!(none.contains("Not provided."), "{none}");
        assert!(
            none.contains("OpenFOAM: no solver log names a version"),
            "{none}"
        );
        assert!(!none.contains("Compliance claim"), "{none}");
        assert!(!panel
            .record
            .clone()
            .unwrap()
            .report_lines()
            .iter()
            .any(|l| l.contains("Compliance claim")));

        // A half-filled link is refused by name; nothing is saved.
        panel.compliance_form.section = "14 CFR 25.301(b)".into();
        assert!(!panel.save_compliance());
        assert!(panel
            .compliance_error
            .as_deref()
            .unwrap()
            .contains("plan or compliance checklist"));
        assert!(panel.store.compliance.is_empty());

        // A full link shows in the record and the report, and survives reopening.
        panel.compliance_form.plan_item = "CP-4.2 Wing loads".into();
        panel.compliance_form.statement = "Limit lift within 2 percent.".into();
        assert!(panel.save_compliance());
        assert!(panel.set_author("A. Engineer"));
        let record_lines = panel.record.clone().unwrap().report_lines();
        assert!(record_lines.contains(&"- Regulation: 14 CFR 25.301(b)".to_string()));
        assert!(record_lines.contains(&"- Plan item: CP-4.2 Wing loads".to_string()));
        let report = panel.vv_report_text(&base, "2026-12-17T08:00:00Z").unwrap();
        assert!(
            report.contains("- Regulation: 14 CFR 25.301(b)"),
            "{report}"
        );
        assert!(
            report.contains("- Statement: Limit lift within 2 percent."),
            "{report}"
        );
        assert!(report.contains("| A. Engineer |"), "{report}");
        assert!(report.contains("Mesh convergence (GCI)"), "{report}");
        let out = root.join("vv.md");
        panel.export_vv_report_to(&out, &base, "2026-12-17T08:00:00Z");
        assert!(matches!(panel.vv_note, Some(Ok(_))), "{:?}", panel.vv_note);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), report);

        let mut again = CredibilityPanel::default();
        again.open(&root, "proj", &studies, &base);
        assert_eq!(again.compliance_form.section, "14 CFR 25.301(b)");
        assert_eq!(again.author_text, "A. Engineer");
        panel.clear_compliance();
        assert!(!panel
            .vv_report_text(&base, "2026-12-17T08:00:00Z")
            .unwrap()
            .contains("Compliance claim"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MIL-06 and FAA-01: the evidence package of the converged run holds the credibility record
    /// and V&V report with the compliance claim (the third output of FAA-01), the case, the
    /// change history and a manifest whose hashes all match; importing it writes the case.
    #[test]
    fn test_mil_06_evidence_package_carries_the_claim_and_imports() {
        let root = unique_dir("cred-mil06");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        for (rel, text) in [
            ("system/controlDict", "application simpleFoam;\n"),
            ("constant/polyMesh/owner", "note \"nCells:2\";\n"),
            ("0/U", "internalField uniform (1 0 0);\n"),
            ("log.simpleFoam", "Exec : simpleFoam\n"),
        ] {
            let p = base.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        std::fs::write(root.join("proj.history.jsonl"), "{\"kind\":\"edit\"}\n").unwrap();
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        panel.compliance_form = numerical_trust::compliance::ComplianceLink {
            section: "14 CFR 25.301(b)".into(),
            means: String::new(),
            plan_item: "CP-4.2 Wing loads".into(),
            statement: "Limit lift within 2 percent.".into(),
        };
        assert!(panel.save_compliance());
        let pkg = root.join("pkg");
        panel.export_evidence_to(
            &pkg,
            &base,
            &project_store::marking::HandlingMarking::default(),
            "2026-12-17T09:00:00Z",
        );
        assert!(matches!(panel.vv_note, Some(Ok(_))), "{:?}", panel.vv_note);
        let record =
            std::fs::read_to_string(pkg.join("credibility/credibility-record.txt")).unwrap();
        assert!(
            record.contains("- Regulation: 14 CFR 25.301(b)"),
            "{record}"
        );
        assert!(
            record.contains("- Plan item: CP-4.2 Wing loads"),
            "{record}"
        );
        assert!(pkg
            .join("credibility/validation-and-analysis-report.md")
            .is_file());
        let vv = std::fs::read_to_string(pkg.join("credibility/vv-report.md")).unwrap();
        assert!(
            vv.contains("- Statement: Limit lift within 2 percent."),
            "{vv}"
        );
        let manifest = std::fs::read_to_string(pkg.join("manifest.json")).unwrap();
        assert!(manifest.contains("14 CFR 25.301(b)"), "{manifest}");
        let out = root.join("again");
        let report = crate::evidence_package::import_package(&pkg, &out).unwrap();
        assert_eq!(report.run_id, "run-1");
        assert!(out.join("system/controlDict").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// FAA-04 and NUM-09: for a study with a compliance link the report has the four parts
    /// filled — the model, the validation (a missing validation comparison is stated), the limits
    /// and the coefficients with their combined numerical uncertainty (mesh part from the study,
    /// iteration part from the history).
    #[test]
    fn test_faa_04_report_has_four_parts_with_numerical_uncertainty() {
        let root = unique_dir("cred-faa04");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let out = base.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&out).unwrap();
        let mut text = String::from("# Time Cm Cd Cl Cl(f) Cl(r)\n");
        for i in 1..=300 {
            text.push_str(&format!(
                "{i} -0.021 {:.6} 0.452 0.2 0.25\n",
                0.0312 + 1e-7 * i as f64
            ));
        }
        std::fs::write(out.join("forceCoeffs.dat"), text).unwrap();
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        panel.compliance_form = numerical_trust::compliance::ComplianceLink {
            section: "14 CFR 25.301(b)".into(),
            means: String::new(),
            plan_item: "CP-4.2".into(),
            statement: "Limit lift.".into(),
        };
        assert!(panel.save_compliance());
        let report = panel
            .faa_report_text(&base, "2026-12-17T10:00:00Z")
            .unwrap();
        for part in numerical_trust::faa_report::PARTS {
            assert!(report.contains(part.get()), "{part}\n{report}");
        }
        assert!(
            report.contains("- Regulation: 14 CFR 25.301(b)"),
            "{report}"
        );
        // No validation basis was chosen: stated, not left out.
        assert!(
            report.contains(numerical_trust::faa_report::NO_VALIDATION.get()),
            "{report}"
        );
        // The CD line carries the combined uncertainty with both parts named.
        let cd = report.lines().find(|l| l.contains("CD 0.03")).unwrap();
        assert!(cd.contains("u_num = sqrt("), "{cd}");
        assert!(cd.contains("mesh ") && cd.contains("iteration "), "{cd}");
        // The V&V report carries the same coefficient lines.
        let vv = panel.vv_report_text(&base, "2026-12-17T10:00:00Z").unwrap();
        assert!(vv.contains(cd.trim_start_matches("- ")), "{vv}");
        let path = root.join("faa.md");
        panel.export_faa_report_to(&path, &base, "2026-12-17T10:00:00Z");
        assert!(matches!(panel.vv_note, Some(Ok(_))), "{:?}", panel.vv_note);
        assert_eq!(std::fs::read_to_string(path).unwrap(), report);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MIL-05 acceptance: a steady incompressible RANS run with a symmetry plane lists those
    /// three assumptions with no user input; an entry the user adds appears in the card, in the
    /// record's report lines (the exported report), and is still there after the project is
    /// opened again. An empty entry is refused next to the field.
    #[test]
    fn test_mil_05_register_fills_from_setup_and_keeps_a_user_entry() {
        let root = unique_dir("cred-mil05");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let mut panel = CredibilityPanel::default();
        panel.set_setup_facts(SetupFacts {
            steady: Some(true),
            compressible: Some(false),
            turbulence_model: Some("k-omega SST".to_string()),
            wall_functions: Some(true),
            symmetry_patches: vec!["midPlane".to_string()],
            ..Default::default()
        });
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        let lines = panel.record.clone().unwrap().report_lines();
        for wanted in [
            "Assumptions and limitations:",
            "- Steady flow:",
            "- Incompressible flow:",
            "- RANS turbulence model k-omega SST:",
            "- Symmetry plane 'midPlane':",
        ] {
            assert!(
                lines.iter().any(|l| l.starts_with(wanted)),
                "{wanted} in {lines:?}"
            );
        }

        assert!(!panel.add_assumption("   "));
        assert!(panel.assumption_error.is_some());
        assert!(panel.add_assumption("Landing gear and antennas are not modelled."));
        assert!(panel.assumption_error.is_none());
        let added = "- Landing gear and antennas are not modelled. (added)";
        assert!(panel
            .record
            .clone()
            .unwrap()
            .report_lines()
            .contains(&added.to_string()));
        let text = render_text(&mut panel, &studies, &base);
        assert!(text.contains(added), "{text}");
        assert!(text.contains(ADD_ASSUMPTION_LABEL.get()), "{text}");

        // Saved with the project's credibility file: a fresh panel has it.
        let mut again = CredibilityPanel::default();
        again.open(&root, "proj", &studies, &base);
        assert!(again
            .record
            .unwrap()
            .report_lines()
            .contains(&added.to_string()));

        panel.remove_assumption(0);
        assert!(!panel
            .record
            .clone()
            .unwrap()
            .report_lines()
            .contains(&added.to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Issue #40: two converged runs of the same case and a completed study that covers the
    /// older one. The record opens on the latest converged run, which the study does not cover:
    /// Mesh convergence is Not Done. Choosing the older run in the card's Run picker shows it
    /// Done, with the study's GCI.
    #[test]
    fn test_issue_40_mesh_convergence_follows_the_selected_run() {
        let root = unique_dir("cred-issue-40");
        let base = root.join("case");
        std::fs::create_dir_all(&root).unwrap();
        let on_base = |id: &str| RunRecord {
            inputs: None,
            case_dir: Some(base.clone()),
            ..converged_run(id)
        };
        RunHistory {
            records: vec![on_base("run-1"), on_base("run-2")],
        }
        .save(&root.join("proj.runs.json"))
        .unwrap();
        let mut studies = StudyStore::default();
        studies.upsert(
            completed_2_to_1_study(&base, &[OutputQuantity::Cd]).covering(Some("run-1".into())),
        );
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        assert_eq!(panel.selected_run.as_deref(), Some("run-2"));
        let record = panel.record.clone().unwrap();
        let other_run =
            "Not Done — the latest convergence study of this case covers run run-1, not this run";
        assert_eq!(
            record.item(ItemKind::MeshConvergence).status.text(),
            other_run,
            "the study covers run-1, not run-2"
        );
        assert!(record.item(ItemKind::IterativeConvergence).status.is_done());
        let text = render_text(&mut panel, &studies, &base);
        assert!(!text.lines().any(|l| l.starts_with("Done — ")), "{text}");
        assert!(text.contains(other_run), "the card says why: {text}");

        panel.selected_run = Some("run-1".to_string());
        panel.rebuild(&studies, &base);
        let record = panel.record.clone().unwrap();
        assert!(record.item(ItemKind::MeshConvergence).status.is_done());
        let text = render_text(&mut panel, &studies, &base);
        assert!(text.lines().any(|l| l.starts_with("Done — ")), "{text}");

        // A study file saved by an earlier version (no run recorded) covers no run — and the
        // card says so, with what to do.
        let mut legacy = StudyStore::default();
        legacy.upsert(completed_2_to_1_study(&base, &[OutputQuantity::Cd]));
        panel.rebuild(&legacy, &base);
        let text = render_text(&mut panel, &legacy, &base);
        assert!(
            text.contains(
                "Not Done — the latest convergence study was saved by an earlier ORION \
                 version that did not record its run; start a new study"
            ),
            "{text}"
        );
        // No study at all.
        panel.rebuild(&StudyStore::default(), &base);
        let text = render_text(&mut panel, &StudyStore::default(), &base);
        assert!(
            text.contains("Not Done — no completed convergence study for this case"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// TOR-07-vX3k9qZ: Given a record whose code-verification basis cites a library reference
    /// case, When it is displayed, Then the cited case shows its data source and its stated
    /// tolerance.
    #[test]
    fn test_tor_07_vx3k9qz_card_shows_reference_source_and_tolerance() {
        let root = unique_dir("cred-vx3k9qz");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        panel.set_bases(
            RunBases {
                code_verification: Some("roache-gci".to_string()),
                validation: None,
            },
            &studies,
            &base,
        );
        // Saved for the run, so reopening shows the same basis.
        let mut reopened = CredibilityPanel::default();
        reopened.open(&root, "proj", &studies, &base);
        reopened.visible = true;
        let text = render_text(&mut reopened, &studies, &base);
        assert!(text.contains("data source: Celik et al. 2008"), "{text}");
        assert!(text.contains("tolerance: 1% on the GCI"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_no_runs_enters_empty_with_exact_text() {
        let root = unique_dir("cred-empty");
        std::fs::create_dir_all(&root).unwrap();
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &StudyStore::default(), &root);
        panel.visible = true;
        assert_eq!(panel.state(), CredibilityState::Empty);
        assert!(render_text(&mut panel, &StudyStore::default(), &root).contains(EMPTY_TEXT.get()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_unreadable_run_history_enters_error_with_named_problem() {
        let root = unique_dir("cred-error");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("proj.runs.json"), "not json").unwrap();
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &StudyStore::default(), &root);
        assert_eq!(panel.state(), CredibilityState::Error);
        assert!(panel
            .error
            .as_ref()
            .unwrap()
            .problem
            .starts_with("Could not load the credibility record"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// TOR-07-6iiNBJ9: Given a credibility record for a converged run, When the user clicks
    /// "Attach to Report", Then the Report Preview on Post-Processing includes that
    /// credibility record — and so does the exported report text. Drives the real S-06 screen
    /// and S-05 screen types the app wires together (`gui.rs::render_history_trust`).
    #[test]
    fn test_tor_07_6iinbj9_attach_to_report_puts_record_in_s05_preview() {
        use crate::screens::history_trust::HistoryTrust;
        use crate::screens::post_processing::PostProcessing;

        let root = unique_dir("cred-6iinbj9");
        let base = root.join("case");
        std::fs::create_dir_all(&root).unwrap();
        RunHistory {
            records: vec![converged_run("run-1")],
        }
        .save(&root.join("proj.runs.json"))
        .unwrap();
        let mut studies = StudyStore::default();
        studies.upsert(
            completed_2_to_1_study(&base, &[OutputQuantity::Cd]).covering(Some("run-1".into())),
        );
        studies.save(&root, "proj").unwrap();

        let mut s06 = HistoryTrust::default();
        s06.open(&root, "proj");
        s06.open_trust_regions(&base);
        s06.credibility.visible = true;
        let record = s06
            .credibility
            .record
            .clone()
            .expect("a record for the converged run");
        assert!(record.item(ItemKind::IterativeConvergence).status.is_done());

        s06.credibility.attach_to_report(0.0);
        assert_eq!(
            s06.credibility.toast.as_ref().map(|(t, _)| t.as_str()),
            Some(ATTACHED_TOAST.get())
        );

        // What the app does with the request each frame.
        let mut s05 = PostProcessing::default();
        s05.case_name = "plane.stl".to_string();
        s05.attached_credibility = s06.credibility.attach_request.take();

        let preview = s05.report_preview_lines();
        let report = s05.report_text();
        for line in record.report_lines() {
            assert!(
                preview.contains(&line),
                "preview is missing '{line}': {preview:?}"
            );
            assert!(report.contains(&line), "report is missing '{line}'");
        }
        assert!(preview[0].starts_with("Case: plane.stl"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Layout floor baseline: with the wireframe's 50 recorded changes above them, the
    /// convergence-study region and the credibility card are below the bottom of a 1024 × 768
    /// window — the screen body scrolls (`HistoryTrust::scroll_area`, as `gui.rs` renders it),
    /// so "Attach to Report" and the last record row can still be reached.
    #[test]
    fn test_s06_trust_regions_reachable_at_minimum_window_size_with_50_changes() {
        use crate::screens::history_trust::HistoryTrust;

        let root = unique_dir("cred-layout-floor");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        studies.save(&root, "proj").unwrap();
        for i in 0..50 {
            change_history::append_entry(
                &root,
                "proj",
                &change_history::ChangeEntry::field_edit(format!("field{i}"), "1", "2"),
            )
            .unwrap();
        }
        let mut s06 = HistoryTrust::default();
        s06.open(&root, "proj");
        s06.open_trust_regions(&base);
        s06.credibility.visible = true;
        let mut case_setup = crate::screens::case_setup_wizard::CaseSetupWizard::default();

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
        let ctx = egui::Context::default();
        let mut time = 0.0;
        // The painted text of one frame, with each label's top edge.
        let mut frame = |events: Vec<egui::Event>| -> Vec<(String, f32)> {
            time += 1.0 / 60.0;
            ctx.begin_frame(egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            });
            egui::CentralPanel::default().show(&ctx, |ui| {
                ui.heading("History & Trust");
                HistoryTrust::scroll_area().show(ui, |ui| {
                    s06.render_populated_state(ui, &mut case_setup, &base);
                    s06.render_trust_regions(ui);
                });
            });
            ctx.end_frame()
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::epaint::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos.y)),
                    _ => None,
                })
                .collect()
        };
        let on_screen = |texts: &[(String, f32)], label: &str| {
            texts
                .iter()
                .any(|(t, y)| t.starts_with(label) && *y >= 0.0 && *y < screen.height())
        };

        let first = frame(vec![]);
        let first = frame(vec![]).into_iter().chain(first).collect::<Vec<_>>();
        assert!(
            !on_screen(&first, "Attach to Report"),
            "the card starts below the window, so this test exercises scrolling"
        );

        let mut last = Vec::new();
        for _ in 0..60 {
            last = frame(vec![
                egui::Event::PointerMoved(egui::pos2(500.0, 400.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -400.0),
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        for _ in 0..10 {
            last = frame(vec![]);
        }
        assert!(on_screen(&last, "Attach to Report"), "{last:?}");
        assert!(on_screen(&last, "Validation basis"), "{last:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MIL-04: a measured data set with full pedigree adds no mark to the V&V report, the FAA-04
    /// report or the attached record; the same set without its uncertainty carries
    /// `Missing pedigree: measurement uncertainty` in each.
    #[test]
    fn test_mil_04_reports_mark_a_missing_pedigree_and_a_full_one_has_no_mark() {
        let root = unique_dir("cred-mil04");
        let base = root.join("case");
        let studies = project_with_converged_run(&root, &base);
        let mut panel = CredibilityPanel::default();
        panel.open(&root, "proj", &studies, &base);
        panel.visible = true;
        let full = "# source: NASA Langley 14x22 ft tunnel\n# citation: NASA TM-1234\n\
                    # date: 2019-05-01\n# uncertainty: 0.002\n# conditions: Mach 0.15, Re 2e6\n\
                    # distribution: Distribution A\nalpha,CL\n0,0.1\n2,0.3\n";
        let now = "2026-12-17T08:00:00Z";
        panel.measured_data =
            Some(crate::measured_data::parse_measured(full, "tunnel.csv").unwrap());
        let vv = panel.vv_report_text(&base, now).unwrap();
        let faa = panel.faa_report_text(&base, now).unwrap();
        panel.attach_to_report(0.0);
        let attached = panel.attach_request.take().unwrap().join("\n");
        for text in [&vv, &faa, &attached] {
            assert!(text.contains("tunnel.csv"), "{text}");
            assert!(text.contains("NASA Langley 14x22 ft tunnel"), "{text}");
            assert!(!text.contains("Missing pedigree"), "{text}");
        }

        let no_u = full.replace("# uncertainty: 0.002\n", "");
        panel.measured_data =
            Some(crate::measured_data::parse_measured(&no_u, "tunnel.csv").unwrap());
        let vv = panel.vv_report_text(&base, now).unwrap();
        let faa = panel.faa_report_text(&base, now).unwrap();
        panel.attach_to_report(0.0);
        let attached = panel.attach_request.take().unwrap().join("\n");
        for text in [&vv, &faa, &attached] {
            assert!(
                text.contains("Missing pedigree: measurement uncertainty"),
                "{text}"
            );
        }

        panel.measured_data = None;
        assert!(!panel
            .vv_report_text(&base, now)
            .unwrap()
            .contains("tunnel.csv"));
    }
}
