//! ADV-36 / ADV-37 / ADV-38: the "Pipe flow" section of the Study panel. The user picks a
//! straight pipe or a 90 degree bend, the fluid (water, air, a fluid of their own or a power-law
//! fluid), the size and the flow, and sees what the Moody chart predicts before anything is
//! written. Write pipe case writes the same `simpleFoam` case `orion pipe-case` / `orion
//! bend-case` write (`case_writer::pipe`, `case_writer::pipe_bend`) into a new or empty folder.
//! Read flow balance reads a solved pipe case with `post_processing::flow_balance`, the same
//! reader `orion flow-balance` uses: the mass flow of each patch, the balance error and the
//! pressure drop and loss coefficient between two patches.

use crate::widgets::group::GroupExt;
use case_writer::pipe::{Fluid, PipeDrive, PipeSpec};
use case_writer::pipe_bend::BendSpec;
use egui::Ui;
use std::path::Path;

// not-ui-text: section name, matched with options.csv
pub const HEADING: &str = "Pipe flow";
pub const WRITE_LABEL: ui_text::Text = ui_text::text!("pipe_flow.write_label");
pub const BALANCE_LABEL: ui_text::Text = ui_text::text!("pipe_flow.balance_label");
pub const CHOOSE_LABEL: ui_text::Text = ui_text::text!("pipe_flow.choose_label");
pub const INTRO_TEXT: ui_text::Text = ui_text::text!("pipe_flow.intro_text");
pub const NO_TARGET_TEXT: ui_text::Text = ui_text::text!("pipe_flow.no_target_text");
pub const SAME_CASE_TEXT: ui_text::Text = ui_text::text!("pipe_flow.same_case_text");
pub const NOT_EMPTY_TEXT: ui_text::Text = ui_text::text!("pipe_flow.not_empty_text");
pub const NO_BALANCE_TARGET_TEXT: ui_text::Text =
    ui_text::text!("pipe_flow.no_balance_target_text");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Straight,
    Bend,
}

