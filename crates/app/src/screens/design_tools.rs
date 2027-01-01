//! NUM-11, INT-12, INT-14, PRJ-03, NUM-08 / NUM-10: the Study panel's "Study design and
//! optimization" section. These were command-line only (`orion lhs-design`, `propagate-uncertainty`,
//! `surrogate`, `optimize`, `branch-case`, `compare-study`). Each part here calls the same
//! function the command calls, shows the same text, and keeps long work (a search that runs a
//! program per evaluation, a case copy) on a background thread with progress, so the window
//! stays responsive.
//!
//! The section is one collapsed group of the Study panel, so the Case Setup scroll grows by one
//! line until it is opened.

use crate::study_results::StudyResults;
use crate::widgets::group::GroupExt;
use crate::widgets::tool_button::{self, Icon};
use case_writer::units::LengthUnit;
use case_writer::wizard_state::WizardState;
use egui::Ui;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

/// The section's heading.
// not-ui-text: section name, matched with options.csv
pub const HEADING: &str = "Study design and optimization";
pub const INTRO_TEXT: ui_text::Text = ui_text::text!("design_tools.intro_text");
pub const NO_RESULTS_TEXT: ui_text::Text = ui_text::text!("design_tools.no_results_text");
pub const NO_COEFFICIENT_TEXT: ui_text::Text = ui_text::text!("design_tools.no_coefficient_text");

pub const LHS_HEADING: ui_text::Text = ui_text::text!("design_tools.lhs_heading");
pub const LHS_WRITE_LABEL: ui_text::Text = ui_text::text!("design_tools.lhs_write_label");
pub const LHS_USE_LABEL: ui_text::Text = ui_text::text!("design_tools.lhs_use_label");
pub const LHS_EXPORT_LABEL: ui_text::Text = ui_text::text!("design_tools.lhs_export_label");
pub const SURROGATE_HEADING: ui_text::Text = ui_text::text!("design_tools.surrogate_heading");
pub const UNCERTAINTY_LABEL: ui_text::Text = ui_text::text!("design_tools.uncertainty_label");
pub const SURROGATE_LABEL: ui_text::Text = ui_text::text!("design_tools.surrogate_label");
pub const SURROGATE_EXPORT_LABEL: ui_text::Text =
    ui_text::text!("design_tools.surrogate_export_label");
pub const OPTIMIZE_HEADING: ui_text::Text = ui_text::text!("design_tools.optimize_heading");
pub const OPTIMIZE_RUN_LABEL: ui_text::Text = ui_text::text!("design_tools.optimize_run_label");
pub const OPTIMIZE_STOP_LABEL: ui_text::Text = ui_text::text!("design_tools.optimize_stop_label");
pub const OPTIMIZE_EXPORT_LABEL: ui_text::Text =
    ui_text::text!("design_tools.optimize_export_label");
pub const BRANCH_HEADING: ui_text::Text = ui_text::text!("design_tools.branch_heading");
pub const BRANCH_LABEL: ui_text::Text = ui_text::text!("design_tools.branch_label");
pub const BRANCH_CHOOSE_LABEL: ui_text::Text = ui_text::text!("design_tools.branch_choose_label");
pub const COMPARE_HEADING: ui_text::Text = ui_text::text!("design_tools.compare_heading");
pub const COMPARE_MAKE_LABEL: ui_text::Text = ui_text::text!("design_tools.compare_make_label");
pub const COMPARE_READ_LABEL: ui_text::Text = ui_text::text!("design_tools.compare_read_label");

/// What `branch_case` can change, as `(name for --set, what the user reads)`.
pub const BRANCH_PARAMETERS: [(&str, ui_text::Text); 7] = [
    ("speed", ui_text::text!("design_tools.inlet_speed_m_s")),
    (
        "alpha",
        ui_text::text!("design_tools.angle_of_attack_degrees"),
    ),
    (
        "beta",
        ui_text::text!("design_tools.sideslip_angle_degrees"),
    ),
    ("end_time", ui_text::text!("design_tools.end_time")),
    ("delta_t", ui_text::text!("design_tools.time_step")),
    (
        "write_interval",
        ui_text::text!("design_tools.write_interval"),
    ),
    (
        "kinematic_viscosity",
        ui_text::text!("design_tools.kinematic_viscosity_m_s"),
    ),
];

/// BAS-09: the unit of the branch's "New value" for the parameter chosen (`BRANCH_PARAMETERS`
/// index); the three run controls take the source case's.
fn branch_unit(parameter: usize, case_dir: &std::path::Path) -> &'static str {
    let run = || crate::screens::run_monitoring::live_parameter_units(case_dir);
    match BRANCH_PARAMETERS[parameter.min(BRANCH_PARAMETERS.len() - 1)].0 {
        "speed" => "m/s",
        "alpha" | "beta" => "deg",
        "end_time" => run()[0],
        "write_interval" => run()[1],
        "delta_t" => run()[2],
        _ => "m²/s",
    }
}

/// Background work: one result comes back, `progress` is a line the worker updates, `cancel` is
/// set by the user's Stop.
struct Job<T> {
    rx: mpsc::Receiver<T>,
    progress: Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
}

impl<T: Send + 'static> Job<T> {
    fn spawn(
        ctx: &egui::Context,
        work: impl FnOnce(&AtomicBool, &Mutex<String>) -> T + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (p, c, ctx) = (progress.clone(), cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work(&c, &p));
            ctx.request_repaint();
        });
        Job {
            rx,
            progress,
            cancel,
        }
    }

    fn poll(&self) -> Option<T> {
        self.rx.try_recv().ok()
    }

    fn progress_text(&self) -> String {
        self.progress.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// What the app tells the section each frame.
pub struct Inputs<'a> {
    /// The case Case Setup writes (the base of a branch and of a comparison).
    pub case_dir: &'a Path,
    /// The finished study's results, when they have been read.
    pub results: Option<&'a StudyResults>,
    /// The study's own parameters (a design over another name will not run).
    pub parameter_names: Vec<String>,
    pub wizard: &'a WizardState,
    pub unit: Option<LengthUnit>,
    pub view: &'a crate::option_panel::PanelView,
}

