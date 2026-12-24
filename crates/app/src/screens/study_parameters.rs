//! PHY-24 / PHY-27: the study parameters (flow conditions, angles, control surface deflections,
//! each with a unit and a valid range, optionally set by an expression over the others), shown
//! as a collapsible "Parameters" section on the Case Setup tab. The parameters themselves are
//! part of the project state (`ProjectState::parameters`); this holds only what is being typed
//! and the problems found.

use crate::widgets::group::GroupExt;
use egui::{DragValue, Ui};
use std::collections::BTreeMap;
use study::{check_one, Parameter, ParameterKind, ParameterSet};

/// The section's heading.
pub const HEADING: &str = "Parameters";
/// UIX-37: the panel name the Study sections are listed under in options.csv.
pub const PANEL: &str = "Study";
/// What the table shows while there are none.
pub const EMPTY_TEXT: &str = "No parameters yet. Add one below to vary it in a study.";
/// The Add row's button.
pub const ADD_LABEL: &str = "Add parameter";

/// The Add row's fields as typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub name: String,
    pub kind: ParameterKind,
    pub value: String,
    pub expression: String,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            name: String::new(),
            kind: ParameterKind::Alpha,
            value: "0".to_string(),
            expression: String::new(),
        }
    }
}

#[derive(Default)]
pub struct StudyParameters {
    /// The project's parameters (saved with it).
    pub set: ParameterSet,
    pub draft: Draft,
    /// The Add row's problem, shown beside its fields.
    pub add_error: Option<String>,
    /// A row's problem (an edit refused, a removal refused), by parameter name.
    pub row_errors: BTreeMap<String, String>,
    focus_name: bool,
    /// PHY-25: the geometry's patch names, offered as a control surface's surface.
    pub patches: Vec<String>,
    /// PHY-25: the project's length unit, which the hinge point is shown and typed in (it is
    /// kept in metres). `None` (no project) shows metres.
    pub length_unit: Option<case_writer::units::LengthUnit>,
    /// PHY-28: the study matrix section under this one.
    pub matrix: crate::screens::study_matrix::StudyMatrixEditor,
    /// UIX-37: the Study panel's search box and advanced toggle (the master copy; the screen
    /// hands copies to the matrix and results sections each frame).
    pub options_view: crate::option_panel::PanelView,
}

impl StudyParameters {
    /// Replaces the parameters (project load, undo) and drops the problems shown for the old ones.
    pub fn restore(&mut self, set: &ParameterSet, matrix: &Option<study::StudyMatrix>) {
        self.set = set.clone();
        self.matrix.restore(matrix);
        self.add_error = None;
        self.row_errors.clear();
    }

