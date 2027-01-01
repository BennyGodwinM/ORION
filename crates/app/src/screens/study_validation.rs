//! FAA-02: the "Validation ranges" part of the Study results section. It records the conditions
//! each validation comparison covers (Mach number, Reynolds number, angle of attack, sideslip,
//! configuration), saved with the project in `<project name>.validation.json`, and marks every
//! study case whose conditions are outside every range of the same configuration as
//! extrapolated, naming the parameter that is outside (`numerical_trust::validation_range`).

use crate::study_results::StudyResults;
use crate::widgets::group::GroupExt;
use egui::Ui;
use numerical_trust::validation_range::{
    assess, parse_bound, range_from_columns, Condition, Conditions, ValidationRange, Verdict,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use study::{ParameterKind, ParameterSet};

// not-ui-text: section name, matched with options.csv
pub const HEADING: &str = "Validation ranges";
pub const ADD_LABEL: ui_text::Text = ui_text::text!("study_validation.add_label");
pub const FILL_LABEL: ui_text::Text = ui_text::text!("study_validation.fill_label");
pub const EMPTY_TEXT: ui_text::Text = ui_text::text!("study_validation.empty_text");
/// The column the results table gets once a range is recorded.
pub const COLUMN: ui_text::Text = ui_text::text!("study_validation.column");

/// What is saved: the study's configuration and the ranges.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ValidationFile {
    pub configuration: String,
    pub ranges: Vec<ValidationRange>,
}

/// The add-a-range form's fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RangeForm {
    pub name: String,
    pub configuration: String,
    pub mach: String,
    pub reynolds: String,
    pub alpha: String,
    pub beta: String,
}

#[derive(Default)]
pub struct ValidationPanel {
    pub file: ValidationFile,
    /// Each case folder's conditions, from its parameters (set when the results are read).
    pub conditions: BTreeMap<String, Conditions>,
    pub form: RangeForm,
    pub note: Option<Result<String, String>>,
    /// The file changed since the last save; the app saves it.
    pub changed: bool,
    loaded_from: Option<PathBuf>,
}

/// The conditions of one case: its Mach number and Reynolds number from the speed (a velocity
/// parameter, or Mach at the altitude's speed of sound), the altitude's standard atmosphere and
/// the case's reference length `l_ref_m`; alpha and beta from the parameters bound to them.
pub fn case_conditions(
    set: &ParameterSet,
    values: &BTreeMap<String, f64>,
    l_ref_m: Option<f64>,
) -> Conditions {
    let has = |kind: ParameterKind| set.parameters.iter().any(|p| p.kind == kind);
    let mut c = Conditions::default();
    let Ok(bound) = study::bindings::bound_settings(set, values) else {
        return c;
    };
    if has(ParameterKind::Alpha) {
        c.alpha_deg = Some(bound.alpha_deg);
    }
    if has(ParameterKind::Beta) {
        c.beta_deg = Some(bound.beta_deg);
    }
    let altitude = set
        .parameters
        .iter()
        .find(|p| p.kind == ParameterKind::Altitude)
        .and_then(|p| values.get(&p.name).copied())
        .unwrap_or(0.0);
    if let (Some(speed), Ok(air)) = (
        bound.speed_mps,
        case_writer::atmosphere::standard_atmosphere(altitude),
    ) {
        c.mach = Some(speed / air.speed_of_sound_mps);
        c.reynolds = l_ref_m.map(|l| air.density_kg_m3 * speed * l / air.dynamic_viscosity_pa_s);
    }
    c
}

impl ValidationPanel {
    /// Reads the file at `path` once per path (a missing or unreadable file is an empty record).
    pub fn ensure_loaded(&mut self, path: &Path) {
        if self.loaded_from.as_deref() == Some(path) {
            return;
        }
        self.loaded_from = Some(path.to_path_buf());
        self.file = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        self.changed = false;
    }