/// A file the section wants written; the app asks where, then calls `save`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsvRequest {
    Design,
    Surrogate,
    Optimization,
}

impl CsvRequest {
    pub fn default_name(self) -> &'static str {
        match self {
            CsvRequest::Design => "lhs-design.csv",
            CsvRequest::Surrogate => "surrogate-table.csv",
            CsvRequest::Optimization => "optimization.csv",
        }
    }
}

/// One design case: a value per parameter.
pub type Case = std::collections::BTreeMap<String, f64>;

/// The result of a background branch: the one-line summary or the problem.
type Branched = Result<String, String>;
/// The result of making the comparison cases.
type Made = Result<
    (
        PathBuf,
        crate::compare_study::CompareKind,
        Vec<(PathBuf, String)>,
    ),
    String,
>;

#[derive(Default)]
pub struct DesignTools {
    // Latin hypercube
    pub lhs_vars: String,
    pub lhs_samples: String,
    pub lhs_seed: String,
    /// The design made last: its cases and its text.
    pub lhs_cases: Vec<Case>,
    pub lhs_note: Option<Result<String, String>>,
    /// Set by "Use as study cases": the app puts the cases into the study matrix.
    pub use_cases: Option<(Vec<Case>, Vec<String>)>,
    // Uncertainty and surrogate
    pub coefficient: String,
    pub surrogate_params: String,
    pub surrogate_point: String,
    pub surrogate_note: Option<Result<String, String>>,
    surrogate_table: Option<String>,
    // Optimization
    pub opt_vars: String,
    pub opt_evaluator: String,
    pub opt_evaluator_args: String,
    pub opt_evals: String,
    pub opt_tolerance: String,
    pub opt_tool: String,
    pub opt_tool_args: String,
    opt_job: Option<Job<Result<study::optimize::Optimum, String>>>,
    pub opt_note: Option<Result<String, String>>,
    opt_csv: Option<String>,
    // Branch
    pub branch_parameter: usize,
    pub branch_value: String,
    pub branch_target: String,
    pub branch_choose_request: bool,
    branch_job: Option<Job<Branched>>,
    pub branch_note: Option<Result<String, String>>,
    // Compare
    pub compare_kind: Option<crate::compare_study::CompareKind>,
    compare_job: Option<Job<Made>>,
    /// The comparison cases made and waiting to join the run queue (case folder, label).
    pub queue_cases: Vec<(PathBuf, String)>,
    compare_study: Option<(PathBuf, crate::compare_study::CompareKind)>,
    pub compare_note: Option<Result<String, String>>,
    pub compare_table: Option<String>,
    /// The file the section wants written (the app asks where, then calls `save`).
    pub csv_request: Option<CsvRequest>,
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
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

fn area(ui: &mut Ui, label: &str, text: &mut String, hint: &str) {
    let l = ui.label(label);
    ui.add(
        egui::TextEdit::multiline(text)
            .desired_rows(2)
            .desired_width(360.0)
            .hint_text(hint),
    )
    .labelled_by(l.id)
    .on_hover_text(crate::widgets::enter_hover(label));
}

fn show_note(ui: &mut Ui, note: &Option<Result<String, String>>) {
    match note {
        Some(Ok(text)) => {
            ui.label(text.as_str());
        }
        Some(Err(problem)) => {
            ui.colored_label(ui.visuals().error_fg_color, problem.as_str());
        }
        None => {}
    }
}

impl DesignTools {
    /// The tables a finished fit and search leave, so their export buttons are on.
    #[cfg(test)]
    pub(crate) fn tables_for_test(&mut self, csv: &str) {
        self.surrogate_table = Some(csv.to_string());
        self.opt_csv = Some(csv.to_string());
    }

    /// Reads a count field, or the sentence that names the fix.
    fn count(text: &str, what: &str, default: usize) -> Result<usize, String> {
        let t = text.trim();
        if t.is_empty() {
            return Ok(default);
        }
        t.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(|| {
            ui_text::tr!(
                "design_tools.is_not_a_whole_number_above",
                t = t,
                what = what
            )
        })
    }

    /// NUM-11: the design the fields describe, as cases.
    pub fn make_design(&mut self, parameter_names: &[String]) {
        let result = (|| {
            let vars = lines(&self.lhs_vars)
                .iter()
                .map(|v| crate::study_design::parse_variable(v))
                .collect::<Result<Vec<_>, String>>()?;
            if vars.is_empty() {
                return Err(
                    ui_text::tr!("design_tools.give_at_least_one_parameter_one").to_string()
                );
            }
            let samples = Self::count(
                &self.lhs_samples,
                ui_text::tr!("design_tools.number_of_samples"),
                20,
            )?;
            let seed = Self::count(&self.lhs_seed, "seed", 1)? as u64;
            let cases = study::sampling::design(&vars, samples, seed)?;
            Ok((vars, cases, samples, seed))
        })();
        match result {
            Ok((vars, cases, samples, seed)) => {
                let missing: Vec<&str> = vars
                    .iter()
                    .map(|v| v.parameter.as_str())
                    .filter(|n| !parameter_names.iter().any(|p| p == n))
                    .collect();
                let mut text = ui_text::tr!(
                    "design_tools.a_latin_hypercube_design_of_samples",
                    samples = samples,
                    vars = vars.len(),
                    else_value = if vars.len() == 1 { "" } else { "s" },
                    seed = seed
                );
                if !missing.is_empty() {
                    text.push_str(&ui_text::tr!(
                        "design_tools.the_study_has_no_parameter_named",
                        missing = missing.join(", ")
                    ));
                }
                self.lhs_cases = cases;
                self.lhs_note = Some(Ok(text));
            }
            Err(problem) => {
                self.lhs_cases.clear();
                self.lhs_note = Some(Err(problem));
            }
        }
    }