    /// The Add button: checks and adds the drafted parameter. On a problem nothing is added,
    /// the problem is kept for display and focus returns to the name field.
    pub fn add_draft(&mut self) {
        let d = self.draft.clone();
        let result = d
            .value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| {
                "Enter the value as a number, for example 5 (or leave it and give an expression)."
                    .to_string()
            })
            .and_then(|value| {
                let mut p = Parameter::new(&d.name, d.kind, value);
                let expr = d.expression.trim();
                if !expr.is_empty() {
                    p.expression = Some(expr.to_string());
                }
                self.set.add(p)
            });
        match result {
            Ok(()) => {
                self.draft = Draft {
                    kind: d.kind,
                    ..Draft::default()
                };
                self.add_error = None;
            }
            Err(e) => {
                self.add_error = Some(e);
                self.focus_name = true;
            }
        }
    }

    /// The Remove button of the row named `name`.
    pub fn remove(&mut self, name: &str) {
        match self.set.remove(name) {
            Ok(_) => {
                self.row_errors.remove(name);
            }
            Err(e) => {
                self.row_errors.insert(name.to_string(), e);
            }
        }
    }

    /// Edits the parameter named `name` through `change` (what a row's fields do), keeping the
    /// edit only when the whole set stays valid. Returns whether the parameter exists.
    pub fn edit(&mut self, name: &str, change: impl FnOnce(&mut Parameter)) -> bool {
        let Some(index) = self.set.parameters.iter().position(|p| p.name == name) else {
            return false;
        };
        let mut edited = self.set.parameters[index].clone();
        change(&mut edited);
        self.try_edit(index, edited);
        true
    }

    /// Replaces row `index` by `edited` when the whole set stays valid; otherwise keeps the row
    /// and records why.
    fn try_edit(&mut self, index: usize, edited: Parameter) {
        let name = self.set.parameters[index].name.clone();
        let mut trial = self.set.clone();
        trial.parameters[index] = edited;
        let result =
            check_one(&trial.parameters[index]).and_then(|()| trial.evaluate().map(|_| ()));
        match result {
            Ok(()) => {
                self.set = trial;
                self.row_errors.remove(&name);
            }
            Err(e) => {
                self.row_errors.insert(name, e);
            }
        }
    }

    pub fn render(&mut self, ui: &mut Ui) {
        let header =
            egui::CollapsingHeader::new(egui::RichText::new(HEADING).heading()).default_open(true);
        if let Some(header) = self.options_view.collapsing(PANEL, HEADING, header) {
            header.show_remembered(ui, "study_parameters/study_parameters", |ui| {
                self.render_body(ui)
            });
        }
    }

    fn render_body(&mut self, ui: &mut Ui) {
        if self.set.parameters.is_empty() {
            ui.label(EMPTY_TEXT);
        } else {
            self.render_table(ui);
        }
        ui.separator();
        self.render_add_row(ui);
    }

    fn render_table(&mut self, ui: &mut Ui) {
        let evaluated = self.set.evaluate().ok();
        let mut remove: Option<String> = None;
        let mut edit: Option<(usize, Parameter)> = None;
        // UIX-37: the Expression column (user-written expressions) is an advanced option.
        let advanced = self.options_view.show_advanced;
        egui::ScrollArea::horizontal()
            .id_source("study_parameters_table")
            .show(ui, |ui| {
                egui::Grid::new("study_parameters_grid")
                    .striped(true)
                    .num_columns(if advanced { 8 } else { 7 })
                    .show(ui, |ui| {
                        for h in [
                            "Name",
                            "Type",
                            "Value",
                            "Range",
                            "Lowest",
                            "Highest",
                            "Expression",
                            "",
                        ] {
                            if h == "Expression" && !advanced {
                                continue;
                            }
                            if h == "Lowest" {
                                ui.horizontal(|ui| {
                                    ui.strong(h);
                                    crate::option_help::button(ui, "study.param_range");
                                });
                            } else {
                                ui.strong(h);
                            }
                        }
                        ui.end_row();
                        for (i, p) in self.set.parameters.iter().enumerate() {
                            let mut e = p.clone();
                            let name_label = ui.label(&p.name);
                            ui.label(p.kind.label());
                            ui.horizontal(|ui| {
                                if p.expression.is_some() {
                                    let v = evaluated.as_ref().and_then(|m| m.get(&p.name));
                                    ui.label(match v {
                                        Some(v) => p.kind.with_unit(*v),
                                        None => "not worked out".to_string(),
                                    });
                                } else {
                                    let step = ((p.max - p.min) / 200.0).max(1e-6);
                                    ui.add(
                                        DragValue::new(&mut e.value).speed(step).max_decimals(6),
                                    )
                                    .labelled_by(name_label.id)
                                    .on_hover_text(format!("Value of {} in the case", p.name));
                                    ui.label(shown_unit(p.unit()));
                                }
                            });
                            ui.label(p.range_text());
                            let step = ((p.max - p.min) / 200.0).max(1e-6);
                            ui.add(
                                DragValue::new(&mut e.min)
                                    .speed(step)
                                    .max_decimals(6)
                                    .suffix(format!(" {}", shown_unit(p.unit()))),
                            )
                            .labelled_by(name_label.id)
                            .on_hover_text(format!("Lowest value of {}", p.name));
                            ui.add(
                                DragValue::new(&mut e.max)
                                    .speed(step)
                                    .max_decimals(6)
                                    .suffix(format!(" {}", shown_unit(p.unit()))),
                            )
                            .labelled_by(name_label.id)
                            .on_hover_text(format!("Highest value of {}", p.name));
                            if advanced {
                                let id = egui::Id::new(("study_parameter_expression", &p.name));
                                let mut text = ui
                                    .data_mut(|d| d.get_temp::<String>(id))
                                    .unwrap_or_else(|| p.expression.clone().unwrap_or_default());
                                let r = ui
                                    .add(egui::TextEdit::singleline(&mut text).desired_width(140.0))
                                    .labelled_by(name_label.id)
                                    .on_hover_text(format!("Expression of {}", p.name));
                                if r.changed() {
                                    ui.data_mut(|d| d.insert_temp(id, text.clone()));
                                }
                                if r.lost_focus() {
                                    ui.data_mut(|d| d.remove_temp::<String>(id));
                                    let t = text.trim();
                                    e.expression = (!t.is_empty()).then(|| t.to_string());
                                } else if !r.has_focus() && !r.changed() {
                                    ui.data_mut(|d| d.remove_temp::<String>(id));
                                }
                            }
                            if ui
                                .button("Remove")
                                .on_hover_text(format!("Remove {}", p.name))
                                .clicked()
                            {
                                remove = Some(p.name.clone());
                            }
                            ui.end_row();
                            if p.kind.group() == study::parameters::ParameterGroup::ControlSurface {
                                render_hinge_row(ui, &mut e, &self.patches, self.length_unit);
                            }
                            if &e != p && edit.is_none() {
                                edit = Some((i, e));
                            }
                            if let Some(problem) = self.row_errors.get(&p.name) {
                                ui.colored_label(ui.visuals().error_fg_color, &p.name);
                                ui.colored_label(ui.visuals().error_fg_color, problem);
                                ui.end_row();
                            }
                        }
                    });
            });
        if let Some((i, e)) = edit {
            self.try_edit(i, e);
        }
        if let Some(name) = remove {
            self.remove(&name);
        }
    }

    fn render_add_row(&mut self, ui: &mut Ui) {
        ui.strong("Add a parameter");
        let mut submit = false;
        ui.horizontal_wrapped(|ui| {
            let l = ui.label("Parameter name");
            let r = ui
                .add(egui::TextEdit::singleline(&mut self.draft.name).desired_width(110.0))
                .on_hover_text("A name for the new parameter, such as alpha or flap")
                .labelled_by(l.id);
            if std::mem::take(&mut self.focus_name) {
                r.request_focus();
            }
            submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            let l = ui.label("Parameter type");
            egui::ComboBox::from_id_source("study_parameter_kind")
                .selected_text(self.draft.kind.label())
                .show_ui(ui, |ui| {
                    for kind in ParameterKind::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.draft.kind,
                            kind,
                            kind.label(),
                        )
                        .on_hover_text(crate::option_hints::parameter_kind(kind));
                    }
                })
                .response
                .on_hover_text("What the parameter is: an angle, a speed, a deflection, …")
                .labelled_by(l.id);
            crate::option_help::button(ui, "study.param_kind");

            let l = ui.label("Parameter value");
            let r = ui
                .add(egui::TextEdit::singleline(&mut self.draft.value).desired_width(70.0))
                .on_hover_text("The parameter's starting value")
                .labelled_by(l.id);
            submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.label(shown_unit(self.draft.kind.unit()));

            if self.options_view.show_advanced {
                let l = ui.label("Parameter expression (optional)");
                let r = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.draft.expression).desired_width(140.0),
                    )
                    .on_hover_text("Work the value out from other parameters, such as 2 * alpha")
                    .labelled_by(l.id);
                crate::option_help::button(ui, "study.param_expression");
                submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            }
            if ui
                .button(ADD_LABEL)
                .on_hover_text("Add this parameter to the study (Enter)")
                .clicked()
            {
                submit = true;
            }
        });
        if let Some(e) = &self.add_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if submit {
            self.add_draft();
        }
    }
}

