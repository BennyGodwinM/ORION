//! The History & Trust screen (S-06). The Change History region (Epic notBBDU) composes the
//! S-06 wireframe's `PageHeader`, `Table`, and `AlertDialog` regions
//! (`docs/product-vision-planning/ux/wireframes/S-06-history-trust.html`); the `Form`/`Card`
//! mesh-convergence region and the credibility-record `Card` (Epic KbcEj8T) live in
//! `convergence_study` and `credibility_record` and render below it via
//! `render_trust_regions`. TOR-06-euXu5ZG / TOR-06-4WlJ8AX / TOR-06-iTPXv3J / TOR-06-XJQfbcf /
//! TOR-06-yOALijI / TOR-06-gIrS165.
//!
//! Rows are listed oldest first — change #1 at the top — so "in order" (TOR-06-euXu5ZG) reads
//! top to bottom and a row's position matches its "#". Suppressing a change rebuilds the case
//! by replaying every other change, applies the rebuilt values to the live Case Setup (and so
//! the project file and the next written case), and shows the resulting diff. A suppressed
//! change can be brought back with "Restore this change" (UX Baseline "Undo"); both are new,
//! appended history entries.

use crate::screens::case_setup_wizard::{CaseRebuild, CaseSetupWizard};
use crate::screens::convergence_study::ConvergenceStudyPanel;
use crate::screens::credibility_record::CredibilityPanel;
use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::modal::{self, ModalFocus};
use change_history::{ChangeEntry, ChangeLog, DependencyConflict, SuppressOutcome};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenState {
    Loading,
    Empty,
    Error,
    Populated,
}

/// The exact text TOR-06-4WlJ8AX and the S-06 wireframe name for the Empty state.
pub const EMPTY_STATE_TEXT: &str = "No changes recorded yet for this case.";

/// The row action that opens the suppress flow (TOR-06-iTPXv3J / TOR-06-XJQfbcf).
pub const SUPPRESS_BUTTON: &str = "Suppress this change";

/// The Actions cell of a geometry, patch, mesh-setting or core-count entry (issue #49): it says
/// in words that the entry cannot be suppressed (yet).
pub const NOT_SUPPRESSIBLE_YET: &str = "Not suppressible yet";

/// Issue #49: shown under the table when a row's Actions cell reads "—" or "Not suppressible
/// yet".
pub const UNSUPPRESSIBLE_LEGEND: &str =
    "Entries marked \"—\" or \"Not suppressible yet\" cannot be suppressed: only Case Setup values \
     can be, because the case is rebuilt from them. Rolling back geometry and mesh-setting edits \
     is not available yet.";
/// The row action that undoes a suppression.
pub const RESTORE_BUTTON: &str = "Restore this change";
/// TOR-06-yOALijI: the conflict dialog's resolving action.
pub const RESOLVE_BUTTON: &str = "Resolve and Suppress";

/// What a rebuild did, as shown in the diff region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RebuildAction {
    Suppressed,
    Restored,
}

/// The last suppression/restoration: the rebuilt case's diff and what happened to the case.
#[derive(Clone, Debug, PartialEq)]
pub struct RebuildReport {
    pub action: RebuildAction,
    pub outcome: SuppressOutcome,
    /// Dependents whose reference was cleared by "Resolve and Suppress" (TOR-06-yOALijI).
    pub resolved: Vec<u64>,
    pub case: CaseRebuild,
}

/// A value as shown in the table/diff: an empty text field reads "(empty)", not a blank cell.
fn shown_value(value: Option<&str>) -> String {
    match value {
        None => "—".to_string(),
        Some("") => "(empty)".to_string(),
        Some(v) => v.to_string(),
    }
}

/// The Time column's text: the RFC 3339 UTC timestamp as "YYYY-MM-DD HH:MM:SS" (the column
/// header says UTC); anything else is shown as stored, never hidden.
pub fn shown_time(timestamp: &str) -> String {
    match timestamp.strip_suffix('Z') {
        Some(t) if t.len() == 19 && t.as_bytes()[10] == b'T' => t.replacen('T', " ", 1),
        _ => timestamp.to_string(),
    }
}

