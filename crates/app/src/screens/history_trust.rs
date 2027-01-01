//! The History & Trust screen. The Change History region (Epics notBBDU and czhzI0d)
//! composes the S-06 wireframe's `PageHeader`, `Table`, and `AlertDialog` regions
//! (`docs/product-vision-planning/ux/wireframes/S-06-history-trust.html`); the `Form`/`Card`
//! mesh-convergence region and the credibility-record `Card` (Epic KbcEj8T) live in
//! `convergence_study` and `credibility_record` and render below it via
//! `render_trust_regions`. TOR-06-euXu5ZG / TOR-06-4WlJ8AX / TOR-06-iTPXv3J / TOR-06-XJQfbcf /
//! TOR-06-yOALijI / TOR-06-gIrS165.
//!
//! Rows are listed oldest first — change #1 at the top — so "in order" (TOR-06-euXu5ZG) reads
//! top to bottom and a row's position matches its "#". Suppressing a Case Setup edit rebuilds the
//! case by replaying every other change, applies the rebuilt values to the live Case Setup (and
//! so the project file and the next written case), and shows the resulting diff. A suppressed
//! change can be brought back with "Restore this change" (UX Baseline "Undo"); both are new,
//! appended history entries.
//!
//! Epic czhzI0d: every row says in visible text whether it can be suppressed and why not
//! (TOR-06-cBTXGNl); every other recorded kind (geometry, patches, domain, boxes, material point,
//! mesh settings, core count) is suppressed, and the case rolled back to any change, through a
//! [`HistoryRequest`] this screen leaves in [`HistoryTrust::pending_request`] for the application
//! to carry out — the screen never touches the project state itself. The application hands the
//! result back with [`HistoryTrust::finish_request`]. Rolled-back rows stay listed, marked
//! "Rolled back", with no control that applies one on its own (TOR-06-9hxOvqI).
//!
//! The table is virtualized: only the rows in (or just outside) the visible part of the screen
//! are laid out, and what a row shows is worked out once per log revision and cached, so a
//! 5,000-entry log scrolls as smoothly as a 50-entry one.

use crate::history_requests::{
    stop_instruction, HistoryContext, HistoryOutcome, HistoryRequest, HistoryResult,
};
use crate::screens::case_setup_wizard::{CaseRebuild, CaseSetupWizard};
use crate::screens::convergence_study::ConvergenceStudyPanel;
use crate::screens::credibility_record::CredibilityPanel;
use crate::theme;
use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::skippable::add_enabled_skippable;
use crate::widgets::tool_button::{self, Icon};
use change_history::{
    category, ChangeEntry, ChangeLog, DependencyConflict, SuppressOutcome, Suppressibility,
    PROJECT_EDIT_KIND,
};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenState {
    Loading,
    Empty,
    Error,
    Populated,
}

/// The exact text TOR-06-4WlJ8AX and the S-06 wireframe name for the Empty state.
pub const EMPTY_STATE_TEXT: ui_text::Text = ui_text::text!("history_trust.empty_state_text");

/// The row action that opens the suppress flow (TOR-06-iTPXv3J / TOR-06-XJQfbcf).
pub const SUPPRESS_BUTTON: ui_text::Text = ui_text::text!("history_trust.suppress_button");
/// The row action that undoes a suppression.
pub const RESTORE_BUTTON: ui_text::Text = ui_text::text!("history_trust.restore_button");
/// TOR-06-yOALijI: the conflict dialog's resolving action.
pub const RESOLVE_BUTTON: ui_text::Text = ui_text::text!("history_trust.resolve_button");
/// TOR-06-emazp5M: the row action that opens the roll-back confirmation.
pub const ROLL_BACK_BUTTON: ui_text::Text = ui_text::text!("history_trust.roll_back_button");
/// The roll-back confirmation's confirming action.
pub const ROLL_BACK_CONFIRM: ui_text::Text = ui_text::text!("history_trust.roll_back_confirm");
/// TOR-06-q2GCtyK: the control on the row of the roll-back that can still be undone.
pub const UNDO_ROLLBACK_BUTTON: ui_text::Text =
    ui_text::text!("history_trust.undo_rollback_button");
/// TOR-06-kfpL0JN / TOR-06-saEGFwr: the dependency dialog's confirming action for a project edit
/// other changes depend on.
pub const SUPPRESS_ALL_BUTTON: ui_text::Text = ui_text::text!("history_trust.suppress_all_button");
/// TOR-06-emazp5M / TOR-06-9hxOvqI: what marks a change the case no longer includes because it
/// was rolled back — in text, never by colour alone.
pub const ROLLED_BACK_LABEL: ui_text::Text = ui_text::text!("history_trust.rolled_back_label");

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

/// A control on a change's row; the unit of "focus returns to the invoking control".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowControl {
    Suppress,
    Restore,
    RollBack,
    UndoRollback,
}

/// An action dialog that ends in a [`HistoryRequest`] (the legacy Case Setup dialogs,
/// `conflict_dialog` and `confirm_suppress_dialog`, end in the screen's own rebuild instead).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionDialog {
    /// Suppress a change nothing depends on (TOR-06-sbcGu8z, tMERj3f, iTokSQT, feyOd4Z).
    Suppress { id: u64 },
    /// Suppress a change together with every change that depends on it, all named
    /// (TOR-06-kfpL0JN, TOR-06-saEGFwr).
    SuppressWithDependents { id: u64, dependents: Vec<u64> },
    /// Return the case to the state right after change `id`; `affected` are the changes that
    /// will be marked "Rolled back" (TOR-06-emazp5M).
    RollBack { id: u64, affected: Vec<u64> },
}

impl ActionDialog {
    fn row(&self) -> u64 {
        match self {
            Self::Suppress { id }
            | Self::SuppressWithDependents { id, .. }
            | Self::RollBack { id, .. } => *id,
        }
    }

    fn invoker(&self) -> RowControl {
        match self {
            Self::RollBack { .. } => RowControl::RollBack,
            _ => RowControl::Suppress,
        }
    }
}

/// What the table shows for one change that depends on the log as a whole (what is suppressed,
/// what is rolled back, what else depends on it). Worked out for visible rows only and kept per
/// log revision — see [`ViewCache`].
#[derive(Clone, Debug, PartialEq)]
struct RowView {
    suppressed: bool,
    rolled_back_by: Option<u64>,
    /// `Suppressibility::text()`: "Can be suppressed" / "Cannot be suppressed: <reason>".
    suppress_text: String,
    /// "Suppress this change" is on the row (it is enabled unless a job runs). It is also there
    /// when the only reason the change cannot be suppressed on its own is that others depend on
    /// it: the click then opens the dialog that names them.
    suppress_offered: bool,
    /// `Ok` enables "Roll back here"; `Err` is the reason shown in text.
    roll_back: Result<(), String>,
    /// On a suppressed row: the suppressed change that must be restored first, because this
    /// one uses a patch only that change creates.
    restore_blocked_by: Option<u64>,
}

#[derive(Debug, Default)]
struct ViewCache {
    /// (log revision, log length, running job): the rows are valid only for this key.
    key: Option<(u64, usize, Option<String>)>,
    rows: HashMap<u64, RowView>,
    undo_target: Option<u64>,
}

/// `"change #5"`, `"changes #5 and #8"`, `"changes #5, #6 and #8"` — the engine's wording for
/// the dependents in a suppressibility reason.
fn ordinals_text(ids: &[u64]) -> String {
    match ids {
        [] => String::new(),
        [one] => ui_text::tr!("history_trust.change", one = one),
        [first @ .., last] => ui_text::tr!(
            "history_trust.changes_and",
            value = first
                .iter()
                .map(|i| format!("#{i}"))
                .collect::<Vec<_>>()
                .join(", "),
            last = last
        ),
    }
}

/// The reason `ChangeLog::suppressibility` gives when only dependent changes stand in the way.
fn dependents_reason(dependents: &[u64]) -> String {
    ui_text::tr!(
        "history_trust.depend_on_it",
        dependents = ordinals_text(dependents),
        else_value = if dependents.len() == 1 { "s" } else { "" }
    )
}

/// `#5 to #10` for runs of three or more consecutive ordinals, else each one: "#5 to #10 and
/// #12".
fn ranges_text(ids: &[u64]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < ids.len() {
        let mut j = i;
        while j + 1 < ids.len() && ids[j + 1] == ids[j] + 1 {
            j += 1;
        }
        if j - i >= 2 {
            parts.push(ui_text::tr!("history_trust.to", i = ids[i], j = ids[j]));
        } else {
            parts.extend(ids[i..=j].iter().map(|id| format!("#{id}")));
        }
        i = j + 1;
    }
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => {
            ui_text::tr!("history_trust.and", value = first.join(", "), last = last)
        }
    }
}

fn compute_row_view(log: &ChangeLog, running: Option<&str>, id: u64) -> RowView {
    let suppressed = log.is_suppressed(id);
    let rolled_back_by = log.rolled_back_by(id);
    let verdict = log.suppressibility(id, running);
    let idle = if running.is_some() {
        log.suppressibility(id, None)
    } else {
        verdict.clone()
    };
    let suppress_offered = rolled_back_by.is_none()
        && !suppressed
        && match &idle {
            Suppressibility::Can => true,
            Suppressibility::Cannot(reason) => {
                let dependents = log.dependents_closure(id);
                !dependents.is_empty() && *reason == dependents_reason(&dependents)
            }
        };
    RowView {
        suppressed,
        rolled_back_by,
        suppress_text: verdict.text(),
        suppress_offered,
        roll_back: log.can_roll_back_to(id, running),
        restore_blocked_by: if suppressed {
            log.restore_blocker(id)
        } else {
            None
        },
    }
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

/// TOR-06-qWNiC3n: "10 snapshots · 1.25 MB".
pub fn snapshot_status_text(count: usize, megabytes: f64) -> String {
    ui_text::tr!(
        "history_trust.snapshot_mb",
        count = count,
        else_value = if count == 1 { "" } else { "s" },
        megabytes = format!("{:.2}", megabytes)
    )
}

/// The part of the case a [`PROJECT_EDIT_KIND`] row edits, as the Field column names it.
fn category_label(entry: &ChangeEntry) -> Option<&'static str> {
    if entry.kind != PROJECT_EDIT_KIND {
        return None;
    }
    Some(match entry.category.as_deref()? {
        category::GEOMETRY => ui_text::tr!("history_trust.geometry"),
        category::PATCH => ui_text::tr!("history_trust.patch"),
        category::DOMAIN => ui_text::tr!("history_trust.domain"),
        category::REFINEMENT_BOX => ui_text::tr!("history_trust.refinement_box"),
        category::MATERIAL_POINT => ui_text::tr!("history_trust.material_point"),
        category::MESH_SETTING => ui_text::tr!("history_trust.mesh_setting"),
        category::CORE_COUNT => ui_text::tr!("history_trust.core_count"),
        _ => ui_text::tr!("history_trust.project"),
    })
}

// ---- table geometry ---------------------------------------------------------------------------

const ID_COLUMN_WIDTH: f32 = 44.0;
const TIME_COLUMN_WIDTH: f32 = 140.0;
const COLUMN_GAP: f32 = 8.0;
const ROW_MARGIN_X: f32 = 6.0;
const ROW_MARGIN_Y: f32 = 5.0;
/// What a row not laid out yet is assumed to be high until it has been (then its real height).
const ESTIMATED_ROW_HEIGHT: f32 = 72.0;
/// How far above and below the visible part of the screen rows are still laid out, so a scroll
/// of a few rows never shows an empty gap.
const OVERSCAN: f32 = 320.0;

#[derive(Clone, Copy, Debug)]
struct Columns {
    field: f32,
    change: f32,
    status: f32,
    actions: f32,
}

impl Columns {
    /// Splits the width left after the fixed `#` and Time columns. Issue #53 / Layout floor:
    /// every text cell wraps within its column, so nothing is cut off at the panel edge.
    fn for_width(inner: f32) -> Self {
        let rest = (inner - ID_COLUMN_WIDTH - TIME_COLUMN_WIDTH - COLUMN_GAP * 5.0).max(480.0);
        Self {
            field: rest * 0.20,
            change: rest * 0.21,
            status: rest * 0.27,
            actions: rest * 0.32,
        }
    }
}

/// One column of a row: top-aligned, `width` wide, the lines in it a few points apart. A column
/// of plain text is pushed down by `top_pad` so its first line sits level with the text of the
/// buttons in the column beside it.
fn cell<R>(ui: &mut egui::Ui, width: f32, top_pad: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(top_pad);
            ui.spacing_mut().item_spacing.y = 3.0;
            add(ui)
        },
    )
    .inner
}

fn wrapped(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    ui.add(egui::Label::new(text.into()).wrap())
}

fn muted(ui: &egui::Ui) -> egui::Color32 {
    theme::color32(theme::tokens_for(ui.visuals()).mid)
}

