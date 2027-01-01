//! FAA-10: the "Envelope load cases" form of the Study matrix. The user enters the design
//! speeds, the load factors, the gust points and the altitudes of a flight envelope;
//! `study::envelope` gives the corner points as flow conditions, and pressing Make load cases
//! turns them into the study's explicit cases: each sets the Mach number and altitude parameters
//! (and the angle of attack with a lift model) and carries the label of its envelope point.

use crate::screens::study_matrix::parse_values;
use crate::widgets::group::GroupExt;
use egui::Ui;
use std::collections::BTreeMap;
use study::envelope::{cases, Envelope, GustPoint, LiftModel};
use study::parameters::format_number;
use study::{ParameterKind, ParameterSet};

// not-ui-text: section name, matched with options.csv
pub const HEADING: &str = "Envelope load cases";
pub const MAKE_LABEL: ui_text::Text = ui_text::text!("study_envelope.make_label");
pub const GUST_HINT: &str = "C 130 0.8; D 160 0.6";

/// The form's text fields.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvelopeForm {
    pub v_a: String,
    pub v_c: String,
    pub v_d: String,
    pub n_max: String,
    pub n_min: String,
    /// `name speed delta_n` entries separated by `;`.
    pub gust: String,
    pub altitudes: String,
    /// The optional lift model; all three empty means none.
    pub wing_loading: String,
    pub cl_alpha: String,
    pub alpha_zero: String,
    /// The last press's outcome.
    pub note: Option<Result<String, String>>,
}

impl Default for EnvelopeForm {
    fn default() -> Self {
        Self {
            v_a: String::new(),
            v_c: String::new(),
            v_d: String::new(),
            n_max: "2.5".into(),
            n_min: "-1".into(),
            gust: String::new(),
            altitudes: "0".into(),
            wing_loading: String::new(),
            cl_alpha: String::new(),
            alpha_zero: String::new(),
            note: None,
        }
    }
}

/// The rows a press makes: the case settings texts and the point labels.
pub type MadeCases = (Vec<BTreeMap<String, f64>>, Vec<String>);

fn number(name: &str, text: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ui_text::tr!("study_envelope.is_not_a_number_enter_as", name = name))
}

/// The gust points of `text` (`C 130 0.8; D 160 0.6`).
pub fn parse_gust(text: &str) -> Result<Vec<GustPoint>, String> {
    let mut out = Vec::new();
    for entry in text.split(';').map(str::trim).filter(|e| !e.is_empty()) {
        let parts: Vec<&str> = entry.split_whitespace().collect();
        let [name, speed, delta] = parts[..] else {
            return Err(ui_text::tr!(
                "study_envelope.is_not_a_gust_point_write",
                entry = entry,
                GUST_HINT = GUST_HINT
            ));
        };
        out.push(GustPoint {
            name: name.to_string(),
            eas_mps: number(
                &ui_text::tr!("study_envelope.the_speed_of_gust", name = name),
                speed,
            )?,
            delta_n: number(
                &ui_text::tr!("study_envelope.the_increment_of_gust", name = name),
                delta,
            )?,
        });
    }
    Ok(out)
}

impl EnvelopeForm {
    /// The envelope the fields describe.
    pub fn envelope(&self) -> Result<Envelope, String> {
        let lift = if [&self.wing_loading, &self.cl_alpha, &self.alpha_zero]
            .iter()
            .all(|t| t.trim().is_empty())
        {
            None
        } else {
            Some(LiftModel {
                wing_loading_pa: number(
                    ui_text::tr!("study_envelope.the_wing_loading"),
                    &self.wing_loading,
                )?,
                cl_alpha_per_deg: number(
                    ui_text::tr!("study_envelope.the_lift_curve_slope"),
                    &self.cl_alpha,
                )?,
                alpha_zero_lift_deg: if self.alpha_zero.trim().is_empty() {
                    0.0
                } else {
                    number(
                        ui_text::tr!("study_envelope.the_zero_lift_angle"),
                        &self.alpha_zero,
                    )?
                },
            })
        };
        Ok(Envelope {
            v_a_mps: number("V_A", &self.v_a)?,
            v_c_mps: number("V_C", &self.v_c)?,
            v_d_mps: number("V_D", &self.v_d)?,
            n_max: number(
                ui_text::tr!("study_envelope.the_positive_load_factor"),
                &self.n_max,
            )?,
            n_min: number(
                ui_text::tr!("study_envelope.the_negative_load_factor"),
                &self.n_min,
            )?,
            gust: parse_gust(&self.gust)?,
            altitudes_m: parse_values(&self.altitudes)
                .map_err(|e| ui_text::tr!("study_envelope.the_altitudes_are_not_a_list", e = e))?,
            lift,
        })
    }

    /// The study cases of the envelope for the parameters of `set`: each case sets the first
    /// Mach number parameter and the first altitude parameter (and the first angle of attack
    /// with a lift model). The error names the parameter to add.
    pub fn make(&self, set: &ParameterSet) -> Result<MadeCases, String> {
        let envelope = self.envelope()?;
        let name_of = |kind: ParameterKind, what: &str| {
            set.parameters
                .iter()
                .find(|p| p.kind == kind && p.expression.is_none())
                .map(|p| p.name.clone())
                .ok_or_else(|| {
                    ui_text::tr!("study_envelope.the_study_has_no_parameter_add", what = what)
                })
        };
        let mach = name_of(
            ParameterKind::Mach,
            ui_text::tr!("study_envelope.mach_number"),
        )?;
        let altitude = name_of(ParameterKind::Altitude, "altitude")?;
        let alpha = match envelope.lift {
            Some(_) => Some(name_of(
                ParameterKind::Alpha,
                ui_text::tr!("study_envelope.angle_of_attack"),
            )?),
            None => None,
        };
        let made = cases(&envelope)?;
        let mut rows = Vec::new();
        let mut labels = Vec::new();
        for c in made {
            let mut row =
                BTreeMap::from([(mach.clone(), c.mach), (altitude.clone(), c.altitude_m)]);
            if let (Some(name), Some(a)) = (&alpha, c.alpha_deg) {
                row.insert(name.clone(), a);
            }
            // The rows are text with 6 decimals: the study runs the values the rows show.
            for v in row.values_mut() {
                *v = format_number(*v).parse().unwrap_or(*v);
            }
            rows.push(row);
            labels.push(c.label);
        }
        Ok((rows, labels))
    }