pub struct HistoryTrust {
    pub state: ScreenState,
    pub error: Option<ErrorBanner>,
    log: ChangeLog,
    project_dir: PathBuf,
    project_name: String,
    /// The named dependency conflict from a blocked suppression, if the dialog is open
    /// (TOR-06-XJQfbcf).
    pub conflict_dialog: Option<DependencyConflict>,
    /// The change pending a plain suppress confirmation (no named dependency) — CLAUDE.md's
    /// Destructive actions baseline names "suppress a change" explicitly, so this applies only
    /// after the user confirms, never on the first click.
    pub confirm_suppress_dialog: Option<u64>,
    /// `true` until an opened dialog has put focus on "Cancel" (the safe default).
    dialog_needs_initial_focus: bool,
    /// Keyboard & focus: Tab/Shift+Tab cycle inside the open dialog only.
    modal_focus: ModalFocus,
    /// The (Cancel, confirm) button ids of the open dialog, as last rendered.
    pub dialog_button_ids: Option<(egui::Id, egui::Id)>,
    /// Each row's action button ("Suppress this change" / "Restore this change"), as last
    /// rendered — where focus returns when a dialog closes.
    row_action_ids: BTreeMap<u64, egui::Id>,
    /// The row whose action button gets focus back once the dialog that it opened has closed.
    focus_return_row: Option<u64>,
    /// TOR-06-iTPXv3J: the last suppression/restoration's diff, shown above the table.
    pub last_rebuild: Option<RebuildReport>,
    scroll_to_rebuild: bool,
    /// Set when a suppression/restoration could not be applied or saved — the in-memory log is
    /// rolled back to match the disk, so this is the only trace left.
    pub persist_error: Option<ErrorBanner>,
    /// Epic KbcEj8T: the Mesh Convergence / GCI Study region.
    pub convergence: ConvergenceStudyPanel,
    /// Epic KbcEj8T: the Credibility Record card.
    pub credibility: CredibilityPanel,
}

impl Default for HistoryTrust {
    fn default() -> Self {
        Self {
            state: ScreenState::Empty,
            error: None,
            log: ChangeLog::new(),
            project_dir: std::env::temp_dir().join("orion-case"),
            project_name: "untitled".to_string(),
            conflict_dialog: None,
            confirm_suppress_dialog: None,
            dialog_needs_initial_focus: false,
            modal_focus: ModalFocus::default(),
            dialog_button_ids: None,
            row_action_ids: BTreeMap::new(),
            focus_return_row: None,
            last_rebuild: None,
            scroll_to_rebuild: false,
            persist_error: None,
            convergence: ConvergenceStudyPanel::default(),
            credibility: CredibilityPanel::default(),
        }
    }
}

impl HistoryTrust {
    /// Reads `<project_dir>/<project_name>.history.jsonl` and enters the matching state. The
    /// read is a synchronous local file read (no background thread, unlike the Mesh/Geometry
    /// workspaces' long-running external processes) — `ScreenState::Loading` exists so the
    /// screen still composes the wireframe's Loading region, but this call resolves straight
    /// through it to Empty/Populated/Error within the same frame.
    pub fn open(&mut self, project_dir: &Path, project_name: &str) {
        self.state = ScreenState::Loading;
        self.project_dir = project_dir.to_path_buf();
        self.project_name = project_name.to_string();
        self.conflict_dialog = None;
        self.confirm_suppress_dialog = None;
        self.dialog_button_ids = None;
        self.persist_error = None;
        match ChangeLog::load(&self.project_dir, &self.project_name) {
            Ok(log) => {
                self.log = log;
                self.error = None;
                self.state = if self.log.is_empty() {
                    ScreenState::Empty
                } else {
                    ScreenState::Populated
                };
            }
            Err(e) => {
                // The cause names a line number or an OS error — never the file's path.
                tracing::error!("change history could not be loaded: {e}");
                self.error = Some(ErrorBanner::new(
                    format!(
                        "Could not load the change history: the history log could not be read \
                         ({e})."
                    ),
                    "Open the project folder to check for a lock file.",
                    "Retry",
                ));
                self.state = ScreenState::Error;
            }
        }
    }

    pub fn log(&self) -> &ChangeLog {
        &self.log
    }