/// PHY-25: what a control surface's hinge row says while the geometry has no named patch.
pub const NO_PATCHES_TEXT: &str =
    "Name the control surface's patch on the Geometry tab, then set its hinge here.";

/// PHY-25: the hinge point's label, naming the project's length unit it is typed in.
/// BAS-09: the unit written beside a parameter's number; "(-)" for a dimensionless one.
fn shown_unit(unit: &str) -> &str {
    if unit.is_empty() {
        "(-)"
    } else {
        unit
    }
}

pub fn hinge_point_label(unit: case_writer::units::LengthUnit) -> String {
    format!("Hinge point ({})", unit.label())
}

/// PHY-25: the Set hinge label on a control surface deflection's row.
pub const SET_HINGE_LABEL: &str = "Set hinge";

/// PHY-25: a control surface deflection's hinge, under its row: Set hinge, or the surface
/// (patch), a point on the hinge line (in the project's length unit, kept in metres) and its
/// direction, and Clear hinge.
fn render_hinge_row(
    ui: &mut Ui,
    p: &mut Parameter,
    patches: &[String],
    unit: Option<case_writer::units::LengthUnit>,
) {
    let unit = unit.unwrap_or(case_writer::units::LengthUnit::Metre);
    let hinge_label = ui
        .horizontal(|ui| {
            let l = ui.label(format!("Hinge of {}", p.name));
            crate::option_help::button(ui, "study.param_hinge");
            l
        })
        .inner;
    let name = p.name.clone();
    ui.horizontal(|ui| match &mut p.hinge {
        None if patches.is_empty() => {
            ui.label(NO_PATCHES_TEXT);
        }
        None => {
            ui.label("Not set: this deflection changes no geometry.");
            if ui
                .button(SET_HINGE_LABEL)
                .on_hover_text(format!(
                    "Choose the surface {name} turns and its hinge line"
                ))
                .clicked()
            {
                let mut hinge =
                    study::Hinge::new(patches.first().map(String::as_str).unwrap_or(""));
                if p.kind == study::ParameterKind::BladePitch {
                    // ADV-22: a rotor has several blades; three is the usual start.
                    hinge.blades = 3;
                }
                p.hinge = Some(hinge);
            }
        }
        Some(h) => {
            if p.kind == study::ParameterKind::BladePitch && h.blades >= 2 {
                // ADV-22: the blades are the patches <name>1 to <name>N.
                let l = ui.label("Blade patch name");
                ui.add(egui::TextEdit::singleline(&mut h.patch).desired_width(90.0))
                    .on_hover_text(format!(
                        "The blades are the patches {0}1 to {0}{1}",
                        h.patch, h.blades
                    ))
                    .labelled_by(l.id)
                    .labelled_by(hinge_label.id);
            } else {
                let l = ui.label("Surface");
                egui::ComboBox::from_id_source(("study_hinge_patch", &name))
                    .selected_text(if h.patch.is_empty() {
                        "choose a patch"
                    } else {
                        h.patch.as_str()
                    })
                    .show_ui(ui, |ui| {
                        for patch in patches {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut h.patch,
                                patch.clone(),
                                patch.as_str(),
                            )
                            .on_hover_text(format!("Turn the patch {patch} about the hinge"));
                        }
                    })
                    .response
                    .on_hover_text("The surface the control surface hinges on")
                    .labelled_by(l.id)
                    .labelled_by(hinge_label.id);
            }
            let symbol = unit.label();
            let l = ui.label(hinge_point_label(unit));
            for (i, axis) in ["x", "y", "z"].iter().enumerate() {
                let mut shown = unit.from_metres(h.point_m[i]);
                let changed = ui
                    .add(
                        DragValue::new(&mut shown)
                            .speed(0.001 / unit.metres_per_unit())
                            .max_decimals(6),
                    )
                    .labelled_by(l.id)
                    .on_hover_text(format!("Hinge point {axis} of {name}, {symbol}"))
                    .changed();
                // Written back only on an edit, so an untouched value keeps its exact metres.
                if changed {
                    h.point_m[i] = unit.to_metres(shown);
                }
            }
            let l = ui.label("Hinge axis (-)");
            for (i, axis) in ["x", "y", "z"].iter().enumerate() {
                ui.add(DragValue::new(&mut h.axis[i]).speed(0.01).max_decimals(6))
                    .labelled_by(l.id)
                    .on_hover_text(format!("Hinge axis {axis} of {name}"));
            }
            if ui
                .button("Clear hinge")
                .on_hover_text(format!("{name} no longer turns a surface"))
                .clicked()
            {
                p.hinge = None;
            }
        }
    });
    ui.end_row();
    if let (study::ParameterKind::BladePitch, Some(h)) = (p.kind, &mut p.hinge) {
        render_rotor_row(ui, &name, h, unit);
    }
}

