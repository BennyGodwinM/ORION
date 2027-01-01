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
pub const HEADING: &str = "Study design and optimization";
pub const INTRO_TEXT: &str = "Tools around the study. Sample a design, read an uncertainty or a \
    surrogate from finished cases, and search for the best parameters. Branch a case, or \
    compare numerical settings.";
pub const NO_RESULTS_TEXT: &str = "There are no finished study cases to read yet. Run a study \
    and refresh its results first.";
pub const NO_COEFFICIENT_TEXT: &str = "The finished cases have no force coefficient. Run the \
    cases with force monitoring on, then refresh the results.";

pub const LHS_HEADING: &str = "Latin hypercube design";
pub const LHS_WRITE_LABEL: &str = "Make design";
pub const LHS_USE_LABEL: &str = "Use in study";
pub const LHS_EXPORT_LABEL: &str = "Export design (CSV)…";
pub const SURROGATE_HEADING: &str = "Uncertainty and surrogate";
pub const UNCERTAINTY_LABEL: &str = "Propagate uncertainty";
pub const SURROGATE_LABEL: &str = "Fit surrogate";
pub const SURROGATE_EXPORT_LABEL: &str = "Export table (CSV)…";
pub const OPTIMIZE_HEADING: &str = "Optimization";
pub const OPTIMIZE_RUN_LABEL: &str = "Run search";
pub const OPTIMIZE_STOP_LABEL: &str = "Stop search";
pub const OPTIMIZE_EXPORT_LABEL: &str = "Export search (CSV)…";
pub const BRANCH_HEADING: &str = "Branch a case";
pub const BRANCH_LABEL: &str = "Branch case";
pub const BRANCH_CHOOSE_LABEL: &str = "Choose branch folder…";
pub const COMPARE_HEADING: &str = "Compare numerical settings";
pub const COMPARE_MAKE_LABEL: &str = "Make comparison cases";
pub const COMPARE_READ_LABEL: &str = "Read comparison";

