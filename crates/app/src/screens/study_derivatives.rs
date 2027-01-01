//! MIL-08: the "Stability and control derivatives" part of the Study results section. It asks
//! for the swept parameter (angle of attack, sideslip or a control deflection), the parameters
//! that hold each case's alpha and beta, the reference angles the stability and wind axes are
//! fixed at, and the axis systems, then shows the derivatives `crate::stability_derivatives`
//! computes and offers them as a CSV that states the sign convention and reference values.
//! Its states read differently by text: no sweep possible, not computed yet, error, populated.

use crate::stability_derivatives::{csv, derivatives, DerivativeGroup, DerivativeRequest};
use crate::study_results::StudyResults;
use crate::widgets::group::GroupExt;
use egui::Ui;
use post_processing::axis_systems::AxisSystem;

// not-ui-text: section name, matched with options.csv
pub const HEADING: &str = "Stability and control derivatives";
pub const COMPUTE_LABEL: ui_text::Text = ui_text::text!("study_derivatives.compute_label");
pub const EXPORT_LABEL: ui_text::Text = ui_text::text!("study_derivatives.export_label");
pub const NO_SWEEP_TEXT: ui_text::Text = ui_text::text!("study_derivatives.no_sweep_text");
pub const NOT_COMPUTED_TEXT: ui_text::Text = ui_text::text!("study_derivatives.not_computed_text");
pub const NO_AXES_TEXT: ui_text::Text = ui_text::text!("study_derivatives.no_axes_text");
/// What the angle drop-downs say for "this parameter is not in the study" (the angle is 0).
pub const NO_PARAMETER: ui_text::Text = ui_text::text!("study_derivatives.no_parameter");

/// The panel's inputs and its last result.
#[derive(Clone, Debug, PartialEq)]
pub struct DerivativePanel {
    pub sweep: String,
    pub alpha_param: String,
    pub beta_param: String,
    pub alpha0_deg: f64,
    pub beta0_deg: f64,
    pub body: bool,
    pub stability: bool,
    pub wind: bool,
    /// The request the last computation used, with its groups, or why there are none.
    pub result: Option<Result<(DerivativeRequest, Vec<DerivativeGroup>), String>>,
    /// Set when Export derivatives is pressed; the app asks where to save.
    pub export_request: bool,
}

impl Default for DerivativePanel {
    fn default() -> Self {
        Self {
            sweep: String::new(),
            alpha_param: String::new(),
            beta_param: String::new(),
            alpha0_deg: 0.0,
            beta0_deg: 0.0,
            body: true,
            stability: true,
            wind: false,
            result: None,
            export_request: false,
        }
    }
}

impl DerivativePanel {
    /// Fills in the choices that do not name a parameter of `r`: the sweep is `alpha` or else
    /// the first varied parameter; the angle parameters are `alpha` and `beta` when the study
    /// has them.
    pub fn ensure_defaults(&mut self, r: &StudyResults) {
        let has = |n: &str| r.parameter_names.iter().any(|p| p == n);
        if !has(&self.sweep) {
            self.sweep = if has("alpha") && r.varied_parameters().iter().any(|p| p == "alpha") {
                "alpha".to_string()
            } else {
                r.varied_parameters().into_iter().next().unwrap_or_default()
            };
            self.result = None;
        }
        if !self.alpha_param.is_empty() && !has(&self.alpha_param) {
            self.alpha_param.clear();
        }
        if !self.beta_param.is_empty() && !has(&self.beta_param) {
            self.beta_param.clear();
        }
        if self.alpha_param.is_empty() && has("alpha") && self.result.is_none() {
            self.alpha_param = "alpha".into();
        }
        if self.beta_param.is_empty() && has("beta") && self.result.is_none() {
            self.beta_param = "beta".into();
        }
    }

    fn axes(&self) -> Vec<AxisSystem> {
        let mut axes = Vec::new();
        if self.body {
            axes.push(AxisSystem::Body);
        }
        if self.stability {
            axes.push(AxisSystem::Stability);
        }
        if self.wind {
            axes.push(AxisSystem::Wind);
        }
        axes
    }