/// ADV-22: a blade pitch's rotor, under its hinge row: how many blades, a point on the rotor
/// axis (in the project's length unit, kept in metres) and the rotor axis direction. One pitch
/// angle turns every blade about its own axis, the first blade's pitch axis being the hinge.
fn render_rotor_row(
    ui: &mut Ui,
    name: &str,
    h: &mut study::Hinge,
    unit: case_writer::units::LengthUnit,
) {
    ui.horizontal_wrapped(|ui| {
        crate::option_help::button(ui, "study.param_rotor");
        let l = ui.label("Number of blades");
        ui.add(DragValue::new(&mut h.blades).range(0..=64))
            .labelled_by(l.id)
            .on_hover_text(format!(
                "How many blades {name} turns. 0 or 1 turns the one surface named above"
            ));
        let l = ui.label(format!("Rotor centre ({})", unit.label()));
        for (i, axis) in ["x", "y", "z"].iter().enumerate() {
            let mut shown = unit.from_metres(h.rotor_point_m[i]);
            let changed = ui
                .add(
                    DragValue::new(&mut shown)
                        .speed(0.001 / unit.metres_per_unit())
                        .max_decimals(6),
                )
                .labelled_by(l.id)
                .on_hover_text(format!("Rotor centre {axis} of {name}"))
                .changed();
            if changed {
                h.rotor_point_m[i] = unit.to_metres(shown);
            }
        }
        let l = ui.label("Rotor axis (-)");
        for (i, axis) in ["x", "y", "z"].iter().enumerate() {
            ui.add(
                DragValue::new(&mut h.rotor_axis[i])
                    .speed(0.01)
                    .max_decimals(6),
            )
            .labelled_by(l.id)
            .on_hover_text(format!("Rotor axis {axis} of {name}"));
        }
    });
    ui.end_row();
}