/// A block above the table: drawn in a scope when there is something to show, else it still uses
/// up the one id a scope uses, so what follows is numbered the same either way.
fn block(ui: &mut egui::Ui, present: bool, add_contents: impl FnOnce(&mut egui::Ui)) {
    if present {
        ui.scope(add_contents);
    } else {
        ui.skip_ahead_auto_ids(1);
    }
}

/// What the click on a row's controls asked for, this frame.
#[derive(Debug, Default)]
struct RowClicks {
    suppress: Option<u64>,
    restore: Option<u64>,
    roll_back: Option<u64>,
    undo_rollback: Option<u64>,
}

/// What one row is drawn from.
struct RowInput<'a> {
    id: u64,
    entry: &'a ChangeEntry,
    view: &'a RowView,
    is_undo_target: bool,
    running: Option<&'a str>,
    striped: bool,
    columns: Columns,
    inner_width: f32,
    /// Give this control the keyboard focus (a dialog just closed that it opened).
    focus_wanted: Option<RowControl>,
}

#[derive(Default)]
struct RowOutput {
    height: f32,
    controls: Vec<(RowControl, egui::Id)>,
    clicked: Option<RowControl>,
}

/// One row of the Change History table (TOR-06-cBTXGNl: every row states in text whether the
/// change can be suppressed; TOR-06-9hxOvqI: a "Rolled back" row has no control at all).
fn row_ui(ui: &mut egui::Ui, input: &RowInput) -> RowOutput {
    let RowInput {
        id,
        entry,
        view,
        columns,
        ..
    } = input;
    let id = *id;
    let mut out = RowOutput::default();
    let fill = if input.striped {
        ui.visuals().faint_bg_color
    } else {
        egui::Color32::TRANSPARENT
    };
    let frame = egui::Frame::none()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(ROW_MARGIN_X, ROW_MARGIN_Y));
    let enabled_by_job = input.running.is_none();
    let muted = muted(ui);
    let warn = ui.visuals().warn_fg_color;
    // The text beside a button starts as far down as the button's own text does.
    let pad = ui.spacing().button_padding.y;
    let mut responses: Vec<(RowControl, egui::Response)> = Vec::new();
    let shown = ui.push_id(("history_row", id), |ui| {
        frame.show(ui, |ui| {
            ui.set_width(input.inner_width);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                cell(ui, ID_COLUMN_WIDTH, pad, |ui| {
                    ui.label(id.to_string());
                });
                cell(ui, columns.field, pad, |ui| {
                    wrapped(ui, row_field_text(entry));
                    if let Some(kind) = category_label(entry) {
                        ui.label(egui::RichText::new(kind).small().color(muted));
                    }
                });
                cell(ui, columns.change, pad, |ui| {
                    wrapped(
                        ui,
                        format!(
                            "{} → {}",
                            shown_value(entry.old_value.as_deref()),
                            shown_value(entry.new_value.as_deref())
                        ),
                    );
                });
                cell(ui, TIME_COLUMN_WIDTH, pad, |ui| {
                    ui.label(shown_time(&entry.timestamp))
                        .on_hover_text(ui_text::tr!(
                            "history_trust.utc",
                            timestamp = entry.timestamp
                        ));
                });
                cell(ui, columns.status, pad, |ui| {
                    if view.rolled_back_by.is_some() {
                        ui.label(egui::RichText::new(ROLLED_BACK_LABEL).strong().color(warn));
                    } else if view.suppressed {
                        ui.label(ui_text::tr!("history_trust.suppressed"));
                    }
                    wrapped(ui, view.suppress_text.clone());
                });
                cell(ui, columns.actions, 0.0, |ui| {
                    let mut add = |ui: &mut egui::Ui,
                                   control: RowControl,
                                   label: &str,
                                   enabled: bool,
                                   hover: String| {
                        // A disabled control is drawn with a hover-only sense, so Tab steps
                        // over it (WCAG 2.1.1; #177).
                        let response = if control == RowControl::UndoRollback {
                            tool_button::with_icon(ui, Icon::Undo, label, None, |ui, text| {
                                add_enabled_skippable(ui, enabled, egui::Button::new(text))
                            })
                        } else {
                            add_enabled_skippable(ui, enabled, egui::Button::new(label))
                        };
                        let response = response
                            .on_hover_text(hover.clone())
                            .on_disabled_hover_text(hover);
                        responses.push((control, response));
                    };
                    // TOR-06-9hxOvqI: a rolled-back change is kept for audit only — no control
                    // on its row applies it, suppresses it or rolls back to it.
                    if view.rolled_back_by.is_none() {
                        if view.suppressed {
                            add(
                                ui,
                                RowControl::Restore,
                                RESTORE_BUTTON.get(),
                                enabled_by_job && view.restore_blocked_by.is_none(),
                                match view.restore_blocked_by {
                                    Some(creator) => {
                                        crate::history_actions::restore_blocked_text(id, creator)
                                    }
                                    None => ui_text::tr!(
                                        "history_trust.bring_change_back_into_the_case",
                                        id = id
                                    ),
                                },
                            );
                        } else if view.suppress_offered {
                            add(
                                ui,
                                RowControl::Suppress,
                                SUPPRESS_BUTTON.get(),
                                enabled_by_job,
                                ui_text::tr!(
                                    "history_trust.rebuild_the_case_as_if_change",
                                    id = id
                                ),
                            );
                        }
                        add(
                            ui,
                            RowControl::RollBack,
                            ROLL_BACK_BUTTON.get(),
                            view.roll_back.is_ok(),
                            ui_text::tr!("history_trust.return_the_case_to_the_state", id = id),
                        );
                    }
                    if let Err(reason) = &view.roll_back {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(ui_text::tr!(
                                    "history_trust.cannot_roll_back_to_here",
                                    reason = reason
                                ))
                                .small()
                                .color(muted),
                            )
                            .wrap(),
                        );
                    }
                    if input.is_undo_target {
                        add(
                            ui,
                            RowControl::UndoRollback,
                            UNDO_ROLLBACK_BUTTON.get(),
                            enabled_by_job,
                            ui_text::tr!("history_trust.return_the_case_to_how_it", id = id),
                        );
                        if let Some(job) = input.running {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(ui_text::tr!(
                                        "history_trust.cannot_undo_the_roll_back_is",
                                        job = job
                                    ))
                                    .small()
                                    .color(muted),
                                )
                                .wrap(),
                            );
                        }
                    }
                });
            });
        })
    });
    out.height = shown.inner.response.rect.height();
    let enabled = ui.is_enabled();
    for (control, response) in &responses {
        out.controls.push((*control, response.id));
        if response.gained_focus() {
            // egui does not scroll to a control a Tab press focused: keep it on screen.
            response.scroll_to_me(None);
        }
        if response.clicked() {
            out.clicked = Some(*control);
        }
    }
    if let (Some(wanted), true) = (input.focus_wanted, enabled) {
        let target = responses
            .iter()
            .find(|(c, r)| *c == wanted && r.enabled())
            .or_else(|| responses.iter().find(|(_, r)| r.enabled()));
        if let Some((_, response)) = target {
            response.request_focus();
        }
    }
    out
}

/// Epic czhzI0d: what the screen needs to keep a snapshot for the entries a legacy Case Setup
/// suppress, restore or resolve records. The application lends it before each draw of the
/// screen (its snapshot store, and the project as it stands) and takes it back after.
pub struct LegacySnapshots {
    pub snapshotter: crate::case_snapshots::Snapshotter,
    pub base: crate::project_state::ProjectState,
}

pub struct HistoryTrust {
    /// Lent by the application while the screen is drawn; `None` in a bare screen.
    pub legacy_snapshots: Option<LegacySnapshots>,
    pub state: ScreenState,
    pub error: Option<ErrorBanner>,
    log: ChangeLog,
    project_dir: PathBuf,
    project_name: String,
    /// Epic czhzI0d: what the application tells the screen each frame — the running job (which
    /// refuses every suppression and roll-back) and the snapshot store's size.
    pub context: HistoryContext,
    /// Epic czhzI0d: the suppression, restoration, roll-back or undo the user just asked for,
    /// left for the application to take the same frame and carry out all-or-nothing; it answers
    /// with [`HistoryTrust::finish_request`].
    pub pending_request: Option<HistoryRequest>,
    /// The named dependency conflict from a blocked Case Setup suppression, if the dialog is open
    /// (TOR-06-XJQfbcf).
    pub conflict_dialog: Option<DependencyConflict>,
    /// The Case Setup change pending a plain suppress confirmation (no named dependency) —
    /// CLAUDE.md's Destructive actions baseline names "suppress a change" explicitly, so this
    /// applies only after the user confirms, never on the first click.
    pub confirm_suppress_dialog: Option<u64>,
    /// Epic czhzI0d: the dialog of a request the application carries out (project-edit
    /// suppression, suppression with dependents, roll-back).
    pub action_dialog: Option<ActionDialog>,
    /// `true` until an opened dialog has put focus on "Cancel" (the safe default).
    dialog_needs_initial_focus: bool,
    /// Keyboard & focus: Tab/Shift+Tab cycle inside the open dialog only.
    modal_focus: ModalFocus,
    /// The (Cancel, confirm) button ids of the open dialog, as last rendered.
    pub dialog_button_ids: Option<(egui::Id, egui::Id)>,
    /// Every control on the rows laid out in the last frame — where focus returns when a dialog
    /// closes, and which row Tab is walking through.
    row_controls: BTreeMap<(u64, RowControl), egui::Id>,
    /// The control that gets focus back once the dialog it opened has closed.
    focus_return: Option<(u64, RowControl)>,
    /// TOR-06-iTPXv3J: the last suppression/restoration's diff, shown above the table.
    pub last_rebuild: Option<RebuildReport>,
    /// Epic czhzI0d: what the application reported for the last request — summary, the exact
    /// fields changed, and a sentence for every other change it altered.
    pub last_outcome: Option<HistoryOutcome>,
    scroll_to_rebuild: bool,
    /// Set when a suppression/restoration/roll-back could not be applied or saved — the
    /// in-memory log is rolled back to match the disk, so this is the only trace left.
    pub persist_error: Option<ErrorBanner>,
    /// Bumped whenever `log` changes, so the per-row cache is never stale.
    log_revision: u64,
    cache: ViewCache,
    /// How many rows' views were worked out so far (a row is worked out once per log revision,
    /// and only when it is on screen) — a test hook for the 5,000-entry bar.
    pub row_views_computed: usize,
    /// How many rows were laid out in the last frame.
    pub rows_laid_out: usize,
    /// The measured height of each row (0 = not laid out yet) — what the virtualized table
    /// uses to place the rows it does not lay out.
    row_heights: Vec<f32>,
    /// Epic KbcEj8T: the Mesh Convergence / GCI Study region.
    pub convergence: ConvergenceStudyPanel,
    /// Epic KbcEj8T: the Credibility Record card.
    pub credibility: CredibilityPanel,
}

