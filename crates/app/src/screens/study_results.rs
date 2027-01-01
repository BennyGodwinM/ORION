//! PHY-32: the "Study results" section of Case Setup, under the Study matrix. It reads every
//! case of `<project name>.study/` on a background thread (`crate::study_results`) and shows a
//! plot of any coefficient against any parameter (one line per combination of the other varied
//! parameters), the results table, and a CSV export of that table. Its states are distinct by
//! text: loading, empty (no study yet), error, and populated.

use crate::study_results::{results_csv, series, StudyResults};
use crate::widgets::a11y::ShowNamed;
use crate::widgets::group::GroupExt;
use crate::widgets::tool_button::{self, Icon};
use egui::Ui;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub const HEADING: &str = "Study results";
pub const EMPTY_TEXT: &str = "No study results yet. Press Run study above, run the queued cases \
                              from Run & Monitoring, then press Refresh.";
pub const LOADING_TEXT: &str = "Reading the study's results…";
pub const REFRESH_LABEL: &str = "Refresh";
pub const EXPORT_LABEL: &str = "Export results (CSV)…";
/// NUM-12: loads a measured-data CSV to compare with the plotted results.
pub const MEASURED_LABEL: &str = "Load measured data…";
/// NUM-12: takes the measured data off the plot.
pub const MEASURED_REMOVE_LABEL: &str = "Remove measured data";
/// NUM-12: the difference table's heading.
pub const DIFFERENCE_HEADING: &str = "Difference from measured data";
/// NUM-12: saves the difference table.
pub const DIFFERENCE_EXPORT_LABEL: &str = "Export differences (CSV)…";
/// INT-13: merges this study's table with another study's exported table into a new file.
pub const MERGE_LABEL: &str = "Merge another study…";
/// PHY-34: what an out-of-date case's row says after its folder name.
pub const OUT_OF_DATE: &str = "out of date";

/// PHY-34: the button that offers to make the out-of-date cases again.
pub const REMAKE_LABEL: &str = "Remake out-of-date cases…";
/// PHY-34: the confirmation's confirm button (Cancel is the default and Escape's).
pub const REMAKE_CONFIRM_LABEL: &str = "Delete and remake";

/// PHY-34: the confirmation's title.
pub fn remake_title(n: usize) -> String {
    format!(
        "Remake {n} out-of-date {}?",
        if n == 1 { "case" } else { "cases" }
    )
}

/// PHY-34: what the confirmation says will happen.
pub const REMAKE_BODY: &str = "Each case folder below, its results included, is deleted and \
    made again from the current Case Setup, then queued. A case no longer in the study matrix \
    is kept as it is. This cannot be undone.";

/// PHY-34: the note over the table naming the cases made from an earlier Case Setup, and how
/// to make them again.
pub fn out_of_date_text(folders: &[&str]) -> String {
    let n = folders.len();
    let listed = if n > 5 {
        format!("{} and {} more", folders[..5].join(", "), n - 5)
    } else {
        folders.join(", ")
    };
    format!(
        "{} {} made from an earlier Case Setup, so {} results do not reflect the current setup \
         ({listed}). Press {} to make {} again.",
        crate::screens::study_matrix::cases_text(n),
        if n == 1 { "was" } else { "were" },
        if n == 1 { "its" } else { "their" },
        REMAKE_LABEL.trim_end_matches('…'),
        if n == 1 { "it" } else { "them" },
    )
}

/// The table shows at most this many cases.
pub const TABLE_CAP: usize = 500;

/// What the section shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ResultsState {
    /// Never read yet: the first render starts a read.
    #[default]
    Unread,
    Loading,
    /// There is no study folder.
    Empty,
    Error(String),
    Populated(StudyResults),
}

#[derive(Default)]
pub struct StudyResultsView {
    /// UIX-37: the Study panel's search and advanced toggle (set by the screen each frame).
    pub options: crate::option_panel::PanelView,
    pub state: ResultsState,
    /// The study folder last read.
    dir: Option<PathBuf>,
    rx: Option<mpsc::Receiver<ResultsState>>,
    /// The plot's parameter (x) and coefficient (y).
    pub x: String,
    pub y: String,
    /// Set when Export results is pressed; the app asks where to save.
    pub export_request: bool,
    /// INT-13: Merge another study… was pressed (the GUI asks for the files).
    pub merge_request: bool,
    pub export_note: Option<Result<String, String>>,
    /// MIL-03 / MIL-07: the identity and marking every export carries; set before an export.
    pub stamp: crate::export_stamp::ExportStamp,
    /// NUM-12: the measured data on the plot, or why the chosen file could not be read.
    pub measured: Option<Result<crate::measured_data::MeasuredTable, String>>,
    /// NUM-12: Load measured data… was pressed (the GUI asks for the file).
    pub measured_request: bool,
    /// NUM-12: Export differences (CSV)… was pressed (the GUI asks where to save).
    pub differences_export_request: bool,
    /// FAA-03: the numerical, input and measurement standard uncertainties as typed (absolute,
    /// in the plotted coefficient's units; blank is 0).
    pub uncertainty_text: [String; 3],
    /// PHY-34: the case Case Setup writes (the study's base), whose inputs each case is
    /// compared with to find the out-of-date ones. Set by the app each frame.
    pub base_case: Option<PathBuf>,
    /// NUM-09: the project folder and name, whose `<project>.convergence.json` gives the mesh
    /// part of each case's numerical uncertainty (set by the app each frame).
    pub project: Option<(PathBuf, String)>,
    /// PHY-34: the out-of-date cases the open "Remake" confirmation names.
    remake_confirm: Option<Vec<String>>,
    remake_focus: crate::widgets::modal::ModalFocus,
    remake_needs_focus: bool,
    remake_invoker: Option<egui::Id>,
    /// PHY-34: set when the user confirmed remaking these case folders; the app runs the
    /// study update with them.
    pub remake_request: Option<Vec<String>>,
    /// PST-15: the table's sort column and direction (case order, ascending, at first).
    pub sort: crate::study_results::SortKey,
    pub descending: bool,
    /// MIL-08: the stability and control derivatives part.
    pub derivatives: crate::screens::study_derivatives::DerivativePanel,
    /// FAA-02: the validation ranges, and where they are saved (set by the app each frame).
    pub validation: crate::screens::study_validation::ValidationPanel,
    pub validation_path: Option<PathBuf>,
    /// The study's parameters (set by the app each frame): the conditions of each case come
    /// from them.
    pub parameters: study::ParameterSet,
}

