//! The History & Trust screen's (S-06) Credibility Record card (Epic KbcEj8T): all four items
//! for a run — a missing one marked "Not Done" — the library reference each basis cites, and
//! "Attach to Report". Composes the S-06 wireframe's `Card`/`Table` and `Toast` regions.
//! TOR-07-96GojK7 / TOR-07-vX3k9qZ / TOR-07-6iiNBJ9.

use crate::widgets::error_banner::ErrorBanner;
use numerical_trust::assumptions::{self, SetupFacts};
use numerical_trust::credibility::{
    build_record, CredibilityRecord, CredibilityStore, ItemStatus, RunBases,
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

pub const EMPTY_TEXT: &str = "No runs yet — run the solver to create a credibility record.";
/// MIL-05: the label of the register's entry field.
pub const ADD_ASSUMPTION_LABEL: &str = "Add assumption";
pub const ATTACHED_TOAST: &str = "Credibility record attached to the report.";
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
                    "Could not load the credibility record: the run history or the credibility \
                     file could not be read.",
                    "Open the project folder to check the .runs.json and .credibility.json files.",
                    "Retry",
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
        match build_record(run, study, &self.bases()) {
            Ok(record) => {
                self.record = Some(
                    record
                        .with_out_of_date_mesh(self.out_of_date_mesh.clone())
                        .with_assumptions(self.assumptions()),
                );
                self.error = None;
            }
            Err(e) => {
                self.error = Some(ErrorBanner::new(
                    format!("Could not build the credibility record: {e}."),
                    "Choose the code verification and validation basis again.",
                    "Clear bases",
                ));
            }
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
            self.assumption_error =
                Some("Type the assumption or limitation first, then click Add.".to_string());
            return false;
        }
        if self.assumptions().iter().any(|a| a.text == text) {
            self.assumption_error =
                Some("That entry is already in the register. Type a different one.".to_string());
            return false;
        }
        self.store.user_assumptions.push(text.to_string());
        if let Err(e) = self.store.save(&self.project_dir, &self.project_name) {
            self.store.user_assumptions.pop();
            self.assumption_error = Some(format!(
                "Could not save the entry ({e}). Check the project folder is writable, then \
                 click Add again."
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
            self.assumption_error = Some(format!(
                "Could not remove the entry ({e}). Check the project folder is writable, then \
                 try again."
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
            ui.label("None recorded: finish Case Setup, or add an entry below.");
        }
        let mut remove = None;
        let mut user_index = 0;
        for (i, entry) in entries.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(entry.line());
                if entry.added_by_user {
                    let index = user_index;
                    if ui
                        .push_id(("remove_assumption", i), |ui| ui.small_button("Remove"))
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
                .labelled_by(label.id);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Add").clicked() || enter {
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
                format!("Could not save the credibility record basis: {e}."),
                "Check the project folder is writable and try again.",
                "Dismiss",
            ));
            return;
        }
        self.rebuild(studies, base_case);
    }

    /// TOR-07-6iiNBJ9: "Attach to Report" — hands the record's lines to the report.
    pub fn attach_to_report(&mut self, now: f64) {
        if let Some(record) = &self.record {
            self.attach_request = Some(record.report_lines());
            self.toast = Some((ATTACHED_TOAST.to_string(), now));
        }
    }

    pub fn render(&mut self, ui: &mut egui::Ui, studies: &StudyStore, base_case: &Path) {
        let now = ui.input(|i| i.time);
        ui.horizontal(|ui| {
            let label = if self.visible {
                "Hide Credibility Record"
            } else {
                "View Credibility Record"
            };
            if ui.button(label).clicked() {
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
                egui::Button::new("Attach to Report"),
            )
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

        ui.label(egui::RichText::new("Credibility Record").strong());
        match self.state() {
            CredibilityState::Loading => {
                ui.label("Loading credibility record…");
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
        let run_label = ui.label("Run");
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
                    );
                }
            })
            .response
            .labelled_by(run_label.id);
        if selected != self.selected_run {
            self.selected_run = selected;
            self.rebuild(studies, base_case);
        }

        let mut bases = self.bases();
        let before = bases.clone();
        basis_picker(
            ui,
            "Code verification basis",
            "credibility_code",
            &mut bases.code_verification,
        );
        basis_picker(
            ui,
            "Validation basis",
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
                ui.label("Item");
                ui.label("Status");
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
        self.render_assumptions(ui);
    }
}

/// A labelled picker over the validation library, with "None" for no recorded basis.
fn basis_picker(ui: &mut egui::Ui, label: &str, id: &str, value: &mut Option<String>) {
    ui.horizontal(|ui| {
        let l = ui.label(label);
        let current = value
            .as_deref()
            .and_then(numerical_trust::reference_library::find)
            .map(|r| r.name)
            .unwrap_or("None");
        egui::ComboBox::from_id_source(id)
            .selected_text(current)
            .show_ui(ui, |ui| {
                crate::widgets::selectable::selectable_value(ui, value, None, "None");
                for r in LIBRARY {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        value,
                        Some(r.id.to_string()),
                        r.name,
                    );
                }
            })
            .response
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
        assert!(text.contains(ADD_ASSUMPTION_LABEL), "{text}");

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
        assert!(render_text(&mut panel, &StudyStore::default(), &root).contains(EMPTY_TEXT));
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
    /// "Attach to Report", Then the Report Preview on Post-Processing (S-05) includes that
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
            Some(ATTACHED_TOAST)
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
}