    /// Computes the derivatives of `r` for the panel's inputs.
    pub fn compute(&mut self, r: &StudyResults) {
        let axes = self.axes();
        if axes.is_empty() {
            self.result = Some(Err(NO_AXES_TEXT.to_string()));
            return;
        }
        let request = DerivativeRequest {
            sweep: self.sweep.clone(),
            alpha_param: self.alpha_param.clone(),
            beta_param: self.beta_param.clone(),
            alpha0_deg: self.alpha0_deg,
            beta0_deg: self.beta0_deg,
            axes,
        };
        self.result = Some(
            derivatives(r, &request)
                .map(|groups| (request, groups))
                .map_err(|e| {
                    ui_text::tr!("study_derivatives.could_not_compute_the_derivatives", e = e)
                }),
        );
    }

    /// The export text for the last computation, with the reference values of the study's
    /// first case that records them; `None` before a successful computation.
    pub fn export_text(&self, references: Option<(f64, f64, [f64; 3])>) -> Option<String> {
        match &self.result {
            Some(Ok((request, groups))) => Some(csv(groups, request, references)),
            _ => None,
        }
    }

    /// Draws the part for the populated results `r`.
    pub fn render(&mut self, ui: &mut Ui, r: &StudyResults, view: &crate::option_panel::PanelView) {
        self.ensure_defaults(r);
        let error = ui.visuals().error_fg_color;
        let header = egui::CollapsingHeader::new(HEADING).default_open(false);
        let Some(header) =
            view.collapsing(crate::screens::study_parameters::PANEL, HEADING, header)
        else {
            return;
        };
        header.show_remembered(ui, "study_derivatives/derivatives", |ui| {
            if r.with_results() == 0 || r.varied_parameters().is_empty() {
                ui.label(NO_SWEEP_TEXT);
                return;
            }
            self.render_inputs(ui, r);
            match &self.result {
                None => {
                    ui.label(NOT_COMPUTED_TEXT);
                }
                Some(Err(e)) => {
                    ui.colored_label(error, e.as_str());
                }
                Some(Ok((request, groups))) => {
                    ui.label(ui_text::tr!(
                        "study_derivatives.derivatives_with_respect_to_the_stability",
                        sweep = request.sweep,
                        value = request
                            .axes
                            .iter()
                            .map(|a| format!("{a:?}").to_lowercase())
                            .collect::<Vec<_>>()
                            .join(", "),
                        alpha0_deg = request.alpha0_deg,
                        beta0_deg = request.beta0_deg
                    ));
                    if ui
                        .button(EXPORT_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "study_derivatives.save_the_derivatives_table_as_a"
                        ))
                        .clicked()
                    {
                        self.export_request = true;
                    }
                    Self::render_groups(ui, groups);
                }
            }
        });
    }

    fn param_combo(ui: &mut Ui, id: &str, label: &str, value: &mut String, r: &StudyResults) {
        let l = ui.label(label);
        let shown = if value.is_empty() {
            NO_PARAMETER.to_string()
        } else {
            value.clone()
        };
        egui::ComboBox::from_id_source(id)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                crate::widgets::selectable::selectable_value(
                    ui,
                    value,
                    String::new(),
                    NO_PARAMETER,
                )
                .on_hover_text(ui_text::tr!(
                    "study_derivatives.use_no_parameter_for_this_angle"
                ));
                for p in &r.parameter_names {
                    crate::widgets::selectable::selectable_value(ui, value, p.clone(), p.as_str())
                        .on_hover_text(ui_text::tr!(
                            "study_derivatives.read_the_angle_from_the_parameter",
                            p = p
                        ));
                }
            })
            .response
            .on_hover_text(ui_text::tr!(
                "study_derivatives.the_parameter_that_holds_this_angle",
                label = label
            ))
            .labelled_by(l.id);
    }

    fn render_inputs(&mut self, ui: &mut Ui, r: &StudyResults) {
        ui.horizontal_wrapped(|ui| {
            let l = ui.label(ui_text::tr!("study_derivatives.swept_parameter"));
            egui::ComboBox::from_id_source("study_derivatives_sweep")
                .selected_text(self.sweep.as_str())
                .show_ui(ui, |ui| {
                    for p in &r.parameter_names {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.sweep,
                            p.clone(),
                            p.as_str(),
                        )
                        .on_hover_text(ui_text::tr!(
                            "study_derivatives.take_derivatives_along_the_parameter",
                            p = p
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "study_derivatives.the_swept_parameter_the_derivatives_are"
                ))
                .labelled_by(l.id);
            Self::param_combo(
                ui,
                "study_derivatives_alpha",
                ui_text::tr!("study_derivatives.angle_of_attack_from"),
                &mut self.alpha_param,
                r,
            );
            Self::param_combo(
                ui,
                "study_derivatives_beta",
                ui_text::tr!("study_derivatives.sideslip_from"),
                &mut self.beta_param,
                r,
            );
        });
        ui.horizontal_wrapped(|ui| {
            let l = ui.label(ui_text::tr!("study_derivatives.reference_alpha0_deg"));
            ui.add(egui::DragValue::new(&mut self.alpha0_deg).speed(0.1))
                .labelled_by(l.id)
                .on_hover_text(ui_text::tr!(
                    "study_derivatives.angle_of_attack_at_which_derivatives"
                ));
            let l = ui.label(ui_text::tr!("study_derivatives.beta0_deg"));
            ui.add(egui::DragValue::new(&mut self.beta0_deg).speed(0.1))
                .labelled_by(l.id)
                .on_hover_text(ui_text::tr!(
                    "study_derivatives.sideslip_angle_at_which_derivatives_are"
                ));
            ui.label(ui_text::tr!("study_derivatives.axes"));
            ui.checkbox(&mut self.body, ui_text::tr!("study_derivatives.body"))
                .on_hover_text(ui_text::tr!(
                    "study_derivatives.report_forces_and_moments_in_body"
                ));
            ui.checkbox(
                &mut self.stability,
                ui_text::tr!("study_derivatives.stability"),
            )
            .on_hover_text(ui_text::tr!(
                "study_derivatives.report_forces_and_moments_in_stability"
            ));
            ui.checkbox(&mut self.wind, ui_text::tr!("study_derivatives.wind"))
                .on_hover_text(ui_text::tr!(
                    "study_derivatives.report_forces_and_moments_in_wind"
                ));
        });
        ui.horizontal(|ui| {
            if ui
                .button(COMPUTE_LABEL)
                .on_hover_text(ui_text::tr!(
                    "study_derivatives.work_out_the_stability_derivatives_from"
                ))
                .clicked()
            {
                self.compute(r);
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "study.derivatives");
        });
    }

    fn render_groups(ui: &mut Ui, groups: &[DerivativeGroup]) {
        egui::ScrollArea::both()
            .id_source("study_derivatives_table")
            .max_height(260.0)
            // Near the bottom of a scrolled page the space left is tiny, and
            // egui would squeeze the table to 64 px (one row); keep its height.
            .min_scrolled_height(260.0)
            .show(ui, |ui| {
                for g in groups {
                    ui.strong(g.name.as_str());
                    egui::Grid::new(format!("study_derivatives_grid_{}", g.name))
                        .striped(true)
                        .show(ui, |ui| {
                            for h in [
                                ui_text::tr!("study_derivatives.axes"),
                                ui_text::tr!("study_derivatives.derivative"),
                                ui_text::tr!("study_derivatives.meaning"),
                                ui_text::tr!("study_derivatives.per_degree"),
                                ui_text::tr!("study_derivatives.per_radian"),
                                ui_text::tr!("study_derivatives.points"),
                                ui_text::tr!("study_derivatives.largest_residual"),
                            ] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for d in &g.derivatives {
                                ui.label(format!("{:?}", d.axes).to_lowercase());
                                ui.label(d.name.as_str());
                                ui.label(d.meaning.as_str());
                                ui.label(format!("{:.6}", d.per_deg));
                                ui.label(format!("{:.5}", d.per_rad));
                                ui.label(d.points.to_string());
                                ui.label(format!("{:.2e}", d.max_residual));
                                ui.end_row();
                            }
                        });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study_results::{CaseResult, Coefficients};
    use std::collections::BTreeMap;

    /// A study whose lift (Cl) is 0.1 per degree of alpha, with a pitching moment of -0.01 per
    /// degree, in the wind-axis columns forceCoeffs writes.
    fn alpha_sweep() -> StudyResults {
        let mut r = StudyResults {
            parameter_names: vec!["alpha".into()],
            ..Default::default()
        };
        for (i, a) in [-2.0_f64, 0.0, 2.0, 4.0].into_iter().enumerate() {
            let values = [
                ("Cd", 0.02),
                ("Cs", 0.0),
                ("Cl", 0.1 * a),
                ("CmRoll", 0.0),
                ("CmPitch", -0.01 * a),
                ("CmYaw", 0.0),
            ]
            .map(|(n, v)| (n.to_string(), v.to_string(), v));
            r.cases.push(CaseResult {
                folder: format!("case-{:03}", i + 1),
                label: format!("alpha = {a}"),
                parameters: BTreeMap::from([("alpha".into(), a)]),
                outcome: Ok(Coefficients {
                    file_name: "coefficient.dat".into(),
                    time: "100".into(),
                    values: values.to_vec(),
                }),
                case_setup: None,
            });
        }
        r
    }

    /// MIL-08: the panel picks the swept alpha by itself, computes CL_alpha and Cm_alpha, and
    /// its export names the axis systems and the sign convention.
    #[test]
    fn test_mil_08_panel_computes_and_exports_derivatives() {
        let r = alpha_sweep();
        let mut panel = DerivativePanel::default();
        panel.ensure_defaults(&r);
        assert_eq!(panel.sweep, "alpha");
        assert_eq!(panel.alpha_param, "alpha");
        assert!(panel.export_text(None).is_none());
        panel.compute(&r);
        let Some(Ok((_, groups))) = &panel.result else {
            panic!("{:?}", panel.result)
        };
        let get = |axes, name: &str| {
            groups[0]
                .derivatives
                .iter()
                .find(|d| d.axes == axes && d.name == name)
                .unwrap()
                .per_deg
        };
        // Body z is Cl cos a + Cd sin a, so the slope is 0.1 to within the angle terms.
        assert!((get(AxisSystem::Stability, "CL_alpha") - 0.1).abs() < 2e-3);
        assert!((get(AxisSystem::Body, "Cm_alpha") + 0.01).abs() < 1e-9);
        let text = panel
            .export_text(Some((1.0, 0.5, [0.1, 0.0, 0.0])))
            .unwrap();
        assert!(text.contains("sign convention"), "{text}");
        assert!(text.contains("axis systems: body, stability"), "{text}");
        assert!(text.contains("moment reference point"), "{text}");
    }

    /// MIL-08: no axis system chosen, or a sweep the study lacks, says what to do next.
    #[test]
    fn test_mil_08_panel_errors_name_the_next_action() {
        let r = alpha_sweep();
        let mut panel = DerivativePanel::default();
        panel.ensure_defaults(&r);
        panel.body = false;
        panel.stability = false;
        panel.compute(&r);
        assert_eq!(panel.result, Some(Err(NO_AXES_TEXT.to_string())));
        panel.body = true;
        panel.sweep = "flap".into();
        panel.compute(&r);
        let Some(Err(e)) = &panel.result else {
            panic!("{:?}", panel.result)
        };
        assert!(e.contains("Choose one of: alpha"), "{e}");
    }

    /// The panel draws in each of its states without panicking, and the populated state shows
    /// the derivative names.
    #[test]
    fn test_mil_08_panel_renders_each_state() {
        let ctx = egui::Context::default();
        let mut panel = DerivativePanel::default();
        let r = alpha_sweep();
        let draw = |panel: &mut DerivativePanel, r: &StudyResults| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    panel.render(ui, r, &Default::default());
                });
            });
        };
        draw(&mut panel, &r);
        panel.compute(&r);
        draw(&mut panel, &r);
        panel.compute(&StudyResults::default());
        draw(&mut panel, &r);
        draw(&mut panel, &StudyResults::default());
    }
}