    /// Draws the form; `Some` when Make load cases was pressed and made cases.
    pub fn render(
        &mut self,
        ui: &mut Ui,
        set: &ParameterSet,
        view: &crate::option_panel::PanelView,
    ) -> Option<MadeCases> {
        let mut made = None;
        let error = ui.visuals().error_fg_color;
        let header = egui::CollapsingHeader::new(HEADING).default_open(false);
        let header = view.collapsing(crate::screens::study_parameters::PANEL, HEADING, header)?;
        header.show_remembered(ui, "study_envelope/envelope", |ui| {
            ui.label(ui_text::tr!(
                "study_envelope.enter_the_design_speeds_as_equivalent"
            ));
            let field = |ui: &mut Ui, label: &str, text: &mut String, hint: &str, w: f32| {
                let l = ui.label(label);
                ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width(w)
                        .hint_text(hint),
                )
                .labelled_by(l.id);
            };
            ui.horizontal_wrapped(|ui| {
                field(ui, "V_A (m/s)", &mut self.v_a, "90", 60.0);
                field(ui, "V_C (m/s)", &mut self.v_c, "130", 60.0);
                field(ui, "V_D (m/s)", &mut self.v_d, "160", 60.0);
                field(
                    ui,
                    ui_text::tr!("study_envelope.positive_load_factor"),
                    &mut self.n_max,
                    "2.5",
                    50.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_envelope.negative_load_factor"),
                    &mut self.n_min,
                    "-1",
                    50.0,
                );
            });
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("study_envelope.gust_points"),
                    &mut self.gust,
                    GUST_HINT,
                    220.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_envelope.altitudes_m"),
                    &mut self.altitudes,
                    "0, 9000",
                    120.0,
                );
            });
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("study_envelope.wing_loading_pa_optional"),
                    &mut self.wing_loading,
                    "3000",
                    60.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_envelope.lift_slope_per_deg"),
                    &mut self.cl_alpha,
                    "0.1",
                    50.0,
                );
                field(
                    ui,
                    ui_text::tr!("study_envelope.zero_lift_angle_deg"),
                    &mut self.alpha_zero,
                    "0",
                    50.0,
                );
            });
            if ui
                .button(MAKE_LABEL)
                .on_hover_text(ui_text::tr!(
                    "study_envelope.replace_the_list_of_cases_with"
                ))
                .clicked()
            {
                match self.make(set) {
                    Ok(m) => {
                        self.note = Some(Ok(ui_text::tr!(
                            "study_envelope.made_from_the_envelope_check_the",
                            m = crate::screens::study_matrix::cases_text(m.0.len())
                        )));
                        made = Some(m);
                    }
                    Err(e) => self.note = Some(Err(e)),
                }
            }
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
        made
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
        set.add(Parameter::new("h", ParameterKind::Altitude, 0.0))
            .unwrap();
        set
    }

    fn form() -> EnvelopeForm {
        EnvelopeForm {
            v_a: "90".into(),
            v_c: "130".into(),
            v_d: "160".into(),
            gust: "C 130 0.8".into(),
            altitudes: "0, 9000".into(),
            ..Default::default()
        }
    }

    /// FAA-10: the form's 6 corner points at 2 altitudes become 12 explicit cases, each setting
    /// the Mach number and altitude parameters and carrying its envelope point label, which the
    /// study matrix keeps on the case.
    #[test]
    fn test_faa_10_form_makes_twelve_labelled_cases_for_the_study() {
        let set = set();
        let (rows, labels) = form().make(&set).unwrap();
        assert_eq!((rows.len(), labels.len()), (12, 12));
        assert_eq!(labels[0], "A at 0 m, n = 2.5");
        assert_eq!(rows[0]["h"], 0.0);
        assert!((rows[0]["M"] - 90.0 / 340.294).abs() < 1e-5);
        let matrix = study::StudyMatrix::Explicit {
            cases: rows,
            labels,
        };
        let cases = matrix.cases(&set).unwrap();
        assert_eq!(cases.len(), 12);
        assert!(cases[2].label().starts_with("E at 0 m, n = 0 (M = "));
        assert!(cases.iter().all(|c| c.point.is_some()));
    }

    /// FAA-10: a missing parameter, a bad number and a bad gust entry each name the next step.
    #[test]
    fn test_faa_10_form_errors_name_the_next_step() {
        assert!(form()
            .make(&ParameterSet::default())
            .unwrap_err()
            .contains("Add one under Parameters"));
        let mut f = form();
        f.v_a = "fast".into();
        assert!(f.make(&set()).unwrap_err().contains("V_A is not a number"));
        let mut f = form();
        f.gust = "C 130".into();
        assert!(f.make(&set()).unwrap_err().contains("not a gust point"));
        let mut f = form();
        f.wing_loading = "3000".into();
        assert!(f.make(&set()).unwrap_err().contains("lift-curve slope"));
        f.cl_alpha = "0.1".into();
        assert!(f
            .make(&set())
            .unwrap_err()
            .contains("angle of attack parameter"));
    }
}