/// What `branch_case` can change, as `(name for --set, what the user reads)`.
pub const BRANCH_PARAMETERS: [(&str, &str); 7] = [
    ("speed", "Inlet speed (m/s)"),
    ("alpha", "Angle of attack (degrees)"),
    ("beta", "Sideslip angle (degrees)"),
    ("end_time", "End time"),
    ("delta_t", "Time step"),
    ("write_interval", "Write interval"),
    ("kinematic_viscosity", "Kinematic viscosity (m²/s)"),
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
            format!("'{t}' is not a whole number above 0. Type the {what} as a whole number.")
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
                return Err("Give at least one parameter, one per line, for example \
                            alpha=-2:8."
                    .to_string());
            }
            let samples = Self::count(&self.lhs_samples, "number of samples", 20)?;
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
                let mut text = format!(
                    "A Latin hypercube design of {samples} samples over {} parameter{} (seed {seed}).",
                    vars.len(),
                    if vars.len() == 1 { "" } else { "s" }
                );
                if !missing.is_empty() {
                    text.push_str(&format!(
                        " The study has no parameter named {}. Add it under Parameters before \
                         using these cases.",
                        missing.join(", ")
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
        let samples = Self::count(&self.lhs_samples, "number of samples", 20)?;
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
        let evals = match Self::count(&self.opt_evals, "number of evaluations", 20) {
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
                .ok_or(format!(
                    "'{t}' is not a tolerance. Type a number of 0 or more, or leave it empty."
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
                "Give at least one parameter with its bounds, one per line, for example \
                 alpha=-2:8."
                    .to_string()
            } else {
                "Give the evaluator program: the program that gets the parameters and prints \
                 the objective."
                    .to_string()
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
                        Ok(v) => format!("Evaluation {count} of {evals}: objective {v}."),
                        Err(e) => format!("Evaluation {count} of {evals} failed: {e}"),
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
                self.opt_note = Some(Ok(format!(
                    "Best of {} evaluations: {values}, objective {}.",
                    found.evaluations.len(),
                    study::parameters::format_number(best.objective)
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
                "Type the new value of the parameter, then press Branch case.".to_string(),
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
                *p = "Copying the case and linking its mesh.".to_string();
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
                *p = format!("Making the {} cases.", kind.title());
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
                format!(
                    "{summary}. The branch is a new case folder: open it as a project case or \
                     run it from a terminal."
                )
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
                    self.compare_note = Some(Ok(format!(
                        "Made {} cases in '{folder}' and queued them. Open Run & Monitor and \
                         press Run queue; when they finish, press Read comparison.",
                        cases.len()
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
            self.compare_note = Some(Err(
                "Make the comparison cases first, run them, then press Read comparison."
                    .to_string(),
            ));
            return;
        };
        match crate::compare_study::write_outputs(&dir, kind) {
            Ok((_, table)) => {
                self.compare_note = Some(Ok(format!(
                    "Wrote {} and {} in the study folder.",
                    crate::compare_study::TABLE_FILE,
                    crate::compare_study::PLOT_FILE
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
            CsvRequest::Surrogate => self
                .surrogate_table
                .clone()
                .ok_or_else(|| "Press Fit surrogate first, then export its table.".to_string()),
            CsvRequest::Optimization => self
                .opt_csv
                .clone()
                .ok_or_else(|| "Run the search first, then export it.".to_string()),
        };
        let note = text.and_then(|csv| {
            project_store::atomic_write::atomic_write(path, stamp.csv(&csv).as_bytes())
                .map(|()| format!("Exported to {name}."))
                .map_err(|e| {
                    format!(
                        "Could not write {name} ({e}). Choose a folder you can write to, then \
                         export again."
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
                    ui.label("Spread parameters over a range with the fewest cases.");
                    crate::option_help::button(ui, "study.design_lhs");
                });
                area(
                    ui,
                    "Parameters",
                    &mut self.lhs_vars,
                    "alpha=-2:8\nspeed=normal:40:2",
                );
                ui.horizontal_wrapped(|ui| {
                    field(ui, "Samples", &mut self.lhs_samples, "20", 60.0);
                    field(ui, "Seed (-)", &mut self.lhs_seed, "1", 60.0);
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(LHS_WRITE_LABEL)
                        .on_hover_text("Work out the design: one case per sample")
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
                    .on_hover_text(
                        "Replace the study's cases with the design's, as a list of cases",
                    )
                    .on_disabled_hover_text("Make a design first, then use it in the study")
                    .clicked()
                    {
                        let labels = (1..=self.lhs_cases.len())
                            .map(|i| format!("sample {i} of {}", self.lhs_cases.len()))
                            .collect();
                        self.use_cases = Some((self.lhs_cases.clone(), labels));
                    }
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        have,
                        egui::Button::new(LHS_EXPORT_LABEL),
                    )
                    .on_hover_text("Save the design as a table, one column per parameter")
                    .on_disabled_hover_text("Make a design first, then export it")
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
                    ui.label("Read the finished study cases.");
                    crate::option_help::button(ui, "study.design_surrogate");
                });
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label("Coefficient");
                    let shown = if self.coefficient.is_empty() {
                        names.first().cloned().unwrap_or_else(|| "None yet".into())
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
                                .on_hover_text(format!("Study the coefficient {n}"));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text("Choose the coefficient to study");
                    field(
                        ui,
                        "Over parameters",
                        &mut self.surrogate_params,
                        "all varied",
                        140.0,
                    );
                    field(
                        ui,
                        "Predict at",
                        &mut self.surrogate_point,
                        "alpha=3,flap=7",
                        160.0,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(UNCERTAINTY_LABEL)
                        .on_hover_text(
                            "The mean and variance of the coefficient over the finished cases",
                        )
                        .clicked()
                    {
                        self.propagate(inputs.results);
                    }
                    if ui
                    .button(SURROGATE_LABEL)
                    .on_hover_text(
                        "Interpolate the coefficient over the parameters and show its model error",
                    )
                    .clicked()
                {
                    self.fit(inputs.results);
                }
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        self.surrogate_table.is_some(),
                        egui::Button::new(SURROGATE_EXPORT_LABEL),
                    )
                    .on_hover_text("Save the cases with their leave-one-out errors")
                    .on_disabled_hover_text("Fit the surrogate first, then export its table")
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
                    ui.label("Search for the parameters that give the lowest objective.");
                    crate::option_help::button(ui, "study.design_optimize");
                });
                area(ui, "Parameter bounds", &mut self.opt_vars, "alpha=-2:8");
                field(
                    ui,
                    "Evaluator program",
                    &mut self.opt_evaluator,
                    "program that prints the objective",
                    260.0,
                );
                area(
                    ui,
                    "Evaluator arguments (one per line)",
                    &mut self.opt_evaluator_args,
                    "",
                );
                ui.horizontal_wrapped(|ui| {
                    field(ui, "Evaluations", &mut self.opt_evals, "20", 60.0);
                    field(ui, "Stop tolerance (-)", &mut self.opt_tolerance, "0", 60.0);
                });
                field(
                    ui,
                    "External optimizer (optional)",
                    &mut self.opt_tool,
                    "built-in search",
                    200.0,
                );
                area(
                    ui,
                    "Optimizer arguments (one per line)",
                    &mut self.opt_tool_args,
                    "",
                );
                let running = self.opt_job.is_some();
                ui.horizontal_wrapped(|ui| {
                    if tool_button::with_icon(
                        ui,
                        Icon::Run,
                        OPTIMIZE_RUN_LABEL,
                        None,
                        |ui, text| {
                            crate::widgets::skippable::add_enabled_skippable(
                                ui,
                                !running,
                                egui::Button::new(text),
                            )
                        },
                    )
                    .on_hover_text("Run the evaluator once per evaluation and keep the best")
                    .on_disabled_hover_text("A search is already running")
                    .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_search(&ctx);
                    }
                    if tool_button::with_icon(
                        ui,
                        Icon::Stop,
                        OPTIMIZE_STOP_LABEL,
                        None,
                        |ui, text| {
                            crate::widgets::skippable::add_enabled_skippable(
                                ui,
                                running,
                                egui::Button::new(text),
                            )
                        },
                    )
                    .on_hover_text("End the search after the evaluation in progress")
                    .on_disabled_hover_text("No search is running")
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
                    .on_hover_text("Save every evaluation and the best one")
                    .on_disabled_hover_text("Run a search first, then export it")
                    .clicked()
                    {
                        self.csv_request = Some(CsvRequest::Optimization);
                    }
                });
                if let Some(job) = &self.opt_job {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("Searching. {}", job.progress_text()));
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
                    ui.label(
                        "Copy the case with one parameter changed; the mesh is linked, not copied.",
                    );
                    crate::option_help::button(ui, "study.design_branch");
                });
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label("Parameter");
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
                                .on_hover_text(format!("Change {text} in the new branch"));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text("Choose the parameter the branch changes");
                    field(ui, "New value", &mut self.branch_value, "40", 80.0);
                    ui.label(branch_unit(self.branch_parameter, inputs.case_dir));
                });
                ui.horizontal_wrapped(|ui| {
                    let hint = Self::default_branch_folder(
                        inputs.case_dir,
                        BRANCH_PARAMETERS[self.branch_parameter.min(BRANCH_PARAMETERS.len() - 1)].0,
                        &self.branch_value,
                    );
                    let hint = if self.branch_value.trim().is_empty() {
                        "beside the case, named for the change".to_string()
                    } else {
                        hint.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    };
                    field(ui, "Branch folder", &mut self.branch_target, &hint, 260.0);
                    if ui
                        .button(BRANCH_CHOOSE_LABEL)
                        .on_hover_text("Choose a new or empty folder for the branch")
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
                .on_hover_text("Make the branch: a new case folder beside this one")
                .on_disabled_hover_text("A branch is already being made")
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
        egui::CollapsingHeader::new(COMPARE_HEADING).default_open(false).show_remembered(ui, "design_tools/compare", |ui| {
            ui.horizontal(|ui| {
                ui.label("Solve the same case with each numerical choice and see how far the forces move.");
                crate::option_help::button(ui, "study.design_compare");
            });
            let kind = self.compare_kind.unwrap_or(CompareKind::Schemes);
            ui.horizontal_wrapped(|ui| {
                let l = ui.label("Compare");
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
                            ).on_hover_text(crate::option_hints::compare_kind(k));
                            if chosen != kind {
                                self.compare_kind = Some(chosen);
                            }
                        }
                    })
                    .response
                    .labelled_by(l.id)
.on_hover_text("Choose which numerical choice to compare");
            });
            ui.horizontal_wrapped(|ui| {
                if crate::widgets::skippable::add_enabled_skippable(ui,
                        self.compare_job.is_none(),
                        egui::Button::new(COMPARE_MAKE_LABEL),
                    )
                    .on_hover_text("Copy the meshed case once per option and queue the copies")
.on_disabled_hover_text("A comparison is already being made")
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_compare(&ctx, inputs);
                }
                if crate::widgets::skippable::add_enabled_skippable(ui,
                        self.compare_study.is_some(),
                        egui::Button::new(COMPARE_READ_LABEL),
                    )
                    .on_hover_text("Read the finished cases into a table and a plot")
.on_disabled_hover_text("Make the comparison first, then read it")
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
