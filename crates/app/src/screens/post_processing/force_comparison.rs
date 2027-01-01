//! NUM-16: the Force Comparison section of Post-Processing. The user picks a direction and a
//! method (surface integral or momentum balance); the section shows the pressure, viscous and
//! total wall force along that direction by the surface integral, the force the walls must carry
//! for the whole domain's momentum to balance, and how far apart the two totals are. The same
//! numbers `orion flow-balance --force-direction --force-method` prints.
//!
//! The balance reads the mesh and the latest written time from disk, so it runs on its own
//! thread; the section shows a spinner and a Cancel button while it runs.

use super::*;
use post_processing::domain_balance::{domain_balance, ForceComparison, ForceMethod};

pub const FORCE_COMPARISON_TITLE: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_comparison_title");
pub const FORCE_COMPARISON_BUTTON: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_comparison_button");
pub const FORCE_COMPARISON_CANCEL: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_comparison_cancel");
pub const FORCE_COMPARISON_EMPTY: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_comparison_empty");
pub const FORCE_METHOD_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_method_label");
pub const FORCE_DIRECTION_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_direction_label");
pub const FORCE_DENSITY_LABEL: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_density_label");
pub const FORCE_COMPRESSIBLE_NOTE: ui_text::Text =
    ui_text::text!("post_processing.force_comparison.force_compressible_note");

/// The two methods a user can select, in the order the section lists them.
const METHODS: [ForceMethod; 2] = [ForceMethod::SurfaceIntegral, ForceMethod::MomentumBalance];

/// The balance running on its own thread.
struct Job {
    rx: mpsc::Receiver<Result<ForceComparison, String>>,
}

/// The section's inputs as typed, the running balance and the last result.
pub struct ForceComparisonPanel {
    pub direction: [String; 3],
    pub density: String,
    pub method: ForceMethod,
    /// The first problem with the inputs, shown next to them.
    pub input_error: Option<String>,
    /// The last comparison, or why it could not be made.
    pub result: Option<Result<ForceComparison, String>>,
    job: Option<Job>,
    /// Set by a failed submission so that the first invalid field takes the focus.
    focus_invalid: Option<usize>,
}

impl Default for ForceComparisonPanel {
    fn default() -> Self {
        Self {
            direction: ["1".into(), "0".into(), "0".into()],
            density: "1".into(),
            method: ForceMethod::SurfaceIntegral,
            input_error: None,
            result: None,
            job: None,
            focus_invalid: None,
        }
    }
}

impl ForceComparisonPanel {
    /// Whether the balance is still being worked out.
    pub fn running(&self) -> bool {
        self.job.is_some()
    }

    /// Forgets the last result and any running balance (a different case was opened).
    pub fn clear(&mut self) {
        self.result = None;
        self.input_error = None;
        self.job = None;
        self.focus_invalid = None;
    }

    /// The typed direction and density, or the first problem with them: its field (0 to 2 for
    /// the direction, 3 for the density) and the text that names the fix.
    pub fn parsed(&self, compressible: bool) -> Result<([f64; 3], f64), (usize, String)> {
        let mut direction = [0.0; 3];
        for (i, text) in self.direction.iter().enumerate() {
            direction[i] = text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    (
                        i,
                        ui_text::tr!(
                            "post_processing.force_comparison.the_force_direction_is_not_a",
                            i = ["x", "y", "z"][i],
                            text = text.trim()
                        ),
                    )
                })?;
        }
        if direction.iter().all(|v| *v == 0.0) {
            return Err((
                0,
                ui_text::tr!("post_processing.force_comparison.the_force_direction_has_no_length")
                    .to_string(),
            ));
        }
        let density = if compressible {
            1.0
        } else {
            self.density
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.0)
                .ok_or_else(|| {
                    (
                        3,
                        ui_text::tr!(
                            "post_processing.force_comparison.the_fluid_density_must_be_a",
                            density = self.density.trim()
                        ),
                    )
                })?
        };
        Ok((direction, density))
    }

    /// Starts the comparison for `case_dir` on its own thread, or records the first problem with
    /// the inputs. `compressible` says p is in Pa (the density is then the solver's own).
    pub fn start(&mut self, case_dir: &Path, compressible: bool) {
        let (direction, density) = match self.parsed(compressible) {
            Ok(v) => v,
            Err((field, why)) => {
                self.input_error = Some(why);
                self.focus_invalid = Some(field);
                return;
            }
        };
        self.input_error = None;
        let (tx, rx) = mpsc::channel();
        let case = case_dir.to_path_buf();
        std::thread::spawn(move || {
            let result = domain_balance(&case, density, compressible)
                .and_then(|d| d.momentum.force_comparison(direction));
            let _ = tx.send(result);
        });
        self.job = Some(Job { rx });
    }

    /// Collects a finished comparison; `true` while one is still running.
    pub fn poll(&mut self) -> bool {
        let Some(job) = &self.job else {
            return false;
        };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return true,
            Err(mpsc::TryRecvError::Disconnected) => Err(ui_text::tr!(
                "post_processing.force_comparison.the_force_comparison_stopped_unexpectedly"
            )
            .to_string()),
        };
        self.job = None;
        self.result = Some(result);
        false
    }

    /// Gives up on the running comparison; its result is thrown away when it arrives.
    pub fn cancel(&mut self) {
        self.job = None;
    }
}