impl Shape {
    pub fn label(&self) -> &'static str {
        match self {
            Shape::Straight => ui_text::tr!("pipe_flow.straight_pipe"),
            Shape::Bend => ui_text::tr!("pipe_flow.n_90_degree_bend"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluidChoice {
    Water,
    Air,
    Custom,
    PowerLaw,
}

impl FluidChoice {
    pub fn label(&self) -> &'static str {
        match self {
            FluidChoice::Water => ui_text::tr!("pipe_flow.water_at_20_degc"),
            FluidChoice::Air => ui_text::tr!("pipe_flow.air_at_15_degc_sea_level"),
            FluidChoice::Custom => ui_text::tr!("pipe_flow.own_density_and_viscosity"),
            FluidChoice::PowerLaw => ui_text::tr!("pipe_flow.power_law_fluid"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveChoice {
    FlowRate,
    PressureDrop,
}

/// The form's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct PipeForm {
    pub shape: Shape,
    pub fluid: FluidChoice,
    pub density: String,
    pub viscosity: String,
    pub consistency: String,
    pub index: String,
    pub diameter: String,
    /// The pipe length (straight pipe).
    pub length: String,
    pub roughness: String,
    pub drive: DriveChoice,
    pub drive_value: String,
    /// ADV-39: the inlet copies the developed profile of the pipe (a mapped condition).
    pub developed_inlet: bool,
    /// ADV-35: also add a passive scalar `tracer` released on the inner part of the inlet.
    pub tracer: bool,
    /// The fraction of the pipe radius the scalar is released on (0 to 1).
    pub tracer_core: String,
    pub bend_radius: String,
    pub inlet_length: String,
    pub outlet_length: String,
    /// Where the pipe case is written.
    pub target: String,
    /// The solved case the flow balance is read from.
    pub balance_target: String,
    pub balance_density: String,
    pub from_patch: String,
    pub to_patch: String,
    /// Which folder field Choose case folder fills: `Some(false)` the pipe case folder,
    /// `Some(true)` the solved case. The app asks for the folder.
    pub choose_request: Option<bool>,
    pub note: Option<Result<String, Vec<String>>>,
    pub balance_note: Option<Result<String, String>>,
}

impl Default for PipeForm {
    fn default() -> Self {
        Self {
            shape: Shape::Straight,
            fluid: FluidChoice::Water,
            density: "998.2".into(),
            viscosity: "1.002e-3".into(),
            consistency: "0.5".into(),
            index: "0.6".into(),
            diameter: "0.05".into(),
            length: "2".into(),
            roughness: "0".into(),
            drive: DriveChoice::FlowRate,
            drive_value: String::new(),
            developed_inlet: false,
            tracer: false,
            tracer_core: "0.5".into(),
            bend_radius: "0.075".into(),
            inlet_length: "0.5".into(),
            outlet_length: "1".into(),
            target: String::new(),
            balance_target: String::new(),
            balance_density: "998.2".into(),
            from_patch: "inlet".into(),
            to_patch: "outlet".into(),
            choose_request: None,
            note: None,
            balance_note: None,
        }
    }
}

fn number(name: &str, text: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ui_text::tr!("pipe_flow.is_not_a_number_enter_as", name = name))
}

impl PipeForm {
    /// The pipe the fields describe. The error lists every field that does not read as a
    /// number; the template's own checks (`PipeSpec::problems`) come with the prediction and
    /// the write.
    pub fn pipe(&self) -> Result<PipeSpec, Vec<String>> {
        let mut errors = Vec::new();
        let mut take = |r: Result<f64, String>| match r {
            Ok(v) => v,
            Err(e) => {
                errors.push(e);
                f64::NAN
            }
        };
        let diameter = take(number(
            ui_text::tr!("pipe_flow.the_diameter"),
            &self.diameter,
        ));
        let length = match self.shape {
            Shape::Straight => take(number(ui_text::tr!("pipe_flow.the_length"), &self.length)),
            Shape::Bend => {
                take(number(
                    ui_text::tr!("pipe_flow.the_inlet_length"),
                    &self.inlet_length,
                )) + take(number(
                    ui_text::tr!("pipe_flow.the_outlet_length"),
                    &self.outlet_length,
                ))
            }
        };
        let roughness = take(number(
            ui_text::tr!("pipe_flow.the_roughness"),
            &self.roughness,
        ));
        let drive_value = take(number(
            match self.drive {
                DriveChoice::FlowRate => ui_text::tr!("pipe_flow.the_flow_rate"),
                DriveChoice::PressureDrop => ui_text::tr!("pipe_flow.the_pressure_drop"),
            },
            &self.drive_value,
        ));
        let fluid = match self.fluid {
            FluidChoice::Water => Fluid::water_20c(),
            FluidChoice::Air => Fluid::air_isa(),
            FluidChoice::Custom => Fluid {
                name: ui_text::tr!("pipe_flow.user_fluid").into(),
                density_kg_m3: take(number(ui_text::tr!("pipe_flow.the_density"), &self.density)),
                viscosity_pa_s: take(number(
                    ui_text::tr!("pipe_flow.the_viscosity"),
                    &self.viscosity,
                )),
                power_law: None,
            },
            FluidChoice::PowerLaw => Fluid::power_law(
                ui_text::tr!("pipe_flow.user_power_law_fluid"),
                take(number(ui_text::tr!("pipe_flow.the_density"), &self.density)),
                take(number(
                    ui_text::tr!("pipe_flow.the_consistency"),
                    &self.consistency,
                )),
                take(number(
                    ui_text::tr!("pipe_flow.the_flow_behaviour_index"),
                    &self.index,
                )),
            ),
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(PipeSpec {
            diameter_m: diameter,
            length_m: length,
            roughness_m: roughness,
            developed_inlet: self.developed_inlet,
            fluid,
            drive: match self.drive {
                DriveChoice::FlowRate => PipeDrive::FlowRate(drive_value),
                DriveChoice::PressureDrop => PipeDrive::PressureDrop(drive_value),
            },
        })
    }

    /// The bend the fields describe (the pipe plus the radius and the lengths).
    pub fn bend(&self) -> Result<BendSpec, Vec<String>> {
        let mut errors = Vec::new();
        let pipe = match self.pipe() {
            // The bend template has no developed inlet: the box applies to the straight pipe.
            Ok(p) => Some(PipeSpec {
                developed_inlet: false,
                ..p
            }),
            Err(e) => {
                errors.extend(e);
                None
            }
        };
        let mut take = |name: &str, text: &str| match number(name, text) {
            Ok(v) => v,
            Err(e) => {
                errors.push(e);
                f64::NAN
            }
        };
        let radius = take(ui_text::tr!("pipe_flow.the_bend_radius"), &self.bend_radius);
        let inlet = take(
            ui_text::tr!("pipe_flow.the_inlet_length"),
            &self.inlet_length,
        );
        let outlet = take(
            ui_text::tr!("pipe_flow.the_outlet_length"),
            &self.outlet_length,
        );
        let Some(pipe) = pipe.filter(|_| errors.is_empty()) else {
            errors.dedup();
            return Err(errors);
        };
        if !matches!(pipe.drive, PipeDrive::FlowRate(_)) {
            return Err(vec![ui_text::tr!(
                "pipe_flow.the_bend_template_is_driven_by"
            )
            .into()]);
        }
        Ok(BendSpec {
            pipe,
            bend_radius_m: radius,
            inlet_length_m: inlet,
            outlet_length_m: outlet,
        })
    }

    /// Everything the template refuses about the current fields, in words naming the fix.
    pub fn problems(&self) -> Vec<String> {
        match self.shape {
            Shape::Straight => match self.pipe() {
                Ok(p) => p.problems(),
                Err(e) => e,
            },
            Shape::Bend => match self.bend() {
                Ok(b) => b.problems(),
                Err(e) => e,
            },
        }
    }

    /// What the Moody chart predicts for the current fields, one line each, shown before
    /// anything is written. `None` while a field has a problem.
    pub fn prediction(&self) -> Option<Vec<String>> {
        if !self.problems().is_empty() {
            return None;
        }
        // The bend's O-grid is made for wall functions, so its turbulent case keeps them.
        let (spec, s) = match self.shape {
            Shape::Straight => {
                let p = self.pipe().ok()?;
                (p.clone(), p.summary())
            }
            Shape::Bend => {
                let b = self.bend().ok()?;
                let summary = b
                    .straight_equivalent()
                    .summary_for(case_writer::pipe::WallTreatment::WallFunctions);
                (b.pipe.clone(), summary)
            }
        };
        let mut lines = vec![
            ui_text::tr!(
                "pipe_flow.reynolds_number_mean_velocity_m_s",
                reynolds = format!("{:.0}", s.reynolds),
                label = s.regime.label(),
                mean_velocity_m_s = format!("{:.4}", s.mean_velocity_m_s)
            ),
            ui_text::tr!(
                "pipe_flow.moody_friction_factor_pressure_drop_of",
                friction_factor = format!("{:.5}", s.friction_factor),
                pressure_drop_pa = format!("{:.4}", s.pressure_drop_pa)
            ),
            ui_text::tr!(
                "pipe_flow.mesh_axial_x_radial_cells",
                axial_cells = s.mesh.axial_cells,
                radial_cells = s.mesh.radial_cells
            ),
        ];
        let _ = spec;
        lines.extend(
            s.warnings
                .iter()
                .map(|w| ui_text::tr!("pipe_flow.warning", w = w)),
        );
        Some(lines)
    }

    /// The target folder, or the problem with it. A pipe case is written into a folder that is
    /// new, empty or already a pipe case (it has `pipe-template.json`), never the project's own
    /// case and never a folder with other files.
    pub fn target_dir(&self, own_case: &Path) -> Result<std::path::PathBuf, String> {
        let text = self.target.trim();
        if text.is_empty() {
            return Err(NO_TARGET_TEXT.to_string());
        }
        let dir = std::path::PathBuf::from(text);
        let same = match (dir.canonicalize(), own_case.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => dir == own_case,
        };
        if same {
            return Err(SAME_CASE_TEXT.to_string());
        }
        if dir.is_dir() {
            let empty = std::fs::read_dir(&dir)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
            if !empty && !dir.join("pipe-template.json").is_file() {
                return Err(NOT_EMPTY_TEXT.to_string());
            }
        }
        Ok(dir)
    }

    /// ADV-35: the passive scalar to add, when the box is ticked; problems name the fix.
    pub fn tracer(&self) -> Result<Option<case_writer::passive_scalar::Tracer>, Vec<String>> {
        if !self.tracer || self.shape != Shape::Straight {
            return Ok(None);
        }
        let core_fraction = number(
            ui_text::tr!("pipe_flow.the_fraction_of_the_radius"),
            &self.tracer_core,
        )
        .map_err(|e| vec![e])?;
        let t = case_writer::passive_scalar::Tracer {
            core_fraction,
            ..Default::default()
        };
        let problems = t.problems();
        if problems.is_empty() {
            Ok(Some(t))
        } else {
            Err(problems)
        }
    }

    /// Writes the case; the note says what was written or what to fix. True when written.
    pub fn write(&mut self, own_case: &Path) -> bool {
        let result = self
            .target_dir(own_case)
            .map_err(|e| vec![e])
            .and_then(|dir| match self.shape {
                Shape::Straight => self.pipe().and_then(|p| {
                    let tracer = self.tracer()?;
                    let summary = case_writer::pipe::write_pipe_case(&dir, &p)?;
                    if let Some(t) = tracer {
                        case_writer::passive_scalar::add_tracer(&dir, &p, &t)?;
                    }
                    Ok(summary)
                }),
                Shape::Bend => self
                    .bend()
                    .and_then(|b| case_writer::pipe_bend::write_bend_case(&dir, &b)),
            });
        match result {
            Ok(s) => {
                self.note = Some(Ok(ui_text::tr!(
                    "pipe_flow.wrote_the_pipe_case_reynolds_number",
                    reynolds = format!("{:.0}", s.reynolds),
                    axial_cells = s.mesh.axial_cells,
                    radial_cells = s.mesh.radial_cells
                )));
                self.balance_target = self.target.clone();
                true
            }
            Err(problems) => {
                self.note = Some(Err(problems));
                false
            }
        }
    }

    /// Reads the flow balance of the solved case in `balance_target`; the note carries the
    /// report (and the pressure loss between the two patches when both are named) or the
    /// problem. Returns whether a report was made.
    pub fn read_balance(&mut self) -> bool {
        use post_processing::flow_balance::{flow_balance, pressure_loss};
        let text = self.balance_target.trim();
        if text.is_empty() {
            self.balance_note = Some(Err(NO_BALANCE_TARGET_TEXT.to_string()));
            return false;
        }
        let density = match number(ui_text::tr!("pipe_flow.the_density"), &self.balance_density) {
            Ok(d) if d > 0.0 => d,
            Ok(_) => {
                self.balance_note = Some(Err(ui_text::tr!(
                    "pipe_flow.the_density_must_be_above_0"
                )
                .into()));
                return false;
            }
            Err(e) => {
                self.balance_note = Some(Err(e));
                return false;
            }
        };
        let dir = std::path::PathBuf::from(text);
        let result = flow_balance(&dir, density).and_then(|b| {
            let mut report = b.report();
            let (from, to) = (self.from_patch.trim(), self.to_patch.trim());
            if !from.is_empty() && !to.is_empty() {
                let l = pressure_loss(&dir, &b, from, to, density, true)?;
                report.push_str(&ui_text::tr!(
                    "pipe_flow.pressure_drop_to_static_pa_total",
                    from = l.from,
                    to = l.to,
                    static_drop_pa = format!("{:.6e}", l.static_drop_pa),
                    total_drop_pa = format!("{:.6e}", l.total_drop_pa),
                    reference_velocity_m_s = format!("{:.6e}", l.reference_velocity_m_s),
                    loss_coefficient = format!("{:.6}", l.loss_coefficient)
                ));
            }
            // ADV-35: a pipe case written with a scalar also reports the scalar's balance.
            if dir.join("0/tracer").is_file() {
                match case_writer::passive_scalar::tracer_balance(&dir, "tracer") {
                    Ok(t) => report.push_str(&ui_text::tr!(
                        "pipe_flow.scalar_tracer_in_out_balance_error",
                        inflow = format!("{:.6e}", t.inflow),
                        outflow = format!("{:.6e}", t.outflow),
                        error_percent = format!("{:.5}", t.error_percent)
                    )),
                    Err(e) => report.push_str(&ui_text::tr!("pipe_flow.scalar_tracer", e = e)),
                }
            }
            Ok(report)
        });
        let ok = result.is_ok();
        self.balance_note = Some(result);
        ok
    }

    /// Draws the section; true when Write pipe case wrote the case.
    pub fn render(
        &mut self,
        ui: &mut Ui,
        own_case: &Path,
        view: &crate::option_panel::PanelView,
    ) -> bool {
        let mut written = false;
        let error = ui.visuals().error_fg_color;
        let header = egui::CollapsingHeader::new(HEADING).default_open(false);
        let Some(header) =
            view.collapsing(crate::screens::study_parameters::PANEL, HEADING, header)
        else {
            return false;
        };
        header.show_remembered(ui, "pipe_flow/pipe_flow", |ui| {
            ui.label(INTRO_TEXT);
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(ui_text::tr!("pipe_flow.shape"));
                egui::ComboBox::from_id_source("pipe_shape")
                    .selected_text(self.shape.label())
                    .show_ui(ui, |ui| {
                        for s in [Shape::Straight, Shape::Bend] {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.shape,
                                s,
                                s.label(),
                            )
                            .on_hover_text(crate::option_hints::pipe_shape(s));
                        }
                    })
                    .response
                    .labelled_by(l.id)
                    .on_hover_text(crate::widgets::choose_hover(ui_text::tr!(
                        "pipe_flow.shape"
                    )));
                let l = ui.label(ui_text::tr!("pipe_flow.fluid"));
                egui::ComboBox::from_id_source("pipe_fluid")
                    .selected_text(self.fluid.label())
                    .show_ui(ui, |ui| {
                        for f in [
                            FluidChoice::Water,
                            FluidChoice::Air,
                            FluidChoice::Custom,
                            FluidChoice::PowerLaw,
                        ] {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.fluid,
                                f,
                                f.label(),
                            )
                            .on_hover_text(crate::option_hints::pipe_fluid(f));
                        }
                    })
                    .response
                    .labelled_by(l.id)
                    .on_hover_text(crate::widgets::choose_hover(ui_text::tr!(
                        "pipe_flow.fluid"
                    )));
            });
            if matches!(self.fluid, FluidChoice::Custom | FluidChoice::PowerLaw) {
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("pipe_flow.density_kg_m3"),
                        &mut self.density,
                        "998.2",
                        60.0,
                    );
                    if self.fluid == FluidChoice::Custom {
                        field(
                            ui,
                            ui_text::tr!("pipe_flow.viscosity_pa_s"),
                            &mut self.viscosity,
                            "1.002e-3",
                            70.0,
                        );
                    } else {
                        field(
                            ui,
                            ui_text::tr!("pipe_flow.consistency_k_pa_s_n"),
                            &mut self.consistency,
                            "0.5",
                            60.0,
                        );
                        field(
                            ui,
                            ui_text::tr!("pipe_flow.flow_behaviour_index_n"),
                            &mut self.index,
                            "0.6",
                            50.0,
                        );
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("pipe_flow.diameter_m"),
                    &mut self.diameter,
                    "0.05",
                    60.0,
                );
                field(
                    ui,
                    ui_text::tr!("pipe_flow.roughness_m"),
                    &mut self.roughness,
                    "0",
                    60.0,
                );
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "study.pipe_roughness");
                if self.shape == Shape::Straight {
                    field(
                        ui,
                        ui_text::tr!("pipe_flow.length_m"),
                        &mut self.length,
                        "2",
                        60.0,
                    );
                } else {
                    field(
                        ui,
                        ui_text::tr!("pipe_flow.bend_centre_line_radius_m"),
                        &mut self.bend_radius,
                        "0.075",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("pipe_flow.inlet_length_m"),
                        &mut self.inlet_length,
                        "0.5",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("pipe_flow.outlet_length_m"),
                        &mut self.outlet_length,
                        "1",
                        60.0,
                    );
                }
            });
            ui.horizontal_wrapped(|ui| {
                let l = ui.label(ui_text::tr!("pipe_flow.flow_is_set_by"));
                egui::ComboBox::from_id_source("pipe_drive")
                    .selected_text(match self.drive {
                        DriveChoice::FlowRate => ui_text::tr!("pipe_flow.flow_rate_m3_s"),
                        DriveChoice::PressureDrop => ui_text::tr!("pipe_flow.pressure_drop_pa"),
                    })
                    .show_ui(ui, |ui| {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.drive,
                            DriveChoice::FlowRate,
                            ui_text::tr!("pipe_flow.flow_rate_m3_s"),
                        )
                        .on_hover_text(ui_text::tr!("pipe_flow.type_the_flow_rate_and_get"));
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.drive,
                            DriveChoice::PressureDrop,
                            ui_text::tr!("pipe_flow.pressure_drop_pa"),
                        )
                        .on_hover_text(ui_text::tr!("pipe_flow.type_the_pressure_drop_and_get"));
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "pipe_flow.choose_which_quantity_sets_the_flow"
                    ))
                    .labelled_by(l.id);
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "study.pipe_drive");
                let value = match self.drive {
                    DriveChoice::FlowRate => ui_text::tr!("pipe_flow.value_m3_s"),
                    DriveChoice::PressureDrop => ui_text::tr!("pipe_flow.value_pa"),
                };
                field(ui, value, &mut self.drive_value, "0.002", 70.0);
            });
            if self.shape == Shape::Straight {
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut self.developed_inlet,
                        ui_text::tr!("pipe_flow.fully_developed_inlet_copies_the_profile"),
                    )
                    .on_hover_text(ui_text::tr!("pipe_flow.feed_the_inlet_with_the_profile"));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.pipe_developed");
                });
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut self.tracer,
                        ui_text::tr!("pipe_flow.add_a_passive_scalar_released_on"),
                    )
                    .on_hover_text(ui_text::tr!("pipe_flow.track_a_dye_like_quantity_to"));
                    if self.tracer {
                        field(
                            ui,
                            ui_text::tr!("pipe_flow.fraction_of_the_radius"),
                            &mut self.tracer_core,
                            "0.5",
                            50.0,
                        );
                    }
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.pipe_tracer");
                });
            }
            ui.add_space(4.0);
            ui.strong(ui_text::tr!("pipe_flow.what_the_moody_chart_predicts"));
            match self.prediction() {
                Some(lines) => {
                    for l in lines {
                        ui.label(l);
                    }
                }
                None => {
                    for p in self.problems() {
                        ui.colored_label(error, p);
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("pipe_flow.pipe_case_folder"),
                    &mut self.target,
                    "",
                    320.0,
                );
                if ui
                    .button(CHOOSE_LABEL)
                    .on_hover_text(ui_text::tr!("pipe_flow.choose_the_folder_for_the_pipe"))
                    .clicked()
                {
                    self.choose_request = Some(false);
                }
            });
            if ui
                .button(WRITE_LABEL)
                .on_hover_text(ui_text::tr!("pipe_flow.write_the_simplefoam_case_of_the"))
                .clicked()
            {
                written = self.write(own_case);
            }
            match &self.note {
                Some(Ok(s)) => {
                    ui.label(s.as_str());
                }
                Some(Err(problems)) => {
                    for p in problems {
                        ui.colored_label(error, p.as_str());
                    }
                }
                None => {}
            }
            ui.add_space(4.0);
            ui.strong(ui_text::tr!("pipe_flow.flow_balance_of_a_solved_pipe"));
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("pipe_flow.solved_case_folder"),
                    &mut self.balance_target,
                    "",
                    320.0,
                );
                if ui
                    .button(format!("{CHOOSE_LABEL} "))
                    .on_hover_text(ui_text::tr!("pipe_flow.choose_the_folder_of_a_solved"))
                    .clicked()
                {
                    self.choose_request = Some(true);
                }
            });
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("pipe_flow.density_kg_m3"),
                    &mut self.balance_density,
                    "998.2",
                    60.0,
                );
                field(
                    ui,
                    ui_text::tr!("pipe_flow.pressure_drop_from_patch"),
                    &mut self.from_patch,
                    "inlet",
                    60.0,
                );
                field(
                    ui,
                    ui_text::tr!("pipe_flow.to_patch"),
                    &mut self.to_patch,
                    "outlet",
                    60.0,
                );
            });
            if ui
                .button(BALANCE_LABEL)
                .on_hover_text(ui_text::tr!("pipe_flow.read_the_mass_flow_of_each"))
                .clicked()
            {
                self.read_balance();
            }
            match &self.balance_note {
                Some(Ok(report)) => {
                    for line in report.lines() {
                        ui.label(line);
                    }
                }
                Some(Err(p)) => {
                    ui.colored_label(error, p.as_str());
                }
                None => {}
            }
        });
        written
    }
}

fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, width: f32) {
    let l = ui.label(label);
    ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(width)
            .hint_text(hint),
    )
    .labelled_by(l.id)
    .on_hover_text(crate::widgets::enter_hover(label));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> PipeForm {
        PipeForm {
            drive_value: "0.0013".into(),
            ..Default::default()
        }
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-pipe-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// ADV-36: the form's fields become the same case `orion pipe-case` writes, and the
    /// prediction shows the Reynolds number and the Moody friction factor before the write.
    #[test]
    fn test_adv_36_form_writes_the_same_files_as_the_command() {
        let target = scratch("straight");
        let own = scratch("own");
        let mut form = filled();
        form.target = target.to_string_lossy().into_owned();
        let lines = form.prediction().unwrap();
        assert!(lines[0].starts_with("Reynolds number"), "{lines:?}");
        assert!(lines[1].contains("Moody friction factor"));
        assert!(form.write(&own), "{:?}", form.note);
        let other = scratch("reference");
        case_writer::pipe::write_pipe_case(&other, &form.pipe().unwrap()).unwrap();
        for f in [
            "system/blockMeshDict",
            "system/controlDict",
            "0/U",
            "pipe-template.json",
        ] {
            assert_eq!(
                std::fs::read_to_string(target.join(f)).unwrap(),
                std::fs::read_to_string(other.join(f)).unwrap(),
                "{f}"
            );
        }
        // Writing again into the same pipe case is allowed.
        assert!(form.write(&own));
        for d in [target, own, other] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-37: the bend shape writes the bend's O-grid blockMeshDict and needs a flow rate.
    #[test]
    fn test_adv_37_form_writes_the_bend_and_needs_a_flow_rate() {
        let target = scratch("bend");
        let own = scratch("own-bend");
        let mut form = filled();
        form.shape = Shape::Bend;
        form.drive_value = "0.004".into();
        form.diameter = "0.05".into();
        form.target = target.to_string_lossy().into_owned();
        assert!(form.write(&own), "{:?}", form.note);
        let text = std::fs::read_to_string(target.join("system/blockMeshDict")).unwrap();
        let spec = form.bend().unwrap();
        assert_eq!(text, {
            let header = "FoamFile\n{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      blockMeshDict;\n}\n\n";
            format!("{header}{}", case_writer::pipe_bend::block_mesh_dict(&spec))
        });
        form.drive = DriveChoice::PressureDrop;
        let problems = form.problems();
        assert!(
            problems[0].contains("driven by a flow rate"),
            "{problems:?}"
        );
        for d in [target, own] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-38: a power-law fluid with laminar flow is written; each field that is not a number
    /// is named with its fix, and nothing is written.
    #[test]
    fn test_adv_38_power_law_and_field_problems() {
        let target = scratch("pl");
        let own = scratch("own-pl");
        let mut form = filled();
        form.fluid = FluidChoice::PowerLaw;
        form.density = "1000".into();
        form.consistency = "0.5".into();
        form.index = "0.6".into();
        form.drive_value = "1e-5".into();
        form.target = target.to_string_lossy().into_owned();
        assert!(form.write(&own), "{:?}", form.note);
        let mut bad = filled();
        bad.target = scratch("bad").to_string_lossy().into_owned();
        bad.diameter = "wide".into();
        bad.drive_value = String::new();
        let problems = bad.problems();
        assert!(problems
            .iter()
            .any(|p| p.contains("The diameter is not a number")));
        assert!(problems
            .iter()
            .any(|p| p.contains("The flow rate is not a number")));
        assert!(bad.prediction().is_none());
        assert!(!bad.write(&own));
        assert!(!std::path::Path::new(&bad.target).exists());
        for d in [target, own] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-35: the scalar box writes the same scalar files as `orion pipe-case --tracer-core`,
    /// a bad fraction is refused with nothing written, and a bend ignores the box.
    #[test]
    fn test_adv_35_scalar_box_writes_the_scalar_and_refuses_a_bad_fraction() {
        let (target, own, reference) = (
            scratch("tracer"),
            scratch("own-tracer"),
            scratch("tracer-ref"),
        );
        let mut form = filled();
        form.tracer = true;
        form.tracer_core = "0.4".into();
        form.target = target.to_string_lossy().into_owned();
        assert!(form.write(&own), "{:?}", form.note);
        let spec = form.pipe().unwrap();
        case_writer::pipe::write_pipe_case(&reference, &spec).unwrap();
        let t = case_writer::passive_scalar::Tracer {
            core_fraction: 0.4,
            ..Default::default()
        };
        case_writer::passive_scalar::add_tracer(&reference, &spec, &t).unwrap();
        for f in [
            "0/tracer",
            "system/fvSchemes",
            "system/fvSolution",
            "system/controlDict",
        ] {
            assert_eq!(
                std::fs::read_to_string(target.join(f)).unwrap(),
                std::fs::read_to_string(reference.join(f)).unwrap(),
                "{f}"
            );
        }
        // A fraction above 1 is refused, nothing is written.
        let bad = scratch("tracer-bad");
        form.target = bad.to_string_lossy().into_owned();
        form.tracer_core = "1.5".into();
        assert!(!form.write(&own));
        assert!(!bad.exists());
        assert!(matches!(&form.note, Some(Err(p)) if p.iter().any(|m| m.contains("fraction"))));
        form.shape = Shape::Bend;
        assert_eq!(form.tracer(), Ok(None));
        for d in [target, own, reference] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-39: the developed-inlet box writes the mapped inlet, a short pipe is refused with the
    /// fix named, and a bend ignores the box.
    #[test]
    fn test_adv_39_developed_inlet_writes_the_mapped_inlet() {
        let target = scratch("developed");
        let own = scratch("own-developed");
        let mut form = filled();
        form.developed_inlet = true;
        form.target = target.to_string_lossy().into_owned();
        assert!(form.write(&own), "{:?}", form.note);
        let dict = std::fs::read_to_string(target.join("system/blockMeshDict")).unwrap();
        assert!(dict.contains("type mappedPatch;"), "{dict}");
        let u = std::fs::read_to_string(target.join("0/U")).unwrap();
        assert!(u.contains("type mapped; field U; setAverage yes;"), "{u}");
        form.length = "0.1".into();
        let problems = form.problems();
        assert!(
            problems.iter().any(|p| p.contains("at least 4 diameters")),
            "{problems:?}"
        );
        form.shape = Shape::Bend;
        form.drive_value = "0.004".into();
        assert!(form.bend().is_ok());
        for d in [target, own] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The target folder is checked: none, the project's own case and a folder with other files
    /// are refused with the next step named; an empty folder is accepted.
    #[test]
    fn test_adv_36_target_folder_is_checked() {
        let own = scratch("own-t");
        std::fs::create_dir_all(&own).unwrap();
        let mut form = filled();
        assert_eq!(form.target_dir(&own).unwrap_err(), NO_TARGET_TEXT);
        form.target = own.to_string_lossy().into_owned();
        assert_eq!(form.target_dir(&own).unwrap_err(), SAME_CASE_TEXT);
        let busy = scratch("busy");
        std::fs::create_dir_all(&busy).unwrap();
        std::fs::write(busy.join("notes.txt"), "x").unwrap();
        form.target = busy.to_string_lossy().into_owned();
        assert_eq!(form.target_dir(&own).unwrap_err(), NOT_EMPTY_TEXT);
        std::fs::remove_file(busy.join("notes.txt")).unwrap();
        assert!(form.target_dir(&own).is_ok());
        for d in [own, busy] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-37: Read flow balance names the folder and density problems, and the solver-not-run
    /// state, each with the next step.
    #[test]
    fn test_adv_37_flow_balance_problems_name_the_next_step() {
        let mut form = filled();
        assert!(!form.read_balance());
        assert_eq!(
            form.balance_note,
            Some(Err(NO_BALANCE_TARGET_TEXT.to_string()))
        );
        let dir = scratch("unsolved");
        std::fs::create_dir_all(&dir).unwrap();
        form.balance_target = dir.to_string_lossy().into_owned();
        form.balance_density = "-1".into();
        assert!(!form.read_balance());
        let Some(Err(e)) = &form.balance_note else {
            panic!()
        };
        assert!(e.contains("above 0"));
        form.balance_density = "998.2".into();
        assert!(!form.read_balance());
        assert!(matches!(form.balance_note, Some(Err(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The section draws with every shape and fluid without panicking, and its options are in
    /// options.csv.
    #[test]
    fn test_adv_36_section_renders_and_its_options_are_listed() {
        let ctx = egui::Context::default();
        let own = std::path::PathBuf::from("none");
        for (shape, fluid) in [
            (Shape::Straight, FluidChoice::Water),
            (Shape::Bend, FluidChoice::Custom),
            (Shape::Straight, FluidChoice::PowerLaw),
        ] {
            let mut form = filled();
            form.shape = shape;
            form.fluid = fluid;
            form.note = Some(Err(vec!["A problem. Fix it.".into()]));
            form.balance_note = Some(Ok("Inflow 1\n".into()));
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    form.render(ui, &own, &Default::default());
                });
            });
        }
        let rows = crate::option_panel::of_panel(crate::screens::study_parameters::PANEL);
        assert!(rows.iter().filter(|r| r.section == HEADING).count() >= 4);
    }
}