impl Default for HistoryTrust {
    fn default() -> Self {
        Self {
            legacy_snapshots: None,
            state: ScreenState::Empty,
            error: None,
            log: ChangeLog::new(),
            project_dir: std::env::temp_dir().join("orion-case"),
            project_name: "untitled".to_string(),
            context: HistoryContext::default(),
            pending_request: None,
            conflict_dialog: None,
            confirm_suppress_dialog: None,
            action_dialog: None,
            dialog_needs_initial_focus: false,
            modal_focus: ModalFocus::default(),
            dialog_button_ids: None,
            row_controls: BTreeMap::new(),
            focus_return: None,
            last_rebuild: None,
            last_outcome: None,
            scroll_to_rebuild: false,
            persist_error: None,
            log_revision: 0,
            cache: ViewCache::default(),
            row_views_computed: 0,
            rows_laid_out: 0,
            row_heights: Vec::new(),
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
        self.action_dialog = None;
        self.dialog_button_ids = None;
        self.persist_error = None;
        self.focus_return = None;
        self.row_heights.clear();
        self.load_log();
    }

    /// Replaces the log with what is on disk and enters the matching state.
    fn load_log(&mut self) {
        match ChangeLog::load(&self.project_dir, &self.project_name) {
            Ok(log) => {
                self.log = log;
                self.log_changed();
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
                    ui_text::tr!("history_trust.could_not_load_the_change_history", e = e),
                    ui_text::tr!("history_trust.open_the_project_folder_to_check"),
                    ui_text::tr!("history_trust.retry"),
                ));
                self.state = ScreenState::Error;
            }
        }
    }

    /// Every row's cached view is out of date from here on.
    fn log_changed(&mut self) {
        self.log_revision += 1;
    }

    pub fn log(&self) -> &ChangeLog {
        &self.log
    }

    /// The suppress (or restore) button rendered on change `id`'s row, if any.
    pub fn row_action_id(&self, id: u64) -> Option<egui::Id> {
        self.row_control_id(id, RowControl::Suppress)
            .or_else(|| self.row_control_id(id, RowControl::Restore))
    }

    /// The control `control` rendered on change `id`'s row in the last frame, if any.
    pub fn row_control_id(&self, id: u64, control: RowControl) -> Option<egui::Id> {
        self.row_controls.get(&(id, control)).copied()
    }

    /// Keyboard & focus: every dialog is modal.
    pub fn modal_open(&self) -> bool {
        self.conflict_dialog.is_some()
            || self.confirm_suppress_dialog.is_some()
            || self.action_dialog.is_some()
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
        ui.label(ui_text::tr!("history_trust.loading_change_history"));
    }

    /// TOR-06-4WlJ8AX: the empty state's exact text.
    pub fn render_empty_state(ui: &mut egui::Ui) {
        ui.label(EMPTY_STATE_TEXT);
    }

    /// Epic czhzI0d: the application's answer to the [`HistoryRequest`] it took from
    /// [`HistoryTrust::pending_request`]. The log is read again from disk either way — what is
    /// on screen is what was saved, whether the request went through, failed, or was refused
    /// (TOR-06-nwapp4B: "when the user reopens the Change History table"). `Ok` shows the
    /// summary, the fields that changed (before → after) and a sentence for every other change
    /// the request touched; `Err` shows the named problem and the next action.
    pub fn finish_request(&mut self, result: HistoryResult) {
        self.load_log();
        if self.state == ScreenState::Error {
            // The log on disk could not be read back: the Error state names that, and has Retry.
            return;
        }
        match result {
            Ok(outcome) => {
                tracing::info!(
                    "change history: {}; {} field(s) changed",
                    outcome.summary,
                    outcome.changed.len()
                );
                self.persist_error = None;
                self.last_rebuild = None;
                self.last_outcome = Some(outcome);
                self.scroll_to_rebuild = true;
            }
            Err(banner) => {
                tracing::error!("change history: request refused: {}", banner.problem);
                self.persist_error = Some(banner);
            }
        }
    }

    /// TOR-06-xudsVCW: a visible notice, at the top, naming the running job and how to stop it.
    fn render_running_notice(&self, ui: &mut egui::Ui) {
        let Some(job) = self.context.running_job.as_deref() else {
            return;
        };
        let warn = ui.visuals().warn_fg_color;
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(1.5_f32, warn))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(ui_text::tr!(
                        "history_trust.suppressing_and_rolling_back_are"
                    ))
                    .strong()
                    .color(warn),
                );
                ui.label(stop_instruction(job));
            });
        ui.add_space(4.0);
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
        let title = ui.strong(ui_text::tr!(
            "history_trust.change_case_rebuilt",
            id = id,
            verb = verb
        ));
        if std::mem::take(&mut self.scroll_to_rebuild) {
            title.scroll_to_me(Some(egui::Align::TOP));
        }
        for dependent in &report.resolved {
            ui.label(ui_text::tr!(
                "history_trust.change_no_longer_depends_on_change",
                dependent = dependent,
                id = id
            ));
        }
        if report.outcome.changes.is_empty() {
            ui.label(ui_text::tr!("history_trust.no_field_changed_as_a_result"));
        } else {
            ui.label(ui_text::tr!("history_trust.fields_changed_as_a_result"));
            changes_grid(ui, "history_trust_rebuild_diff", &report.outcome.changes);
        }
        match &report.case {
            CaseRebuild::WizardUpdated => {
                ui.label(ui_text::tr!(
                    "history_trust.case_setup_now_holds_the_rebuilt"
                ));
            }
            CaseRebuild::CaseRewritten => {
                ui.label(ui_text::tr!(
                    "history_trust.the_case_dictionaries_were_rewritten_with"
                ));
            }
            CaseRebuild::NeedsSetup(problem) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    ui_text::tr!(
                        "history_trust.the_rebuilt_case_is_not_valid",
                        problem = problem
                    ),
                );
                ui.label(ui_text::tr!("history_trust.open_case_setup_to_fix_it"));
            }
        }
        ui.separator();
    }

    /// Epic czhzI0d (TOR-06-sbcGu8z, tMERj3f, iTokSQT, feyOd4Z, kfpL0JN): the application's
    /// report of the last request: its summary, the exact diff, and every other change named.
    fn render_outcome_report(&mut self, ui: &mut egui::Ui) {
        let Some(outcome) = self.last_outcome.clone() else {
            return;
        };
        let title = ui.strong(&outcome.summary);
        if std::mem::take(&mut self.scroll_to_rebuild) {
            title.scroll_to_me(Some(egui::Align::TOP));
        }
        if outcome.changed.is_empty() {
            ui.label(ui_text::tr!("history_trust.no_field_changed_as_a_result"));
        } else {
            ui.label(ui_text::tr!("history_trust.fields_changed_as_a_result"));
            egui::ScrollArea::vertical()
                .id_source("history_trust_outcome_scroll")
                .max_height(260.0)
                // Near the bottom of a scrolled page the space left is tiny, and
                // egui would squeeze the table to 64 px (one row); keep its height.
                .min_scrolled_height(260.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    changes_grid(ui, "history_trust_outcome_diff", &outcome.changed);
                });
        }
        for also in &outcome.also {
            wrapped(ui, also.clone());
        }
        ui.separator();
    }

    /// TOR-06-euXu5ZG / TOR-06-iTPXv3J / TOR-06-XJQfbcf / TOR-06-yOALijI / TOR-06-gIrS165 and
    /// Epic czhzI0d: the Change History table, oldest first. Every row says whether it can be
    /// suppressed; a Case Setup edit's "Suppress this change" opens the dependency-conflict dialog
    /// when another change depends on it, or a plain confirm dialog otherwise, and rebuilds the
    /// case here (CLAUDE.md's Destructive actions baseline); any other kind's, and "Roll back to
    /// here", open a dialog that ends in a [`HistoryRequest`] for the application. Restore
    /// applies at once — it is itself the undo of a suppression. Dialogs are drawn by
    /// `render_dialogs`.
    pub fn render_populated_state(
        &mut self,
        ui: &mut egui::Ui,
        case_setup: &mut CaseSetupWizard,
        case_dir: &Path,
    ) {
        // egui numbers a widget by how many came before it in its parent: every block above the
        // table uses up exactly one number whether or not it is shown, so a row's controls keep
        // their ids when a notice, a banner or a report appears or goes (focus stays on them).
        let running = self.context.running_job.is_some();
        block(ui, running, |ui| self.render_running_notice(ui));
        let banner = self.persist_error.clone();
        let mut dismissed = false;
        block(ui, banner.is_some(), |ui| {
            if let Some(banner) = &banner {
                dismissed = ui
                    .push_id("history_persist_error", |ui| banner.ui(ui))
                    .inner
                    .clicked();
            }
        });
        if dismissed {
            self.persist_error = None;
        }
        let has_rebuild = self.last_rebuild.is_some();
        block(ui, has_rebuild, |ui| self.render_rebuild_report(ui));
        let has_outcome = self.last_outcome.is_some();
        block(ui, has_outcome, |ui| self.render_outcome_report(ui));

        ui.horizontal(|ui| {
            ui.label(ui_text::tr!(
                "history_trust.changes_recorded",
                log = self.log.len()
            ));
            // TOR-06-qWNiC3n: the snapshot store, in text.
            if let Some(count) = self.context.snapshot_count {
                ui.label(snapshot_status_text(
                    count,
                    self.context.snapshot_megabytes.unwrap_or(0.0),
                ));
            }
        });

        let clicks = self.render_table(ui);

        if let Some(id) = clicks.suppress {
            self.request_suppress(id);
        }
        if let Some(id) = clicks.restore {
            self.request_restore(id, case_setup, case_dir);
        }
        if let Some(id) = clicks.roll_back {
            self.request_roll_back(id);
        }
        if let Some(rollback_id) = clicks.undo_rollback {
            self.queue(HistoryRequest::UndoRollback { rollback_id });
        }
    }

    /// The header and the rows in or near the visible part of the screen (see the module docs):
    /// the rows above and below are one blank space each, as high as their rows were last
    /// laid out.
    fn render_table(&mut self, ui: &mut egui::Ui) -> RowClicks {
        let n = self.log.len();
        // The cache is valid for one (revision, length, running job).
        let running = self.context.running_job.clone();
        let key = (self.log_revision, n, running.clone());
        if self.cache.key.as_ref() != Some(&key) {
            self.cache.rows.clear();
            self.cache.undo_target = self.log.undoable_rollback();
            self.cache.key = Some(key);
        }
        self.row_heights.resize(n, 0.0);

        let width = ui.available_width();
        let inner_width = (width - ROW_MARGIN_X * 2.0).max(0.0);
        let columns = Columns::for_width(inner_width);
        let ctx = ui.ctx().clone();
        let saved_spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.y = 0.0;

        // Header.
        egui::Frame::none()
            .inner_margin(egui::Margin::symmetric(ROW_MARGIN_X, ROW_MARGIN_Y))
            .show(ui, |ui| {
                ui.set_width(inner_width);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    for (w, title) in [
                        (ID_COLUMN_WIDTH, "#"),
                        (columns.field, ui_text::tr!("history_trust.field")),
                        (columns.change, ui_text::tr!("history_trust.old_new")),
                        (TIME_COLUMN_WIDTH, ui_text::tr!("history_trust.time_utc")),
                        (columns.status, ui_text::tr!("history_trust.status")),
                        (columns.actions, ui_text::tr!("history_trust.actions")),
                    ] {
                        cell(ui, w, 0.0, |ui| {
                            ui.label(egui::RichText::new(title).strong());
                        });
                    }
                });
            });
        ui.separator();

        // Which rows are laid out: those overlapping the visible part (plus the overscan), and
        // the row Tab is on with its neighbours, so Tab can always step to the next row.
        let known: Vec<f32> = self
            .row_heights
            .iter()
            .copied()
            .filter(|h| *h > 0.0)
            .collect();
        let estimate = if known.is_empty() {
            ESTIMATED_ROW_HEIGHT
        } else {
            known.iter().sum::<f32>() / known.len() as f32
        };
        let height_of = |heights: &[f32], idx: usize| {
            if heights[idx] > 0.0 {
                heights[idx]
            } else {
                estimate
            }
        };
        let clip = ui.clip_rect();
        let top = ui.cursor().top();
        let (view_top, view_bottom) = (clip.top() - top - OVERSCAN, clip.bottom() - top + OVERSCAN);
        let mut first = 0;
        let mut y = 0.0;
        while first < n && y + height_of(&self.row_heights, first) < view_top {
            y += height_of(&self.row_heights, first);
            first += 1;
        }
        let mut last = first;
        while last < n && y < view_bottom {
            y += height_of(&self.row_heights, last);
            last += 1;
        }
        let focused_row = ctx.memory(|m| m.focused()).and_then(|focused| {
            self.row_controls
                .iter()
                .find(|(_, id)| **id == focused)
                .map(|((row, _), _)| *row)
        });
        if let Some(row) = focused_row.or(self.focus_return.map(|(row, _)| row)) {
            let idx = row as usize - 1;
            if idx + 2 >= first && idx <= last + 1 {
                first = first.min(idx.saturating_sub(1));
                last = last.max((idx + 2).min(n));
            }
        }
        let above: f32 = (0..first).map(|i| height_of(&self.row_heights, i)).sum();
        ui.allocate_space(egui::vec2(width, above));
        // Row `r` is made when the table has used up the same number of ids whichever rows come
        // first, so its controls keep their ids as the table scrolls.
        ui.skip_ahead_auto_ids(first);

        let mut clicks = RowClicks::default();
        let mut controls = BTreeMap::new();
        let mut heights_changed = false;
        for idx in first..last {
            let id = idx as u64 + 1;
            let Some(entry) = self.log.entry(id).cloned() else {
                continue;
            };
            let view = match self.cache.rows.get(&id) {
                Some(view) => view.clone(),
                None => {
                    let view = compute_row_view(&self.log, running.as_deref(), id);
                    self.row_views_computed += 1;
                    self.cache.rows.insert(id, view.clone());
                    view
                }
            };
            let focus_wanted = match self.focus_return {
                Some((row, control)) if row == id => Some(control),
                _ => None,
            };
            let out = row_ui(
                ui,
                &RowInput {
                    id,
                    entry: &entry,
                    view: &view,
                    is_undo_target: self.cache.undo_target == Some(id),
                    running: running.as_deref(),
                    striped: idx % 2 == 0,
                    columns,
                    inner_width,
                    focus_wanted,
                },
            );
            if (self.row_heights[idx] - out.height).abs() > 0.5 {
                heights_changed = true;
            }
            self.row_heights[idx] = out.height;
            for (control, control_id) in out.controls {
                controls.insert((id, control), control_id);
            }
            match out.clicked {
                Some(RowControl::Suppress) => clicks.suppress = Some(id),
                Some(RowControl::Restore) => clicks.restore = Some(id),
                Some(RowControl::RollBack) => clicks.roll_back = Some(id),
                Some(RowControl::UndoRollback) => clicks.undo_rollback = Some(id),
                None => {}
            }
        }
        self.rows_laid_out = last - first;
        let below: f32 = (last..n).map(|i| height_of(&self.row_heights, i)).sum();
        ui.allocate_space(egui::vec2(width, below));
        ui.spacing_mut().item_spacing = saved_spacing;
        self.row_controls = controls;
        // A focus return to a row that is not on screen is dropped (the dialog closed with the
        // table scrolled away); one waiting for the screen to be enabled again is kept.
        if ui.is_enabled() {
            self.focus_return = None;
        }
        if heights_changed {
            ctx.request_repaint();
        }
        clicks
    }

    /// The modal dialogs (UX Baseline "Keyboard & focus" + "Destructive actions"): dimmed
    /// click-absorbing backdrop, Tab trapped inside, "Cancel" focused on open and triggered by
    /// Escape, focus back on the row's control that opened it on close. Call once per frame
    /// after the screen body.
    pub fn render_dialogs(
        &mut self,
        ctx: &egui::Context,
        case_setup: &mut CaseSetupWizard,
        case_dir: &Path,
    ) {
        let Some(spec) = self.dialog_spec() else {
            self.dialog_button_ids = None;
            return;
        };
        let id = spec.row;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_dialogs(id, spec.invoker);
            return;
        }
        modal::backdrop(ctx, "history_trust_dialog_backdrop");
        let mut buttons = None;
        modal::dialog_window(&spec.title).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.label(&spec.body);
            if !spec.list.is_empty() {
                egui::ScrollArea::vertical()
                    .id_source("history_trust_dialog_list")
                    .max_height(220.0)
                    .auto_shrink([true, true])
                    .show(ui, |ui| {
                        for line in &spec.list {
                            ui.label(line);
                        }
                    });
            }
            ui.horizontal(|ui| {
                let cancel = ui
                    .button(ui_text::tr!("history_trust.cancel"))
                    .on_hover_text(ui_text::tr!("history_trust.keep_the_history_as_it_is"));
                let confirm = ui.button(spec.confirm_label).on_hover_text(ui_text::tr!(
                    "history_trust.go_ahead_with_the_change_described"
                ));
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
            self.close_dialogs(id, spec.invoker);
        } else if confirm.clicked() {
            let legacy_conflict = self.conflict_dialog.is_some();
            let action = self.action_dialog.clone();
            self.close_dialogs(id, spec.invoker);
            match action {
                Some(ActionDialog::Suppress { id }) => self.queue(HistoryRequest::Suppress { id }),
                Some(ActionDialog::SuppressWithDependents { id, .. }) => {
                    self.queue(HistoryRequest::SuppressWithDependents { id })
                }
                Some(ActionDialog::RollBack { id, .. }) => {
                    self.queue(HistoryRequest::RollBack { id })
                }
                None if legacy_conflict => {
                    self.confirm_resolve_and_suppress(id, case_setup, case_dir)
                }
                None => self.apply_suppress(id, case_setup, case_dir),
            }
        }
    }

    /// What the open dialog (if any) says.
    fn dialog_spec(&self) -> Option<DialogSpec> {
        if let Some(conflict) = &self.conflict_dialog {
            return Some(DialogSpec {
                row: conflict.suppressed_id,
                invoker: RowControl::Suppress,
                title: conflict_title(conflict),
                body: self.conflict_body(conflict),
                list: Vec::new(),
                confirm_label: RESOLVE_BUTTON.get(),
            });
        }
        if let Some(id) = self.confirm_suppress_dialog {
            return Some(DialogSpec {
                row: id,
                invoker: RowControl::Suppress,
                title: ui_text::tr!("history_trust.suppress_change", id = id),
                body: ui_text::tr!(
                    "history_trust.this_rebuilds_the_case_as_if",
                    id = id,
                    id2 = self.describe(id),
                    RESTORE_BUTTON = RESTORE_BUTTON
                ),
                list: Vec::new(),
                confirm_label: ui_text::tr!("history_trust.suppress"),
            });
        }
        let dialog = self.action_dialog.as_ref()?;
        let row = dialog.row();
        let invoker = dialog.invoker();
        Some(match dialog {
            ActionDialog::Suppress { id } => DialogSpec {
                row,
                invoker,
                title: ui_text::tr!("history_trust.suppress_change", id = id),
                body: ui_text::tr!(
                    "history_trust.this_rebuilds_the_case_as_if",
                    id = id,
                    id2 = self.describe(*id),
                    RESTORE_BUTTON = RESTORE_BUTTON
                ),
                list: Vec::new(),
                confirm_label: ui_text::tr!("history_trust.suppress"),
            },
            ActionDialog::SuppressWithDependents { id, dependents } => DialogSpec {
                row,
                invoker,
                title: dependents_title(*id, dependents),
                body: ui_text::tr!(
                    "history_trust.change_cannot_be_suppressed_on_its",
                    id = id,
                    id2 = self.describe(*id),
                    SUPPRESS_ALL_BUTTON = SUPPRESS_ALL_BUTTON
                ),
                list: dependents
                    .iter()
                    .map(|d| ui_text::tr!("history_trust.change_2", d = d, d2 = self.describe(*d)))
                    .collect(),
                confirm_label: SUPPRESS_ALL_BUTTON.get(),
            },
            ActionDialog::RollBack { id, affected } => DialogSpec {
                row,
                invoker,
                title: ui_text::tr!("history_trust.roll_back_to_change", id = id),
                body: if affected.is_empty() {
                    ui_text::tr!(
                        "history_trust.this_returns_the_case_to_the",
                        id = id,
                        id2 = self.describe(*id)
                    )
                } else {
                    ui_text::tr!(
                        "history_trust.this_returns_the_case_to_the_2",
                        id = id,
                        id2 = self.describe(*id),
                        affected = ranges_text(affected),
                        ROLLED_BACK_LABEL = ROLLED_BACK_LABEL,
                        UNDO_ROLLBACK_BUTTON = UNDO_ROLLBACK_BUTTON
                    )
                },
                list: Vec::new(),
                confirm_label: ROLL_BACK_CONFIRM.get(),
            },
        })
    }

    fn close_dialogs(&mut self, id: u64, invoker: RowControl) {
        self.conflict_dialog = None;
        self.confirm_suppress_dialog = None;
        self.action_dialog = None;
        self.dialog_button_ids = None;
        self.focus_return = Some((id, invoker));
    }

    /// Leaves `request` for the application (one at a time: a request still waiting is not
    /// replaced).
    fn queue(&mut self, request: HistoryRequest) {
        if self.pending_request.is_none() {
            self.pending_request = Some(request);
        }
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
                ui_text::tr!(
                    "history_trust.change_applies_to_patch_whose_role",
                    dependent = dependent,
                    dependent2 = self.describe(*dependent),
                    patch = patch,
                    id = id,
                    id2 = self.describe(id)
                )
            })
            .collect();
        lines.push(ui_text::tr!(
            "history_trust.clears_that_dependency_on_change_then",
            RESOLVE_BUTTON = RESOLVE_BUTTON,
            id = id
        ));
        lines.join("\n")
    }

    /// Whether change `id` is a Case Setup field edit — the kind this screen still rebuilds
    /// itself (with `CaseSetupWizard`); every other kind is the application's to carry out.
    fn is_case_setup_edit(&self, id: u64) -> bool {
        self.log.entry(id).is_some_and(ChangeEntry::is_suppressible)
    }

    /// TOR-06-XJQfbcf / TOR-06-kfpL0JN / TOR-06-saEGFwr: names the dependencies and blocks
    /// suppression until the user chooses. Otherwise opens a plain confirm dialog (Destructive
    /// actions baseline) rather than suppressing on the first click.
    fn request_suppress(&mut self, id: u64) {
        if self.is_case_setup_edit(id) {
            let dependents = self.log.dependents_of(id);
            if dependents.is_empty() {
                self.confirm_suppress_dialog = Some(id);
            } else {
                self.conflict_dialog = Some(DependencyConflict {
                    suppressed_id: id,
                    dependent_ids: dependents,
                });
            }
        } else {
            let dependents = self.log.dependents_closure(id);
            self.action_dialog = Some(if dependents.is_empty() {
                ActionDialog::Suppress { id }
            } else {
                ActionDialog::SuppressWithDependents { id, dependents }
            });
        }
        self.dialog_needs_initial_focus = true;
    }

    /// TOR-06-emazp5M: asks for confirmation, naming the changes that will be marked.
    fn request_roll_back(&mut self, id: u64) {
        let affected = ((id + 1)..=self.log.len() as u64)
            .filter(|later| !self.log.is_rolled_back(*later))
            .collect();
        self.action_dialog = Some(ActionDialog::RollBack { id, affected });
        self.dialog_needs_initial_focus = true;
    }

    /// UX Baseline "Undo": brings a suppressed change back — at once, it is itself the undo.
    fn request_restore(&mut self, id: u64, case_setup: &mut CaseSetupWizard, case_dir: &Path) {
        if self.is_case_setup_edit(id) {
            self.apply_restore(id, case_setup, case_dir);
        } else {
            self.queue(HistoryRequest::Restore { id });
        }
        self.focus_return = Some((id, RowControl::Restore));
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

    /// Epic czhzI0d: a snapshot of the case with `wizard` applied for each entry from `start` on,
    /// so a later roll-back or undo finds the case as the last snapshot kept it. Only when the
    /// application lent its snapshot store; an entry that could not get one is recorded without
    /// (and the result names that), as for every other edit.
    fn keep_snapshots(
        &mut self,
        start: usize,
        wizard: &case_writer::wizard_state::WizardState,
    ) -> Option<ErrorBanner> {
        let legacy = self.legacy_snapshots.as_mut()?;
        let first = change_history::history_line_count(&self.project_dir, &self.project_name)
            .ok()? as u64
            + 1;
        let mut state = legacy.base.clone();
        state.case_setup.wizard = wizard.clone();
        let mut entries = self.log.entries()[start..].to_vec();
        if let Err(e) = legacy
            .snapshotter
            .assign_current(first, &state, &mut entries)
        {
            tracing::error!("snapshots could not be kept: {e}");
            return Some(ErrorBanner::new(
                ui_text::tr!("history_trust.the_change_was_recorded_but_a", e = e),
                ui_text::tr!("history_trust.check_the_project_folder_is_writable"),
                ui_text::tr!("history_trust.dismiss"),
            ));
        }
        for (i, entry) in entries.into_iter().enumerate() {
            if let Some(snapshot) = entry.snapshot {
                self.log.set_snapshot((start + i + 1) as u64, snapshot);
            }
        }
        None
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
        self.log_changed();
        let wizard = match case_setup.rebuilt_wizard(&outcome.changes) {
            Ok(wizard) => wizard,
            Err(problem) => {
                self.log.truncate(start);
                self.log_changed();
                tracing::error!("change history: could not {verb} change #{id}: {problem}");
                self.persist_error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "history_trust.could_not_change_the_case_cannot",
                        verb = verb,
                        id = id,
                        problem = problem
                    ),
                    ui_text::tr!("history_trust.check_that_the_mesh_still_has"),
                    ui_text::tr!("history_trust.dismiss"),
                ));
                return;
            }
        };
        let snapshot_problem = self.keep_snapshots(start, &wizard);
        if let Err(e) = self
            .log
            .persist_from(&self.project_dir, &self.project_name, start)
        {
            self.log.truncate(start);
            self.log_changed();
            tracing::error!(
                "change history: could not save the change history for change #{id}: {e}"
            );
            self.persist_error = Some(ErrorBanner::new(
                ui_text::tr!(
                    "history_trust.could_not_save_the_change_history",
                    e = e,
                    id = id,
                    done = done
                ),
                ui_text::tr!("history_trust.check_the_project_folder_is_writable_2"),
                ui_text::tr!("history_trust.dismiss"),
            ));
            return;
        }
        let case = case_setup.apply_rebuilt_wizard(wizard, case_dir);
        tracing::info!(
            "change history: change #{id} {done}; {} field(s) changed; {} dependent(s) resolved",
            outcome.changes.len(),
            resolved.len()
        );
        self.persist_error = snapshot_problem;
        self.state = ScreenState::Populated;
        self.last_outcome = None;
        self.last_rebuild = Some(RebuildReport {
            action,
            outcome,
            resolved,
            case,
        });
        self.scroll_to_rebuild = true;
    }
}

