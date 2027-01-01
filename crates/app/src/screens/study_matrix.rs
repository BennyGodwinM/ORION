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
pub const HEADING: &str = "Study matrix";
/// What the section shows while there is no matrix.
pub const EMPTY_TEXT: &str =
    "No study matrix yet. Choose a type and add a factor or a case below to plan a study.";
pub const ADD_FACTOR_LABEL: &str = "Add factor";
pub const ADD_CASE_LABEL: &str = "Add case";
pub const EXPORT_LABEL: &str = "Export cases (CSV)…";
pub const RUN_LABEL: &str = crate::study_run::RUN_LABEL;
pub const CANCEL_LABEL: &str = "Cancel study copy";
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
            MatrixKind::FullFactorial => "Full factorial",
            MatrixKind::OneAtATime => "One factor at a time",
            MatrixKind::Explicit => "Explicit list of cases",
        }
    }
}

/// One factor row as typed: the parameter it varies and its values text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactorRow {
    pub parameter: String,
    pub text: String,
}

const VALUES_HINT: &str = "Enter comma-separated numbers such as 0, 4, 8, or first:last:count \
                           such as -2:10:7.";

/// The values of a factor from its text: `0, 4, 8` or `first:last:count` (evenly spaced, the
/// ends exact, at least 2 values).
pub fn parse_values(text: &str) -> Result<Vec<f64>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("This factor has no values. {VALUES_HINT}"));
    }
    let number = |item: &str| {
        item.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("'{}' is not a number. {VALUES_HINT}", item.trim()))
    };
    if text.contains(':') {
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() != 3 {
            return Err(format!(
                "A range needs exactly first:last:count. {VALUES_HINT}"
            ));
        }
        let (first, last) = (number(parts[0])?, number(parts[1])?);
        let count = parts[2]
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (2..=MAX_CASES).contains(n))
            .ok_or_else(|| {
                format!(
                    "'{}' is not a valid count. Use a whole number from 2 to {MAX_CASES} after \
                     the second colon.",
                    parts[2].trim()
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
            return Err(format!(
                "'{}' has no '='. Write each setting as name = value, for example alpha = 4, \
                 flap = 20.",
                part.trim()
            ));
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(
                "A setting has no parameter name. Write name = value, for example \
                        alpha = 4."
                    .to_string(),
            );
        }
        let value = value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| {
                format!(
                    "'{}' is not a number. Write the value of {name} as a number, for example \
                     {name} = 4.",
                    value.trim()
                )
            })?;
        if out.insert(name.to_string(), value).is_some() {
            return Err(format!(
                "{name} is set twice in this case. Set each parameter once."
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
        "1 case".to_string()
    } else {
        format!("{n} cases")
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
                            return Err("Choose the parameter this factor varies.".to_string());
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
            None => {
                Err("There is no study matrix to export. Add a factor or a case first.".to_string())
            }
            Some(Err(e)) => Err(format!(
                "The cases cannot be exported: {e} Fix the study matrix, then export again."
            )),
            Some(Ok(cases)) => {
                let text = self.stamp.csv(&cases_csv(set, &cases));
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match project_store::atomic_write::atomic_write(path, text.as_bytes()) {
                    Ok(()) => Ok(format!("Exported {} to {name}.", cases_text(cases.len()))),
                    Err(e) => {
                        tracing::error!("study matrix: the cases file could not be written: {e}");
                        Err(format!(
                            "Could not write {name} ({e}). Choose a folder you can write to, \
                             then export again."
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
            let l = ui.label("Matrix type");
            egui::ComboBox::from_id_source("study_matrix_kind")
                .selected_text(self.kind.label())
                .show_ui(ui, |ui| {
                    let mut kind = self.kind;
                    for k in MatrixKind::ALL {
                        crate::widgets::selectable::selectable_value(ui, &mut kind, k, k.label()).on_hover_text(crate::option_hints::matrix_kind(k));
                    }
                    if kind != self.kind {
                        new_kind = Some(kind);
                    }
                })
                .response
.on_hover_text("How the cases are chosen: every combination of factors (full factorial), or a list of cases")
                .labelled_by(l.id);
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
                let l = ui.label(format!("Factor {n} parameter"));
                egui::ComboBox::from_id_source(("study_matrix_factor_parameter", i))
                    .selected_text(if row.parameter.is_empty() {
                        "Choose…"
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
                            .on_hover_text(format!("Vary the parameter {}", p.name));
                        }
                    })
                    .response
                    .on_hover_text("The parameter this factor varies")
                    .labelled_by(l.id);
                let l = ui.label(format!("Factor {n} values"));
                ui.add(
                    egui::TextEdit::singleline(&mut row.text)
                        .desired_width(200.0)
                        .hint_text("0, 4, 8 or -2:10:7"),
                )
                .on_hover_text("The values this factor takes: a list (0, 4, 8) or start:stop:count")
                .labelled_by(l.id);
                if ui
                    .button("Remove")
                    .on_hover_text(format!("Remove factor {n}"))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
            let problem = if row.parameter.is_empty() {
                Some("Choose the parameter this factor varies.".to_string())
            } else {
                parse_values(&row.text).err()
            };
            if let Some(p) = problem {
                ui.colored_label(error, format!("Factor {n}: {p}"));
            }
        }
        if let Some(i) = remove {
            self.remove_factor(i);
        }
        if ui
            .button(ADD_FACTOR_LABEL)
            .on_hover_text("Add another parameter to vary; the cases are every combination")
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
                    Some(point) => format!("Case {n} ({point}) settings"),
                    None => format!("Case {n} settings"),
                });
                ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width(300.0)
                        .hint_text("alpha = 4, flap = 20"),
                )
                .on_hover_text("This case's parameter values, as name = value pairs")
                .labelled_by(l.id);
                if ui
                    .button("Remove")
                    .on_hover_text(format!("Remove case {n}"))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
            if let Err(p) = parse_case(text) {
                ui.colored_label(error, format!("Case {n}: {p}"));
            }
        }
        if let Some(i) = remove {
            self.remove_case(i);
        }
        if ui
            .button(ADD_CASE_LABEL)
            .on_hover_text("Add one more case with its own parameter values")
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
                        .on_hover_text("Save the case list as a CSV file")
                        .clicked();
                });
                egui::ScrollArea::both()
                    .id_source("study_matrix_preview")
                    .max_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new("study_matrix_preview_grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for h in ["Case", "Folder", "Settings"] {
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
                    ui.label(format!("… and {} more", cases.len() - PREVIEW_CAP));
                }
                // PHY-29 / PHY-31: Run study makes a case folder per case and queues them.
                let blocker = if progress.is_some() {
                    Some("The study's cases are being copied. Wait for it to finish.".to_string())
                } else {
                    app_block
                        .clone()
                        .or_else(|| crate::study_run::parameter_blocker(set, cases))
                };
                ui.horizontal(|ui| {
                    let mut button =
                        tool_button::with_icon(ui, Icon::Run, RUN_LABEL, None, |ui, text| {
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
                        ui.label(format!("{RUN_LABEL} is not available: {reason}"));
                    }
                }
                if let Some((fraction, line)) = &progress {
                    ui.add(
                        egui::ProgressBar::new(*fraction)
                            .show_percentage()
                            .text(line.as_str()),
                    );
                    cancel = ui.button(CANCEL_LABEL).on_hover_text("Escape").clicked()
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