    /// The action button rendered on change `id`'s row, if any.
    pub fn row_action_id(&self, id: u64) -> Option<egui::Id> {
        self.row_action_ids.get(&id).copied()
    }

    /// Keyboard & focus: either dialog is modal.
    pub fn modal_open(&self) -> bool {
        self.conflict_dialog.is_some() || self.confirm_suppress_dialog.is_some()
    }

    /// Call before the frame runs (`eframe::App::raw_input_hook`).
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.modal_open() {
            self.modal_focus.filter_input(raw_input);
        }
    }

    /// Layout floor baseline: the scroll area the screen body (change log, then the trust
    /// regions) renders in, so no control is clipped at the 1024 × 768 minimum window size.
    pub fn scroll_area() -> egui::ScrollArea {
        egui::ScrollArea::vertical()
            .id_source("history_trust_scroll")
            .auto_shrink([false, false])
    }

    /// Epic KbcEj8T: loads the convergence-study and credibility-record regions for the case
    /// in `case_dir`. Independent of the change log — a study or a record is shown whether or
    /// not any change has been recorded.
    pub fn open_trust_regions(&mut self, case_dir: &std::path::Path) {
        let (dir, name) = (self.project_dir.clone(), self.project_name.clone());
        self.convergence.open(&dir, &name, case_dir);
        self.credibility
            .open(&dir, &name, self.convergence.store(), case_dir);
    }

    /// TOR-07-NFsnsuB / TOR-07-m4G4lEn / TOR-07-oj6yD5f / TOR-07-96GojK7 / TOR-07-vX3k9qZ /
    /// TOR-07-6iiNBJ9: the convergence-study region, then the credibility-record card.
    pub fn render_trust_regions(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let was_running = self.convergence.is_running();
        self.convergence.render(ui);
        let base_case = self.convergence.base_case().to_path_buf();
        if was_running && !self.convergence.is_running() {
            // A study just finished — the record's mesh-convergence item may now be Done.
            self.credibility
                .rebuild(self.convergence.store(), &base_case);
        }
        ui.separator();
        self.credibility
            .render(ui, self.convergence.store(), &base_case);
    }

    /// TOR-06-euXu5ZG / TOR-06-4WlJ8AX: the Loading region's exact wireframe wording.
    pub fn render_loading_state(ui: &mut egui::Ui) {
        ui.label("Loading change history…");
    }

    /// TOR-06-4WlJ8AX: the empty state's exact text.
    pub fn render_empty_state(ui: &mut egui::Ui) {
        ui.label(EMPTY_STATE_TEXT);
    }

    /// TOR-06-iTPXv3J: the diff region — which fields changed as a result of the last
    /// suppression/restoration, and what happened to the written case.
    fn render_rebuild_report(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.last_rebuild.clone() else {
            return;
        };
        let id = report.outcome.suppressed_id;
        let verb = match report.action {
            RebuildAction::Suppressed => "suppressed",
            RebuildAction::Restored => "restored",
        };
        let title = ui.strong(format!("Change #{id} {verb} — case rebuilt"));
        if std::mem::take(&mut self.scroll_to_rebuild) {
            title.scroll_to_me(Some(egui::Align::TOP));
        }
        for dependent in &report.resolved {
            ui.label(format!(
                "Change #{dependent} no longer depends on change #{id}."
            ));
        }
        if report.outcome.changes.is_empty() {
            ui.label("No field changed as a result.");
        } else {
            ui.label("Fields changed as a result:");
            egui::Grid::new("history_trust_rebuild_diff")
                .striped(true)
                .show(ui, |ui| {
                    ui.label("Field");
                    ui.label("Before → After");
                    ui.end_row();
                    for change in &report.outcome.changes {
                        ui.label(&change.field);
                        ui.label(format!(
                            "{} → {}",
                            shown_value(change.before.as_deref()),
                            shown_value(change.after.as_deref())
                        ));
                        ui.end_row();
                    }
                });
        }
        match &report.case {
            CaseRebuild::WizardUpdated => {
                ui.label("Case Setup now holds the rebuilt values.");
            }
            CaseRebuild::CaseRewritten => {
                ui.label("The case dictionaries were rewritten with the rebuilt values.");
            }
            CaseRebuild::NeedsSetup(problem) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("The rebuilt case is not valid yet: {problem}"),
                );
                ui.label("Open Case Setup to fix it, then click Solve to write the case.");
            }
        }
        ui.separator();
    }

    /// TOR-06-euXu5ZG / TOR-06-iTPXv3J / TOR-06-XJQfbcf / TOR-06-yOALijI / TOR-06-gIrS165: the
    /// Change History table, oldest first, with each suppressible edit's "Suppress this
    /// change" (or, once suppressed, "Restore this change") action. Suppress opens the
    /// dependency-conflict dialog when another change depends on it, or a plain confirm dialog
    /// otherwise (CLAUDE.md's Destructive actions baseline); both are drawn by
    /// `render_dialogs`. Restore applies at once — it is itself the undo of a suppression, and
    /// suppressing again undoes it.
    pub fn render_populated_state(
        &mut self,
        ui: &mut egui::Ui,
        case_setup: &mut CaseSetupWizard,
        case_dir: &Path,
    ) {
        if let Some(banner) = self.persist_error.clone() {
            if ui
                .push_id("history_persist_error", |ui| banner.ui(ui))
                .inner
                .clicked()
            {
                self.persist_error = None;
            }
        }
        self.render_rebuild_report(ui);

        ui.label(format!("{} changes recorded", self.log.len()));

        let mut suppress_clicked: Option<u64> = None;
        let mut restore_clicked: Option<u64> = None;
        let mut row_action_ids = BTreeMap::new();
        let mut any_unsuppressible = false;
        // Issue #53 / Layout floor: the Field and Old → New cells wrap within a share of the
        // screen's width, so a long entry (a mesh run's resolution) is read in full, not cut off
        // at the panel edge.
        let text_column = (ui.available_width() * 0.32).max(160.0);
        let wrapped = |ui: &mut egui::Ui, text: String| {
            ui.scope(|ui| {
                ui.set_max_width(text_column);
                ui.add(egui::Label::new(text).wrap());
            });
        };
        egui::Grid::new("history_trust_change_table")
            .striped(true)
            .show(ui, |ui| {
                ui.label("#");
                ui.label("Field");
                ui.label("Old → New");
                ui.label("Time (UTC)");
                ui.label("Actions");
                ui.end_row();

                for (idx, entry) in self.log.entries().iter().enumerate() {
                    let id = idx as u64 + 1;
                    ui.label(id.to_string());
                    wrapped(ui, row_field_text(entry));
                    wrapped(
                        ui,
                        format!(
                            "{} → {}",
                            shown_value(entry.old_value.as_deref()),
                            shown_value(entry.new_value.as_deref())
                        ),
                    );
                    ui.label(shown_time(&entry.timestamp))
                        .on_hover_text(format!("{} (UTC)", entry.timestamp));
                    if !entry.is_suppressible() {
                        // A mesh run, an override, a geometry or mesh-setting edit (issue #49),
                        // or a suppression/restoration record: the replay rebuilds Case Setup
                        // values only, so there is nothing of this entry to leave out of it.
                        any_unsuppressible = true;
                        let cell = if entry.kind == crate::state_history::PROJECT_EDIT_KIND {
                            NOT_SUPPRESSIBLE_YET
                        } else {
                            "—"
                        };
                        ui.label(cell).on_hover_text(
                            "Only Case Setup values can be suppressed: the case is rebuilt from \
                             them.",
                        );
                    } else {
                        let suppressed = self.log.is_suppressed(id);
                        let response = ui
                            .horizontal(|ui| {
                                if suppressed {
                                    ui.label("Suppressed");
                                    ui.button(RESTORE_BUTTON)
                                } else {
                                    ui.button(SUPPRESS_BUTTON)
                                }
                            })
                            .inner;
                        row_action_ids.insert(id, response.id);
                        if self.focus_return_row == Some(id) && ui.is_enabled() {
                            response.request_focus();
                            self.focus_return_row = None;
                        }
                        if response.clicked() {
                            if suppressed {
                                restore_clicked = Some(id);
                            } else {
                                suppress_clicked = Some(id);
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        self.row_action_ids = row_action_ids;
        // UX Baseline "Keyboard & focus": what the dash means is written out, not only a hover
        // tip a keyboard user cannot reach.
        if any_unsuppressible {
            ui.label(UNSUPPRESSIBLE_LEGEND);
        }

        if let Some(id) = suppress_clicked {
            self.request_suppress(id);
        }
        if let Some(id) = restore_clicked {
            self.apply_restore(id, case_setup, case_dir);
        }
    }

    /// The modal suppress-confirm and dependency-conflict dialogs (UX Baseline "Keyboard &
    /// focus" + "Destructive actions"): dimmed click-absorbing backdrop, Tab trapped inside,
    /// "Cancel" focused on open and triggered by Escape, focus back on the row's action button
    /// on close. Call once per frame after the screen body.
    pub fn render_dialogs(
        &mut self,
        ctx: &egui::Context,
        case_setup: &mut CaseSetupWizard,
        case_dir: &Path,
    ) {
        let Some(id) = self
            .conflict_dialog
            .as_ref()
            .map(|c| c.suppressed_id)
            .or(self.confirm_suppress_dialog)
        else {
            self.dialog_button_ids = None;
            return;
        };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_dialogs(id);
            return;
        }
        modal::backdrop(ctx, "history_trust_dialog_backdrop");
        let (title, body, confirm_label) = match &self.conflict_dialog {
            Some(conflict) => (
                conflict_title(conflict),
                self.conflict_body(conflict),
                RESOLVE_BUTTON,
            ),
            None => (
                format!("Suppress change #{id}?"),
                format!(
                    "This rebuilds the case as if change #{id} ({}) had never been made. The \
                     suppression is recorded as a new change-history entry; \"{RESTORE_BUTTON}\" \
                     on its row brings it back.",
                    self.describe(id)
                ),
                "Suppress",
            ),
        };
        let mut buttons = None;
        modal::dialog_window(&title).show(ctx, |ui| {
            ui.label(body);
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancel");
                let confirm = ui.button(confirm_label);
                buttons = Some((cancel, confirm));
            });
        });
        let Some((cancel, confirm)) = buttons else {
            return;
        };
        if std::mem::take(&mut self.dialog_needs_initial_focus) {
            cancel.request_focus();
        }
        self.modal_focus.cycle(ctx, &[cancel.id, confirm.id]);
        self.dialog_button_ids = Some((cancel.id, confirm.id));
        if cancel.clicked() {
            self.close_dialogs(id);
        } else if confirm.clicked() {
            let resolving = self.conflict_dialog.is_some();
            self.close_dialogs(id);
            if resolving {
                self.confirm_resolve_and_suppress(id, case_setup, case_dir);
            } else {
                self.apply_suppress(id, case_setup, case_dir);
            }
        }
    }

    fn close_dialogs(&mut self, id: u64) {
        self.conflict_dialog = None;
        self.confirm_suppress_dialog = None;
        self.dialog_button_ids = None;
        self.focus_return_row = Some(id);
    }

    /// "Inlet velocity (m/s): 10 → 20" for change `id`.
    fn describe(&self, id: u64) -> String {
        self.log.entry(id).map(describe_entry).unwrap_or_default()
    }

    /// TOR-06-XJQfbcf: names each dependent change, what it is, and the patch it shares with
    /// the change being suppressed (S-06 wireframe's conflict body).
    fn conflict_body(&self, conflict: &DependencyConflict) -> String {
        let id = conflict.suppressed_id;
        let patch = self
            .log
            .entry(id)
            .and_then(|e| e.patch_created.clone())
            .unwrap_or_default();
        let mut lines: Vec<String> = conflict
            .dependent_ids
            .iter()
            .map(|dependent| {
                format!(
                    "Change #{dependent} ({}) applies to patch \"{patch}\", whose role was set \
                     by change #{id} ({}).",
                    self.describe(*dependent),
                    self.describe(id)
                )
            })
            .collect();
        lines.push(format!(
            "\"{RESOLVE_BUTTON}\" clears that dependency on change #{id}, then suppresses it. \
             Resolve this before suppressing."
        ));
        lines.join("\n")
    }

    /// TOR-06-XJQfbcf: names the dependency and blocks suppression immediately. Otherwise opens
    /// a plain confirm dialog (Destructive actions baseline) rather than suppressing on the
    /// first click.
    fn request_suppress(&mut self, id: u64) {
        let dependents = self.log.dependents_of(id);
        if dependents.is_empty() {
            self.confirm_suppress_dialog = Some(id);
        } else {
            self.conflict_dialog = Some(DependencyConflict {
                suppressed_id: id,
                dependent_ids: dependents,
            });
        }
        self.dialog_needs_initial_focus = true;
    }

    /// TOR-06-iTPXv3J / TOR-06-gIrS165: suppresses `id` once the user has confirmed. If a
    /// dependent appeared since the dialog opened (the engine still guards), the conflict
    /// dialog opens instead.
    fn apply_suppress(&mut self, id: u64, case_setup: &mut CaseSetupWizard, case_dir: &Path) {
        let start = self.log.len();
        match self.log.suppress(id) {
            Ok(outcome) => self.finish_rebuild(
                start,
                RebuildAction::Suppressed,
                outcome,
                Vec::new(),
                case_setup,
                case_dir,
            ),
            Err(conflict) => {
                self.conflict_dialog = Some(conflict);
                self.dialog_needs_initial_focus = true;
            }
        }
    }

    /// TOR-06-yOALijI: applies the suppression after the user resolves the named conflict.
    fn confirm_resolve_and_suppress(
        &mut self,
        id: u64,
        case_setup: &mut CaseSetupWizard,
        case_dir: &Path,
    ) {
        let start = self.log.len();
        let resolved = self.log.dependents_of(id);
        let outcome = self.log.resolve_and_suppress(id);
        self.finish_rebuild(
            start,
            RebuildAction::Suppressed,
            outcome,
            resolved,
            case_setup,
            case_dir,
        );
    }

    /// UX Baseline "Undo": brings a suppressed change back.
    fn apply_restore(&mut self, id: u64, case_setup: &mut CaseSetupWizard, case_dir: &Path) {
        let start = self.log.len();
        if let Some(outcome) = self.log.restore(id) {
            self.finish_rebuild(
                start,
                RebuildAction::Restored,
                outcome,
                Vec::new(),
                case_setup,
                case_dir,
            );
        }
    }

    /// All-or-nothing: checks the rebuilt values apply to Case Setup, persists every new log
    /// entry in one append, and only then applies them to the live case. Any failure rolls the
    /// in-memory log back to `start` (so the screen never shows an effect that was not saved
    /// or applied) and names the problem and the next action (CLAUDE.md error standard).
    fn finish_rebuild(
        &mut self,
        start: usize,
        action: RebuildAction,
        outcome: SuppressOutcome,
        resolved: Vec<u64>,
        case_setup: &mut CaseSetupWizard,
        case_dir: &Path,
    ) {
        let id = outcome.suppressed_id;
        let (verb, done) = match action {
            RebuildAction::Suppressed => ("suppress", "suppressed"),
            RebuildAction::Restored => ("restore", "restored"),
        };
        let wizard = match case_setup.rebuilt_wizard(&outcome.changes) {
            Ok(wizard) => wizard,
            Err(problem) => {
                self.log.truncate(start);
                tracing::error!("change history: could not {verb} change #{id}: {problem}");
                self.persist_error = Some(ErrorBanner::new(
                    format!("Could not {verb} change #{id}: the case cannot take the rebuilt values ({problem})."),
                    "Check that the mesh still has the patches the change history names on \
                     Case Setup, then try again.",
                    "Dismiss",
                ));
                return;
            }
        };
        if let Err(e) = self
            .log
            .persist_from(&self.project_dir, &self.project_name, start)
        {
            self.log.truncate(start);
            tracing::error!(
                "change history: could not save the change history for change #{id}: {e}"
            );
            self.persist_error = Some(ErrorBanner::new(
                format!(
                    "Could not save the change history to disk ({e}). Change #{id} was not {done}."
                ),
                "Check the project folder is writable and try again.",
                "Dismiss",
            ));
            return;
        }
        let case = case_setup.apply_rebuilt_wizard(wizard, case_dir);
        tracing::info!(
            "change history: change #{id} {done}; {} field(s) changed; {} dependent(s) resolved",
            outcome.changes.len(),
            resolved.len()
        );
        self.persist_error = None;
        self.state = ScreenState::Populated;
        self.last_rebuild = Some(RebuildReport {
            action,
            outcome,
            resolved,
            case,
        });
        self.scroll_to_rebuild = true;
    }
}

/// "Change #41 depends on change #37" (or "Changes #41, #45 depend on change #37").
fn conflict_title(conflict: &DependencyConflict) -> String {
    let dependents = conflict
        .dependent_ids
        .iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(", ");
    if conflict.dependent_ids.len() == 1 {
        format!(
            "Change {dependents} depends on change #{}",
            conflict.suppressed_id
        )
    } else {
        format!(
            "Changes {dependents} depend on change #{}",
            conflict.suppressed_id
        )
    }
}

/// The Field column: the edited field, or what a non-field entry records.
fn row_field_text(entry: &ChangeEntry) -> String {
    if entry.is_meta() || entry.field.is_none() {
        entry.description.clone()
    } else {
        entry.field.clone().unwrap_or_default()
    }
}

fn describe_entry(entry: &ChangeEntry) -> String {
    format!(
        "{}: {} → {}",
        row_field_text(entry),
        shown_value(entry.old_value.as_deref()),
        shown_value(entry.new_value.as_deref())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-history-trust-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// A malformed history file enters Error with the wireframe wording, the cause (a line
    /// number — never a path), the next action, and a Retry action.
    #[test]
    fn test_malformed_history_file_enters_error_with_named_problem_and_retry() {
        let dir = unique_dir("malformed");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("demo.history.jsonl"), "not valid json\n").unwrap();

        let mut screen = HistoryTrust::default();
        screen.open(&dir, "demo");
        assert_eq!(screen.state, ScreenState::Error);
        let banner = screen.error.clone().expect("error banner set");
        assert!(
            banner.problem.starts_with(
                "Could not load the change history: the history log could not be read \
                 (line 1 is not a valid change entry"
            ),
            "{}",
            banner.problem
        );
        assert!(!banner.problem.contains(&dir.display().to_string()));
        assert_eq!(
            banner.next_action,
            "Open the project folder to check for a lock file."
        );
        assert_eq!(banner.action_label, "Retry");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A suppression whose disk write fails is rolled back in memory, leaves the case setup
    /// untouched, and is shown as a named problem with the next action.
    #[test]
    fn test_suppress_persist_failure_rolls_back_and_shows_named_error() {
        // The project directory is never created, so the append fails with a real I/O error.
        let dir = unique_dir("persist-failure");
        let mut screen = HistoryTrust::default();
        screen
            .log
            .record(ChangeEntry::field_edit("Inlet velocity (m/s)", "", "20"));
        screen.project_dir = dir.clone();
        screen.project_name = "demo".to_string();
        let mut case_setup = CaseSetupWizard::default();
        case_setup.wizard.inlet_velocity_text = "20".to_string();

        screen.apply_suppress(1, &mut case_setup, &dir);

        assert!(!screen.log().is_suppressed(1), "rolled back");
        assert_eq!(screen.log().len(), 1);
        assert_eq!(
            case_setup.wizard.inlet_velocity_text, "20",
            "case untouched"
        );
        assert!(screen.last_rebuild.is_none());
        let banner = screen.persist_error.clone().expect("a named error");
        assert!(banner
            .problem
            .starts_with("Could not save the change history to disk ("));
        assert!(banner.problem.ends_with("Change #1 was not suppressed."));
        assert_eq!(
            banner.next_action,
            "Check the project folder is writable and try again."
        );
    }

    /// The time column shows "YYYY-MM-DD HH:MM:SS" for an RFC 3339 UTC timestamp, and any other
    /// stored text as-is.
    #[test]
    fn test_shown_time_formats_rfc3339_compactly() {
        assert_eq!(shown_time("2026-11-18T14:02:07Z"), "2026-11-18 14:02:07");
        assert_eq!(shown_time("yesterday"), "yesterday");
    }
}