    /// NUM-11: the design as the CSV `orion lhs-design` writes.
    pub fn design_csv(&self) -> Result<String, String> {
        let vars = lines(&self.lhs_vars)
            .iter()
            .map(|v| crate::study_design::parse_variable(v))
            .collect::<Result<Vec<_>, String>>()?;
        let samples = Self::count(
            &self.lhs_samples,
            ui_text::tr!("design_tools.number_of_samples"),
            20,
        )?;
        let seed = Self::count(&self.lhs_seed, "seed", 1)? as u64;
        crate::study_design::design_csv(&vars, samples, seed)
    }

    fn surrogate_inputs<'a>(
        &self,
        results: Option<&'a StudyResults>,
    ) -> Result<(&'a StudyResults, String), String> {
        let results = results.ok_or(NO_RESULTS_TEXT)?;
        let coefficient = if self.coefficient.is_empty() {
            results
                .coefficient_names
                .first()
                .cloned()
                .ok_or(NO_COEFFICIENT_TEXT)?
        } else {
            self.coefficient.clone()
        };
        Ok((results, coefficient))
    }

    /// NUM-11: the mean and variance of the coefficient over the finished cases.
    pub fn propagate(&mut self, results: Option<&StudyResults>) {
        self.surrogate_table = None;
        self.surrogate_note = Some(
            self.surrogate_inputs(results)
                .and_then(|(r, c)| crate::study_design::propagation_text(r, &c)),
        );
    }

    /// INT-14: the surrogate over the chosen parameters, its model error, and the prediction at
    /// the point when one is given.
    pub fn fit(&mut self, results: Option<&StudyResults>) {
        let outcome = self.surrogate_inputs(results).and_then(|(r, c)| {
            let params: Vec<String> = self
                .surrogate_params
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect();
            let s = crate::study_design::fit_surrogate(r, &c, &params)?;
            let at = match self.surrogate_point.trim() {
                "" => None,
                point => Some(crate::study_design::parse_point(point)?),
            };
            let text = crate::study_design::surrogate_text(&s, &c, at.as_ref())?;
            Ok((text, s.table_csv()))
        });
        match outcome {
            Ok((text, csv)) => {
                self.surrogate_table = Some(csv);
                self.surrogate_note = Some(Ok(text));
            }
            Err(problem) => {
                self.surrogate_table = None;
                self.surrogate_note = Some(Err(problem));
            }
        }
    }

    /// INT-12: starts the search on a background thread.
    pub fn start_search(&mut self, ctx: &egui::Context) {
        if self.opt_job.is_some() {
            return;
        }
        let evals = match Self::count(
            &self.opt_evals,
            ui_text::tr!("design_tools.number_of_evaluations"),
            20,
        ) {
            Ok(n) => n,
            Err(e) => {
                self.opt_note = Some(Err(e));
                return;
            }
        };
        let tolerance = match self.opt_tolerance.trim() {
            "" => Ok(0.0),
            t => t
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .ok_or(ui_text::tr!(
                    "design_tools.is_not_a_tolerance_type_a",
                    t = t
                )),
        };
        let tolerance = match tolerance {
            Ok(t) => t,
            Err(e) => {
                self.opt_note = Some(Err(e));
                return;
            }
        };
        let vars = lines(&self.opt_vars);
        let evaluator = self.opt_evaluator.trim().to_string();
        if vars.is_empty() || evaluator.is_empty() {
            self.opt_note = Some(Err(if vars.is_empty() {
                ui_text::tr!("design_tools.give_at_least_one_parameter_with").to_string()
            } else {
                ui_text::tr!("design_tools.give_the_evaluator_program_the_program").to_string()
            }));
            return;
        }
        let evaluator_args = lines(&self.opt_evaluator_args);
        let tool = Some(self.opt_tool.trim().to_string()).filter(|t| !t.is_empty());
        let tool_args = lines(&self.opt_tool_args);
        self.opt_note = None;
        self.opt_csv = None;
        self.opt_job = Some(Job::spawn(ctx, move |cancel, progress| {
            let request = crate::study_design::SearchRequest {
                vars: &vars,
                evaluator: &evaluator,
                evaluator_args: &evaluator_args,
                evals,
                tolerance,
                tool: tool.as_deref(),
                tool_args: &tool_args,
            };
            crate::study_design::search(&request, cancel, &mut |count, result| {
                if let Ok(mut p) = progress.lock() {
                    *p = match result {
                        Ok(v) => ui_text::tr!(
                            "design_tools.evaluation_of_objective",
                            count = count,
                            evals = evals,
                            v = v
                        ),
                        Err(e) => ui_text::tr!(
                            "design_tools.evaluation_of_failed",
                            count = count,
                            evals = evals,
                            e = e
                        ),
                    };
                }
            })
        }));
    }

    /// INT-12: takes the finished search, when there is one.
    pub fn poll_search(&mut self) {
        let Some(outcome) = self.opt_job.as_ref().and_then(Job::poll) else {
            return;
        };
        self.opt_job = None;
        match outcome {
            Ok(found) => {
                let best = found.best();
                let values = best
                    .values
                    .iter()
                    .map(|(n, v)| format!("{n} = {}", study::parameters::format_number(*v)))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.opt_note = Some(Ok(ui_text::tr!(
                    "design_tools.best_of_evaluations_objective",
                    evaluations = found.evaluations.len(),
                    values = values,
                    objective = study::parameters::format_number(best.objective)
                )));
                self.opt_csv = Some(found.csv());
            }
            Err(problem) => self.opt_note = Some(Err(problem)),
        }
    }

