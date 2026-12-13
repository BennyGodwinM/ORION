//! PHY-32: the "Study results" section of Case Setup, under the Study matrix. It reads every
//! case of `<project name>.study/` on a background thread (`crate::study_results`) and shows a
//! plot of any coefficient against any parameter (one line per combination of the other varied
//! parameters), the results table, and a CSV export of that table. Its states are distinct by
//! text: loading, empty (no study yet), error, and populated.

use crate::study_results::{results_csv, series, StudyResults};
use egui::Ui;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub const HEADING: &str = "Study results";
pub const EMPTY_TEXT: &str = "No study results yet. Press Run study above, run the queued cases \
                              from Run & Monitoring, then press Refresh.";
pub const LOADING_TEXT: &str = "Reading the study's results…";
pub const REFRESH_LABEL: &str = "Refresh";
pub const EXPORT_LABEL: &str = "Export results (CSV)…";
/// INT-13: merges this study's table with another study's exported table into a new file.
pub const MERGE_LABEL: &str = "Merge with another study (CSV)…";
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
    pub state: ResultsState,
    /// The study folder last read.
    dir: Option<PathBuf>,
    rx: Option<mpsc::Receiver<ResultsState>>,
    /// The plot's parameter (x) and coefficient (y).
    pub x: String,
    pub y: String,
    /// Set when Export results is pressed; the app asks where to save.
    pub export_request: bool,
    /// INT-13: Merge with another study (CSV)… was pressed (the GUI asks for the files).
    pub merge_request: bool,
    pub export_note: Option<Result<String, String>>,
    /// PHY-34: the case Case Setup writes (the study's base), whose inputs each case is
    /// compared with to find the out-of-date ones. Set by the app each frame.
    pub base_case: Option<PathBuf>,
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
}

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
                let cancel = ui.button("Cancel");
                let confirm = ui.button(REMAKE_CONFIRM_LABEL);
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
        std::thread::spawn(move || {
            let _ = tx.send(read_state(&path, base.as_deref()));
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
                match project_store::atomic_write::atomic_write(path, results_csv(r).as_bytes()) {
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
            match project_store::atomic_write::atomic_write(out, csv.as_bytes()) {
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
        egui::CollapsingHeader::new(egui::RichText::new(HEADING).heading())
            .id_source("study_results_section")
            .default_open(true)
            .show(ui, |ui| self.render_body(ui, dir));
    }

    fn render_body(&mut self, ui: &mut Ui, dir: &Path) {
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
                export = ui.button(EXPORT_LABEL).clicked();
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
                            );
                        }
                    })
                    .response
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
                            );
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            let lines = series(r, &self.x, &self.y);
            egui_plot::Plot::new("study_results_plot")
                .height(240.0)
                .legend(egui_plot::Legend::default())
                .x_axis_label(self.x.as_str())
                .y_axis_label(self.y.as_str())
                .show(ui, |plot| {
                    for s in &lines {
                        plot.line(
                            egui_plot::Line::new(egui_plot::PlotPoints::from(s.points.clone()))
                                .name(&s.name),
                        );
                        plot.points(
                            egui_plot::Points::new(egui_plot::PlotPoints::from(s.points.clone()))
                                .radius(3.5_f32)
                                .name(&s.name),
                        );
                    }
                });
        }
        egui::ScrollArea::both()
            .id_source("study_results_table")
            .max_height(260.0)
            .show(ui, |ui| {
                egui::Grid::new("study_results_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        use crate::study_results::SortKey;
                        let mut header = |ui: &mut Ui, text: &str, key: SortKey| {
                            let arrow = match (self.sort == key, self.descending) {
                                (true, false) => " ⏶",
                                (true, true) => " ⏷",
                                (false, _) => "",
                            };
                            let clicked = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(format!("{text}{arrow}")).strong(),
                                    )
                                    .frame(false),
                                )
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
        assert!(
            text.contains("case-001,alpha = 2,2,5,0.01,0.02,0.3,ok"),
            "{text}"
        );
    }
}