/// NUM-09: the heading of the numerical-uncertainty section of the Study results.
pub const NUMERICAL_UNCERTAINTY_HEADING: &str = "Numerical uncertainty";
const UNQUANTIFIED_TEXT: &str = crate::study_results::UNQUANTIFIED;

/// Reads `dir` the way the background read does; `base_case` (the case Case Setup writes) is
/// what each case's recorded Case Setup is compared with (PHY-34).
pub fn read_state(dir: &Path, base_case: Option<&Path>) -> ResultsState {
    if !dir.is_dir() {
        return ResultsState::Empty;
    }
    if crate::study_run::is_incomplete(dir) {
        return ResultsState::Error(
            "The study was not finished being made (ORION stopped while copying its cases). \
             Press Run study to make it again."
                .to_string(),
        );
    }
    match crate::study_results::read_study(dir) {
        Ok(r) if r.cases.is_empty() => ResultsState::Empty,
        Ok(mut r) => {
            r.current_case_setup = base_case.and_then(crate::study_run::case_setup_digest);
            ResultsState::Populated(r)
        }
        Err(e) => ResultsState::Error(e),
    }
}

impl StudyResultsView {
    /// Keyboard & focus: while the Remake confirmation is open, Tab cycles its buttons only.
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.remake_confirm.is_some() {
            self.remake_focus.filter_input(raw_input);
        }
    }

    /// Opens the Remake confirmation as the Remake button would.
    #[cfg(test)]
    pub(crate) fn populate_for_test(&mut self, dir: &Path, results: StudyResults) {
        self.dir = Some(dir.to_path_buf());
        self.state = ResultsState::Populated(results);
    }

    #[cfg(test)]
    pub(crate) fn ask_remake_for_test(&mut self, folders: &[&str]) {
        self.remake_confirm = Some(folders.iter().map(|f| f.to_string()).collect());
    }

    /// PHY-34: whether the Remake confirmation is open.
    pub fn remake_confirm_open(&self) -> bool {
        self.remake_confirm.is_some()
    }

    fn close_remake(&mut self, ctx: &egui::Context) {
        self.remake_confirm = None;
        if let Some(id) = self.remake_invoker.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// PHY-34 (UX Baseline "Destructive actions"): the Remake confirmation, a modal whose
    /// Cancel is focused on open and is what Escape does; focus returns to the Remake button.
    pub fn render_dialog(&mut self, ctx: &egui::Context) {
        let Some(folders) = self.remake_confirm.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_remake(ctx);
            return;
        }
        crate::widgets::modal::backdrop(ctx, "study_remake_backdrop");
        let mut buttons = None;
        crate::widgets::modal::dialog_window(&remake_title(folders.len())).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.label(REMAKE_BODY);
            egui::ScrollArea::vertical()
                .id_source("study_remake_list")
                .max_height(200.0)
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    for f in &folders {
                        ui.label(f);
                    }
                });
            ui.horizontal(|ui| {
                let cancel = ui
                    .button("Cancel")
                    .on_hover_text("Keep the results as they are (Escape)");
                let confirm = tool_button::action_button(ui, Icon::Delete, REMAKE_CONFIRM_LABEL)
                    .on_hover_text("Make the cases again; the existing results are replaced");
                buttons = Some((cancel, confirm));
            });
        });
        let Some((cancel, confirm)) = buttons else {
            return;
        };
        if std::mem::take(&mut self.remake_needs_focus) {
            cancel.request_focus();
        }
        self.remake_focus.cycle(ctx, &[cancel.id, confirm.id]);
        if cancel.clicked() {
            self.close_remake(ctx);
        } else if confirm.clicked() {
            self.close_remake(ctx);
            self.remake_request = Some(folders);
        }
    }

    /// Starts reading `dir` on a background thread.
    pub fn refresh(&mut self, dir: &Path, wake: Option<egui::Context>) {
        let (tx, rx) = mpsc::channel();
        let path = dir.to_path_buf();
        let base = self.base_case.clone();
        let project = self.project.clone();
        std::thread::spawn(move || {
            let mut state = read_state(&path, base.as_deref());
            if let (ResultsState::Populated(r), Some(base), Some((dir, name))) =
                (&mut state, &base, &project)
            {
                // NUM-09: the mesh part comes from the latest completed mesh study of this case.
                if let Ok(store) = numerical_trust::study::StudyStore::load(dir, name) {
                    if let Some(study) = store
                        .studies
                        .iter()
                        .rev()
                        .find(|s| &s.base_case == base && s.is_complete())
                    {
                        r.apply_mesh_study(study);
                    }
                }
            }
            let _ = tx.send(state);
            if let Some(ctx) = wake {
                ctx.request_repaint();
            }
        });
        self.dir = Some(dir.to_path_buf());
        self.rx = Some(rx);
        self.state = ResultsState::Loading;
    }

    /// Takes a finished read; keeps the plot's choices when they still exist.
    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let Ok(state) = rx.try_recv() else { return };
        self.rx = None;
        if let ResultsState::Populated(r) = &state {
            if !r.parameter_names.contains(&self.x) {
                self.x = r
                    .varied_parameters()
                    .into_iter()
                    .next()
                    .or_else(|| r.parameter_names.first().cloned())
                    .unwrap_or_default();
            }
            if !r.coefficient_names.contains(&self.y) {
                self.y = ["Cl", "Cd"]
                    .iter()
                    .map(|s| s.to_string())
                    .find(|s| r.coefficient_names.contains(s))
                    .or_else(|| r.coefficient_names.first().cloned())
                    .unwrap_or_default();
            }
        }
        if let (ResultsState::Populated(r), Some(dir)) = (&state, &self.dir) {
            self.validation.set_conditions(r, &self.parameters, dir);
        }
        self.state = state;
    }

    /// Reads `dir` when it was never read, or when the study folder changed (another project).
    pub fn ensure_read(&mut self, dir: &Path, wake: Option<egui::Context>) {
        if self.state == ResultsState::Unread || self.dir.as_deref() != Some(dir) {
            self.refresh(dir, wake);
        }
    }

    /// Writes the table as CSV to `path`, with a note saying what happened.
    pub fn export_csv_to(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.export_note = Some(match &self.state {
            ResultsState::Populated(r) => {
                // MIL-12: with measured data loaded, its comparison error is in the table too.
                let compare = match &self.measured {
                    Some(Ok(t)) => Some(crate::study_results::MeasuredCompare {
                        table: t,
                        x_param: self.x.as_str(),
                    }),
                    _ => None,
                };
                let csv = crate::study_results::results_csv_with(r, compare.as_ref());
                match project_store::atomic_write::atomic_write(
                    path,
                    self.stamp.csv(&csv).as_bytes(),
                ) {
                    Ok(()) => Ok(format!(
                        "Exported {} to {name}.",
                        crate::screens::study_matrix::cases_text(r.cases.len())
                    )),
                    Err(e) => Err(format!(
                        "Could not write {name} ({e}). Choose a folder you can write to, then \
                         export again."
                    )),
                }
            }
            _ => Err("There are no study results to export. Press Refresh first.".to_string()),
        });
    }

    /// NUM-12: reads the measured-data file at `path` for the plot and the difference table.
    pub fn load_measured(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.measured = Some(
            std::fs::read_to_string(path)
                .map_err(|e| {
                    format!("Could not read {name} ({e}). Choose a CSV file you can open.")
                })
                .and_then(|text| {
                    crate::measured_data::parse_measured(&text, &name)
                        .map_err(|e| format!("Could not load {name}: {e}."))
                }),
        );
    }

    /// FAA-03: the ASME V&V 20 uncertainty parts the fields give: `None` when all are blank,
    /// else the parts (a blank one is 0) or the problem with a field.
    pub fn uncertainty_parts(
        &self,
    ) -> Result<Option<numerical_trust::asme_vv20::UncertaintyParts>, String> {
        if self.uncertainty_text.iter().all(|t| t.trim().is_empty()) {
            return Ok(None);
        }
        let names = [
            "numerical uncertainty",
            "input uncertainty",
            "measurement uncertainty",
        ];
        let mut v = [0.0; 3];
        for (i, text) in self.uncertainty_text.iter().enumerate() {
            if text.trim().is_empty() {
                continue;
            }
            v[i] = text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite() && *x >= 0.0)
                .ok_or_else(|| {
                    format!(
                        "The {} '{}' is not a number of 0 or more. Enter the standard \
                         uncertainty in the units of the plotted coefficient.",
                        names[i],
                        text.trim()
                    )
                })?;
        }
        Ok(Some(numerical_trust::asme_vv20::UncertaintyParts {
            numerical: v[0],
            input: v[1],
            measurement: v[2],
        }))
    }

    /// NUM-12: the measured points for the current plot and their differences from the CFD
    /// series, or why there are none. `None` when no measured data is loaded.
    pub fn comparison(
        &self,
        r: &StudyResults,
    ) -> Option<Result<crate::measured_data::Comparison, String>> {
        let table = match self.measured.as_ref()? {
            Ok(t) => t,
            Err(e) => return Some(Err(e.clone())),
        };
        Some(table.points(&self.x, &self.y).map(|points| {
            let rows = crate::measured_data::differences(&series(r, &self.x, &self.y), &points);
            (points, rows)
        }))
    }

    /// NUM-12: writes the difference table to `path`, with a note saying what happened.
    pub fn export_differences_to(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ResultsState::Populated(r) = &self.state else {
            return;
        };
        let note = match self.comparison(r) {
            Some(Ok((_, rows))) => {
                let parts = self.uncertainty_parts().ok().flatten();
                let mut csv = match &self.measured {
                    Some(Ok(t)) => {
                        let mut head = vec![format!("# Measured data: {}", t.file_name)];
                        head.extend(t.pedigree.comment_lines());
                        head.join("\n") + "\n"
                    }
                    _ => String::new(),
                };
                csv.push_str(&crate::measured_data::differences_csv_with(
                    &rows,
                    &self.x,
                    &self.y,
                    parts.as_ref(),
                ));
                match project_store::atomic_write::atomic_write(
                    path,
                    self.stamp.csv(&csv).as_bytes(),
                ) {
                    Ok(()) => Ok(format!("Exported {} differences to {name}.", rows.len())),
                    Err(e) => Err(format!(
                        "Could not write {name} ({e}). Choose a folder you can write to, then \
                         export again."
                    )),
                }
            }
            Some(Err(e)) => Err(e),
            None => Err("Load measured data first.".to_string()),
        };
        self.export_note = Some(note);
    }

    /// INT-13: merges this study's table (named `this_name` in the `study` column) with the
    /// exported table at `other` (the newer study) and writes the merged table to `out`, with a
    /// note saying what happened.
    pub fn merge_csv_to(&mut self, this_name: &str, other: &Path, out: &Path) {
        use crate::study_merge;
        let name = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let ResultsState::Populated(r) = &self.state else {
            self.export_note = Some(Err(
                "There are no study results to merge. Press Refresh first.".into(),
            ));
            return;
        };
        let this = match study_merge::parse_table(&results_csv(r)) {
            Ok(t) => t,
            Err(e) => {
                self.export_note = Some(Err(format!("Could not read this study's table: {e}.")));
                return;
            }
        };
        let other_table = std::fs::read_to_string(other)
            .map_err(|e| {
                format!(
                    "Could not read {} ({e}). Choose a CSV file you can open.",
                    name(other)
                )
            })
            .and_then(|text| {
                study_merge::parse_table(&text).map_err(|e| {
                    format!(
                        "Could not merge {}: {e}. Choose a table made by {}.",
                        name(other),
                        EXPORT_LABEL.trim_end_matches('…')
                    )
                })
            });
        let other_table = match other_table {
            Ok(t) => t,
            Err(e) => {
                self.export_note = Some(Err(e));
                return;
            }
        };
        let merged = study_merge::merge(
            &this,
            this_name,
            &other_table,
            &study_merge::study_name(other),
        );
        let csv = study_merge::table_csv(&merged.table);
        self.export_note = Some(
            match project_store::atomic_write::atomic_write(out, self.stamp.csv(&csv).as_bytes()) {
                Ok(()) => Ok(study_merge::outcome_text(&merged, &name(out))),
                Err(e) => Err(format!(
                    "Could not write {} ({e}). Choose a folder you can write to, then merge \
                     again.",
                    name(out)
                )),
            },
        );
    }

    /// Draws the section; `dir` is the study folder (a press of Refresh reads it again).
    pub fn render(&mut self, ui: &mut Ui, dir: &Path) {
        let header =
            egui::CollapsingHeader::new(egui::RichText::new(HEADING).heading()).default_open(true);
        if let Some(header) =
            self.options
                .collapsing(crate::screens::study_parameters::PANEL, HEADING, header)
        {
            header.show_remembered(ui, "study_results/results", |ui| self.render_body(ui, dir));
        }
    }

    fn render_body(&mut self, ui: &mut Ui, dir: &Path) {
        if let Some(path) = self.validation_path.clone() {
            self.validation.ensure_loaded(&path);
        }
        self.poll();
        let error = ui.visuals().error_fg_color;
        let mut refresh = false;
        let mut export = false;
        let mut merge = false;
        ui.horizontal(|ui| {
            refresh = ui
                .button(REFRESH_LABEL)
                .on_hover_text("Read every study case's latest coefficients again")
                .clicked();
            if matches!(self.state, ResultsState::Populated(_)) {
                export = ui
                    .button(EXPORT_LABEL)
                    .on_hover_text("Save the results table as a CSV file")
                    .clicked();
                merge = ui
                    .button(MERGE_LABEL)
                    .on_hover_text(
                        "Combine this study's table with another study's exported table into \
                         one table with no duplicate rows",
                    )
                    .clicked();
            }
        });
        match &self.state {
            ResultsState::Unread | ResultsState::Loading => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(LOADING_TEXT);
                });
            }
            ResultsState::Empty => {
                ui.label(EMPTY_TEXT);
            }
            ResultsState::Error(e) => {
                ui.colored_label(error, e.as_str());
            }
            ResultsState::Populated(r) => {
                let r = r.clone();
                self.render_populated(ui, &r, error);
            }
        }
        match &self.export_note {
            Some(Ok(s)) => {
                ui.label(s.as_str());
            }
            Some(Err(e)) => {
                ui.colored_label(error, e.as_str());
            }
            None => {}
        }
        if let Some(path) = self.validation_path.clone() {
            self.validation.save_if_changed(&path);
        }
        if refresh {
            self.refresh(dir, Some(ui.ctx().clone()));
        }
        if export {
            self.export_request = true;
        }
        if merge {
            self.merge_request = true;
        }
    }

    /// NUM-12: the measured-data buttons, its note or error, and the difference table.
    fn render_measured(
        &mut self,
        ui: &mut Ui,
        comparison: Option<Result<crate::measured_data::Comparison, String>>,
        error: egui::Color32,
    ) {
        ui.horizontal(|ui| {
            if ui
                .button(MEASURED_LABEL)
                .on_hover_text(
                    "Compare with wind tunnel, flight test or other measured data: a CSV with a \
                     header naming the plotted parameter and coefficient",
                )
                .clicked()
            {
                self.measured_request = true;
            }
            if self.measured.is_some()
                && ui
                    .button(MEASURED_REMOVE_LABEL)
                    .on_hover_text("Stop comparing the results with the measured data")
                    .clicked()
            {
                self.measured = None;
            }
        });
        let rows = match comparison {
            None => return,
            Some(Err(e)) => {
                ui.colored_label(error, e);
                return;
            }
            Some(Ok((points, rows))) => {
                if let Some(Ok(t)) = &self.measured {
                    ui.label(format!(
                        "Measured data: {}, {} {} ({} against {}).",
                        t.file_name,
                        points.len(),
                        if points.len() == 1 { "point" } else { "points" },
                        self.y,
                        self.x
                    ));
                    if let Some(mark) = t.pedigree.mark() {
                        ui.colored_label(ui.visuals().warn_fg_color, mark);
                    }
                }
                rows
            }
        };
        // FAA-03: the ASME V&V 20 uncertainty parts.
        let parts = match self.uncertainty_parts() {
            Ok(p) => p,
            Err(e) => {
                ui.colored_label(error, e);
                None
            }
        };
        ui.horizontal_wrapped(|ui| {
            for (text, label) in self.uncertainty_text.iter_mut().zip([
                "Numerical uncertainty",
                "Input uncertainty",
                "Measurement uncertainty",
            ]) {
                let l = ui.label(label);
                ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width(70.0)
                        .hint_text("0.01"),
                )
                .on_hover_text(format!(
                    "{label}: a number, in the units of the compared quantity"
                ))
                .labelled_by(l.id);
            }
        });
        egui::CollapsingHeader::new(DIFFERENCE_HEADING)
            .default_open(true)
            .show_remembered(ui, "study_results/differences", |ui| {
                if ui
                    .button(DIFFERENCE_EXPORT_LABEL)
                    .on_hover_text("Save the differences between cases as a CSV file")
                    .clicked()
                {
                    self.differences_export_request = true;
                }
                let fmt = |v: Option<f64>| v.map(|v| format!("{v:.6}")).unwrap_or("—".into());
                egui::ScrollArea::both()
                    .id_source("study_results_differences_table")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        egui::Grid::new("study_results_differences_grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for h in [
                                    "Series".to_string(),
                                    self.x.clone(),
                                    format!("Measured {}", self.y),
                                    format!("CFD {}", self.y),
                                    "Difference".into(),
                                    "Difference %".into(),
                                ] {
                                    ui.strong(h);
                                }
                                if parts.is_some() {
                                    ui.strong("Validation uncertainty");
                                    ui.strong("Within validation uncertainty");
                                }
                                ui.end_row();
                                for row in rows.iter().take(TABLE_CAP) {
                                    ui.label(row.series.as_str());
                                    ui.label(format!("{}", row.x));
                                    ui.label(format!("{}", row.measured));
                                    if row.cfd.is_none() {
                                        ui.label("outside the study's range");
                                    } else {
                                        ui.label(fmt(row.cfd));
                                    }
                                    ui.label(fmt(row.difference));
                                    ui.label(fmt(row.percent));
                                    if let Some(parts) = &parts {
                                        match crate::measured_data::validation_of(row, parts) {
                                            Some(c) => {
                                                ui.label(format!(
                                                    "{:.6}",
                                                    c.validation_uncertainty
                                                ));
                                                ui.label(if c.within {
                                                    "yes"
                                                } else {
                                                    "no: larger than the validation uncertainty"
                                                });
                                            }
                                            None => {
                                                ui.label("");
                                                ui.label("");
                                            }
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });
    }

    /// NUM-09: how each case's numerical uncertainty of the plotted coefficient was combined from
    /// its mesh, iteration and time-step parts (a part with no estimate is named as such).
    fn render_numerical_uncertainty(ui: &mut Ui, r: &StudyResults, coefficient: &str) {
        egui::CollapsingHeader::new(NUMERICAL_UNCERTAINTY_HEADING).show_remembered(
            ui,
            "study_results/numerical_uncertainty",
            |ui| {
                ui.label(format!(
                    "Numerical uncertainty of {coefficient}: u_num is the root sum of squares of a \
                     mesh part, an iteration part and a time-step part. The mesh part is the \
                     fine-mesh GCI of the latest completed mesh study times the value. The \
                     iteration part is the end-of-run estimate from the coefficient history."
                ));
                for case in &r.cases {
                    if case.outcome.is_err() {
                        continue;
                    }
                    let text = match r
                        .uncertainties
                        .get(&(case.folder.clone(), coefficient.to_string()))
                    {
                        Some(u) => u.explanation(),
                        None => format!(
                            "{UNQUANTIFIED_TEXT}: no part was estimated. Run a mesh convergence \
                             study for this case, or let the run write more iterations."
                        ),
                    };
                    ui.label(format!("{}: {text}", case.folder));
                }
            },
        );
    }

    fn render_populated(&mut self, ui: &mut Ui, r: &StudyResults, error: egui::Color32) {
        ui.strong(format!(
            "{} of {} have results",
            r.with_results(),
            crate::screens::study_matrix::cases_text(r.cases.len())
        ));
        let stale = r.out_of_date();
        if !stale.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, out_of_date_text(&stale));
            let button = ui.button(REMAKE_LABEL).on_hover_text(
                "Delete these cases and make them again from the current Case Setup",
            );
            if button.clicked() {
                self.remake_confirm = Some(stale.iter().map(|s| s.to_string()).collect());
                self.remake_needs_focus = true;
                self.remake_invoker = Some(button.id);
            }
        }
        if r.with_results() > 0 && !r.parameter_names.is_empty() {
            ui.horizontal(|ui| {
                let l = ui.label("Plot");
                egui::ComboBox::from_id_source("study_results_y")
                    .selected_text(self.y.as_str())
                    .show_ui(ui, |ui| {
                        for c in &r.coefficient_names {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.y,
                                c.clone(),
                                c.as_str(),
                            )
                            .on_hover_text(format!("Plot {c} on the vertical axis"));
                        }
                    })
                    .response
                    .on_hover_text("The coefficient plotted on the vertical axis")
                    .labelled_by(l.id);
                let l = ui.label("against");
                egui::ComboBox::from_id_source("study_results_x")
                    .selected_text(self.x.as_str())
                    .show_ui(ui, |ui| {
                        for p in &r.parameter_names {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.x,
                                p.clone(),
                                p.as_str(),
                            )
                            .on_hover_text(format!("Plot against {p}"));
                        }
                    })
                    .response
                    .on_hover_text("The parameter plotted on the horizontal axis")
                    .labelled_by(l.id);
            });
            let lines = series(r, &self.x, &self.y);
            let comparison = self.comparison(r);
            let measured_points = match &comparison {
                Some(Ok((points, _))) => Some(points.clone()),
                _ => None,
            };
            let measured_name = match &self.measured {
                Some(Ok(t)) => match t.pedigree.mark() {
                    Some(mark) => format!("Measured ({}) — {mark}", t.file_name),
                    None => format!("Measured ({})", t.file_name),
                },
                _ => String::new(),
            };
            let mut names: Vec<String> = lines.iter().map(|s| s.name.clone()).collect();
            if measured_points.is_some() {
                names.push(measured_name.clone());
            }
            let hidden =
                crate::screens::plot_series::toggle_legend(ui, "study_results_plot", &names);
            egui_plot::Plot::new("study_results_plot")
                .height(240.0)
                .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                    ui,
                    self.x.as_str(),
                )])
                .y_axis_label(self.y.as_str())
                .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
                .show_named(ui, "Study results plot", |plot| {
                    let dark = plot.ctx().style().visuals.dark_mode;
                    for (i, s) in lines.iter().enumerate() {
                        if hidden.contains(&s.name) {
                            continue;
                        }
                        let (colour, style) = crate::screens::plot_series::residual_line(i, dark);
                        plot.line(
                            egui_plot::Line::new(egui_plot::PlotPoints::from(s.points.clone()))
                                .name(&s.name)
                                .color(colour)
                                .style(style),
                        );
                        plot.points(
                            egui_plot::Points::new(egui_plot::PlotPoints::from(s.points.clone()))
                                .shape(crate::screens::plot_series::residual_marker(i))
                                .radius(3.5_f32)
                                .name(&s.name)
                                .color(colour),
                        );
                    }
                    if let Some(points) = &measured_points {
                        if !hidden.contains(&measured_name) {
                            let i = lines.len();
                            plot.points(
                                egui_plot::Points::new(egui_plot::PlotPoints::from(points.clone()))
                                    .shape(crate::screens::plot_series::residual_marker(i))
                                    .radius(4.0_f32)
                                    .name(&measured_name)
                                    .color(crate::screens::plot_series::residual_line(i, dark).0),
                            );
                        }
                    }
                });
            self.render_measured(ui, comparison, error);
            Self::render_numerical_uncertainty(ui, r, &self.y);
        }
        let validated = !self.validation.file.ranges.is_empty();
        egui::ScrollArea::both()
            .id_source("study_results_table")
            .max_height(260.0)
            .show(ui, |ui| {
                egui::Grid::new("study_results_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        use crate::study_results::SortKey;
                        let mut header = |ui: &mut Ui, text: &str, key: SortKey| {
                            let add = |ui: &mut Ui, label: egui::WidgetText| {
                                ui.add(egui::Button::new(label).frame(false))
                            };
                            let response = match (self.sort == key, self.descending) {
                                (true, descending) => {
                                    let icon = if descending {
                                        Icon::SortDescending
                                    } else {
                                        Icon::SortAscending
                                    };
                                    let color = Some(ui.visuals().strong_text_color());
                                    tool_button::with_icon(ui, icon, text, color, add)
                                }
                                (false, _) => add(ui, egui::RichText::new(text).strong().into()),
                            };
                            let clicked = response
                                .on_hover_text(format!("Sort the table by {text}"))
                                .clicked();
                            if clicked {
                                if self.sort == key {
                                    self.descending = !self.descending;
                                } else {
                                    self.sort = key;
                                    self.descending = false;
                                }
                            }
                        };
                        header(ui, "Case", SortKey::Case);
                        if validated {
                            ui.strong(crate::screens::study_validation::COLUMN);
                        }
                        header(ui, "Settings", SortKey::Settings);
                        for p in &r.parameter_names {
                            header(ui, p, SortKey::Parameter(p.clone()));
                        }
                        header(ui, "Time", SortKey::Time);
                        for c in &r.coefficient_names {
                            header(ui, c, SortKey::Coefficient(c.clone()));
                        }
                        ui.end_row();
                        let order =
                            crate::study_results::sorted_order(r, &self.sort, !self.descending);
                        for case in order.iter().map(|&i| &r.cases[i]).take(TABLE_CAP) {
                            if stale.contains(&case.folder.as_str()) {
                                ui.label(format!("{} ({OUT_OF_DATE})", case.folder));
                            } else {
                                ui.label(&case.folder);
                            }
                            if validated {
                                match self.validation.verdict(&case.folder) {
                                    Some(v) if v.is_extrapolated() => {
                                        ui.colored_label(ui.visuals().warn_fg_color, v.mark());
                                    }
                                    Some(v) => {
                                        ui.label(v.mark());
                                    }
                                    None => {
                                        ui.label("");
                                    }
                                }
                            }
                            ui.label(&case.label);
                            for p in &r.parameter_names {
                                ui.label(case.parameters.get(p).map_or(String::new(), |v| {
                                    study::parameters::format_number(*v)
                                }));
                            }
                            match &case.outcome {
                                Ok(c) => {
                                    ui.label(&c.time);
                                    for n in &r.coefficient_names {
                                        ui.label(c.text(n).unwrap_or_default());
                                    }
                                }
                                Err(e) => {
                                    ui.colored_label(error, e.as_str());
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        if r.cases.len() > TABLE_CAP {
            ui.label(format!(
                "… and {} more (all are in the CSV export)",
                r.cases.len() - TABLE_CAP
            ));
        }
        self.derivatives.render(ui, r, &self.options);
        let measured = match &self.measured {
            Some(Ok(t)) => Some(t.clone()),
            _ => None,
        };
        self.validation
            .render(ui, r, measured.as_ref(), &self.options);
    }

    /// MIL-08: writes the derivatives to `path` (the reference values come from the first case
    /// folder that records them), with a note saying what happened.
    pub fn export_derivatives_to(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let references = match (&self.state, &self.dir) {
            (ResultsState::Populated(r), Some(dir)) => r.cases.iter().find_map(|c| {
                run_control::polar::read_references(&dir.join(&c.folder))
                    .ok()
                    .map(|r| (r.a_ref_m2, r.l_ref_m, r.cof_r_m))
            }),
            _ => None,
        };
        self.export_note = Some(match self.derivatives.export_text(references) {
            Some(text) => match project_store::atomic_write::atomic_write(
                path,
                self.stamp.csv(&text).as_bytes(),
            ) {
                Ok(()) => Ok(format!("Exported the derivatives to {name}.")),
                Err(e) => Err(format!(
                    "Could not write {name} ({e}). Choose a folder you can write to, then \
                         export again."
                )),
            },
            None => Err(
                "There are no derivatives to export. Press Compute derivatives first.".to_string(),
            ),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PHY-32: the section's four states read differently: a missing study folder is Empty,
    /// a study with a case is Populated, and a file in place of the folder is Empty too (not
    /// a folder); the plot defaults to Cl against the varied parameter.
    #[test]
    fn test_phy_32_section_states_and_defaults() {
        let tmp = crate::study_results::TestDir::new();
        let dir = tmp.path().join("p.study");
        assert_eq!(read_state(&dir, None), ResultsState::Empty);
        let case = dir.join("case-001");
        std::fs::create_dir_all(case.join("postProcessing/fc/0")).unwrap();
        std::fs::write(
            case.join(crate::study_run::CASE_RECORD),
            r#"{"label":"alpha = 2","parameters":{"alpha":2.0}}"#,
        )
        .unwrap();
        std::fs::write(
            case.join("postProcessing/fc/0/forceCoeffs.dat"),
            "# Time Cm Cd Cl\n5 0.01 0.02 0.3\n",
        )
        .unwrap();
        let mut view = StudyResultsView::default();
        view.refresh(&dir, None);
        assert_eq!(view.state, ResultsState::Loading);
        let start = std::time::Instant::now();
        while view.state == ResultsState::Loading {
            assert!(start.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
            view.poll();
        }
        let ResultsState::Populated(r) = &view.state else {
            panic!("{:?}", view.state)
        };
        assert_eq!(r.with_results(), 1);
        assert_eq!(view.x, "alpha");
        assert_eq!(view.y, "Cl");
        let csv = tmp.path().join("out.csv");
        view.export_csv_to(&csv);
        assert!(matches!(view.export_note, Some(Ok(_))));
        let text = std::fs::read_to_string(&csv).unwrap();
        // MIL-12: an uncertainty column per coefficient, `unquantified` without an estimate.
        assert!(
            text.contains(
                "alpha,time,Cm,Cd,Cl,Cm uncertainty,Cd uncertainty,Cl uncertainty,status"
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "case-001,alpha = 2,2,5,0.01,0.02,0.3,unquantified,unquantified,unquantified,ok"
            ),
            "{text}"
        );
    }
    /// NUM-09: the exported table carries the combined numerical uncertainty — the mesh part
    /// from the project's completed mesh study of the base case, the iteration part from the
    /// case's own history — not `unquantified`.
    #[test]
    fn test_num_09_export_carries_mesh_and_iteration_parts() {
        use numerical_trust::study::{ConvergenceStudy, OutputQuantity, QuantityResult};
        let tmp = crate::study_results::TestDir::new();
        let dir = tmp.path().join("p.study");
        let case = dir.join("case-001");
        std::fs::create_dir_all(case.join("postProcessing/fc/0")).unwrap();
        std::fs::write(
            case.join(crate::study_run::CASE_RECORD),
            r#"{"label":"alpha = 2","parameters":{"alpha":2.0}}"#,
        )
        .unwrap();
        let mut rows = String::from("# Time Cm Cd Cl\n");
        for t in 1..=300 {
            rows.push_str(&format!("{t} 0.01 {:.6} 0.3\n", 0.02 + 1e-6 * t as f64));
        }
        std::fs::write(case.join("postProcessing/fc/0/forceCoeffs.dat"), rows).unwrap();
        let base = tmp.path().join("case");
        let gci = numerical_trust::gci::compute_gci(
            &numerical_trust::gci::GciInput {
                cell_counts: [800_000, 100_000, 12_500],
                values: [0.0210, 0.0215, 0.0230],
                dimension: 3,
            },
            numerical_trust::gci::SAFETY_FACTOR_THREE_GRID,
        )
        .unwrap();
        let mut study = ConvergenceStudy::new(
            1,
            &base,
            [PathBuf::new(), PathBuf::new(), PathBuf::new()],
            numerical_trust::study::RefinementRatio::Two,
            vec![OutputQuantity::Cd],
            5.0,
        );
        study.results.push(QuantityResult {
            quantity: OutputQuantity::Cd,
            gci,
            verdict: numerical_trust::verdict::Verdict {
                pass: true,
                gci_percent: gci.gci_fine21 * 100.0,
                tolerance_percent: 5.0,
            },
            asymptotic: numerical_trust::verdict::AsymptoticCheck {
                pass: true,
                ratio: gci.asymptotic_ratio,
                band: 0.1,
            },
        });
        let store = numerical_trust::study::StudyStore {
            studies: vec![study],
        };
        store.save(tmp.path(), "proj").unwrap();
        let mut view = StudyResultsView {
            base_case: Some(base),
            project: Some((tmp.path().to_path_buf(), "proj".to_string())),
            ..Default::default()
        };
        view.refresh(&dir, None);
        let start = std::time::Instant::now();
        while view.state == ResultsState::Loading {
            assert!(start.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
            view.poll();
        }
        let ResultsState::Populated(r) = &view.state else {
            panic!("{:?}", view.state)
        };
        let u = r.uncertainties[&("case-001".to_string(), "Cd".to_string())];
        let (mesh, iter) = (u.mesh.unwrap(), u.iteration.unwrap());
        assert!((mesh - 0.02030 * gci.gci_fine21).abs() < 1e-6, "{mesh}");
        let combined: f64 = r.uncertainty_text("case-001", "Cd").parse().unwrap();
        let hand = (mesh * mesh + iter * iter).sqrt();
        assert!(
            (combined - hand).abs() / hand < 0.01,
            "{combined} vs {hand}"
        );
        // Cl has no mesh study result and a constant history: no mesh part.
        assert!(u.explanation().contains("time step not estimated"));
    }

    /// MIL-04: a measured file with the uncertainty removed shows the missing-pedigree mark in
    /// the exported difference table (and the on-screen note); with full pedigree it shows none.
    #[test]
    fn test_mil_04_missing_pedigree_is_marked_in_the_export() {
        let tmp = crate::study_results::TestDir::new();
        let dir = tmp.path().join("p.study");
        let case = dir.join("case-001");
        std::fs::create_dir_all(case.join("postProcessing/fc/0")).unwrap();
        std::fs::write(
            case.join(crate::study_run::CASE_RECORD),
            r#"{"label":"alpha = 2","parameters":{"alpha":2.0}}"#,
        )
        .unwrap();
        std::fs::write(
            case.join("postProcessing/fc/0/forceCoeffs.dat"),
            "# Time Cm Cd Cl\n5 0.01 0.02 0.3\n",
        )
        .unwrap();
        let mut view = StudyResultsView::default();
        view.refresh(&dir, None);
        while view.state == ResultsState::Loading {
            std::thread::sleep(std::time::Duration::from_millis(5));
            view.poll();
        }
        let header = "# source: tunnel\n# citation: TM-1\n# date: 1998\n# conditions: M 0.2\n\
                      # distribution: Distribution A\n";
        let full = format!("{header}# measurement uncertainty: 0.002\nalpha,Cl\n2,0.29\n");
        let missing = format!("{header}alpha,Cl\n2,0.29\n");
        for (text, mark) in [(full, false), (missing, true)] {
            let measured = tmp.path().join("m.csv");
            std::fs::write(&measured, text).unwrap();
            view.load_measured(&measured);
            let out = tmp.path().join("diff.csv");
            view.export_differences_to(&out);
            let csv = std::fs::read_to_string(&out).unwrap();
            assert_eq!(
                csv.contains("# Missing pedigree: measurement uncertainty"),
                mark,
                "{csv}"
            );
            assert!(csv.contains("# source: tunnel"), "{csv}");
        }
    }

    /// MIL-03 / MIL-07: a study's exported tables (results, differences, merge) carry the
    /// identity (the inputs hash covers every case) and the project's marking; the merge still
    /// reads a stamped table, and one changed character in a case's input changes the hash.
    #[test]
    fn test_mil_03_mil_07_study_exports_carry_identity_and_marking() {
        use project_store::marking::{Distribution, HandlingMarking};
        let tmp = crate::study_results::TestDir::new();
        let dir = tmp.path().join("p.study");
        for (n, alpha) in [("case-001", 2), ("case-002", 4)] {
            let case = dir.join(n);
            std::fs::create_dir_all(case.join("postProcessing/fc/0")).unwrap();
            std::fs::create_dir_all(case.join("system")).unwrap();
            std::fs::write(case.join("system/controlDict"), "endTime 10;\n").unwrap();
            std::fs::write(
                case.join(crate::study_run::CASE_RECORD),
                format!(r#"{{"label":"alpha = {alpha}","parameters":{{"alpha":{alpha}.0}}}}"#),
            )
            .unwrap();
            std::fs::write(
                case.join("postProcessing/fc/0/forceCoeffs.dat"),
                "# Time Cm Cd Cl\n5 0.01 0.02 0.3\n",
            )
            .unwrap();
        }
        let mut view = StudyResultsView::default();
        view.refresh(&dir, None);
        while view.state == ResultsState::Loading {
            std::thread::sleep(std::time::Duration::from_millis(5));
            view.poll();
        }
        let folders: Vec<String> = ["case-001", "case-002"].map(String::from).to_vec();
        let dir_ref = dir.as_path();
        let stamp = {
            let dir = dir_ref;
            let identity = post_processing::provenance::ConfigIdentity {
                orion_version: "0.1.0".into(),
                build_id: "abc123".into(),
                openfoam: Some("OpenFOAM v2406".into()),
                wsl_distribution: Some("Ubuntu".into()),
                inputs_sha256: crate::export_stamp::study_inputs_sha256(dir, &folders),
            };
            let marking = HandlingMarking {
                distribution: Some(Distribution::D),
                reason: "Administrative use".into(),
                date: "2026-12-22".into(),
                office: "AFLCMC/XYZ".into(),
                export_control: true,
                ..Default::default()
            };
            crate::export_stamp::ExportStamp::new(Some(identity), marking)
        };
        view.stamp = stamp;
        let out = tmp.path().join("results.csv");
        view.export_csv_to(&out);
        let csv = std::fs::read_to_string(&out).unwrap();
        let hash = crate::export_stamp::study_inputs_sha256(&dir, &folders).unwrap();
        for needle in [
            "v0.1.0",
            "abc123",
            "OpenFOAM v2406",
            "Ubuntu",
            hash.as_str(),
        ] {
            assert!(csv.contains(needle), "{needle} missing:\n{csv}");
        }
        assert!(csv.starts_with("# DISTRIBUTION STATEMENT D."), "{csv}");
        // The stamped table is still an ORION study table: merging it works.
        let merged = tmp.path().join("merged.csv");
        view.merge_csv_to("this", &out, &merged);
        assert!(
            matches!(&view.export_note, Some(Ok(_))),
            "{:?}",
            view.export_note
        );
        assert!(std::fs::read_to_string(&merged)
            .unwrap()
            .contains("DISTRIBUTION STATEMENT D"));
        // One character in one case's input changes the hash.
        std::fs::write(dir.join("case-002/system/controlDict"), "endTime 11;\n").unwrap();
        assert_ne!(
            hash,
            crate::export_stamp::study_inputs_sha256(&dir, &folders).unwrap()
        );
    }

    /// MIL-12: with measured data loaded, the table export has a `<coefficient> comparison
    /// error` column for each coefficient the measured file names: the case's value minus the
    /// measured value at the case's parameter. A case outside the measured range has none.
    #[test]
    fn test_mil_12_table_export_carries_the_comparison_error() {
        let tmp = crate::study_results::TestDir::new();
        let dir = tmp.path().join("p.study");
        for (n, alpha) in [(1, 2.0), (2, 9.0)] {
            let case = dir.join(format!("case-{n:03}"));
            std::fs::create_dir_all(case.join("postProcessing/fc/0")).unwrap();
            std::fs::write(
                case.join(crate::study_run::CASE_RECORD),
                format!(r#"{{"label":"alpha = {alpha}","parameters":{{"alpha":{alpha}}}}}"#),
            )
            .unwrap();
            std::fs::write(
                case.join("postProcessing/fc/0/forceCoeffs.dat"),
                "# Time Cm Cd Cl\n5 0.01 0.02 0.3\n",
            )
            .unwrap();
        }
        let mut view = StudyResultsView::default();
        view.refresh(&dir, None);
        while view.state == ResultsState::Loading {
            std::thread::sleep(std::time::Duration::from_millis(5));
            view.poll();
        }
        let measured = tmp.path().join("m.csv");
        std::fs::write(&measured, "alpha,Cl\n0,0.2\n4,0.38\n").unwrap();
        view.x = "alpha".into();
        view.load_measured(&measured);
        let out = tmp.path().join("table.csv");
        view.export_csv_to(&out);
        let csv = std::fs::read_to_string(&out).unwrap();
        let mut lines = csv.lines();
        let header: Vec<&str> = lines.next().unwrap().split(',').collect();
        let col = header
            .iter()
            .position(|h| *h == "Cl comparison error")
            .unwrap();
        assert!(!header.contains(&"Cd comparison error"), "{header:?}");
        let row = |l: &str| l.split(',').nth(col).unwrap().to_string();
        // alpha 2: measured 0.29 by interpolation, so CFD 0.3 is 0.01 above.
        let first: f64 = row(lines.next().unwrap()).parse().unwrap();
        assert!((first - 0.01).abs() < 1e-9, "{first}");
        // alpha 9 is outside the measured range: no comparison.
        assert_eq!(row(lines.next().unwrap()), "");
        // Without measured data there is no such column.
        view.measured = None;
        view.export_csv_to(&out);
        assert!(!std::fs::read_to_string(&out)
            .unwrap()
            .contains("comparison error"));
    }

    /// FAA-03: the uncertainty fields give the parts (blank is 0, all blank is none), and a bad
    /// field names the fix.
    #[test]
    fn test_faa_03_uncertainty_fields_give_the_parts_or_name_the_fix() {
        let mut view = StudyResultsView::default();
        assert_eq!(view.uncertainty_parts(), Ok(None));
        view.uncertainty_text = ["0.003".into(), "".into(), "0.012".into()];
        let parts = view.uncertainty_parts().unwrap().unwrap();
        assert_eq!(
            (parts.numerical, parts.input, parts.measurement),
            (0.003, 0.0, 0.012)
        );
        view.uncertainty_text[1] = "-1".into();
        assert!(view
            .uncertainty_parts()
            .unwrap_err()
            .contains("input uncertainty '-1' is not a number of 0 or more"));
    }
}