/// One line per number of the comparison, in the unit of the case's p.
pub fn comparison_lines(c: &ForceComparison, method: ForceMethod, unit: &str) -> Vec<String> {
    let fmt = |v: f64| format!("{} {unit}", format_significant(v));
    let mut lines = vec![
        ui_text::tr!(
            "post_processing.force_comparison.pressure_force",
            pressure = fmt(c.pressure)
        ),
        ui_text::tr!(
            "post_processing.force_comparison.viscous_force",
            viscous = fmt(c.viscous)
        ),
        ui_text::tr!(
            "post_processing.force_comparison.total_surface_integral",
            surface_total = fmt(c.surface_total)
        ),
        ui_text::tr!(
            "post_processing.force_comparison.total_momentum_balance",
            momentum_balance = fmt(c.momentum_balance)
        ),
        ui_text::tr!(
            "post_processing.force_comparison.the_two_totals_differ_by_percent",
            difference_percent = format_significant(c.difference_percent)
        ),
        ui_text::tr!(
            "post_processing.force_comparison.selected_method",
            label = method.label(),
            method = fmt(c.selected(method))
        ),
    ];
    if !c.viscous_included {
        lines.push(
            ui_text::tr!("post_processing.force_comparison.the_viscous_force_is_zero_because")
                .to_string(),
        );
    }
    lines
}

impl PostProcessing {
    /// Whether the loaded case's pressure is a static pressure in Pa (a compressible solver).
    fn force_case_is_compressible(&self) -> bool {
        self.fields.as_ref().is_some_and(|f| f.unit("p") == "Pa")
    }

    /// NUM-16: the Force Comparison section.
    pub fn render_force_comparison(&mut self, ui: &mut egui::Ui) {
        let running = self.force_cmp.poll();
        if running {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        let compressible = self.force_case_is_compressible();
        let unit = if compressible { "N" } else { "m⁴/s²" };
        let loaded = self.poly_mesh.is_some();
        let case_dir = self.case_dir.clone();
        let mut start = false;
        let mut cancel = false;
        let panel = &mut self.force_cmp;
        egui::CollapsingHeader::new(egui::RichText::new(FORCE_COMPARISON_TITLE).strong())
            .default_open(false)
            .show_remembered(ui, "post_processing/force_comparison", |ui| {
                if !loaded {
                    ui.label(ui_text::tr!("post_processing.force_comparison.no_case_is_loaded"));
                    return;
                }
                let focus = panel.focus_invalid.take();
                egui::Grid::new("force_comparison_inputs").show(ui, |ui| {
                    let l = ui.label(FORCE_DIRECTION_LABEL);
                    ui.horizontal(|ui| {
                        for (i, (axis, v)) in ["x", "y", "z"]
                            .iter()
                            .zip(panel.direction.iter_mut())
                            .enumerate()
                        {
                            let r = ui
                                .add(egui::TextEdit::singleline(v).desired_width(60.0))
                                .labelled_by(l.id)
                                .on_hover_text(format!("{FORCE_DIRECTION_LABEL}: {axis}"));
                            if focus == Some(i) {
                                r.request_focus();
                            }
                        }
                    });
                    ui.end_row();
                    let l = ui.label(FORCE_METHOD_LABEL);
                    ui.horizontal(|ui| {
                        for m in METHODS {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut panel.method,
                                m,
                                m.label(),
                            )
                            .on_hover_text(match m {
                                ForceMethod::SurfaceIntegral => {
                                    ui_text::tr!("post_processing.force_comparison.add_up_pressure_and_friction_over")
                                }
                                ForceMethod::MomentumBalance => {
                                    ui_text::tr!("post_processing.force_comparison.infer_the_force_from_momentum_crossing")
                                }
                            });
                        }
                    })
                    .response
                    .labelled_by(l.id);
                    ui.end_row();
                    if compressible {
                        ui.label("");
                        ui.label(FORCE_COMPRESSIBLE_NOTE);
                    } else {
                        let l = ui.label(FORCE_DENSITY_LABEL);
                        let r = ui
                            .add(egui::TextEdit::singleline(&mut panel.density).desired_width(80.0))
                            .on_hover_text(ui_text::tr!("post_processing.force_comparison.set_the_fluid_density_used_by"))
                            .labelled_by(l.id);
                        if focus == Some(3) {
                            r.request_focus();
                        }
                    }
                    ui.end_row();
                });
                if let Some(e) = &panel.input_error {
                    ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                }
                ui.horizontal(|ui| {
                    start = add_enabled_skippable(
                        ui,
                        !running,
                        egui::Button::new(FORCE_COMPARISON_BUTTON),
                    )
                    .on_hover_text(ui_text::tr!("post_processing.force_comparison.work_out_the_force_both_ways"))
                    .on_disabled_hover_text(ui_text::tr!("post_processing.force_comparison.a_comparison_is_already_running"))
                    .clicked();
                    if running {
                        ui.spinner();
                        ui.label(ui_text::tr!("post_processing.force_comparison.working_out_the_momentum_balance"));
                        cancel = ui
                            .button(FORCE_COMPARISON_CANCEL)
                            .on_hover_text(ui_text::tr!("post_processing.force_comparison.stop_the_force_comparison"))
                            .clicked();
                    }
                });
                match &panel.result {
                    None => {
                        if !running {
                            ui.label(FORCE_COMPARISON_EMPTY);
                        }
                    }
                    Some(Err(e)) => {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    Some(Ok(c)) => {
                        for line in comparison_lines(c, panel.method, unit) {
                            ui.label(line);
                        }
                    }
                }
            });
        if start {
            self.force_cmp.start(&case_dir, compressible);
        }
        if cancel {
            self.force_cmp.cancel();
        }
    }
}