    /// Writes the file to `path` when it changed, with a note on a failure.
    pub fn save_if_changed(&mut self, path: &Path) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = serde_json::to_string_pretty(&self.file).unwrap_or_default();
        if let Err(e) = project_store::atomic_write::atomic_write(path, text.as_bytes()) {
            self.note = Some(Err(ui_text::tr!(
                "study_validation.could_not_save_check_the_project",
                name = name,
                e = e
            )));
        }
    }

    /// Works out each case's conditions (reads each case's reference length).
    pub fn set_conditions(&mut self, r: &StudyResults, set: &ParameterSet, dir: &Path) {
        self.conditions = r
            .cases
            .iter()
            .map(|c| {
                let l_ref = run_control::polar::read_references(&dir.join(&c.folder))
                    .ok()
                    .map(|r| r.l_ref_m);
                (c.folder.clone(), case_conditions(set, &c.parameters, l_ref))
            })
            .collect();
    }

    /// The check of one case against the recorded ranges; `None` when no range is recorded.
    pub fn verdict(&self, folder: &str) -> Option<Verdict> {
        if self.file.ranges.is_empty() {
            return None;
        }
        let mut c = self.conditions.get(folder)?.clone();
        c.configuration = self.file.configuration.clone();
        Some(assess(&self.file.ranges, &c))
    }

    /// Builds the range the form describes and adds it.
    pub fn add_from_form(&mut self) {
        let f = self.form.clone();
        let build = || -> Result<ValidationRange, String> {
            if f.name.trim().is_empty() {
                return Err(ui_text::tr!("study_validation.the_range_has_no_name_name").to_string());
            }
            let mut range = ValidationRange {
                name: f.name.trim().to_string(),
                configuration: f.configuration.trim().to_string(),
                ..Default::default()
            };
            for (c, text) in [
                (Condition::Mach, &f.mach),
                (Condition::Reynolds, &f.reynolds),
                (Condition::Alpha, &f.alpha),
                (Condition::Beta, &f.beta),
            ] {
                range.set_bound(c, parse_bound(c.label(), text)?);
            }
            if Condition::ALL.iter().all(|c| range.bound(*c).is_none()) {
                return Err(
                    ui_text::tr!("study_validation.the_range_records_no_condition_enter")
                        .to_string(),
                );
            }
            Ok(range)
        };
        match build() {
            Ok(range) => {
                self.note = Some(Ok(ui_text::tr!(
                    "study_validation.added_the_range",
                    range = range.name
                )));
                self.file.ranges.push(range);
                self.form = RangeForm::default();
                self.changed = true;
            }
            Err(e) => self.note = Some(Err(e)),
        }
    }

    /// Fills the form from the loaded measured data's columns (alpha, beta, Mach, Re).
    pub fn fill_from_measured(&mut self, table: &crate::measured_data::MeasuredTable) {
        let range = range_from_columns(
            &table.file_name,
            &self.file.configuration,
            &table.columns,
            &table.rows,
        );
        let text = |c| {
            range
                .bound(c)
                .map(|(lo, hi)| format!("{lo}, {hi}"))
                .unwrap_or_default()
        };
        self.form = RangeForm {
            name: table.file_name.clone(),
            configuration: self.file.configuration.clone(),
            mach: text(Condition::Mach),
            reynolds: text(Condition::Reynolds),
            alpha: text(Condition::Alpha),
            beta: text(Condition::Beta),
        };
        self.note = Some(Ok(ui_text::tr!(
            "study_validation.filled_the_form_from_the_measured"
        )
        .to_string()));
    }

    /// How many cases are extrapolated, and how many were checked.
    pub fn extrapolated_count(&self, r: &StudyResults) -> (usize, usize) {
        let verdicts: Vec<Verdict> = r
            .cases
            .iter()
            .filter_map(|c| self.verdict(&c.folder))
            .collect();
        (
            verdicts.iter().filter(|v| v.is_extrapolated()).count(),
            verdicts.len(),
        )
    }

    pub fn render(
        &mut self,
        ui: &mut Ui,
        r: &StudyResults,
        measured: Option<&crate::measured_data::MeasuredTable>,
        view: &crate::option_panel::PanelView,
    ) {
        let error = ui.visuals().error_fg_color;
        let header = egui::CollapsingHeader::new(HEADING).default_open(false);
        let Some(header) =
            view.collapsing(crate::screens::study_parameters::PANEL, HEADING, header)
        else {
            return;
        };
        header.show_remembered(ui, "study_validation/study_validation", |ui| {
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(ui_text::tr!("study_validation.study_configuration"));
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.file.configuration)
                            .desired_width(160.0)
                            .hint_text(ui_text::tr!("study_validation.clean_wing")),
                    )
                    .on_hover_text(ui_text::tr!(
                        "study_validation.the_configuration_these_measured_ranges"
                    ))
                    .labelled_by(l.id);
                if edit.changed() {
                    self.changed = true;
                }
            });
            if self.file.ranges.is_empty() {
                ui.label(EMPTY_TEXT);
            } else {
                let (extrapolated, checked) = self.extrapolated_count(r);
                ui.strong(ui_text::tr!(
                    "study_validation.of_extrapolated",
                    extrapolated = extrapolated,
                    checked = crate::screens::study_matrix::cases_text(checked)
                ));
            }
            let mut remove = None;
            for (i, range) in self.file.ranges.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{} ({}): {}",
                        range.name,
                        if range.configuration.trim().is_empty() {
                            ui_text::tr!("study_validation.no_configuration")
                        } else {
                            range.configuration.as_str()
                        },
                        range.describe()
                    ));
                    if ui
                        .button(ui_text::tr!("study_validation.remove"))
                        .on_hover_text(ui_text::tr!(
                            "study_validation.remove_the_range",
                            range = range.name
                        ))
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                self.file.ranges.remove(i);
                self.changed = true;
            }
            ui.separator();
            let field = |ui: &mut Ui, label: &str, text: &mut String, hint: &str, w: f32| {
                let l = ui.label(label);
                ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width(w)
                        .hint_text(hint),
                )
                .on_hover_text(ui_text::tr!(
                    "study_validation.typed_as_a_range_low_then",
                    label = label,
                    hint = hint
                ))
                .labelled_by(l.id);
            };
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("study_validation.range_name"),
                    &mut self.form.name,
                    ui_text::tr!("study_validation.tunnel_run_3"),
                    140.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_validation.range_configuration"),
                    &mut self.form.configuration,
                    ui_text::tr!("study_validation.clean_wing"),
                    120.0,
                );
            });
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("study_validation.mach_number"),
                    &mut self.form.mach,
                    "0.2, 0.6",
                    80.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_validation.reynolds_number"),
                    &mut self.form.reynolds,
                    "2e6, 6e6",
                    90.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_validation.angle_of_attack"),
                    &mut self.form.alpha,
                    "-4, 12",
                    70.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_validation.sideslip"),
                    &mut self.form.beta,
                    "0, 0",
                    60.0,
                );
            });
            ui.horizontal(|ui| {
                if ui
                    .button(ADD_LABEL)
                    .on_hover_text(ui_text::tr!(
                        "study_validation.add_this_measured_range_to_the"
                    ))
                    .clicked()
                {
                    self.add_from_form();
                }
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "study.validation");
                if let Some(table) = measured {
                    if ui
                        .button(FILL_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "study_validation.take_the_conditions_from_the_loaded"
                        ))
                        .clicked()
                    {
                        self.fill_from_measured(table);
                    }
                }
            });
            match &self.note {
                Some(Ok(s)) => {
                    ui.label(s.as_str());
                }
                Some(Err(e)) => {
                    ui.colored_label(error, e.as_str());
                }
                None => {}
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use study::Parameter;

    fn set() -> ParameterSet {
        let mut set = ParameterSet::default();
        let mut mach = Parameter::new("M", ParameterKind::Mach, 0.3);
        mach.max = 1.0;
        set.add(mach).unwrap();
        set.add(Parameter::new("alpha", ParameterKind::Alpha, 0.0))
            .unwrap();
        set
    }

    fn results(machs: &[f64]) -> StudyResults {
        use crate::study_results::{CaseResult, Coefficients};
        let mut r = StudyResults {
            parameter_names: vec!["M".into(), "alpha".into()],
            coefficient_names: vec!["Cl".into()],
            ..Default::default()
        };
        for (i, m) in machs.iter().enumerate() {
            r.cases.push(CaseResult {
                folder: format!("case-{:03}", i + 1),
                label: format!("M = {m}"),
                parameters: BTreeMap::from([("M".into(), *m), ("alpha".into(), 2.0)]),
                outcome: Ok(Coefficients {
                    file_name: "coefficient.dat".into(),
                    time: "100".into(),
                    values: vec![("Cl".into(), "0.3".into(), 0.3)],
                }),
                case_setup: None,
            });
        }
        r
    }

    /// FAA-02: with a validation set over Mach 0.2 to 0.6 recorded through the panel, the case
    /// at Mach 0.5 is within and the case at Mach 0.8 is extrapolated with Mach as the
    /// parameter outside; the record is saved and read back.
    #[test]
    fn test_faa_02_panel_marks_mach_0_8_extrapolated_and_saves_the_ranges() {
        let tmp = crate::study_results::TestDir::new();
        let r = results(&[0.5, 0.8]);
        let mut panel = ValidationPanel::default();
        panel.file.configuration = "clean wing".into();
        assert_eq!(panel.verdict("case-001"), None, "no range, no mark");
        panel.form = RangeForm {
            name: "tunnel run 3".into(),
            configuration: "clean wing".into(),
            mach: "0.2, 0.6".into(),
            ..Default::default()
        };
        panel.add_from_form();
        assert!(matches!(panel.note, Some(Ok(_))), "{:?}", panel.note);
        panel.set_conditions(&r, &set(), tmp.path());
        let inside = panel.verdict("case-001").unwrap();
        assert!(!inside.is_extrapolated(), "{inside:?}");
        let outside = panel.verdict("case-002").unwrap();
        assert_eq!(outside.mark(), "extrapolated: Mach number outside");
        assert_eq!(panel.extrapolated_count(&r), (1, 2));
        let path = tmp.path().join("p.validation.json");
        panel.save_if_changed(&path);
        let mut again = ValidationPanel::default();
        again.ensure_loaded(&path);
        assert_eq!(again.file, panel.file);
        assert!(!again.changed);
    }

    /// FAA-02: the range form refuses an empty name, a bad bound and a range with no condition,
    /// each naming the fix; a Mach number from a velocity parameter works out the same way.
    #[test]
    fn test_faa_02_panel_errors_and_conditions_from_a_velocity() {
        let mut panel = ValidationPanel::default();
        panel.add_from_form();
        assert!(matches!(&panel.note, Some(Err(e)) if e.contains("no name")));
        panel.form.name = "run".into();
        panel.add_from_form();
        assert!(matches!(&panel.note, Some(Err(e)) if e.contains("records no condition")));
        panel.form.mach = "0.6, 0.2".into();
        panel.add_from_form();
        assert!(matches!(&panel.note, Some(Err(e)) if e.contains("lowest value first")));
        assert!(panel.file.ranges.is_empty() && !panel.changed);

        let mut set = ParameterSet::default();
        set.add(Parameter::new("V", ParameterKind::Velocity, 100.0))
            .unwrap();
        let values = BTreeMap::from([("V".to_string(), 102.0588)]);
        // Sea level: a = 340.294 m/s, so 102.0588 m/s is Mach 0.29992; rho 1.225 and mu 1.7894e-5
        // with a 1 m reference length give Re = 1.225 * 102.0588 / 1.7894e-5 = 6.987e6.
        let c = case_conditions(&set, &values, Some(1.0));
        assert!((c.mach.unwrap() - 0.29992).abs() < 1e-4, "{:?}", c.mach);
        assert!(
            (c.reynolds.unwrap() - 6.987e6).abs() < 2e4,
            "{:?}",
            c.reynolds
        );
        assert_eq!(c.alpha_deg, None, "no alpha parameter, no alpha");
    }

    /// The panel and the check draw in their states without panicking.
    #[test]
    fn test_faa_02_panel_renders() {
        let ctx = egui::Context::default();
        let r = results(&[0.5]);
        let mut panel = ValidationPanel::default();
        let draw = |panel: &mut ValidationPanel| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| panel.render(ui, &r, None, &Default::default()));
            });
        };
        draw(&mut panel);
        panel.file.ranges.push(ValidationRange {
            name: "run".into(),
            mach: Some((0.2, 0.6)),
            ..Default::default()
        });
        draw(&mut panel);
    }
}