    /// PRJ-03: the folder a branch is written to when none was typed.
    pub fn default_branch_folder(case: &Path, name: &str, value: &str) -> PathBuf {
        let stem = case
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "case".to_string());
        let value: String = value
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        case.with_file_name(format!("{stem}-{name}-{value}"))
    }

    /// PRJ-03: branches `case` with the one change, on a background thread.
    pub fn start_branch(&mut self, ctx: &egui::Context, case: &Path) {
        if self.branch_job.is_some() {
            return;
        }
        let name = BRANCH_PARAMETERS[self.branch_parameter.min(BRANCH_PARAMETERS.len() - 1)].0;
        let value = self.branch_value.trim().to_string();
        if value.is_empty() {
            self.branch_note = Some(Err(
                ui_text::tr!("design_tools.type_the_new_value_of_the").to_string()
            ));
            return;
        }
        let out = if self.branch_target.trim().is_empty() {
            Self::default_branch_folder(case, name, &value)
        } else {
            PathBuf::from(self.branch_target.trim())
        };
        let case = case.to_path_buf();
        let change = format!("{name}={value}");
        self.branch_note = None;
        self.branch_job = Some(Job::spawn(ctx, move |_, progress| {
            if let Ok(mut p) = progress.lock() {
                *p = ui_text::tr!("design_tools.copying_the_case_and_linking_its").to_string();
            }
            let folder = out
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::branch_case::branch_case(&case, &out, &change)
                .map(|report| report.summary(&folder))
        }));
    }

    /// NUM-08 / NUM-10: starts making the comparison cases from Case Setup.
    pub fn start_compare(&mut self, ctx: &egui::Context, inputs: &Inputs<'_>) {
        use crate::compare_study as cs;
        if self.compare_job.is_some() {
            return;
        }
        let kind = self.compare_kind.unwrap_or(cs::CompareKind::Schemes);
        let case = inputs.case_dir.to_path_buf();
        let setup = inputs.wizard.clone();
        let unit = inputs.unit;
        self.compare_note = None;
        self.compare_table = None;
        self.compare_job = Some(Job::spawn(ctx, move |_, progress| {
            if let Ok(mut p) = progress.lock() {
                *p = ui_text::tr!("design_tools.making_the_cases", title = kind.title());
            }
            let study_dir = cs::next_study_folder(&case, kind);
            cs::prepare(&case, &setup, unit, kind, &study_dir).map(|made| {
                (
                    study_dir,
                    kind,
                    made.into_iter()
                        .map(|m| (m.dir, m.folder))
                        .collect::<Vec<_>>(),
                )
            })
        }));
    }

    /// Takes the finished background work (branch, comparison cases).
    pub fn poll(&mut self) {
        self.poll_search();
        if let Some(outcome) = self.branch_job.as_ref().and_then(Job::poll) {
            self.branch_job = None;
            self.branch_note = Some(outcome.map(|summary| {
                ui_text::tr!("design_tools.the_branch_is_a_new_case", summary = summary)
            }));
        }
        if let Some(outcome) = self.compare_job.as_ref().and_then(Job::poll) {
            self.compare_job = None;
            match outcome {
                Ok((dir, kind, cases)) => {
                    let folder = dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.compare_note = Some(Ok(ui_text::tr!(
                        "design_tools.made_cases_in_and_queued_them",
                        cases = cases.len(),
                        folder = folder
                    )));
                    self.compare_study = Some((dir, kind));
                    self.queue_cases = cases;
                }
                Err(problem) => self.compare_note = Some(Err(format!("{problem}."))),
            }
        }
    }

    /// NUM-08 / NUM-10: reads the finished comparison and writes its table and plot.
    pub fn read_comparison(&mut self) {
        let Some((dir, kind)) = self.compare_study.clone() else {
            self.compare_note = Some(Err(ui_text::tr!(
                "design_tools.make_the_comparison_cases_first_run"
            )
            .to_string()));
            return;
        };
        match crate::compare_study::write_outputs(&dir, kind) {
            Ok((_, table)) => {
                self.compare_note = Some(Ok(ui_text::tr!(
                    "design_tools.wrote_and_in_the_study_folder",
                    compare_study = crate::compare_study::TABLE_FILE,
                    compare_study2 = crate::compare_study::PLOT_FILE
                )));
                self.compare_table = Some(table);
            }
            Err(problem) => {
                self.compare_table = None;
                self.compare_note = Some(Err(format!("{problem}.")));
            }
        }
    }

    /// Writes the CSV `request` stands for to `path`, with the export stamp.
    pub fn save(
        &mut self,
        request: CsvRequest,
        path: &Path,
        stamp: &crate::export_stamp::ExportStamp,
    ) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = match request {
            CsvRequest::Design => self.design_csv(),
            CsvRequest::Surrogate => self.surrogate_table.clone().ok_or_else(|| {
                ui_text::tr!("design_tools.press_fit_surrogate_first_then_export").to_string()
            }),
            CsvRequest::Optimization => self.opt_csv.clone().ok_or_else(|| {
                ui_text::tr!("design_tools.run_the_search_first_then_export").to_string()
            }),
        };
        let note = text.and_then(|csv| {
            project_store::atomic_write::atomic_write(path, stamp.csv(&csv).as_bytes())
                .map(|()| ui_text::tr!("design_tools.exported_to", name = name))
                .map_err(|e| {
                    ui_text::tr!(
                        "design_tools.could_not_write_choose_a_folder",
                        name = name,
                        e = e
                    )
                })
        });
        match request {
            CsvRequest::Design => self.lhs_note = Some(note),
            CsvRequest::Surrogate => self.surrogate_note = Some(note),
            CsvRequest::Optimization => self.opt_note = Some(note),
        }
    }

    fn busy(&self) -> bool {
        self.opt_job.is_some() || self.branch_job.is_some() || self.compare_job.is_some()
    }

    pub fn render(&mut self, ui: &mut Ui, inputs: &Inputs<'_>) {
        self.poll();
        let header = egui::CollapsingHeader::new(HEADING).default_open(false);
        let Some(header) =
            inputs
                .view
                .collapsing(crate::screens::study_parameters::PANEL, HEADING, header)
        else {
            return;
        };
        crate::widgets::group::GroupExt::show_remembered(
            header,
            ui,
            "design_tools/section",
            |ui| {
                ui.label(INTRO_TEXT);
                self.render_lhs(ui, inputs);
                self.render_surrogate(ui, inputs);
                self.render_optimize(ui);
                self.render_branch(ui, inputs);
                self.render_compare(ui, inputs);
            },
        );
        if self.busy() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn render_lhs(&mut self, ui: &mut Ui, inputs: &Inputs<'_>) {
        egui::CollapsingHeader::new(LHS_HEADING)
            .default_open(false)
            .show_remembered(ui, "design_tools/lhs", |ui| {
                ui.horizontal(|ui| {
                    ui.label(ui_text::tr!(
                        "design_tools.spread_parameters_over_a_range_with"
                    ));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.design_lhs");
                });
                area(
                    ui,
                    ui_text::tr!("design_tools.parameters"),
                    &mut self.lhs_vars,
                    // not-ui-text: parameter syntax example
                    "alpha=-2:8\nspeed=normal:40:2",
                );
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("design_tools.samples"),
                        &mut self.lhs_samples,
                        "20",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("design_tools.seed"),
                        &mut self.lhs_seed,
                        "1",
                        60.0,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(LHS_WRITE_LABEL)
                        .on_hover_text(ui_text::tr!("design_tools.work_out_the_design_one_case"))
                        .clicked()
                    {
                        self.make_design(&inputs.parameter_names);
                    }
                    let have = !self.lhs_cases.is_empty();
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        have,
                        egui::Button::new(LHS_USE_LABEL),
                    )
                    .on_hover_text(ui_text::tr!("design_tools.replace_the_study_s_cases_with"))
                    .on_disabled_hover_text(ui_text::tr!(
                        "design_tools.make_a_design_first_then_use"
                    ))
                    .clicked()
                    {
                        let labels = (1..=self.lhs_cases.len())
                            .map(|i| {
                                ui_text::tr!(
                                    "design_tools.sample_of",
                                    i = i,
                                    lhs_cases = self.lhs_cases.len()
                                )
                            })
                            .collect();
                        self.use_cases = Some((self.lhs_cases.clone(), labels));
                    }
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        have,
                        egui::Button::new(LHS_EXPORT_LABEL),
                    )
                    .on_hover_text(ui_text::tr!("design_tools.save_the_design_as_a_table"))
                    .on_disabled_hover_text(ui_text::tr!(
                        "design_tools.make_a_design_first_then_export"
                    ))
                    .clicked()
                    {
                        self.csv_request = Some(CsvRequest::Design);
                    }
                });
                show_note(ui, &self.lhs_note);
            });
    }

    fn render_surrogate(&mut self, ui: &mut Ui, inputs: &Inputs<'_>) {
        egui::CollapsingHeader::new(SURROGATE_HEADING)
            .default_open(false)
            .show_remembered(ui, "design_tools/surrogate", |ui| {
                let names: Vec<String> = inputs
                    .results
                    .map(|r| r.coefficient_names.clone())
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(ui_text::tr!("design_tools.read_the_finished_study_cases"));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.design_surrogate");
                });
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label(ui_text::tr!("design_tools.coefficient"));
                    let shown = if self.coefficient.is_empty() {
                        names
                            .first()
                            .cloned()
                            .unwrap_or_else(|| ui_text::tr!("design_tools.none_yet").into())
                    } else {
                        self.coefficient.clone()
                    };
                    egui::ComboBox::from_id_source("design_tools_coefficient")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for n in &names {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.coefficient,
                                    n.clone(),
                                    n.as_str(),
                                )
                                .on_hover_text(ui_text::tr!(
                                    "design_tools.study_the_coefficient",
                                    n = n
                                ));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text(ui_text::tr!(
                            "design_tools.choose_the_coefficient_to_study"
                        ));
                    field(
                        ui,
                        ui_text::tr!("design_tools.over_parameters"),
                        &mut self.surrogate_params,
                        ui_text::tr!("design_tools.all_varied"),
                        140.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("design_tools.predict_at"),
                        &mut self.surrogate_point,
                        "alpha=3,flap=7",
                        160.0,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(UNCERTAINTY_LABEL)
                        .on_hover_text(ui_text::tr!("design_tools.the_mean_and_variance_of_the"))
                        .clicked()
                    {
                        self.propagate(inputs.results);
                    }
                    if ui
                        .button(SURROGATE_LABEL)
                        .on_hover_text(ui_text::tr!(
                            "design_tools.interpolate_the_coefficient_over_the"
                        ))
                        .clicked()
                    {
                        self.fit(inputs.results);
                    }
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        self.surrogate_table.is_some(),
                        egui::Button::new(SURROGATE_EXPORT_LABEL),
                    )
                    .on_hover_text(ui_text::tr!("design_tools.save_the_cases_with_their_leave"))
                    .on_disabled_hover_text(ui_text::tr!(
                        "design_tools.fit_the_surrogate_first_then_export"
                    ))
                    .clicked()
                    {
                        self.csv_request = Some(CsvRequest::Surrogate);
                    }
                });
                show_note(ui, &self.surrogate_note);
            });
    }

    fn render_optimize(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(OPTIMIZE_HEADING)
            .default_open(false)
            .show_remembered(ui, "design_tools/optimize", |ui| {
                ui.horizontal(|ui| {
                    ui.label(ui_text::tr!(
                        "design_tools.search_for_the_parameters_that_give"
                    ));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.design_optimize");
                });
                area(
                    ui,
                    ui_text::tr!("design_tools.parameter_bounds"),
                    &mut self.opt_vars,
                    "alpha=-2:8",
                );
                field(
                    ui,
                    ui_text::tr!("design_tools.evaluator_program"),
                    &mut self.opt_evaluator,
                    ui_text::tr!("design_tools.program_that_prints_the_objective"),
                    260.0,
                );
                area(
                    ui,
                    ui_text::tr!("design_tools.evaluator_arguments_one_per_line"),
                    &mut self.opt_evaluator_args,
                    "",
                );
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("design_tools.evaluations"),
                        &mut self.opt_evals,
                        "20",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("design_tools.stop_tolerance"),
                        &mut self.opt_tolerance,
                        "0",
                        60.0,
                    );
                });
                field(
                    ui,
                    ui_text::tr!("design_tools.external_optimizer_optional"),
                    &mut self.opt_tool,
                    ui_text::tr!("design_tools.built_in_search"),
                    200.0,
                );
                area(
                    ui,
                    ui_text::tr!("design_tools.optimizer_arguments_one_per_line"),
                    &mut self.opt_tool_args,
                    "",
                );
                let running = self.opt_job.is_some();
                ui.horizontal_wrapped(|ui| {
                    if tool_button::with_icon(
                        ui,
                        Icon::Run,
                        OPTIMIZE_RUN_LABEL.get(),
                        None,
                        |ui, text| {
                            crate::widgets::skippable::add_enabled_skippable(
                                ui,
                                !running,
                                egui::Button::new(text),
                            )
                        },
                    )
                    .on_hover_text(ui_text::tr!(
                        "design_tools.run_the_evaluator_once_per_evaluation"
                    ))
                    .on_disabled_hover_text(ui_text::tr!(
                        "design_tools.a_search_is_already_running"
                    ))
                    .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_search(&ctx);
                    }
                    if tool_button::with_icon(
                        ui,
                        Icon::Stop,
                        OPTIMIZE_STOP_LABEL.get(),
                        None,
                        |ui, text| {
                            crate::widgets::skippable::add_enabled_skippable(
                                ui,
                                running,
                                egui::Button::new(text),
                            )
                        },
                    )
                    .on_hover_text(ui_text::tr!(
                        "design_tools.end_the_search_after_the_evaluation"
                    ))
                    .on_disabled_hover_text(ui_text::tr!("design_tools.no_search_is_running"))
                    .clicked()
                    {
                        if let Some(job) = &self.opt_job {
                            job.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        self.opt_csv.is_some(),
                        egui::Button::new(OPTIMIZE_EXPORT_LABEL),
                    )
                    .on_hover_text(ui_text::tr!(
                        "design_tools.save_every_evaluation_and_the_best"
                    ))
                    .on_disabled_hover_text(ui_text::tr!(
                        "design_tools.run_a_search_first_then_export"
                    ))
                    .clicked()
                    {
                        self.csv_request = Some(CsvRequest::Optimization);
                    }
                });
                if let Some(job) = &self.opt_job {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(ui_text::tr!(
                            "design_tools.searching",
                            progress_text = job.progress_text()
                        ));
                    });
                }
                show_note(ui, &self.opt_note);
            });
    }

    fn render_branch(&mut self, ui: &mut Ui, inputs: &Inputs<'_>) {
        egui::CollapsingHeader::new(BRANCH_HEADING)
            .default_open(false)
            .show_remembered(ui, "design_tools/branch", |ui| {
                ui.horizontal(|ui| {
                    ui.label(ui_text::tr!(
                        "design_tools.copy_the_case_with_one_parameter"
                    ));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.design_branch");
                });
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label(ui_text::tr!("design_tools.parameter"));
                    let current =
                        BRANCH_PARAMETERS[self.branch_parameter.min(BRANCH_PARAMETERS.len() - 1)];
                    egui::ComboBox::from_id_source("design_tools_branch_parameter")
                        .selected_text(current.1)
                        .show_ui(ui, |ui| {
                            for (i, (_, text)) in BRANCH_PARAMETERS.iter().enumerate() {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.branch_parameter,
                                    i,
                                    *text,
                                )
                                .on_hover_text(ui_text::tr!(
                                    "design_tools.change_in_the_new_branch",
                                    text = text
                                ));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text(ui_text::tr!(
                            "design_tools.choose_the_parameter_the_branch_changes"
                        ));
                    field(
                        ui,
                        ui_text::tr!("design_tools.new_value"),
                        &mut self.branch_value,
                        "40",
                        80.0,
                    );
                    ui.label(branch_unit(self.branch_parameter, inputs.case_dir));
                });
                ui.horizontal_wrapped(|ui| {
                    let hint = Self::default_branch_folder(
                        inputs.case_dir,
                        BRANCH_PARAMETERS[self.branch_parameter.min(BRANCH_PARAMETERS.len() - 1)].0,
                        &self.branch_value,
                    );
                    let hint = if self.branch_value.trim().is_empty() {
                        ui_text::tr!("design_tools.beside_the_case_named_for_the").to_string()
                    } else {
                        hint.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    };
                    field(
                        ui,
                        ui_text::tr!("design_tools.branch_folder"),
                        &mut self.branch_target,
                        &hint,
                        260.0,
                    );
                    if ui
                        .button(BRANCH_CHOOSE_LABEL)
                        .on_hover_text(ui_text::tr!("design_tools.choose_a_new_or_empty_folder"))
                        .clicked()
                    {
                        self.branch_choose_request = true;
                    }
                });
                if crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    self.branch_job.is_none(),
                    egui::Button::new(BRANCH_LABEL),
                )
                .on_hover_text(ui_text::tr!("design_tools.make_the_branch_a_new_case"))
                .on_disabled_hover_text(ui_text::tr!("design_tools.a_branch_is_already_being_made"))
                .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_branch(&ctx, inputs.case_dir);
                }
                if let Some(job) = &self.branch_job {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(job.progress_text());
                    });
                }
                show_note(ui, &self.branch_note);
            });
    }

    fn render_compare(&mut self, ui: &mut Ui, inputs: &Inputs<'_>) {
        use crate::compare_study::CompareKind;
        egui::CollapsingHeader::new(COMPARE_HEADING)
            .default_open(false)
            .show_remembered(ui, "design_tools/compare", |ui| {
                ui.horizontal(|ui| {
                    ui.label(ui_text::tr!("design_tools.solve_the_same_case_with_each"));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.design_compare");
                });
                let kind = self.compare_kind.unwrap_or(CompareKind::Schemes);
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label(ui_text::tr!("design_tools.compare"));
                    egui::ComboBox::from_id_source("design_tools_compare_kind")
                        .selected_text(kind.title())
                        .show_ui(ui, |ui| {
                            for k in [CompareKind::Schemes, CompareKind::Turbulence] {
                                let mut chosen = kind;
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut chosen,
                                    k,
                                    k.title(),
                                )
                                .on_hover_text(crate::option_hints::compare_kind(k));
                                if chosen != kind {
                                    self.compare_kind = Some(chosen);
                                }
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text(ui_text::tr!(
                            "design_tools.choose_which_numerical_choice_to_compare"
                        ));
                });
                ui.horizontal_wrapped(|ui| {
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        self.compare_job.is_none(),
                        egui::Button::new(COMPARE_MAKE_LABEL),
                    )
                    .on_hover_text(ui_text::tr!("design_tools.copy_the_meshed_case_once_per"))
                    .on_disabled_hover_text(ui_text::tr!(
                        "design_tools.a_comparison_is_already_being_made"
                    ))
                    .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_compare(&ctx, inputs);
                    }
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        self.compare_study.is_some(),
                        egui::Button::new(COMPARE_READ_LABEL),
                    )
                    .on_hover_text(ui_text::tr!("design_tools.read_the_finished_cases_into_a"))
                    .on_disabled_hover_text(ui_text::tr!(
                        "design_tools.make_the_comparison_first_then_read"
                    ))
                    .clicked()
                    {
                        self.read_comparison();
                    }
                });
                if let Some(job) = &self.compare_job {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(job.progress_text());
                    });
                }
                show_note(ui, &self.compare_note);
                if let Some(table) = &self.compare_table {
                    ui.add(egui::Label::new(
                        egui::RichText::new(table.replace(',', "  ")).monospace(),
                    ));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_num_11_design_makes_cases_and_names_a_missing_parameter() {
        let mut t = DesignTools {
            lhs_vars: "alpha=-2:8\nspeed=normal:40:2".into(),
            lhs_samples: "12".into(),
            ..Default::default()
        };
        t.make_design(&["alpha".to_string()]);
        assert_eq!(t.lhs_cases.len(), 12);
        let note = t.lhs_note.clone().unwrap().unwrap();
        assert!(
            note.contains("12 samples") && note.contains("no parameter named speed"),
            "{note}"
        );
        // The same seed gives the same design the command writes.
        let csv = t.design_csv().unwrap();
        assert_eq!(csv.lines().count(), 13);
    }

    #[test]
    fn test_num_11_a_bad_design_says_what_to_type() {
        let mut t = DesignTools {
            lhs_vars: "alpha".into(),
            ..Default::default()
        };
        t.make_design(&[]);
        assert!(t.lhs_cases.is_empty());
        assert!(t.lhs_note.unwrap().unwrap_err().contains("NAME=LOW:HIGH"));
        let mut t = DesignTools {
            lhs_vars: "alpha=0:1".into(),
            lhs_samples: "zero".into(),
            ..Default::default()
        };
        t.make_design(&[]);
        assert!(t.lhs_note.unwrap().unwrap_err().contains("whole number"));
    }

    #[test]
    fn test_int_12_the_default_branch_folder_sits_beside_the_case() {
        let f = DesignTools::default_branch_folder(Path::new("/p/wing.case"), "alpha", "-4.5");
        assert_eq!(f, Path::new("/p/wing.case-alpha--4_5"));
    }

    #[test]
    fn test_int_12_a_search_without_bounds_or_evaluator_is_refused_with_the_fix() {
        let ctx = egui::Context::default();
        let mut t = DesignTools::default();
        t.start_search(&ctx);
        assert!(t.opt_note.clone().unwrap().unwrap_err().contains("bounds"));
        t.opt_vars = "x=0:4".into();
        t.start_search(&ctx);
        assert!(t
            .opt_note
            .clone()
            .unwrap()
            .unwrap_err()
            .contains("evaluator"));
        assert!(t.opt_job.is_none());
    }

    fn finished_study() -> StudyResults {
        use crate::study_results::{CaseResult, Coefficients};
        let mut r = StudyResults::default();
        for (i, alpha) in [0.0, 2.0, 4.0, 6.0, 8.0].into_iter().enumerate() {
            let cl = 0.1 * alpha + 0.002 * alpha * alpha;
            r.cases.push(CaseResult {
                folder: format!("case-{:03}", i + 1),
                label: String::new(),
                parameters: [("alpha".to_string(), alpha)].into_iter().collect(),
                outcome: Ok(Coefficients {
                    file_name: "forceCoeffs.dat".into(),
                    time: "100".into(),
                    values: vec![("Cl".into(), cl.to_string(), cl)],
                }),
                case_setup: None,
            });
        }
        r.parameter_names = vec!["alpha".into()];
        r.coefficient_names = vec!["Cl".into()];
        r
    }

    /// INT-14 / NUM-11: the buttons read the finished cases and say what the commands say.
    #[test]
    fn test_int_14_surrogate_and_uncertainty_read_the_finished_cases() {
        let results = finished_study();
        let mut t = DesignTools::default();
        t.propagate(Some(&results));
        let text = t.surrogate_note.clone().unwrap().unwrap();
        assert!(text.starts_with("Cl: mean"), "{text}");
        assert_eq!(
            text,
            crate::study_design::propagation_text(&results, "Cl").unwrap()
        );
        t.surrogate_point = "alpha=3".into();
        t.fit(Some(&results));
        let text = t.surrogate_note.clone().unwrap().unwrap();
        assert!(
            text.contains("Model error") && text.contains("Cl at alpha 3 = 0.3178"),
            "{text}"
        );
        assert!(t.surrogate_table.is_some());
        // No finished cases: the fix is named, and nothing is kept.
        t.fit(None);
        assert!(t
            .surrogate_note
            .clone()
            .unwrap()
            .unwrap_err()
            .contains("Run a study"));
        assert!(t.surrogate_table.is_none());
        t.surrogate_point = "flap=3".into();
        t.fit(Some(&results));
        assert!(t.surrogate_note.unwrap().unwrap_err().contains("alpha"));
    }

    /// INT-14: the exports are stamped and written whole.
    #[test]
    fn test_int_14_the_surrogate_table_is_exported_with_the_stamp() {
        let results = finished_study();
        let mut t = DesignTools::default();
        t.fit(Some(&results));
        let dir = std::env::temp_dir().join(format!("orion-design-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("surrogate-table.csv");
        t.save(CsvRequest::Surrogate, &path, &Default::default());
        assert!(t
            .surrogate_note
            .clone()
            .unwrap()
            .unwrap()
            .contains("Exported"));
        let csv = std::fs::read_to_string(&path).unwrap();
        assert_eq!(csv, t.surrogate_table.clone().unwrap());
        // An export before anything was made says what to press first.
        let mut empty = DesignTools::default();
        empty.save(
            CsvRequest::Optimization,
            &dir.join("o.csv"),
            &Default::default(),
        );
        assert!(empty
            .opt_note
            .unwrap()
            .unwrap_err()
            .contains("Run the search"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn wait<T>(mut f: impl FnMut() -> Option<T>) -> T {
        for _ in 0..600 {
            if let Some(v) = f() {
                return v;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the background work did not finish in 30 s");
    }

    /// INT-12: a search runs a real program on a background thread and finds the minimum of
    /// (x - 3)^2; Stop ends a running search.
    #[cfg(unix)]
    #[test]
    fn test_int_12_a_real_evaluator_program_is_searched_in_the_background() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("orion-design-search-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("objective.sh");
        std::fs::write(
            &program,
            "#!/bin/sh\nx=${1#x=}\nawk -v x=\"$x\" 'BEGIN { print (x-3)*(x-3) }'\n",
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let ctx = egui::Context::default();
        let mut t = DesignTools {
            opt_vars: "x=0:10".into(),
            opt_evaluator: program.to_string_lossy().into_owned(), // path-ok: a test fixture path
            opt_evals: "30".into(),
            ..Default::default()
        };
        t.start_search(&ctx);
        assert!(t.opt_job.is_some());
        wait(|| {
            t.poll();
            t.opt_job.is_none().then_some(())
        });
        let note = t.opt_note.clone().unwrap().unwrap();
        assert!(note.starts_with("Best of 30 evaluations: x = 3"), "{note}");
        let csv = t.opt_csv.clone().unwrap();
        assert_eq!(csv.lines().count(), 32, "{csv}");
        // Stop before the first evaluation ends the search with its own message.
        t.start_search(&ctx);
        t.opt_job
            .as_ref()
            .unwrap()
            .cancel
            .store(true, Ordering::Relaxed);
        wait(|| {
            t.poll();
            t.opt_job.is_none().then_some(())
        });
        assert_eq!(
            t.opt_note.unwrap().unwrap_err(),
            crate::study_design::SEARCH_STOPPED
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// INT-12: an evaluator that is not there is a sentence, not a crash.
    #[test]
    fn test_int_12_a_missing_evaluator_is_named() {
        let ctx = egui::Context::default();
        let mut t = DesignTools {
            opt_vars: "x=0:10".into(),
            opt_evaluator: "orion-no-such-program".into(),
            ..Default::default()
        };
        t.start_search(&ctx);
        wait(|| {
            t.poll();
            t.opt_job.is_none().then_some(())
        });
        assert!(t
            .opt_note
            .unwrap()
            .unwrap_err()
            .contains("Could not start the evaluator"));
    }

    /// PRJ-03: the branch is made on a background thread, the mesh linked, one value changed.
    #[test]
    fn test_prj_03_branch_runs_in_the_background_and_changes_one_value() {
        let root = std::env::temp_dir().join(format!("orion-design-branch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("base.case");
        crate::branch_case::tests::make_case(&base, 4096);
        let ctx = egui::Context::default();
        let mut t = DesignTools {
            branch_value: "40".into(),
            ..Default::default()
        };
        t.start_branch(&ctx, &base);
        wait(|| {
            t.poll();
            t.branch_job.is_none().then_some(())
        });
        let note = t.branch_note.clone().unwrap().unwrap();
        assert!(note.contains("inlet_speed=40"), "{note}");
        let out = DesignTools::default_branch_folder(&base, "speed", "40");
        assert!(std::fs::read_to_string(out.join("0/U"))
            .unwrap()
            .contains("(40 0 0)"));
        // A second branch into the same folder is refused with nothing written over.
        t.start_branch(&ctx, &base);
        wait(|| {
            t.poll();
            t.branch_job.is_none().then_some(())
        });
        let second = t.branch_note.clone().unwrap();
        assert!(second.is_err(), "{second:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// NUM-08: a case with no mesh is refused with the fix, and nothing is queued.
    #[test]
    fn test_num_08_comparison_of_an_unmeshed_case_is_refused() {
        let root =
            std::env::temp_dir().join(format!("orion-design-compare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let case = root.join("base.case");
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(case.join("system/controlDict"), "x").unwrap();
        let ctx = egui::Context::default();
        let wizard = WizardState::default();
        let view = crate::option_panel::PanelView::default();
        let inputs = Inputs {
            case_dir: &case,
            results: None,
            parameter_names: Vec::new(),
            wizard: &wizard,
            unit: None,
            view: &view,
        };
        let mut t = DesignTools::default();
        t.start_compare(&ctx, &inputs);
        wait(|| {
            t.poll();
            t.compare_job.is_none().then_some(())
        });
        assert!(t
            .compare_note
            .unwrap()
            .unwrap_err()
            .contains("mesh it first"));
        assert!(t.queue_cases.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_prj_03_a_branch_without_a_value_is_refused() {
        let ctx = egui::Context::default();
        let mut t = DesignTools::default();
        t.start_branch(&ctx, Path::new("/nowhere"));
        assert!(t.branch_note.unwrap().unwrap_err().contains("new value"));
    }
}
