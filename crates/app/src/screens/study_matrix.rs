//! PHY-28: the study matrix (full factorial, one factor at a time, or an explicit list of cases)
//! as a collapsible "Study matrix" section under the Parameters section of Case Setup, with a
//! live preview of the cases it makes and a CSV export of that table. The matrix is part of the
//! project state (`ProjectState::study_matrix`); this holds the typed text of its rows.

use crate::widgets::group::GroupExt;
use crate::widgets::tool_button::{self, Icon};
use egui::Ui;
use std::collections::BTreeMap;
use std::path::Path;
use study::matrix::MAX_CASES;
use study::parameters::format_number;
use study::{Factor, ParameterSet, StudyCase, StudyMatrix};

/// The section's heading.
// not-ui-text: section name, matched with options.csv
pub const HEADING: &str = "Study matrix";
/// What the section shows while there is no matrix.
pub const EMPTY_TEXT: ui_text::Text = ui_text::text!("study_matrix.empty_text");
pub const ADD_FACTOR_LABEL: ui_text::Text = ui_text::text!("study_matrix.add_factor_label");
pub const ADD_CASE_LABEL: ui_text::Text = ui_text::text!("study_matrix.add_case_label");
pub const EXPORT_LABEL: ui_text::Text = ui_text::text!("study_matrix.export_label");
pub const RUN_LABEL: ui_text::Text = crate::study_run::RUN_LABEL;
pub const CANCEL_LABEL: ui_text::Text = ui_text::text!("study_matrix.cancel_label");
/// The preview table shows at most this many cases.
pub const PREVIEW_CAP: usize = 200;

/// How the cases are chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatrixKind {
    #[default]
    FullFactorial,
    OneAtATime,
    Explicit,
}

impl MatrixKind {
    pub const ALL: [MatrixKind; 3] = [
        MatrixKind::FullFactorial,
        MatrixKind::OneAtATime,
        MatrixKind::Explicit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MatrixKind::FullFactorial => ui_text::tr!("study_matrix.full_factorial"),
            MatrixKind::OneAtATime => ui_text::tr!("study_matrix.one_factor_at_a_time"),
            MatrixKind::Explicit => ui_text::tr!("study_matrix.explicit_list_of_cases"),
        }
    }
}

/// One factor row as typed: the parameter it varies and its values text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactorRow {
    pub parameter: String,
    pub text: String,
}

const VALUES_HINT: ui_text::Text = ui_text::text!("study_matrix.values_hint");

/// The values of a factor from its text: `0, 4, 8` or `first:last:count` (evenly spaced, the
/// ends exact, at least 2 values).
pub fn parse_values(text: &str) -> Result<Vec<f64>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ui_text::tr!(
            "study_matrix.this_factor_has_no_values",
            VALUES_HINT = VALUES_HINT
        ));
    }
    let number = |item: &str| {
        item.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| {
                ui_text::tr!(
                    "study_matrix.is_not_a_number",
                    item = item.trim(),
                    VALUES_HINT = VALUES_HINT
                )
            })
    };
    if text.contains(':') {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() != 3 {
            return Err(ui_text::tr!(
                "study_matrix.a_range_needs_exactly_first_last",
                VALUES_HINT = VALUES_HINT
            ));
        }
        let (first, last) = (number(parts[0])?, number(parts[1])?);
        let count = parts[2]
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (2..=MAX_CASES).contains(n))
            .ok_or_else(|| {
                ui_text::tr!(
                    "study_matrix.is_not_a_valid_count_use",
                    parts = parts[2].trim(),
                    MAX_CASES = MAX_CASES
                )
            })?;
        return Ok(Factor::evenly_spaced("x", first, last, count).values);
    }
    text.split(',').map(number).collect()
}