/// What the open dialog says and which row control opened it.
struct DialogSpec {
    row: u64,
    invoker: RowControl,
    title: String,
    body: String,
    /// One line per change the dialog names (the dependents), scrolled when long.
    list: Vec<String>,
    confirm_label: &'static str,
}

/// The Field / Before → After grid of a diff.
fn changes_grid(ui: &mut egui::Ui, id: &str, changes: &[change_history::FieldChange]) {
    egui::Grid::new(id).striped(true).show(ui, |ui| {
        ui.label(ui_text::tr!("history_trust.field"));
        ui.label(ui_text::tr!("history_trust.before_after"));
        ui.end_row();
        for change in changes {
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

/// "Change #41 depends on change #37" (or "Changes #41, #45 depend on change #37").
fn conflict_title(conflict: &DependencyConflict) -> String {
    let dependents = conflict
        .dependent_ids
        .iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(", ");
    if conflict.dependent_ids.len() == 1 {
        ui_text::tr!(
            "history_trust.change_depends_on_change",
            dependents = dependents,
            suppressed_id = conflict.suppressed_id
        )
    } else {
        ui_text::tr!(
            "history_trust.changes_depend_on_change",
            dependents = dependents,
            suppressed_id = conflict.suppressed_id
        )
    }
}

/// TOR-06-kfpL0JN: "Changes #5 and #8 depend on change #3" — every dependent by ordinal (a long
/// list is counted here and named in full in the dialog's list).
fn dependents_title(id: u64, dependents: &[u64]) -> String {
    const NAMED_IN_TITLE: usize = 6;
    if dependents.len() > NAMED_IN_TITLE {
        return ui_text::tr!(
            "history_trust.changes_depend_on_change_2",
            dependents = dependents.len(),
            id = id
        );
    }
    let named = ordinals_text(dependents);
    let mut chars = named.chars();
    let capitalized = chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default();
    ui_text::tr!(
        "history_trust.depend_on_change",
        capitalized = capitalized,
        else_value = if dependents.len() == 1 { "s" } else { "" },
        id = id
    )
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
    if entry.old_value.is_none() && entry.new_value.is_none() {
        return row_field_text(entry);
    }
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

/// Epic czhzI0d: `egui::Context`-level tests of the change table — a real change log on disk
/// (`ChangeLog` + `.history.jsonl` in a temp folder), the screen rendered frame by frame with
/// synthetic pointer and key input, exactly as `gui.rs` runs it (modal Tab filter, body disabled
/// behind a dialog, dialogs drawn after the body).
#[cfg(test)]
mod czhzi0d_tests {
    use super::*;
    use crate::history_requests::HistoryOutcome;
    use change_history::FieldChange;

    const NAME: &str = "Study";

    fn fixture_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "orion-history-czhzi0d-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn stamp(n: usize) -> String {
        format!("2026-11-18T14:{:02}:{:02}Z", (n / 60) % 60, n % 60)
    }

    /// An edit outside Case Setup, with the snapshot the application keeps after it.
    fn project_edit(n: usize, field: &str, category: &str, old: &str, new: &str) -> ChangeEntry {
        ChangeEntry {
            timestamp: stamp(n),
            kind: PROJECT_EDIT_KIND.to_string(),
            description: format!("{field} edited"),
            field: Some(field.to_string()),
            old_value: Some(old.to_string()),
            new_value: Some(new.to_string()),
            category: Some(category.to_string()),
            snapshot: Some(format!("snap{n:04}")),
            ..Default::default()
        }
    }

    fn case_setup_edit(n: usize, field: &str, old: &str, new: &str) -> ChangeEntry {
        ChangeEntry {
            timestamp: stamp(n),
            snapshot: Some(format!("snap{n:04}")),
            ..ChangeEntry::field_edit(field, old, new)
        }
    }

    /// Ten recorded changes, one per row, each with a snapshot; none depends on another.
    fn ten_changes() -> Vec<ChangeEntry> {
        let domain = ["Domain upstream (chords)", "Domain downstream (chords)"];
        (1..=10)
            .map(|n| {
                project_edit(
                    n,
                    domain[n % 2],
                    category::DOMAIN,
                    "5",
                    &format!("{}", 5 + n),
                )
            })
            .collect()
    }

    struct Shot {
        texts: Vec<(String, egui::Rect)>,
        hlines: Vec<f32>,
    }

    fn collect(shape: &egui::Shape, shot: &mut Shot) {
        match shape {
            egui::Shape::Text(t) => shot.texts.push((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            egui::Shape::LineSegment { points, .. } if points[0].y == points[1].y => {
                shot.hlines.push(points[0].y)
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, shot)),
            _ => {}
        }
    }

    impl Shot {
        fn has(&self, text: &str) -> bool {
            self.texts.iter().any(|(t, _)| t == text)
        }

        fn rect(&self, text: &str) -> egui::Rect {
            self.texts
                .iter()
                .find(|(t, _)| t == text)
                .unwrap_or_else(|| {
                    panic!(
                        "{text:?} is not on screen: {:?}",
                        self.texts.iter().map(|(t, _)| t).collect::<Vec<_>>()
                    )
                })
                .1
        }

        fn row_rect(&self, n: u64) -> Option<egui::Rect> {
            self.texts
                .iter()
                .filter(|(t, r)| *t == n.to_string() && r.min.x < 100.0)
                .map(|(_, r)| *r)
                .min_by(|a, b| a.min.y.total_cmp(&b.min.y))
        }

        /// Change `n`'s row, column by column (`#`, Field, Old → New, Time, Status, Actions),
        /// each column's texts top to bottom.
        fn cells(&self, n: u64) -> Vec<Vec<String>> {
            let row = self
                .row_rect(n)
                .unwrap_or_else(|| panic!("row #{n} is not on screen"));
            let next = self
                .texts
                .iter()
                .filter(|(t, r)| t.parse::<u64>().is_ok() && r.min.x < 100.0 && r.min.y > row.max.y)
                .map(|(_, r)| r.min.y)
                .chain(self.hlines.iter().copied().filter(|y| *y > row.max.y))
                .fold(f32::MAX, f32::min);
            let header = |title: &str| {
                // The nearest one above the row (a diff above the table has a "Field" too).
                self.texts
                    .iter()
                    .filter(|(t, r)| t == title && r.max.y < row.min.y)
                    .max_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y))
                    .map(|(_, r)| r.min.x)
                    .unwrap_or_else(|| panic!("no column header {title:?}"))
            };
            let xs: Vec<f32> = ["#", "Field", "Old → New", "Time (UTC)", "Status", "Actions"]
                .iter()
                .map(|t| header(t))
                .collect();
            let mut in_row: Vec<_> = self
                .texts
                .iter()
                .filter(|(_, r)| r.min.y >= row.min.y - 6.0 && r.min.y < next - 6.0)
                .collect();
            in_row.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
            let mut columns = vec![Vec::new(); 6];
            for (text, rect) in in_row {
                if let Some(column) = xs.iter().rposition(|x| *x <= rect.min.x + 0.5) {
                    columns[column].push(text.clone());
                }
            }
            columns
        }

        /// The button `label` on change `n`'s row.
        fn button(&self, n: u64, label: &str) -> egui::Rect {
            let row = self.row_rect(n).unwrap_or_else(|| panic!("no row #{n}"));
            self.texts
                .iter()
                .filter(|(t, r)| t == label && r.min.y >= row.min.y - 6.0)
                .min_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y))
                .map(|(_, r)| *r)
                .filter(|r| r.min.y < row.min.y + 200.0)
                .unwrap_or_else(|| panic!("no {label:?} on row #{n}: {:?}", self.cells(n)))
        }
    }

    const BUTTONS: [ui_text::Text; 5] = [
        SUPPRESS_BUTTON,
        RESTORE_BUTTON,
        ROLL_BACK_BUTTON,
        UNDO_ROLLBACK_BUTTON,
        SUPPRESS_ALL_BUTTON,
    ];

    fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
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

    /// The screen, its context and a real project folder.
    struct Harness {
        ctx: egui::Context,
        screen: HistoryTrust,
        case_setup: CaseSetupWizard,
        dir: PathBuf,
        size: egui::Vec2,
        time: f64,
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Harness {
        /// A project whose history file holds `entries`, opened on S-06 at `size`.
        fn open(label: &str, entries: &[ChangeEntry], size: egui::Vec2) -> Self {
            let dir = fixture_dir(label);
            change_history::append_entries(&dir, NAME, entries).unwrap();
            let ctx = egui::Context::default();
            ctx.set_visuals(theme::egui_visuals(theme::DARK, theme::Mode::Dark));
            let mut screen = HistoryTrust::default();
            screen.open(&dir, NAME);
            let mut harness = Self {
                ctx,
                screen,
                case_setup: CaseSetupWizard::default(),
                dir,
                size,
                time: 0.0,
            };
            harness.settle();
            harness
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Shot {
            self.time += 1.0 / 60.0;
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            self.screen.filter_modal_input(&mut input);
            let modal = self.screen.modal_open();
            let Self {
                ctx,
                screen,
                case_setup,
                dir,
                ..
            } = self;
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.add_enabled_ui(!modal, |ui| {
                        HistoryTrust::scroll_area().show(ui, |ui| match screen.state {
                            ScreenState::Populated => {
                                screen.render_populated_state(ui, case_setup, dir)
                            }
                            ScreenState::Empty => HistoryTrust::render_empty_state(ui),
                            ScreenState::Loading => HistoryTrust::render_loading_state(ui),
                            ScreenState::Error => {
                                if let Some(banner) = screen.error.clone() {
                                    banner.ui(ui);
                                }
                            }
                        });
                    });
                });
                screen.render_dialogs(ctx, case_setup, dir);
            });
            let mut shot = Shot {
                texts: Vec::new(),
                hlines: Vec::new(),
            };
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut shot);
            }
            shot
        }

        /// Frames with no input until the layout has stopped moving.
        fn settle(&mut self) -> Shot {
            let mut previous: Option<Vec<(String, egui::Rect)>> = None;
            for _ in 0..40 {
                let shot = self.frame(vec![]);
                if previous.as_ref() == Some(&shot.texts) {
                    return shot;
                }
                previous = Some(shot.texts);
            }
            panic!("the screen never settled");
        }

        fn click(&mut self, pos: egui::Pos2) -> Shot {
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![pointer(pos, true)]);
            self.frame(vec![pointer(pos, false)]);
            self.settle()
        }

        fn press(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> Shot {
            self.frame(vec![key_event(key, modifiers)]);
            self.settle()
        }

        fn focused(&self) -> Option<egui::Id> {
            self.ctx.memory(|m| m.focused())
        }

        /// The change on disk: what a reopened table would list.
        fn on_disk(&self) -> ChangeLog {
            ChangeLog::load(&self.dir, NAME).unwrap()
        }

        /// What the application does for a roll-back: records it (with real before/after
        /// snapshot ids) in the history file, then answers the screen.
        fn engine_rolls_back(&mut self, target: u64) {
            let mut log = self.on_disk();
            let start = log.len();
            let outcome = log.roll_back(target).unwrap();
            log.persist_from(&self.dir, NAME, start).unwrap();
            self.screen.finish_request(Ok(HistoryOutcome {
                summary: format!("Rolled back to change #{target}."),
                changed: vec![FieldChange {
                    field: "Domain upstream (chords)".into(),
                    before: Some("15".into()),
                    after: Some("8".into()),
                }],
                also: outcome
                    .rolled_back
                    .iter()
                    .map(|id| format!("Change #{id} is marked Rolled back and is not applied."))
                    .collect(),
            }));
        }
    }

    fn big() -> egui::Vec2 {
        egui::vec2(1280.0, 1400.0)
    }

    fn no_button_on(shot: &Shot, n: u64) {
        let cells = shot.cells(n);
        for label in BUTTONS {
            assert!(
                !cells.iter().flatten().any(|t| t == label),
                "row #{n} must offer no {label:?}: {cells:?}"
            );
        }
    }

    // ---- TOR-06-cBTXGNl ----------------------------------------------------------------------

    /// TOR-06-cBTXGNl — Given a Change History table with one change of each recorded kind and one
    /// change that a later change depends on, When the user opens History & Trust, Then every row
    /// shows either "Can be suppressed" or "Cannot be suppressed: " followed by a reason, And a
    /// reason names a dependent change or a running job, and is never blank.
    /// UIX-11: the panel lists all changes, each with its text labels.
    #[test]
    fn test_tor_06_cbtxgnl_every_row_says_whether_it_can_be_suppressed() {
        let mut entries = vec![
            // #1: a Case Setup field edit.
            case_setup_edit(1, "Inlet velocity (m/s)", "10", "20"),
            // #2: a change a later one depends on (a refinement box with a level set on it).
            project_edit(
                2,
                "Refinement box 1",
                category::REFINEMENT_BOX,
                "—",
                "centre (0, 0, 0)",
            ),
            project_edit(
                3,
                "Refinement box 1 level",
                category::MESH_SETTING,
                "2",
                "4",
            ),
        ];
        for (i, (field, cat)) in [
            ("Patch role (wing)", category::PATCH),
            ("Domain upstream (chords)", category::DOMAIN),
            ("Material point", category::MATERIAL_POINT),
            ("Core count", category::CORE_COUNT),
        ]
        .into_iter()
        .enumerate()
        {
            entries.push(project_edit(4 + i, field, cat, "1", "2"));
        }
        // #8: recorded before the project kept snapshots; #9: a decision, not a value.
        entries.push(ChangeEntry {
            snapshot: None,
            ..project_edit(8, "Geometry", category::GEOMETRY, "a", "b")
        });
        entries.push(ChangeEntry {
            timestamp: stamp(9),
            kind: "mesh_quality_override".to_string(),
            description: "Mesh quality gate overridden".to_string(),
            justification: Some("coarse first pass".to_string()),
            ..Default::default()
        });
        let mut h = Harness::open("cbtxgnl", &entries, big());

        let mut verdicts = Vec::new();
        for n in 1..=9u64 {
            let cells = h.settle().cells(n);
            let status = cells[4]
                .iter()
                .find(|t| {
                    t.as_str() == "Can be suppressed" || t.starts_with("Cannot be suppressed: ")
                })
                .unwrap_or_else(|| panic!("row #{n} says nothing about suppression: {cells:?}"))
                .clone();
            if let Some(reason) = status.strip_prefix("Cannot be suppressed: ") {
                assert!(!reason.trim().is_empty(), "row #{n}: a blank reason");
            }
            verdicts.push(status);
        }
        assert_eq!(verdicts[0], "Can be suppressed", "a Case Setup edit");
        assert_eq!(
            verdicts[1], "Cannot be suppressed: change #3 depends on it",
            "the reason names the dependent change"
        );
        assert_eq!(verdicts[2], "Can be suppressed", "a mesh setting");
        for (index, verdict) in verdicts.iter().enumerate().take(7).skip(3) {
            assert_eq!(verdict, "Can be suppressed", "row #{}", index + 1);
        }
        assert!(
            verdicts[7].starts_with(
                "Cannot be suppressed: it was recorded before the project kept a snapshot"
            ),
            "{}",
            verdicts[7]
        );
        assert!(
            verdicts[8].starts_with("Cannot be suppressed: it records a decision"),
            "{}",
            verdicts[8]
        );
        // Every recorded kind has its row: the part of the case it edits is named in text.
        let kinds: Vec<String> = (2..=8)
            .map(|n| shot_cells(&mut h, n)[1].get(1).cloned().unwrap_or_default())
            .collect();
        assert_eq!(
            kinds,
            [
                "Refinement box",
                "Mesh setting",
                "Patch",
                "Domain",
                "Material point",
                "Core count",
                "Geometry"
            ]
        );

        // While a job runs, the reason names it — for every row that could otherwise be suppressed.
        h.screen.context.running_job = Some("The solver run".to_string());
        for n in [1u64, 3, 4, 5, 6, 7] {
            let cells = h.settle().cells(n);
            assert!(
                cells[4].contains(
                    &"Cannot be suppressed: The solver run is running; stop it, then try again"
                        .to_string()
                ),
                "row #{n}: {cells:?}"
            );
        }
    }

    fn shot_cells(h: &mut Harness, n: u64) -> Vec<Vec<String>> {
        h.settle().cells(n)
    }

    // ---- TOR-06-emazp5M, 9hxOvqI, nwapp4B, q2GCtyK -------------------------------------------

    /// TOR-06-emazp5M — Given a case with 10 recorded changes, When the user clicks "Roll back to
    /// here" on change #4 and confirms, Then the application is asked to roll back to #4 (the
    /// screen asks and shows; the application restores the case), And changes #5 to #10 stay
    /// listed, each marked "Rolled back" in text.
    /// PHY-36: the user rolls back to any point.
    /// UIX-11: the roll-back is made from the history panel.
    #[test]
    fn test_tor_06_emazp5m_roll_back_to_4_confirms_then_marks_5_to_10_rolled_back() {
        let mut h = Harness::open("emazp5m", &ten_changes(), big());
        let shot = h.settle();
        let button = shot.button(4, ROLL_BACK_BUTTON.get());

        let shot = h.click(button.center());
        assert!(shot.has("Roll back to change #4?"), "a confirmation first");
        assert_eq!(
            h.screen.pending_request, None,
            "nothing happens before the user confirms"
        );
        let body = shot
            .texts
            .iter()
            .map(|(t, _)| t)
            .find(|t| t.starts_with("This returns the case to the state right after change #4"))
            .expect("the dialog says what will happen")
            .clone();
        assert!(
            body.contains("Changes #5 to #10 stay listed, marked \"Rolled back\""),
            "{body}"
        );
        // Safe default: Cancel has the focus.
        let (cancel, confirm) = h.screen.dialog_button_ids.unwrap();
        assert_eq!(h.focused(), Some(cancel));

        h.click(shot.rect(ROLL_BACK_CONFIRM.get()).center());
        assert_eq!(
            h.screen.pending_request,
            Some(HistoryRequest::RollBack { id: 4 })
        );
        let _ = confirm;

        // The application carries it out and answers.
        h.screen.pending_request = None;
        h.engine_rolls_back(4);
        let shot = h.settle();
        for n in 5..=10u64 {
            let cells = shot.cells(n);
            assert!(
                cells[4].contains(&ROLLED_BACK_LABEL.to_string()),
                "change #{n} is marked in text: {cells:?}"
            );
        }
        for n in 1..=4u64 {
            assert!(!shot.cells(n)[4].contains(&ROLLED_BACK_LABEL.to_string()));
        }
        // The diff the application reported, and a sentence for every other change altered.
        assert!(shot.has("Rolled back to change #4."));
        assert!(shot.has("Domain upstream (chords)"));
        assert!(shot.has("15 → 8"));
        for n in 5..=10 {
            assert!(shot.has(&format!(
                "Change #{n} is marked Rolled back and is not applied."
            )));
        }
    }

    /// TOR-06-emazp5M — "Roll back here" is enabled only when the case can go back to that
    /// change; otherwise the reason is in visible text: the last change (nothing to undo), a
    /// change recorded without a snapshot.
    #[test]
    fn test_tor_06_emazp5m_roll_back_is_disabled_with_its_reason_in_text() {
        let mut entries = ten_changes();
        entries[1].snapshot = None; // change #2 was recorded before snapshots were kept
        let mut h = Harness::open("emazp5m-disabled", &entries, big());
        let shot = h.settle();

        let cells = shot.cells(10);
        assert!(cells[5].contains(&ROLL_BACK_BUTTON.to_string()));
        assert!(
            cells[5].contains(
                &"Cannot roll back to here: the case is already in the state after this change"
                    .to_string()
            ),
            "{cells:?}"
        );
        let cells = shot.cells(2);
        assert!(
            cells[5].iter().any(|t| t.starts_with(
                "Cannot roll back to here: no snapshot of the case was kept after this change"
            )),
            "{cells:?}"
        );
        // A click on a disabled button opens nothing.
        h.click(shot.button(10, ROLL_BACK_BUTTON.get()).center());
        h.click(shot.button(2, ROLL_BACK_BUTTON.get()).center());
        assert!(!h.screen.modal_open());
        assert_eq!(h.screen.pending_request, None);
        // The enabled one opens its dialog.
        h.click(shot.button(5, ROLL_BACK_BUTTON.get()).center());
        assert!(h.screen.modal_open());
    }

    /// TOR-06-9hxOvqI — Given the case was rolled back to change #4 of 10, When the user makes a
    /// new edit, Then it is recorded after the rollback entry, And #5 to #10 are still listed and
    /// marked "Rolled back", And no row marked "Rolled back" offers a control that applies it by
    /// itself.
    #[test]
    fn test_tor_06_9hxovqi_rolled_back_rows_stay_listed_with_no_control_of_their_own() {
        let mut h = Harness::open("9hxovqi", &ten_changes(), big());
        h.engine_rolls_back(4);
        // A new edit after the rollback entry (#11).
        change_history::append_entries(
            &h.dir,
            NAME,
            &[project_edit(
                12,
                "Domain upstream (chords)",
                category::DOMAIN,
                "8",
                "9",
            )],
        )
        .unwrap();
        // Reopen the table.
        h.screen.open(&h.dir.clone(), NAME);
        let shot = h.settle();

        assert!(shot.has("12 changes recorded"));
        assert_eq!(shot.cells(11)[1][0], "Rolled back to change #4");
        assert_eq!(shot.cells(12)[1][0], "Domain upstream (chords)");
        assert!(
            shot.rect("12").min.y > shot.rect("11").min.y,
            "the new edit is listed after the rollback entry"
        );
        for n in 5..=10u64 {
            let cells = shot.cells(n);
            assert!(
                cells[4].contains(&ROLLED_BACK_LABEL.to_string()),
                "#{n}: {cells:?}"
            );
            assert!(
                cells[4].iter().any(|t| t.starts_with("Cannot be suppressed: it was rolled back (change #11)")),
                "#{n}: {cells:?}"
            );
            no_button_on(&shot, n);
            assert!(
                cells[5]
                    .iter()
                    .all(|t| t.starts_with("Cannot roll back to here")),
                "#{n}: only the reason is shown: {cells:?}"
            );
        }
        // The new edit is a live row with its controls.
        assert!(shot.cells(12)[5].contains(&ROLL_BACK_BUTTON.to_string()));
        // The edit ended the chance to undo the rollback.
        assert!(!shot.has(UNDO_ROLLBACK_BUTTON.get()));
    }

    /// TOR-06-nwapp4B — Given the user has just rolled the case back to change #4, When the user
    /// reopens the Change History table, Then it contains a new entry reading "Rolled back to
    /// change #4" with the time of the rollback.
    #[test]
    fn test_tor_06_nwapp4b_the_rollback_is_its_own_row_with_its_time() {
        let mut h = Harness::open("nwapp4b", &ten_changes(), big());
        h.engine_rolls_back(4);
        // Leave and come back: the log is read from disk again.
        h.screen.open(&h.dir.clone(), NAME);
        let shot = h.settle();
        let cells = shot.cells(11);
        assert_eq!(cells[1][0], "Rolled back to change #4");
        let on_disk = h.on_disk();
        assert_eq!(cells[3][0], shown_time(&on_disk.entries()[10].timestamp));
        assert_eq!(on_disk.entries()[10].rolls_back_to, Some(4));
        assert!(
            cells[4]
                .iter()
                .any(|t| t.starts_with("Cannot be suppressed: it records an action on the history")),
            "{cells:?}"
        );
    }

    /// TOR-06-q2GCtyK — Given the case was rolled back to change #4 of 10, When the user clicks
    /// "Undo rollback", Then the application is asked to undo it, And #5 to #10 are no longer
    /// marked "Rolled back", And the table contains a new entry recording the undo.
    #[test]
    fn test_tor_06_q2gctyk_undo_rollback_is_on_the_rollback_row_and_unmarks_5_to_10() {
        let mut h = Harness::open("q2gctyk", &ten_changes(), big());
        h.engine_rolls_back(4);
        let shot = h.settle();
        let undo_rows: Vec<u64> = (1..=11u64)
            .filter(|n| shot.cells(*n)[5].contains(&UNDO_ROLLBACK_BUTTON.to_string()))
            .collect();
        assert_eq!(
            undo_rows,
            vec![11],
            "only the row of the rollback offers the undo"
        );

        // UIX-31: the button carries the standard Undo symbol.
        crate::widgets::tool_button::take_drawn_actions();
        h.settle();
        assert!(
            crate::widgets::tool_button::take_drawn_actions()
                .iter()
                .any(|d| d.label == UNDO_ROLLBACK_BUTTON
                    && d.icon == crate::widgets::tool_button::Icon::Undo),
            "Undo rollback draws the Undo icon"
        );
        h.click(shot.button(11, UNDO_ROLLBACK_BUTTON.get()).center());
        assert_eq!(
            h.screen.pending_request,
            Some(HistoryRequest::UndoRollback { rollback_id: 11 })
        );
        h.screen.pending_request = None;

        // The application undoes it.
        let mut log = h.on_disk();
        let start = log.len();
        log.undo_rollback(11).unwrap();
        log.persist_from(&h.dir, NAME, start).unwrap();
        h.screen.finish_request(Ok(HistoryOutcome {
            summary: "Undid the roll-back to change #4.".into(),
            changed: vec![],
            also: vec![],
        }));
        let shot = h.settle();
        for n in 5..=10u64 {
            assert!(
                !shot.cells(n)[4].contains(&ROLLED_BACK_LABEL.to_string()),
                "#{n}"
            );
            assert!(
                shot.cells(n)[5].contains(&ROLL_BACK_BUTTON.to_string()),
                "#{n} is live again"
            );
        }
        assert_eq!(shot.cells(12)[1][0], "Undid the roll-back to change #4");
        assert!(
            !shot.has(UNDO_ROLLBACK_BUTTON.get()),
            "it can be undone once"
        );
        assert!(shot.has("Undid the roll-back to change #4."));
        assert!(shot.has("No field changed as a result."));
    }

    // ---- TOR-06-sbcGu8z, tMERj3f, iTokSQT, feyOd4Z -------------------------------------------

    /// TOR-06-sbcGu8z / tMERj3f / iTokSQT / feyOd4Z — Given 10 recorded changes of which #3 is a
    /// geometry import, a patch edit, a domain / box / material-point change or a mesh setting and
    /// no later change depends on it, When the user clicks "Suppress this change" on #3 and
    /// confirms, Then the application is asked to suppress it, And the diff lists exactly the
    /// fields that changed, with every other altered change named.
    #[test]
    fn test_tor_06_sbcgu8z_every_kind_suppresses_through_a_request_and_shows_the_exact_diff() {
        let kinds = [
            ("Geometry", category::GEOMETRY),
            ("Patch role (wing)", category::PATCH),
            ("Domain upstream (chords)", category::DOMAIN),
            ("Refinement box 2", category::REFINEMENT_BOX),
            ("Material point", category::MATERIAL_POINT),
            ("Mesh setting", category::MESH_SETTING),
            ("Core count", category::CORE_COUNT),
        ];
        for (field, cat) in kinds {
            let mut entries: Vec<ChangeEntry> = (1..=10)
                .map(|n| {
                    case_setup_edit(
                        n,
                        "Inlet velocity (m/s)",
                        &format!("{n}"),
                        &format!("{}", n + 1),
                    )
                })
                .collect();
            entries[2] = project_edit(3, field, cat, "old", "new");
            // The edits around it touch nothing it needs.
            let mut h = Harness::open(&format!("sbcgu8z-{cat}"), &entries, big());
            let shot = h.settle();
            assert_eq!(
                shot.cells(3)[4],
                vec!["Can be suppressed".to_string()],
                "{cat}"
            );

            let shot = h.click(shot.button(3, SUPPRESS_BUTTON.get()).center());
            assert!(
                shot.has("Suppress change #3?"),
                "{cat}: a confirmation first"
            );
            assert_eq!(
                h.screen.pending_request, None,
                "{cat}: not before confirming"
            );
            assert_eq!(
                h.focused(),
                h.screen.dialog_button_ids.map(|(cancel, _)| cancel)
            );
            h.click(shot.rect("Suppress").center());
            assert_eq!(
                h.screen.pending_request,
                Some(HistoryRequest::Suppress { id: 3 }),
                "{cat}"
            );
            h.screen.pending_request = None;

            // The application answers: the diff is exactly the changed fields; every other
            // change it altered is named.
            let mut log = h.on_disk();
            let start = log.len();
            log.suppress(3).unwrap();
            log.persist_from(&h.dir, NAME, start).unwrap();
            h.screen.finish_request(Ok(HistoryOutcome {
                summary: "Change #3 suppressed — case rebuilt.".into(),
                changed: vec![
                    FieldChange {
                        field: field.to_string(),
                        before: Some("new".into()),
                        after: Some("old".into()),
                    },
                    FieldChange {
                        field: "Mesh".into(),
                        before: Some("coarse".into()),
                        after: None,
                    },
                ],
                also: vec!["The existing mesh is now out of date: mesh the case again.".into()],
            }));
            let shot = h.settle();
            assert!(shot.has("Change #3 suppressed — case rebuilt."), "{cat}");
            assert!(shot.has("Fields changed as a result:"), "{cat}");
            assert!(shot.has("new → old"), "{cat}");
            assert!(shot.has("coarse → —"), "{cat}");
            assert!(shot.has("The existing mesh is now out of date: mesh the case again."));
            assert_eq!(shot.cells(3)[4][0], "Suppressed", "{cat}");
            assert!(
                shot.cells(3)[5].contains(&RESTORE_BUTTON.to_string()),
                "{cat}"
            );
        }
    }

    // ---- TOR-06-kfpL0JN, saEGFwr -------------------------------------------------------------

    fn geometry_with_patch_and_bc() -> Vec<ChangeEntry> {
        let mut entries: Vec<ChangeEntry> = (1..=10)
            .map(|n| {
                project_edit(
                    n,
                    "Domain upstream (chords)",
                    category::DOMAIN,
                    "1",
                    &format!("{}", 1 + n),
                )
            })
            .collect();
        entries[2] = project_edit(3, "Geometry", category::GEOMETRY, "—", "wing");
        entries[4] = ChangeEntry {
            patch_created: Some("wing".into()),
            ..project_edit(
                5,
                "Patch role (wing)",
                category::PATCH,
                "Unassigned",
                "Wall",
            )
        };
        entries[7] = project_edit(
            8,
            "Patch role (tail)",
            category::PATCH,
            "Unassigned",
            "Inlet",
        );
        entries
    }

    /// TOR-06-kfpL0JN — Given change #3 imports the geometry, #5 creates a patch on it, and #8
    /// sets a boundary condition on that patch, When the user clicks "Suppress this change" on
    /// #3, Then a dialog names changes #5 and #8 as depending on #3, And suppression does not
    /// proceed until the user resolves it, And nothing is dropped without a message naming it.
    #[test]
    fn test_tor_06_kfpl0jn_geometry_dialog_names_5_and_8_and_waits_for_the_user() {
        let mut h = Harness::open("kfpl0jn", &geometry_with_patch_and_bc(), big());
        let shot = h.settle();
        assert_eq!(
            shot.cells(3)[4],
            vec!["Cannot be suppressed: changes #5 and #8 depend on it".to_string()],
            "the row names them too"
        );
        assert!(
            shot.cells(3)[5].contains(&SUPPRESS_BUTTON.to_string()),
            "the click is what opens the dialog that names them"
        );

        let shot = h.click(shot.button(3, SUPPRESS_BUTTON.get()).center());
        assert!(shot.has("Changes #5 and #8 depend on change #3"));
        assert!(shot.has("Change #5: Patch role (wing): Unassigned → Wall"));
        assert!(shot.has("Change #8: Patch role (tail): Unassigned → Inlet"));
        assert!(shot.has("Cancel") && shot.has(SUPPRESS_ALL_BUTTON.get()));
        assert_eq!(
            h.screen.pending_request, None,
            "suppression does not proceed until the user resolves it"
        );
        let (cancel, confirm) = h.screen.dialog_button_ids.unwrap();
        assert_eq!(h.focused(), Some(cancel), "Cancel is the default");

        // Escape cancels: nothing requested, focus back on the row's button.
        h.press(egui::Key::Escape, egui::Modifiers::NONE);
        h.settle();
        assert!(!h.screen.modal_open());
        assert_eq!(h.screen.pending_request, None);
        assert_eq!(
            h.focused(),
            h.screen.row_control_id(3, RowControl::Suppress)
        );
        assert!(h.focused().is_some());

        // Again, and choose "Suppress them all".
        let shot = h.settle();
        let shot = h.click(shot.button(3, SUPPRESS_BUTTON.get()).center());
        assert_eq!(h.screen.pending_request, None);
        h.click(shot.rect(SUPPRESS_ALL_BUTTON.get()).center());
        assert_eq!(
            h.screen.pending_request,
            Some(HistoryRequest::SuppressWithDependents { id: 3 })
        );
        let _ = confirm;
    }

    /// TOR-06-saEGFwr — Given change #4 creates a refinement box and #6 sets that box's level,
    /// When the user clicks "Suppress this change" on #4, Then a dialog names change #6 as
    /// depending on #4, And suppression does not proceed until the user resolves it.
    #[test]
    fn test_tor_06_saegfwr_box_dialog_names_change_6() {
        let mut entries: Vec<ChangeEntry> = (1..=10)
            .map(|n| {
                project_edit(
                    n,
                    "Domain upstream (chords)",
                    category::DOMAIN,
                    "1",
                    &format!("{}", 1 + n),
                )
            })
            .collect();
        entries[3] = project_edit(
            4,
            "Refinement box 1",
            category::REFINEMENT_BOX,
            "—",
            "centre (0, 0, 0)",
        );
        entries[5] = project_edit(
            6,
            "Refinement box 1 level",
            category::MESH_SETTING,
            "2",
            "4",
        );
        let mut h = Harness::open("saegfwr", &entries, big());
        let shot = h.settle();
        let shot = h.click(shot.button(4, SUPPRESS_BUTTON.get()).center());
        assert!(shot.has("Change #6 depends on change #4"));
        assert!(shot.has("Change #6: Refinement box 1 level: 2 → 4"));
        assert_eq!(h.screen.pending_request, None);
        h.click(shot.rect("Cancel").center());
        assert_eq!(h.screen.pending_request, None);
        assert!(!h.screen.modal_open());
    }

    // ---- TOR-06-qWNiC3n ----------------------------------------------------------------------

    /// TOR-06-qWNiC3n — Given a project with 10 snapshots, When the user opens History & Trust,
    /// Then it displays the number of snapshots and the size of the snapshot store in megabytes.
    #[test]
    fn test_tor_06_qwnic3n_snapshot_count_and_size_are_shown() {
        let mut h = Harness::open("qwnic3n", &ten_changes(), big());
        assert!(h
            .settle()
            .texts
            .iter()
            .all(|(t, _)| !t.contains("snapshot")));
        h.screen.context.snapshot_count = Some(10);
        h.screen.context.snapshot_megabytes = Some(1.2345);
        let shot = h.settle();
        assert!(shot.has("10 snapshots · 1.23 MB"));
        h.screen.context.snapshot_count = Some(1);
        h.screen.context.snapshot_megabytes = Some(0.0);
        assert!(h.settle().has("1 snapshot · 0.00 MB"));
    }

    // ---- TOR-06-xudsVCW ----------------------------------------------------------------------

    /// TOR-06-xudsVCW — Given a solver run is in progress, When the user tries "Roll back here"
    /// or "Suppress this change", Then the action is refused and the case stays unchanged, And a
    /// message names the running job and says how to stop it.
    #[test]
    fn test_tor_06_xudsvcw_a_running_job_disables_every_action_and_is_named_at_the_top() {
        let mut entries = ten_changes();
        entries.push(ChangeEntry {
            timestamp: stamp(11),
            kind: "rollback".into(),
            description: "Rolled back to change #4".into(),
            rolls_back_to: Some(4),
            snapshot: entries[3].snapshot.clone(),
            before_snapshot: Some("before".into()),
            ..Default::default()
        });
        let mut h = Harness::open("xudsvcw", &entries, big());
        let live = h.settle();
        let (suppress_at, roll_back_at, undo_at) = (
            live.button(2, SUPPRESS_BUTTON.get()).center(),
            live.button(2, ROLL_BACK_BUTTON.get()).center(),
            live.button(11, UNDO_ROLLBACK_BUTTON.get()).center(),
        );
        h.screen.context.running_job = Some("The solver run".to_string());
        let shot = h.settle();

        // At the top: the job, and how to stop it.
        let notice = shot.rect("Suppressing and rolling back are unavailable while a job runs");
        let instruction = shot.rect(&stop_instruction("The solver run"));
        assert!(notice.min.y < shot.rect("11 changes recorded").min.y);
        assert!(instruction.min.y < shot.rect("11 changes recorded").min.y);
        assert!(stop_instruction("The solver run").contains("Stop it on Run & Monitoring"));
        // Every row's reason names the job, and every action stays put.
        let cells = shot.cells(2);
        assert!(
            cells[4].contains(
                &"Cannot be suppressed: The solver run is running; stop it, then try again"
                    .to_string()
            ),
            "{cells:?}"
        );
        assert!(
            cells[5].contains(
                &"Cannot roll back to here: The solver run is running; stop it, then try again"
                    .to_string()
            ),
            "{cells:?}"
        );
        assert!(shot.cells(11)[5]
            .iter()
            .any(|t| t.starts_with("Cannot undo the roll-back: The solver run is running")));
        // Clicking the (disabled) buttons asks for nothing and opens nothing.
        for at in [suppress_at, roll_back_at, undo_at] {
            h.click(at);
            assert!(!h.screen.modal_open());
            assert_eq!(h.screen.pending_request, None);
        }
        // Once it ends, the notice goes and the actions are back.
        h.screen.context.running_job = None;
        let shot = h.settle();
        assert!(!shot.has("Suppressing and rolling back are unavailable while a job runs"));
        h.click(shot.button(2, ROLL_BACK_BUTTON.get()).center());
        assert!(h.screen.modal_open());
    }

    // ---- Keyboard & focus --------------------------------------------------------------------

    /// UX Baseline "Keyboard & focus": the whole flow — reach "Roll back here" on a row, open
    /// its dialog, move inside it, cancel, come back to the same control, confirm — with keys only.
    #[test]
    fn test_roll_back_is_operable_with_keys_only_and_focus_returns_to_the_row_button() {
        let mut h = Harness::open("keys", &ten_changes(), big());
        let target = |h: &Harness| h.screen.row_control_id(4, RowControl::RollBack);
        // Tab through the table until the control on row #4 has the focus.
        let mut steps = 0;
        while h.focused().is_none() || h.focused() != target(&h) {
            h.press(egui::Key::Tab, egui::Modifiers::NONE);
            steps += 1;
            assert!(steps < 40, "Tab never reached \"Roll back here\" on row #4");
        }
        // Enter opens the dialog with Cancel focused (the safe default).
        h.press(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(h.screen.modal_open());
        assert_eq!(h.screen.pending_request, None);
        let (cancel, confirm) = h.screen.dialog_button_ids.unwrap();
        assert_eq!(h.focused(), Some(cancel));
        // Tab stays inside the dialog.
        for expected in [confirm, cancel, confirm] {
            h.press(egui::Key::Tab, egui::Modifiers::NONE);
            assert_eq!(h.focused(), Some(expected));
        }
        h.press(egui::Key::Tab, egui::Modifiers::SHIFT);
        assert_eq!(h.focused(), Some(cancel));
        // Escape cancels and returns to the control that opened it.
        h.press(egui::Key::Escape, egui::Modifiers::NONE);
        h.settle();
        assert!(!h.screen.modal_open());
        assert_eq!(h.screen.pending_request, None);
        assert_eq!(h.focused(), target(&h));
        // Again, Tab to the confirming button, Enter: the request is left for the application.
        h.press(egui::Key::Enter, egui::Modifiers::NONE);
        h.press(egui::Key::Tab, egui::Modifiers::NONE);
        assert_eq!(h.focused(), h.screen.dialog_button_ids.map(|(_, c)| c));
        h.press(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(
            h.screen.pending_request,
            Some(HistoryRequest::RollBack { id: 4 })
        );
    }

    /// The undo is reachable and operable by keys too.
    #[test]
    fn test_undo_rollback_is_operable_with_keys_only() {
        let mut h = Harness::open("keys-undo", &ten_changes(), big());
        h.engine_rolls_back(4);
        h.settle();
        let target = |h: &Harness| h.screen.row_control_id(11, RowControl::UndoRollback);
        assert!(target(&h).is_some());
        let mut steps = 0;
        while h.focused().is_none() || h.focused() != target(&h) {
            h.press(egui::Key::Tab, egui::Modifiers::NONE);
            steps += 1;
            assert!(steps < 40, "Tab never reached \"Undo rollback\"");
        }
        h.press(egui::Key::Space, egui::Modifiers::NONE);
        assert_eq!(
            h.screen.pending_request,
            Some(HistoryRequest::UndoRollback { rollback_id: 11 })
        );
    }

    /// TOR-06-kfpL0JN, keys only: Tab to "Suppress this change" on #3, Enter names #5 and #8,
    /// Escape cancels with nothing requested, and the second time Tab + Enter on "Suppress them
    /// all" leaves the request.
    #[test]
    fn test_suppress_with_dependents_is_operable_with_keys_only() {
        let mut h = Harness::open("keys-dependents", &geometry_with_patch_and_bc(), big());
        let target = |h: &Harness| h.screen.row_control_id(3, RowControl::Suppress);
        let mut steps = 0;
        while h.focused().is_none() || h.focused() != target(&h) {
            h.press(egui::Key::Tab, egui::Modifiers::NONE);
            steps += 1;
            assert!(
                steps < 40,
                "Tab never reached \"Suppress this change\" on row #3"
            );
        }
        let shot = h.press(egui::Key::Enter, egui::Modifiers::NONE);
        assert!(shot.has("Changes #5 and #8 depend on change #3"));
        assert_eq!(h.screen.pending_request, None);
        h.press(egui::Key::Escape, egui::Modifiers::NONE);
        h.settle();
        assert_eq!(h.screen.pending_request, None, "Escape is Cancel");
        assert_eq!(h.focused(), target(&h));
        h.press(egui::Key::Enter, egui::Modifiers::NONE);
        h.press(egui::Key::Tab, egui::Modifiers::NONE);
        h.press(egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(
            h.screen.pending_request,
            Some(HistoryRequest::SuppressWithDependents { id: 3 })
        );
    }

    /// A suppressed project edit offers "Restore this change" (and no Suppress); it leaves a
    /// `Restore` request at once — the restoration is itself the undo.
    #[test]
    fn test_restore_of_a_suppressed_project_edit_is_a_request() {
        let mut h = Harness::open("restore", &ten_changes(), big());
        let mut log = h.on_disk();
        let start = log.len();
        log.suppress(3).unwrap();
        log.persist_from(&h.dir, NAME, start).unwrap();
        h.screen.open(&h.dir.clone(), NAME);
        let shot = h.settle();
        let cells = shot.cells(3);
        assert_eq!(cells[4][0], "Suppressed");
        assert!(cells[4].contains(
            &"Cannot be suppressed: it is already suppressed; restore it instead".to_string()
        ));
        assert!(cells[5].contains(&RESTORE_BUTTON.to_string()));
        assert!(!cells[5].contains(&SUPPRESS_BUTTON.to_string()));
        h.click(shot.button(3, RESTORE_BUTTON.get()).center());
        assert_eq!(
            h.screen.pending_request,
            Some(HistoryRequest::Restore { id: 3 })
        );
        assert!(!h.screen.modal_open(), "no confirmation: it is the undo");
    }

    // ---- finish_request ----------------------------------------------------------------------

    /// A refused request shows the named problem and the next action, changes nothing in the
    /// table, and the log is read again from disk.
    #[test]
    fn test_finish_request_error_shows_the_banner_and_rereads_the_log() {
        let mut h = Harness::open("finish-err", &ten_changes(), big());
        change_history::append_entries(
            &h.dir,
            NAME,
            &[project_edit(
                11,
                "Core count",
                category::CORE_COUNT,
                "2",
                "4",
            )],
        )
        .unwrap();
        h.screen.finish_request(Err(ErrorBanner::new(
            "Could not roll back to change #4: the snapshot file is missing.",
            "Open the project folder and restore the snapshots folder, then try again.",
            "Dismiss",
        )));
        let shot = h.settle();
        assert!(shot.has("Could not roll back to change #4: the snapshot file is missing."));
        assert!(
            shot.has("Open the project folder and restore the snapshots folder, then try again.")
        );
        assert!(
            shot.has("11 changes recorded"),
            "the log was read again from disk"
        );
        assert!(h.screen.last_outcome.is_none());
        // Dismiss clears it.
        h.click(shot.rect("Dismiss").center());
        assert!(h.screen.persist_error.is_none());
    }

    // ---- 5,000 entries -----------------------------------------------------------------------

    /// Performance bar: with 5,000 entries only the rows near the visible part are laid out, a
    /// row's verdict is worked out once per log revision (and only for rows that were on screen),
    /// and scrolling to the end shows the last row.
    #[test]
    fn test_five_thousand_entries_lay_out_and_compute_only_the_visible_rows() {
        let entries: Vec<ChangeEntry> = (1..=5000usize)
            .map(|n| match n % 5 {
                0 => project_edit(
                    n,
                    "Domain upstream (chords)",
                    category::DOMAIN,
                    "1",
                    &format!("{n}"),
                ),
                _ => case_setup_edit(
                    n,
                    "Inlet velocity (m/s)",
                    &format!("{n}"),
                    &format!("{}", n + 1),
                ),
            })
            .collect();
        let mut h = Harness::open("five-thousand", &entries, egui::vec2(1024.0, 768.0));
        let shot = h.settle();
        assert!(shot.has("5000 changes recorded"));
        assert!(
            h.screen.rows_laid_out < 40,
            "{} rows laid out",
            h.screen.rows_laid_out
        );
        let computed = h.screen.row_views_computed;
        assert!(
            computed < 40,
            "{computed} rows worked out for the first screen"
        );
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(
            h.screen.row_views_computed, computed,
            "a settled frame works nothing out again"
        );

        // Work per frame is asserted by counts; the 50 ms budget is the ignored benchmark below.
        let over = egui::pos2(600.0, 400.0);
        let wheel = |dy: f32| {
            vec![
                egui::Event::PointerMoved(over),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, dy),
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        for _ in 0..30 {
            h.frame(wheel(-150.0));
            assert!(
                h.screen.rows_laid_out < 60,
                "{} rows laid out",
                h.screen.rows_laid_out
            );
        }
        assert!(
            h.screen.row_views_computed < 200,
            "{} rows worked out while scrolling 30 frames",
            h.screen.row_views_computed
        );
        // A scrollbar jump across the log lays out only the rows it lands on.
        for _ in 0..10 {
            h.frame(wheel(-4000.0));
            assert!(
                h.screen.rows_laid_out < 60,
                "{} rows laid out",
                h.screen.rows_laid_out
            );
        }

        // Scroll to the very end: the last row is reachable.
        for _ in 0..400 {
            let shot = h.frame(wheel(-20000.0));
            if shot.row_rect(5000).is_some() {
                break;
            }
        }
        let shot = h.settle();
        assert!(shot.row_rect(5000).is_some(), "the last row is on screen");
        let row = shot.row_rect(5000).unwrap();
        assert!(
            shot.texts.iter().any(|(t, r)| (t == "Can be suppressed"
                || t.starts_with("Cannot be suppressed: "))
                && (r.min.y - row.min.y).abs() < 12.0),
            "the last row states whether it can be suppressed"
        );
    }

    /// Benchmark, not part of the default run (wall-clock time depends on machine load):
    /// `cargo test -p app --lib -- --ignored five_thousand_frame_time`.
    #[test]
    #[ignore = "timing benchmark; run explicitly"]
    fn bench_five_thousand_frame_time_stays_inside_the_50_ms_budget() {
        let entries: Vec<ChangeEntry> = (1..=5000usize)
            .map(|n| {
                case_setup_edit(
                    n,
                    "Inlet velocity (m/s)",
                    &format!("{n}"),
                    &format!("{}", n + 1),
                )
            })
            .collect();
        let mut h = Harness::open("five-thousand-bench", &entries, egui::vec2(1024.0, 768.0));
        h.settle();
        let over = egui::pos2(600.0, 400.0);
        let from = std::time::Instant::now();
        for _ in 0..30 {
            h.frame(vec![
                egui::Event::PointerMoved(over),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -150.0),
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let per_frame = from.elapsed().as_secs_f64() / 30.0;
        assert!(per_frame < 0.05, "{per_frame:.3} s per scrolling frame");
    }

    /// Keyboard on a long log: Tab keeps walking row by row (the next row is always laid out)
    /// and scrolls the focused control into view.
    #[test]
    fn test_tab_walks_down_a_long_table_and_keeps_the_focus_on_screen() {
        let entries: Vec<ChangeEntry> = (1..=300usize)
            .map(|n| {
                case_setup_edit(
                    n,
                    "Inlet velocity (m/s)",
                    &format!("{n}"),
                    &format!("{}", n + 1),
                )
            })
            .collect();
        let size = egui::vec2(1024.0, 768.0);
        let mut h = Harness::open("tab-walk", &entries, size);
        let mut last_row = 0;
        for _ in 0..90 {
            h.press(egui::Key::Tab, egui::Modifiers::NONE);
            let focused = h.focused().expect("focus never leaves the table");
            // (The scroll area itself is one stop, as everywhere in the app.)
            let Some(row) = h
                .screen
                .row_controls
                .iter()
                .find(|(_, id)| **id == focused)
                .map(|((row, _), _)| *row)
            else {
                continue;
            };
            assert!(row >= last_row, "Tab moved up from #{last_row} to #{row}");
            last_row = row;
        }
        assert!(last_row >= 20, "focus got as far as row #{last_row}");
        // The focused control is on screen.
        let shot = h.settle();
        let rect = shot
            .row_rect(last_row)
            .expect("the focused row is laid out");
        assert!(rect.min.y >= 0.0 && rect.max.y <= size.y, "{rect:?}");
    }

    // ---- small helpers -----------------------------------------------------------------------

    #[test]
    fn test_ranges_and_titles_name_every_change() {
        assert_eq!(ranges_text(&[5, 6, 7, 8, 9, 10]), "#5 to #10");
        assert_eq!(ranges_text(&[5, 8]), "#5 and #8");
        assert_eq!(ranges_text(&[5, 6, 9]), "#5, #6 and #9");
        assert_eq!(ranges_text(&[5, 6, 7, 8, 12]), "#5 to #8 and #12");
        assert_eq!(dependents_title(3, &[5]), "Change #5 depends on change #3");
        assert_eq!(
            dependents_title(3, &[5, 8]),
            "Changes #5 and #8 depend on change #3"
        );
        assert_eq!(
            dependents_title(3, &[5, 6, 8]),
            "Changes #5, #6 and #8 depend on change #3"
        );
        assert_eq!(
            dependents_title(3, &[4, 5, 6, 7, 8, 9, 10]),
            "7 changes depend on change #3"
        );
    }

    /// The reason text the screen compares against is the one the engine writes.
    #[test]
    fn test_the_dependents_reason_matches_the_engines_wording() {
        let mut log = ChangeLog::new();
        log.record(project_edit(
            1,
            "Refinement box 1",
            category::REFINEMENT_BOX,
            "—",
            "a",
        ));
        log.record(project_edit(
            2,
            "Refinement box 1 level",
            category::MESH_SETTING,
            "1",
            "2",
        ));
        log.record(project_edit(
            3,
            "Refinement box 1 level",
            category::MESH_SETTING,
            "2",
            "3",
        ));
        let deps = log.dependents_closure(1);
        assert_eq!(deps, vec![2, 3]);
        assert_eq!(
            log.suppressibility(1, None),
            Suppressibility::Cannot(dependents_reason(&deps))
        );
        let one = log.dependents_closure(2);
        assert!(one.is_empty());
        let mut log = ChangeLog::new();
        log.record(project_edit(
            1,
            "Refinement box 1",
            category::REFINEMENT_BOX,
            "—",
            "a",
        ));
        log.record(project_edit(
            2,
            "Refinement box 1 level",
            category::MESH_SETTING,
            "1",
            "2",
        ));
        assert_eq!(
            log.suppressibility(1, None),
            Suppressibility::Cannot(dependents_reason(&[2]))
        );
    }
}