/// One explicit case from its text, `alpha = 4, flap = 20` (empty means the baseline).
pub fn parse_case(text: &str) -> Result<BTreeMap<String, f64>, String> {
    let mut out = BTreeMap::new();
    if text.trim().is_empty() {
        return Ok(out);
    }
    for part in text.split(',') {
        let Some((name, value)) = part.split_once('=') else {
            return Err(ui_text::tr!(
                "study_matrix.has_no_write_each_setting_as",
                part = part.trim()
            ));
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(ui_text::tr!("study_matrix.a_setting_has_no_parameter_name").to_string());
        }
        let value = value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| {
                ui_text::tr!(
                    "study_matrix.is_not_a_number_write_the",
                    value = value.trim(),
                    name = name
                )
            })?;
        if out.insert(name.to_string(), value).is_some() {
            return Err(ui_text::tr!(
                "study_matrix.is_set_twice_in_this_case",
                name = name
            ));
        }
    }
    Ok(out)
}

/// The text of a case's settings, the way `parse_case` reads it.
fn case_text(case: &BTreeMap<String, f64>) -> String {
    case.iter()
        .map(|(k, v)| format!("{k} = {}", format_number(*v)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// "24 cases" / "1 case".
pub fn cases_text(n: usize) -> String {
    if n == 1 {
        ui_text::tr!("study_matrix.n_1_case").to_string()
    } else {
        ui_text::tr!("study_matrix.cases", n = n)
    }
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// The cases table as CSV: a header `case,folder,<parameter names>`, then one line per case
/// with its number, folder name and every parameter's value as a plain number. FAA-10: when any
/// case is an envelope point, a last `point` column holds its label.
pub fn cases_csv(set: &ParameterSet, cases: &[StudyCase]) -> String {
    let points = cases.iter().any(|c| c.point.is_some());
    let mut out = String::from("case,folder");
    for p in &set.parameters {
        out.push(',');
        out.push_str(&csv_field(&p.name));
    }
    if points {
        out.push_str(",point");
    }
    out.push('\n');
    for c in cases {
        out.push_str(&format!("{},{}", c.number, c.folder_name()));
        for p in &set.parameters {
            out.push(',');
            if let Some(v) = c.values.get(&p.name) {
                out.push_str(&format_number(*v));
            }
        }
        if points {
            out.push(',');
            out.push_str(&csv_field(c.point.as_deref().unwrap_or("")));
        }
        out.push('\n');
    }
    out
}

type Preview = Result<Vec<StudyCase>, String>;

#[derive(Default)]
pub struct StudyMatrixEditor {
    /// UIX-37: the Study panel's search and advanced toggle (set by the screen each frame).
    pub options: crate::option_panel::PanelView,
    /// The project's study matrix (saved with it); `None` until a row is added.
    pub matrix: Option<StudyMatrix>,
    pub kind: MatrixKind,
    pub factor_rows: Vec<FactorRow>,
    pub case_rows: Vec<String>,
    /// FAA-10: each explicit case's envelope point label, parallel to `case_rows` (empty text
    /// for a case with none).
    pub case_labels: Vec<String>,
    /// FAA-10: the Envelope load cases form.
    pub envelope: crate::screens::study_envelope::EnvelopeForm,
    /// The Export button was pressed; the app asks where to save.
    pub export_request: bool,
    /// The last export's outcome: a success line or a problem with the next step.
    pub export_note: Option<Result<String, String>>,
    /// MIL-03 / MIL-07: the identity and marking the cases file carries; set before an export.
    pub stamp: crate::export_stamp::ExportStamp,
    /// PHY-29: why the app cannot run the study (no written case), set before each frame.
    pub run_block: Option<String>,
    /// The Run study button was pressed; the app makes the cases and queues them.
    pub run_request: bool,
    /// The study's copy is running: its progress (0 to 1) and line; Cancel was pressed.
    pub run_progress: Option<(f32, String)>,
    pub run_cancel: bool,
    /// The last run's outcome: a success line or a problem with the next step.
    pub run_note: Option<Result<String, String>>,
    cache: Option<(StudyMatrix, ParameterSet, Preview)>,
}

impl StudyMatrixEditor {
    /// Replaces the matrix (project load, undo) and rebuilds the rows from it.
    pub fn restore(&mut self, matrix: &Option<StudyMatrix>) {
        self.matrix = matrix.clone();
        self.export_note = None;
        self.factor_rows.clear();
        self.case_rows.clear();
        self.case_labels.clear();
        match matrix {
            Some(StudyMatrix::FullFactorial { factors })
            | Some(StudyMatrix::OneAtATime { factors }) => {
                self.kind = if matches!(matrix, Some(StudyMatrix::FullFactorial { .. })) {
                    MatrixKind::FullFactorial
                } else {
                    MatrixKind::OneAtATime
                };
                self.factor_rows = factors
                    .iter()
                    .map(|f| FactorRow {
                        parameter: f.parameter.clone(),
                        text: f
                            .values
                            .iter()
                            .map(|v| format_number(*v))
                            .collect::<Vec<_>>()
                            .join(", "),
                    })
                    .collect();
            }
            Some(StudyMatrix::Explicit { cases, labels }) => {
                self.kind = MatrixKind::Explicit;
                self.case_rows = cases.iter().map(case_text).collect();
                self.case_labels = (0..cases.len())
                    .map(|i| labels.get(i).cloned().unwrap_or_default())
                    .collect();
            }
            None => {}
        }
    }

    /// The matrix the rows describe, or the problem of the first row that cannot be read.
    /// `Ok(None)` for no rows.
    fn build(&self) -> Result<Option<StudyMatrix>, String> {
        match self.kind {
            MatrixKind::Explicit => {
                if self.case_rows.is_empty() {
                    return Ok(None);
                }
                let cases = self
                    .case_rows
                    .iter()
                    .map(|t| parse_case(t))
                    .collect::<Result<Vec<_>, _>>()?;
                // The labels count only when some case has one.
                let labels = if self.case_labels.iter().any(|l| !l.is_empty()) {
                    (0..cases.len())
                        .map(|i| self.case_labels.get(i).cloned().unwrap_or_default())
                        .collect()
                } else {
                    Vec::new()
                };
                Ok(Some(StudyMatrix::Explicit { cases, labels }))
            }
            kind => {
                if self.factor_rows.is_empty() {
                    return Ok(None);
                }
                let factors = self
                    .factor_rows
                    .iter()
                    .map(|r| {
                        if r.parameter.is_empty() {
                            return Err(ui_text::tr!(
                                "study_matrix.choose_the_parameter_this_factor_varies"
                            )
                            .to_string());
                        }
                        parse_values(&r.text).map(|v| Factor::new(&r.parameter, &v))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Some(if kind == MatrixKind::FullFactorial {
                    StudyMatrix::FullFactorial { factors }
                } else {
                    StudyMatrix::OneAtATime { factors }
                }))
            }
        }
    }

    /// Brings the matrix up to date with the rows. A row that cannot be read leaves the matrix as
    /// it was (the row shows its problem).
    pub fn sync(&mut self) {
        if let Ok(m) = self.build() {
            if m != self.matrix {
                self.matrix = m;
            }
        }
    }

    pub fn set_kind(&mut self, kind: MatrixKind) {
        self.kind = kind;
        self.sync();
    }

    /// Adds a factor row for the first parameter without an expression that no row uses yet.
    pub fn add_factor(&mut self, set: &ParameterSet) {
        let parameter = set
            .parameters
            .iter()
            .find(|p| {
                p.expression.is_none() && !self.factor_rows.iter().any(|r| r.parameter == p.name)
            })
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.factor_rows.push(FactorRow {
            parameter,
            text: String::new(),
        });
        self.sync();
    }

    pub fn remove_factor(&mut self, index: usize) {
        if index < self.factor_rows.len() {
            self.factor_rows.remove(index);
            self.sync();
        }
    }

    pub fn add_case(&mut self) {
        self.case_rows.push(String::new());
        self.case_labels.resize(self.case_rows.len(), String::new());
        self.sync();
    }

    pub fn remove_case(&mut self, index: usize) {
        if index < self.case_rows.len() {
            self.case_rows.remove(index);
            if index < self.case_labels.len() {
                self.case_labels.remove(index);
            }
            self.sync();
        }
    }

    /// FAA-10: replaces the explicit cases with the envelope's (rows and point labels).
    pub fn set_envelope_cases(&mut self, rows: &[BTreeMap<String, f64>], labels: Vec<String>) {
        self.kind = MatrixKind::Explicit;
        self.case_rows = rows.iter().map(case_text).collect();
        self.case_labels = labels;
        self.sync();
    }

    /// The cases of the matrix, worked out again only when the matrix or the parameters changed.
    pub fn preview(&mut self, set: &ParameterSet) -> Option<&Preview> {
        let matrix = self.matrix.as_ref()?;
        let stale = !matches!(&self.cache, Some((m, s, _)) if m == matrix && s == set);
        if stale {
            let result = matrix.cases(set);
            self.cache = Some((matrix.clone(), set.clone(), result));
        }
        self.cache.as_ref().map(|(_, _, r)| r)
    }

    /// Writes the preview table to `path` as CSV; the outcome is kept for display.
    pub fn export_csv_to(&mut self, set: &ParameterSet, path: &Path) {
        let note = match self.preview(set).cloned() {
            None => Err(ui_text::tr!("study_matrix.there_is_no_study_matrix_to").to_string()),
            Some(Err(e)) => Err(ui_text::tr!(
                "study_matrix.the_cases_cannot_be_exported_fix",
                e = e
            )),
            Some(Ok(cases)) => {
                let text = self.stamp.csv(&cases_csv(set, &cases));
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match project_store::atomic_write::atomic_write(path, text.as_bytes()) {
                    Ok(()) => Ok(ui_text::tr!(
                        "study_matrix.exported_to",
                        cases = cases_text(cases.len()),
                        name = name
                    )),
                    Err(e) => {
                        tracing::error!("study matrix: the cases file could not be written: {e}");
                        Err(ui_text::tr!(
                            "study_matrix.could_not_write_choose_a_folder",
                            name = name,
                            e = e
                        ))
                    }
                }
            }
        };
        self.export_note = Some(note);
    }

    pub fn render(&mut self, ui: &mut Ui, set: &ParameterSet) {
        let header =
            egui::CollapsingHeader::new(egui::RichText::new(HEADING).heading()).default_open(true);
        if let Some(header) =
            self.options
                .collapsing(crate::screens::study_parameters::PANEL, HEADING, header)
        {
            header.show_remembered(ui, "study_matrix/matrix", |ui| self.render_body(ui, set));
        }
    }

    fn render_body(&mut self, ui: &mut Ui, set: &ParameterSet) {
        let error = ui.visuals().error_fg_color;
        let mut new_kind = None;
        ui.horizontal(|ui| {
            let l = ui.label(ui_text::tr!("study_matrix.matrix_type"));
            egui::ComboBox::from_id_source("study_matrix_kind")
                .selected_text(self.kind.label())
                .show_ui(ui, |ui| {
                    let mut kind = self.kind;
                    for k in MatrixKind::ALL {
                        crate::widgets::selectable::selectable_value(ui, &mut kind, k, k.label())
                            .on_hover_text(crate::option_hints::matrix_kind(k));
                    }
                    if kind != self.kind {
                        new_kind = Some(kind);
                    }
                })
                .response
                .on_hover_text(ui_text::tr!("study_matrix.how_the_cases_are_chosen_every"))
                .labelled_by(l.id);
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "study.matrix_kind");
        });
        if let Some(kind) = new_kind {
            self.set_kind(kind);
        }
        if self.matrix.is_none() && self.factor_rows.is_empty() && self.case_rows.is_empty() {
            ui.label(EMPTY_TEXT);
        }
        if self.kind == MatrixKind::Explicit {
            if let Some((rows, labels)) = self.envelope.render(ui, set, &self.options) {
                self.set_envelope_cases(&rows, labels);
            }
            self.render_case_rows(ui, error);
        } else {
            self.render_factor_rows(ui, set, error);
        }
        self.sync();
        ui.separator();
        self.render_preview(ui, set, error);
    }

    fn render_factor_rows(&mut self, ui: &mut Ui, set: &ParameterSet, error: egui::Color32) {
        let mut remove = None;
        for (i, row) in self.factor_rows.iter_mut().enumerate() {
            let n = i + 1;
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(ui_text::tr!("study_matrix.factor_parameter", n = n));
                egui::ComboBox::from_id_source(("study_matrix_factor_parameter", i))
                    .selected_text(if row.parameter.is_empty() {
                        ui_text::tr!("study_matrix.choose")
                    } else {
                        row.parameter.as_str()
                    })
                    .show_ui(ui, |ui| {
                        for p in set.parameters.iter().filter(|p| p.expression.is_none()) {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut row.parameter,
                                p.name.clone(),
                                p.name.clone(),
                            )
                            .on_hover_text(ui_text::tr!(
                                "study_matrix.vary_the_parameter",
                                p = p.name
                            ));
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "study_matrix.the_parameter_this_factor_varies"
                    ))
                    .labelled_by(l.id);
                let l = ui.label(ui_text::tr!("study_matrix.factor_values", n = n));
                ui.add(
                    egui::TextEdit::singleline(&mut row.text)
                        .desired_width(200.0)
                        .hint_text(ui_text::tr!("study_matrix.n_0_4_8_or_2_10")),
                )
                .on_hover_text(ui_text::tr!("study_matrix.the_values_this_factor_takes_a"))
                .labelled_by(l.id);
                if ui
                    .button(ui_text::tr!("study_matrix.remove"))
                    .on_hover_text(ui_text::tr!("study_matrix.remove_factor", n = n))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
            let problem = if row.parameter.is_empty() {
                Some(
                    ui_text::tr!("study_matrix.choose_the_parameter_this_factor_varies")
                        .to_string(),
                )
            } else {
                parse_values(&row.text).err()
            };
            if let Some(p) = problem {
                ui.colored_label(error, ui_text::tr!("study_matrix.factor", n = n, p = p));
            }
        }
        if let Some(i) = remove {
            self.remove_factor(i);
        }
        if ui
            .button(ADD_FACTOR_LABEL)
            .on_hover_text(ui_text::tr!(
                "study_matrix.add_another_parameter_to_vary_the"
            ))
            .clicked()
        {
            self.add_factor(set);
        }
    }

    fn render_case_rows(&mut self, ui: &mut Ui, error: egui::Color32) {
        let mut remove = None;
        for (i, text) in self.case_rows.iter_mut().enumerate() {
            let n = i + 1;
            ui.horizontal_wrapped(|ui| {
                let point = self.case_labels.get(i).filter(|l| !l.is_empty());
                let l = ui.label(match point {
                    Some(point) => ui_text::tr!("study_matrix.case_settings", n = n, point = point),
                    None => ui_text::tr!("study_matrix.case_settings_2", n = n),
                });
                ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width(300.0)
                        // not-ui-text: parameter syntax example
                        .hint_text("alpha = 4, flap = 20"),
                )
                .on_hover_text(ui_text::tr!("study_matrix.this_case_s_parameter_values_as"))
                .labelled_by(l.id);
                if ui
                    .button(ui_text::tr!("study_matrix.remove"))
                    .on_hover_text(ui_text::tr!("study_matrix.remove_case", n = n))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
            if let Err(p) = parse_case(text) {
                ui.colored_label(error, ui_text::tr!("study_matrix.case", n = n, p = p));
            }
        }
        if let Some(i) = remove {
            self.remove_case(i);
        }
        if ui
            .button(ADD_CASE_LABEL)
            .on_hover_text(ui_text::tr!("study_matrix.add_one_more_case_with_its"))
            .clicked()
        {
            self.add_case();
        }
    }

    fn render_preview(&mut self, ui: &mut Ui, set: &ParameterSet, error: egui::Color32) {
        let mut export = false;
        let mut run = false;
        let mut cancel = false;
        let app_block = self.run_block.clone();
        let progress = self.run_progress.clone();
        match self.preview(set) {
            None => {}
            Some(Err(e)) => {
                ui.colored_label(error, e.as_str());
            }
            Some(Ok(cases)) => {
                ui.horizontal(|ui| {
                    ui.strong(cases_text(cases.len()));
                    export = ui
                        .button(EXPORT_LABEL)
                        .on_hover_text(ui_text::tr!("study_matrix.save_the_case_list_as_a"))
                        .clicked();
                });
                egui::ScrollArea::both()
                    .id_source("study_matrix_preview")
                    .max_height(260.0)
                    // Near the bottom of a scrolled page the space left is tiny, and
                    // egui would squeeze the table to 64 px (one row); keep its height.
                    .min_scrolled_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new("study_matrix_preview_grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for h in [
                                    ui_text::tr!("study_matrix.case_2"),
                                    ui_text::tr!("study_matrix.folder"),
                                    ui_text::tr!("study_matrix.settings"),
                                ] {
                                    ui.strong(h);
                                }
                                for p in &set.parameters {
                                    ui.strong(&p.name);
                                }
                                ui.end_row();
                                for c in cases.iter().take(PREVIEW_CAP) {
                                    ui.label(c.number.to_string());
                                    ui.label(c.folder_name());
                                    ui.label(c.label());
                                    for p in &set.parameters {
                                        ui.label(
                                            c.values
                                                .get(&p.name)
                                                .map_or(String::new(), |v| format_number(*v)),
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                if cases.len() > PREVIEW_CAP {
                    ui.label(ui_text::tr!(
                        "study_matrix.and_more",
                        cases = cases.len() - PREVIEW_CAP
                    ));
                }
                // PHY-29 / PHY-31: Run study makes a case folder per case and queues them.
                let blocker = if progress.is_some() {
                    Some(ui_text::tr!("study_matrix.the_study_s_cases_are_being").to_string())
                } else {
                    app_block
                        .clone()
                        .or_else(|| crate::study_run::parameter_blocker(set, cases))
                };
                ui.horizontal(|ui| {
                    let mut button =
                        tool_button::with_icon(ui, Icon::Run, RUN_LABEL.get(), None, |ui, text| {
                            crate::widgets::skippable::add_enabled_skippable(
                                ui,
                                blocker.is_none(),
                                egui::Button::new(text),
                            )
                        });
                    if let Some(reason) = &blocker {
                        button = button.on_disabled_hover_text(reason.as_str());
                    }
                    run = button.clicked();
                });
                if progress.is_none() {
                    if let Some(reason) = &blocker {
                        ui.label(ui_text::tr!(
                            "study_matrix.is_not_available",
                            RUN_LABEL = RUN_LABEL,
                            reason = reason
                        ));
                    }
                }
                if let Some((fraction, line)) = &progress {
                    ui.add(
                        egui::ProgressBar::new(*fraction)
                            .show_percentage()
                            .text(line.as_str()),
                    );
                    cancel = ui
                        .button(CANCEL_LABEL)
                        .on_hover_text(ui_text::tr!("study_matrix.escape"))
                        .clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Escape));
                }
            }
        }
        if export {
            self.export_request = true;
        }
        if run {
            self.run_request = true;
        }
        if cancel {
            self.run_cancel = true;
        }
        match &self.run_note {
            Some(Ok(s)) => {
                ui.label(s.as_str());
            }
            Some(Err(e)) => {
                ui.colored_label(error, e.as_str());
            }
            None => {}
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use study::{Parameter, ParameterKind};

    fn set() -> ParameterSet {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("alpha", ParameterKind::Alpha, 0.0))
            .unwrap();
        set.add(Parameter::new("flap", ParameterKind::Flap, 0.0))
            .unwrap();
        set
    }

    /// PHY-28: the cases table as CSV has the header case, folder and the parameter names, one
    /// line per case, and plain numbers.
    #[test]
    fn test_phy_28_cases_csv_has_header_folder_and_plain_numbers() {
        let set = set();
        let matrix = StudyMatrix::FullFactorial {
            factors: vec![
                Factor::new("alpha", &[0.0, 4.5]),
                Factor::new("flap", &[0.0, 20.0]),
            ],
        };
        let cases = matrix.cases(&set).unwrap();
        let csv = cases_csv(&set, &cases);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "case,folder,alpha,flap");
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[1], "1,case-001,0,0");
        assert_eq!(lines[2], "2,case-002,0,20");
        assert_eq!(lines[4], "4,case-004,4.5,20");
    }

    /// PHY-28: a values text is a list or first:last:count; a bad one names the fix.
    #[test]
    fn test_phy_28_values_text_parses_lists_and_ranges() {
        assert_eq!(parse_values("0, 4, 8").unwrap(), vec![0.0, 4.0, 8.0]);
        assert_eq!(parse_values("-2:10:7").unwrap().len(), 7);
        assert_eq!(*parse_values("-2:10:7").unwrap().last().unwrap(), 10.0);
        assert!(parse_values("0, x")
            .unwrap_err()
            .contains("'x' is not a number"));
        assert!(parse_values("1:2")
            .unwrap_err()
            .contains("first:last:count"));
        assert!(parse_values("").unwrap_err().contains("no values"));
        assert!(parse_values("1:2:1").unwrap_err().contains("count"));
        let case = parse_case("alpha = 4, flap = 20").unwrap();
        assert_eq!(case["flap"], 20.0);
        assert!(parse_case("alpha 4").unwrap_err().contains("no '='"));
        assert!(parse_case("").unwrap().is_empty());
    }
    /// FAA-10: Make load cases fills the editor's rows and point labels; the matrix keeps the
    /// labels, they survive a restore (undo, reopen), and the cases CSV has a point column.
    #[test]
    fn test_faa_10_envelope_cases_keep_their_point_labels() {
        use study::{Parameter, ParameterKind};
        let mut set = ParameterSet::default();
        let mut mach = Parameter::new("M", ParameterKind::Mach, 0.3);
        mach.max = 1.0;
        set.add(mach).unwrap();
        set.add(Parameter::new("h", ParameterKind::Altitude, 0.0))
            .unwrap();
        let mut editor = StudyMatrixEditor::default();
        editor.envelope.v_a = "90".into();
        editor.envelope.v_c = "130".into();
        editor.envelope.v_d = "160".into();
        editor.envelope.gust = "C 130 0.8".into();
        editor.envelope.altitudes = "0, 9000".into();
        let (rows, labels) = editor.envelope.make(&set).unwrap();
        editor.set_envelope_cases(&rows, labels);
        let cases = editor.preview(&set).unwrap().clone().unwrap();
        assert_eq!(cases.len(), 12);
        assert_eq!(cases[0].point.as_deref(), Some("A at 0 m, n = 2.5"));
        let saved = editor.matrix.clone();
        let mut again = StudyMatrixEditor::default();
        again.restore(&saved);
        assert_eq!(again.case_labels, editor.case_labels);
        assert_eq!(again.matrix, saved);
        // Removing a case takes its label with it.
        again.remove_case(0);
        assert_eq!(again.case_labels.len(), 11);
        assert_eq!(again.case_labels[0], "D at 0 m, n = 2.5");
        let csv = cases_csv(&set, &cases);
        assert!(csv.lines().next().unwrap().ends_with(",point"));
        assert!(csv.contains(",\"A at 0 m, n = 2.5\""), "{csv}");
    }
}
