//! The Run & Monitoring screen — starts/stops `simpleFoam` over the existing WSL2
//! `Backend` trait via `run_control::session::RunSession`, with no extra background thread
//! (`RunSession::poll` is driven once per UI frame — by `gui.rs` on every frame, whichever tab
//! is showing; `Backend::poll_output`/`try_wait` are already non-blocking).
//! TOR-04-alxx3vv / TOR-04-J9U9MFT / TOR-04-TOXhzlQ / TOR-04-g5MAzhl / TOR-04-62vW5Nx /
//! TOR-04-5XAwmFI.

use crate::screens::plot_export::{
    PlotFormat, PlotKind, EXPORT_COEFFS_CSV_LABEL, EXPORT_COEFFS_IMAGE_LABEL,
    EXPORT_CONTINUITY_CSV_LABEL, EXPORT_CONTINUITY_IMAGE_LABEL, EXPORT_FIELD_RANGE_CSV_LABEL,
    EXPORT_FIELD_RANGE_IMAGE_LABEL, EXPORT_RESIDUALS_CSV_LABEL, EXPORT_RESIDUALS_IMAGE_LABEL,
};
use crate::widgets::a11y::ShowNamed;
use crate::widgets::core_count::CoreCountField;
use crate::widgets::error_banner::ErrorBanner;
use crate::widgets::group::GroupExt;
use crate::widgets::skippable::add_enabled_skippable;
use crate::widgets::tool_button::{self, Icon};
use run_control::convergence::ConvergenceCriterion;
use run_control::force_coeffs::MonitoredQuantity;
use run_control::history::{RunHistory, RunRecord, RunSource, RunStatusRecord};
use run_control::live_parameters::{self, LiveParameter};
use run_control::restart::{apply_restart, restart_log_line, written_times, RestartPoint};
use run_control::session::{RunEvent, RunFailure, RunSession, RunStatus};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, BackendError, OpenFoamInstallation};

/// UX Baseline "Progress feedback": the Loading state (WSL start, `decomposePar`, the first
/// iteration) offers Cancel once it has lasted this long — the same bound the Mesh Workspace
/// uses.
pub const CANCEL_AFTER: Duration = crate::screens::mesh_workspace::CANCEL_AFTER;

/// TOR-04-62vW5Nx: the Empty state's exact text.
pub const EMPTY_STATE_TEXT: ui_text::Text = ui_text::text!("run_monitoring.empty_state_text");
/// TOR-04-62vW5Nx / TOR-04-alxx3vv: the button that starts the solver.
pub const RUN_BUTTON: ui_text::Text = ui_text::text!("run_monitoring.run_button");
/// TOR-04-PAzJ5Rl / UX Baseline "Screen states": the force-coefficient plot before any
/// forceCoeffs output has been read.
pub const FORCE_COEFFS_EMPTY_TEXT: ui_text::Text =
    ui_text::text!("run_monitoring.force_coeffs_empty_text");
/// TOR-04-J9U9MFT: the button that stops a running solver.
pub const STOP_BUTTON: ui_text::Text = ui_text::text!("run_monitoring.stop_button");
/// Issue #101 review (UX Baseline "Progress feedback": over 10 s can be cancelled): offered
/// while the run is stopping and the solver has not been killed yet — ends it at once instead of
/// waiting out the stop timeout.
pub const KILL_NOW_BUTTON: ui_text::Text = ui_text::text!("run_monitoring.kill_now_button");
/// TOR-04-J9U9MFT: the button a stopped run offers to continue from its last time directory.
pub const RESUME_BUTTON: ui_text::Text = ui_text::text!("run_monitoring.resume_button");
/// RUN-07: freezes a running solver without losing its state.
pub const PAUSE_BUTTON: ui_text::Text = ui_text::text!("run_monitoring.pause_button");
/// RUN-07: lets a paused run go on (not the Resume of a stopped run, `RESUME_BUTTON`).
pub const CONTINUE_BUTTON: ui_text::Text = ui_text::text!("run_monitoring.continue_button");

/// RUN-09: the title of the confirmation shown before a restart clears later results.
pub const CLEAR_RESULTS_DIALOG_TITLE: ui_text::Text =
    ui_text::text!("run_monitoring.clear_results_dialog_title");

/// RUN-09: which restart option the Stopped / ended run control has selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RestartChoice {
    /// Continue from the newest written time (the default; a Stop already set it up).
    #[default]
    Latest,
    /// Start from the time chosen in the time list.
    Selected,
    /// Start again from the first (initial-conditions) time.
    Start,
}

/// NUM-01: the heading of the end-of-run convergence report.
pub const CONVERGENCE_REPORT_HEADING: ui_text::Text =
    ui_text::text!("run_monitoring.convergence_report_heading");
/// Full-app test item 1: shown in place of the residual plot when every residual the solver
/// reports is 0 (an explicit, density-based solver such as rhoCentralFoam).
pub const NO_RESIDUALS_TEXT: ui_text::Text = ui_text::text!("run_monitoring.no_residuals_reported");

/// Full-app test item 1: whether the run has residual samples but every residual in them is 0
/// (or below), so a log-scale residual plot has nothing to draw.
pub fn reports_no_residuals(samples: &[run_control::residual::ResidualSample]) -> bool {
    !samples.is_empty()
        && samples.iter().all(|s| {
            s.fields
                .values()
                .chain(s.final_fields.values())
                .all(|v| *v <= 0.0)
        })
}

/// NUM-07: the averaging-start lines a transient run's convergence report carries, and the
/// warning shown above it when the case's field averaging starts inside the start-up transient.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AveragingNote {
    pub lines: Vec<String>,
    pub warning: Option<String>,
}

/// NUM-07: whether `case_dir` is a transient case — its `system/fvSchemes` names a time scheme
/// other than `steadyState`. A case with no readable fvSchemes is not judged transient. A
/// multi-region case (chtMultiRegion*) whose top-level `ddtSchemes` is empty is judged by its
/// regions' `system/<region>/fvSchemes`: transient when any region names another scheme.
pub fn is_transient_case(case_dir: &std::path::Path) -> bool {
    let system = case_dir.join("system");
    if let Some(transient) = ddt_schemes_transient(&system.join("fvSchemes")) {
        return transient;
    }
    let Ok(entries) = std::fs::read_dir(&system) else {
        return false;
    };
    let mut regions: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    regions.sort();
    regions
        .iter()
        .filter_map(|region| ddt_schemes_transient(&region.join("fvSchemes")))
        .any(|transient| transient)
}

/// The time scheme `fvSchemes` at `path` names: `Some(false)` for `steadyState`, `Some(true)`
/// for any other scheme, `None` when the file is missing or its `ddtSchemes` names no scheme
/// (the empty block a multi-region case's top-level fvSchemes carries).
fn ddt_schemes_transient(path: &std::path::Path) -> Option<bool> {
    let text = std::fs::read_to_string(path).ok()?;
    let at = text.find("ddtSchemes")?;
    let block = &text[at + "ddtSchemes".len()..];
    let block = &block[..block.find('}').unwrap_or(block.len())];
    let block = block.trim().trim_start_matches('{').trim();
    if block.is_empty() {
        None
    } else {
        Some(!block.contains("steadyState"))
    }
}

/// BAS-09: the units of the end time, write interval and time step of the case in `case_dir`
/// (`LiveParameter::ALL` order). A steady solver counts iterations; a write interval counts
/// steps unless controlDict writes by run time.
pub(crate) fn live_parameter_units(case_dir: &std::path::Path) -> [&'static str; 3] {
    let steady = !is_transient_case(case_dir);
    let time = if steady { "iterations" } else { "s" };
    let by_step = std::fs::read_to_string(case_dir.join("system").join("controlDict"))
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix("writeControl").map(str::to_string))
        })
        .is_some_and(|value| value.trim().trim_end_matches(';') == "timeStep");
    let write = match (by_step, steady) {
        (true, true) => "iterations",
        (true, false) => "steps",
        (false, _) => "s",
    };
    [time, write, time]
}

/// NUM-07: when the case's `fieldAverage` function object starts averaging: its `timeStart`, or
/// `Some(None)` when it has none (it averages from the run's first step); `None` when the case
/// does not average fields.
pub fn field_average_start(case_dir: &std::path::Path) -> Option<Option<f64>> {
    let text = std::fs::read_to_string(case_dir.join("system/controlDict")).ok()?;
    let at = text.find("fieldAverage;")?;
    // The entry's own braces: from the `{` before the type line to its matching `}`.
    let open = text[..at].rfind('{')?;
    let mut depth = 0usize;
    let mut close = text.len();
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    let entry = &text[open..close];
    Some(entry.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("timeStart")?;
        rest.trim().trim_end_matches(';').trim().parse::<f64>().ok()
    }))
}

/// NUM-07: the averaging note for a transient run with `samples` (force coefficients) in
/// `case_dir`; an empty note for a steady case or no coefficients.
pub fn averaging_note(
    case_dir: &std::path::Path,
    samples: &[run_control::force_coeffs::ForceCoeffSample],
) -> AveragingNote {
    use run_control::averaging_start::{suggest, AveragingStart};
    if samples.is_empty() || !is_transient_case(case_dir) {
        return AveragingNote::default();
    }
    let times: Vec<f64> = samples.iter().map(|s| s.time).collect();
    let cd: Vec<f64> = samples.iter().map(|s| s.cd).collect();
    let seconds = |t: f64| format!("{} s", (t * 1000.0).round() / 1000.0);
    match suggest(&times, &cd) {
        AveragingStart::Settled {
            settled_at,
            suggested_start,
        } => {
            let mut note = AveragingNote {
                lines: vec![ui_text::tr!(
                    "run_monitoring.cd_settled_after_its_start_up",
                    AVERAGING_HEADING = AVERAGING_HEADING,
                    settled_at = seconds(settled_at),
                    suggested_start = seconds(suggested_start)
                )],
                warning: None,
            };
            if let Some(start) = field_average_start(case_dir) {
                let from = start.unwrap_or(times[0]);
                if from < suggested_start {
                    note.warning = Some(ui_text::tr!(
                        "run_monitoring.field_averaging_in_this_case_starts",
                        from = seconds(from),
                        settled_at = seconds(settled_at),
                        suggested_start = (suggested_start * 1000.0).round() / 1000.0
                    ));
                }
            }
            note
        }
        AveragingStart::NotSettled(why) => AveragingNote {
            lines: vec![ui_text::tr!(
                "run_monitoring.no_start_suggested",
                AVERAGING_HEADING = AVERAGING_HEADING,
                why = why
            )],
            warning: None,
        },
    }
}

/// PST-09 / PST-10: what a cached transient analysis was computed from (coefficient sample
/// count, start text, case folder).
type AnalysisKey = (usize, String, std::path::PathBuf);

/// PST-09 / PST-10: the heading of a finished transient run's averages and spectrum.
pub const TRANSIENT_ANALYSIS_HEADING: ui_text::Text =
    ui_text::text!("run_monitoring.transient_analysis_heading");
/// PST-09: the caption of the averaging start field.
pub const AVERAGE_FROM_LABEL: ui_text::Text = ui_text::text!("run_monitoring.average_from_label");

/// PST-09: the averaging start field's id.
pub fn average_from_field_id() -> egui::Id {
    egui::Id::new("run_average_from_field")
}

/// A value with about five significant figures (`0.012346`, `123.46`, `1.2346e-7`).
fn significant(v: f64) -> String {
    let a = v.abs();
    if v == 0.0 {
        return "0".into();
    }
    if !(1e-3..1e5).contains(&a) {
        return format!("{v:.4e}");
    }
    let decimals = (4 - a.log10().floor() as i32).max(0) as usize;
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// PST-09 / PST-10: a transient run's time averages (mean and RMS of the fluctuation) of CD,
/// CL and Cm from the start typed in `from_text` (empty: NUM-07's suggested start, else the
/// first sample), and the peak of CL's spectrum over the same span. `Err` is the problem with
/// the start, for display next to the field.
pub fn transient_analysis(
    samples: &[run_control::force_coeffs::ForceCoeffSample],
    from_text: &str,
) -> Result<Vec<String>, String> {
    use run_control::averaging_start::{suggest, AveragingStart};
    use run_control::time_average::time_average;
    let times: Vec<f64> = samples.iter().map(|s| s.time).collect();
    let cd: Vec<f64> = samples.iter().map(|s| s.cd).collect();
    let cl: Vec<f64> = samples.iter().map(|s| s.cl).collect();
    let cm: Vec<f64> = samples.iter().map(|s| s.cm).collect();
    let mut lines = Vec::new();
    let from = if from_text.trim().is_empty() {
        match suggest(&times, &cd) {
            AveragingStart::Settled {
                suggested_start, ..
            } => {
                lines.push(ui_text::tr!(
                    "run_monitoring.from_s_the_suggested_averaging_start",
                    suggested_start = significant(suggested_start)
                ));
                suggested_start
            }
            AveragingStart::NotSettled(_) => {
                let first = times.first().copied().unwrap_or(0.0);
                lines.push(ui_text::tr!(
                    "run_monitoring.from_s_the_start_of_the",
                    significant = significant(first)
                ));
                first
            }
        }
    } else {
        let from: f64 = from_text
            .trim()
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
            .ok_or(ui_text::tr!("run_monitoring.enter_a_start_time_in_seconds"))?;
        lines.push(ui_text::tr!(
            "run_monitoring.from_s",
            from = significant(from)
        ));
        from
    };
    for (name, values) in [
        ("CD", &cd),
        ("CL", &cl),
        (ui_text::tr!("run_monitoring.cm"), &cm),
    ] {
        let a = time_average(&times, values, from).map_err(|e| {
            let mut c = e.chars();
            match c.next() {
                Some(f) => format!("{}{}.", f.to_uppercase(), c.as_str()),
                None => e,
            }
        })?;
        // Rounding leaves a constant signal a fluctuation of about 1e-16: show it as 0.
        let rms = if a.rms <= 1e-12 * a.mean.abs().max(1e-300) {
            0.0
        } else {
            a.rms
        };
        lines.push(ui_text::tr!(
            "run_monitoring.mean_rms",
            name = name,
            mean = significant(a.mean),
            rms = significant(rms)
        ));
        // MSH-42: how well the mean is known, from the samples after the start.
        let after: Vec<f64> = times
            .iter()
            .zip(values.iter())
            .filter(|(t, _)| **t >= from)
            .map(|(_, v)| *v)
            .collect();
        lines.push(
            match run_control::stat_convergence::stat_convergence(&after) {
                Ok(s) => ui_text::tr!(
                    "run_monitoring.statistical_convergence_standard_error_95",
                    name = name,
                    standard_error = significant(s.standard_error),
                    half_width = significant(s.half_width),
                    effective_sample_size = significant(s.effective_sample_size),
                    samples = s.samples
                ),
                Err(e) => ui_text::tr!(
                    "run_monitoring.statistical_convergence_not_available",
                    name = name,
                    e = e
                ),
            },
        );
    }
    let (t, v): (Vec<f64>, Vec<f64>) = times
        .iter()
        .zip(&cl)
        .filter(|(t, _)| **t >= from)
        .map(|(t, v)| (*t, *v))
        .unzip();
    lines.push(
        match post_processing::spectrum::amplitude_spectrum(&t, &v) {
            Ok(s) => ui_text::tr!(
                "run_monitoring.cl_spectrum_peak_at_hz_amplitude",
                peak_hz = significant(s.peak_hz),
                peak_amplitude = significant(s.peak_amplitude)
            ),
            Err(e) => ui_text::tr!("run_monitoring.cl_spectrum_not_available", e = e),
        },
    );
    Ok(lines)
}

/// NUM-07: the start of the averaging-start line.
pub const AVERAGING_HEADING: ui_text::Text = ui_text::text!("run_monitoring.averaging_heading");

/// NUM-01: what a cached convergence report was computed from (residual and coefficient sample
/// counts, tolerance text, case folder).
type ReportKey = (usize, usize, String, std::path::PathBuf);
/// NUM-01: the coefficient tolerance the report uses when the tolerance field is not valid.
pub const DEFAULT_REPORT_TOLERANCE_PERCENT: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenState {
    Loading,
    Empty,
    Error,
    Populated,
}

/// What `poll` observed this frame that the caller (`gui.rs`, which owns the workflow-bar tab)
/// needs to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunMonitoringEvent {
    None,
    /// TOR-04-TOXhzlQ: the run just converged — the caller switches to Post-Processing.
    Converged,
    /// RUN-16: the run reached its end time without converging.
    Finished,
    /// RUN-16: the run failed.
    Failed,
}

/// What a click on the Populated state asked for.
#[derive(Clone, Debug, Default)]
pub struct PopulatedAction {
    pub stop_clicked: bool,
    /// Issue #101 review: "Stop now" while the run is stopping.
    pub kill_now_clicked: bool,
    /// RUN-07: Pause (while running) or Continue (while paused).
    pub pause_toggle_clicked: bool,
    /// TOR-04-J9U9MFT: Resume (after Stop) or Run (after a finished run) — start the solver
    /// again from the case's latest time directory.
    pub run_clicked: bool,
}

/// What a click on the run settings panel asked for.
#[derive(Clone, Copy, Debug, Default)]
pub struct RunSettingsAction {
    pub apply_convergence_clicked: bool,
    /// RUN-06: "Preview decomposition" was clicked; the app starts the preview.
    pub preview_decomposition_clicked: bool,
    /// RUN-14: "Run on cluster" was clicked; the app starts the cluster run.
    pub cluster_run_clicked: bool,
}

/// RUN-06: what the decomposition preview area shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DecompositionPreviewState {
    /// Nothing has been previewed and the case has no processor folders.
    #[default]
    Empty,
    /// A preview is running on a scratch copy of the mesh.
    Loading,
    /// The preview could not be made: the problem and the next action.
    Failed(String),
    /// The preview, as report lines, and where it came from.
    Ready { lines: Vec<String>, source: String },
}

/// RUN-06: the message a finished preview thread sends back.
pub type DecompositionPreviewResult =
    Result<run_control::decomposition_preview::DecompositionPreview, String>;

/// RUN-06: a decomposition imbalance above this many percent gets a warning line.
/// RUN-06: the preview button's label.
pub const DECOMPOSITION_PREVIEW_LABEL: ui_text::Text =
    ui_text::text!("run_monitoring.decomposition_preview_label");

pub const IMBALANCE_WARNING_PERCENT: f64 = 10.0;

/// RUN-06: the preview as the lines the panel shows; a high imbalance adds a warning.
pub fn preview_lines(p: &run_control::decomposition_preview::DecompositionPreview) -> Vec<String> {
    let mut lines = p.stats.report_lines();
    if p.stats.imbalance_percent() > IMBALANCE_WARNING_PERCENT {
        lines.insert(
            1,
            ui_text::tr!(
                "run_monitoring.warning_the_busiest_processor_has_more",
                imbalance_percent = format!("{:.1}", p.stats.imbalance_percent())
            ),
        );
    }
    lines
}

/// MON-08: the window a coefficient's tolerance is judged over when no monitored convergence
/// criterion sets one.
pub const DEFAULT_STATE_WINDOW: usize = 100;
/// MON-08: the section's heading.
pub const VALUE_STATE_HEADING: ui_text::Text = ui_text::text!("run_monitoring.value_state_heading");

/// MON-08: one plotted value's row in the Convergence state section.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueStateRow {
    pub name: String,
    pub latest: Option<f64>,
    /// The residual target, or the coefficient's tolerance in percent.
    pub criterion: Option<f64>,
    pub is_coefficient: bool,
    pub state: run_control::value_state::ValueState,
    /// Why the typed criterion was not used.
    pub error: Option<String>,
}

/// Q3 (full-app test): a transient run's residuals rise and fall inside each time step's
/// start-up, so a residual still under `TRANSIENT_GROWTH_FLOOR` is not called diverging
/// (the same floor the growth warning uses); one at or above it, or not a number, still is.
pub fn transient_value_states(rows: &mut [ValueStateRow]) {
    use run_control::value_state::ValueState;
    for row in rows.iter_mut().filter(|r| !r.is_coefficient) {
        if row.state == ValueState::Diverging
            && row
                .latest
                .is_some_and(|v| v < run_control::run_warnings::TRANSIENT_GROWTH_FLOOR)
        {
            row.state = ValueState::NotConverged;
        }
    }
}

/// MON-08: each plotted value's latest value, criterion and state: every residual field the
/// solver solves (target from the typed criterion, else the case's residualControl), then
/// Cl, Cd and Cm when there are coefficients (tolerance in percent over the monitored
/// criterion's window, else [`DEFAULT_STATE_WINDOW`]). A typed criterion that is not a
/// number above 0 is reported and the value has none.
pub fn value_state_rows(
    samples: &[run_control::residual::ResidualSample],
    fields: &std::collections::BTreeSet<String>,
    coeffs: &[run_control::force_coeffs::ForceCoeffSample],
    criteria: &std::collections::BTreeMap<String, String>,
    monitored: Option<ConvergenceCriterion>,
    targets: &run_control::residual::ResidualTargets,
) -> Vec<ValueStateRow> {
    use run_control::value_state::{coefficient_state, default_target, residual_state};
    let typed = |name: &str| -> (Option<f64>, Option<String>) {
        match criteria.get(name).map(|t| t.trim()) {
            None | Some("") => (None, None),
            Some(t) => match t.parse::<f64>() {
                Ok(v) if v.is_finite() && v > 0.0 => (Some(v), None),
                _ => (
                    None,
                    Some(ui_text::tr!(
                        "run_monitoring.is_not_a_number_above_0",
                        t = t
                    )),
                ),
            },
        }
    };
    let tail = &samples[samples
        .len()
        .saturating_sub(run_control::value_state::JUMP_WINDOW + 1)..];
    let mut rows = Vec::new();
    for field in fields.iter().cloned() {
        let history: Vec<f64> = tail
            .iter()
            .filter_map(|s| s.fields.get(&field).copied())
            .collect();
        let (value, error) = typed(&field);
        let criterion = value.or_else(|| default_target(&field, targets));
        rows.push(ValueStateRow {
            state: residual_state(&history, criterion),
            latest: history.last().copied(),
            criterion,
            is_coefficient: false,
            error,
            name: field,
        });
    }
    if !coeffs.is_empty() {
        use run_control::force_coeffs::MonitoredQuantity as Q;
        for q in [Q::Cl, Q::Cd, Q::Cm] {
            let name = q.label().to_string();
            let monitored = monitored.filter(|c| c.quantity == q);
            let window = monitored.map_or(DEFAULT_STATE_WINDOW, |c| c.window);
            let (value, error) = typed(&name);
            let criterion = value.or(monitored.map(|c| c.tolerance_percent));
            let history: Vec<f64> = coeffs[coeffs
                .len()
                .saturating_sub(window.max(run_control::value_state::JUMP_WINDOW + 1))..]
                .iter()
                .map(|s| q.value(s))
                .collect();
            rows.push(ValueStateRow {
                state: coefficient_state(&history, criterion.map(|t| (t, window))),
                latest: history.last().copied(),
                criterion,
                is_coefficient: true,
                error,
                name,
            });
        }
    }
    rows
}

/// UX Baseline "Forms": which convergence-criterion field a validation error belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvergenceField {
    Tolerance,
    Window,
}

/// TOR-04-RGQuJRC: the run settings' core-count field id.
pub fn run_core_count_field_id() -> egui::Id {
    egui::Id::new("run_core_count_field")
}

/// The convergence-criterion fields' stable ids (focus moves to the first invalid one).
pub fn convergence_field_id(field: ConvergenceField) -> egui::Id {
    egui::Id::new(("run_convergence_field", field as u8))
}

pub struct RunMonitoring {
    pub state: ScreenState,
    pub error: Option<ErrorBanner>,
    pub run_started_at: Option<std::time::Instant>,
    /// RUN-18: the time-remaining estimate of the run in progress, and the controlDict end time
    /// it aims at (re-read every few seconds, since it can be changed mid-run, RUN-08).
    eta: run_control::eta::EtaEstimator,
    /// The end time, when it was read, and whether the run can end sooner (a steady case whose
    /// fvSolution has a `residualControl`: it stops once its residuals meet their targets).
    eta_end_time: Option<(f64, std::time::Instant, bool)>,
    session: Option<RunSession>,
    pub history: RunHistory,
    current_run_id: Option<String>,
    pub case_dir: PathBuf,
    history_path: PathBuf,
    /// Runs deleted from the table this session — never re-added when the history file is
    /// merged back in before a save.
    deleted_ids: HashSet<String>,
    /// TOR-04-RGQuJRC: the run settings' core-count field — defaults to physical cores minus
    /// one; the same project core count the Mesh Workspace uses (TOR-02-beIdTso; `gui.rs`
    /// keeps the two in step).
    pub cores: CoreCountField,
    /// RUN-05: how a parallel run splits the mesh. Kept in the case's own
    /// `system/decomposeParDict`, read back when the case changes (`load_decomposition_for`).
    pub decomposition: case_writer::dict_writer::DecompositionMethod,
    /// The case `decomposition` was last read from.
    decomposition_case: Option<PathBuf>,
    /// RUN-06: what the "Preview decomposition" area shows.
    pub decomposition_preview: DecompositionPreviewState,
    /// RUN-14: the cluster run section's values and progress.
    pub cluster: crate::screens::cluster_run_panel::ClusterRunPanel,
    /// The case folder the cluster and disk-use sections work on (set by the app each frame).
    pub case_folder: Option<std::path::PathBuf>,
    /// INT-18: the disk-use section.
    pub disk: crate::screens::disk_use_panel::DiskUsePanel,
    /// RUN-06: where a running preview sends its result.
    pub decomposition_preview_rx: Option<std::sync::mpsc::Receiver<DecompositionPreviewResult>>,
    /// TOR-04-vLvHbD1: the monitored-quantity convergence criterion the user has configured, if
    /// any — applied to the session on `begin_run`.
    pub convergence_criterion: Option<ConvergenceCriterion>,
    /// The convergence-criterion editor's text field for tolerance/window, kept as text so an
    /// in-progress edit isn't silently coerced.
    pub convergence_quantity: MonitoredQuantity,
    pub convergence_tolerance_percent: String,
    /// NUM-01: the last convergence report and what it was computed from.
    report_cache: Option<(
        ReportKey,
        run_control::convergence_report::ConvergenceReport,
        AveragingNote,
    )>,
    pub convergence_window: String,
    pub convergence_enabled: bool,
    /// PST-09: the averaging start as typed (empty: the suggested start).
    pub average_from_text: String,
    /// PST-09 / PST-10: the last transient analysis and what it was computed from (coefficient
    /// sample count, start text, case folder).
    analysis_cache: Option<(AnalysisKey, Result<Vec<String>, String>)>,
    /// NUM-05: the last time-step check and what it was computed from (log length, Courant
    /// limit text, case folder).
    time_step_cache: Option<(
        (usize, String, std::path::PathBuf),
        Option<run_control::time_step_report::TimeStepReport>,
    )>,
    /// RUN-13: whether the divergence guard is on (it is by default), and its residual limit
    /// as typed, with the problem shown next to it when it is not a positive number.
    pub divergence_guard_enabled: bool,
    pub divergence_limit_text: String,
    pub divergence_limit_error: Option<String>,
    /// MON-22: the Courant number above which a warning is raised, and what is wrong with it.
    pub courant_warning_text: String,
    pub courant_warning_error: Option<String>,
    /// RUN-11: the run's wall-time limit in minutes as typed (empty: no limit), with the
    /// problem shown next to it when it is not a positive number.
    pub wall_time_text: String,
    pub wall_time_error: Option<String>,
    /// RUN-11: the run's memory cap in GB as typed (empty: none), with the problem shown next
    /// to it when it is not a positive number.
    pub memory_cap_text: String,
    pub memory_cap_error: Option<String>,
    /// REL-16: the limit for the stored time folders in GB as typed (empty: none), the last
    /// reading of what they take (refreshed every few seconds while no run is in progress),
    /// the removal waiting for confirmation, and the outcome of the last removal.
    pub storage_limit_text: String,
    pub storage_limit_error: Option<String>,
    storage: Option<(
        run_control::storage::Storage,
        Option<String>,
        std::time::Instant,
    )>,
    pub storage_confirm: Option<Vec<String>>,
    storage_confirm_needs_focus: bool,
    storage_focus: crate::widgets::modal::ModalFocus,
    pub storage_status: Option<String>,
    /// REL-16: the open project's case folder, set by the app each frame (the stored times
    /// are those of the project's case, whether or not a run has started this session).
    pub project_case_dir: Option<PathBuf>,
    /// UX Baseline "Forms": the last Apply's validation error, shown next to its field.
    pub convergence_error: Option<(ConvergenceField, String)>,
    focus_convergence_field: Option<ConvergenceField>,
    /// TOR-04-J9U9MFT: a Stop that could not leave the run cleanly resumable (problem + next
    /// action), shown above the plots.
    pub run_message: Option<ErrorBanner>,
    /// F30: Retry was clicked on a failed run's banner (taken by `render_populated_state`).
    retry_from_banner: bool,
    /// TOR-08-HqCeiax: why the last Run History action was refused (or a save failure) —
    /// problem + next action — and which action it was.
    pub history_message: Option<ErrorBanner>,
    pub history_refused_action: Option<String>,
    /// The run awaiting the "Delete run?" confirmation, if any.
    pub delete_confirm: Option<String>,
    delete_confirm_needs_initial_focus: bool,
    delete_focus: crate::widgets::modal::ModalFocus,
    /// Issue #98 review: move focus to the restored Run control (`focus_restored_control`).
    focus_after_refusal: bool,
    /// REL-09: reads the free space on the case's drive (swapped in tests).
    pub disk_probe: fn(&std::path::Path) -> std::io::Result<u64>,
    /// REL-09: when the free space was last checked during a run.
    last_disk_check: Option<std::time::Instant>,
    /// REL-09: the under-5-GB warning, shown above the plots while it holds.
    pub disk_warning: Option<String>,
    /// REL-09: the run was stopped because the disk fell under 1 GB.
    disk_paused: bool,
    /// RUN-08: the end time, write interval and time step fields shown while a run runs, in
    /// `LiveParameter::ALL` order, as typed.
    pub live_values: [String; 3],
    /// BAS-09: the unit of each of `live_values`, read from the case with them.
    live_units: [&'static str; 3],
    /// RUN-08: the last Apply's validation or write error, shown under the fields.
    pub live_error: Option<String>,
    /// RUN-08: applied changes still to be written to the change history (`take_pending_history`).
    pending_history: Vec<change_history::ChangeEntry>,
    /// MON-03: the residual fields the user cleared from the plot (kept in the app state file,
    /// so the choice survives a restart). Every other field the solver solves is plotted.
    pub hidden_residuals: std::collections::BTreeSet<String>,
    /// MON-08: the criterion typed for each plotted value, by its name (a residual's target, a
    /// coefficient's tolerance in percent); a value with none uses its default.
    pub value_criteria: std::collections::BTreeMap<String, String>,
    /// MON-08: the case's residual targets (from its fvSolution), read once per case folder.
    case_targets: std::cell::RefCell<Option<(PathBuf, run_control::residual::ResidualTargets)>>,
    /// MON-09: the residual plot's series, appended to as samples arrive and drawn decimated,
    /// instead of rebuilt from every sample each frame.
    residual_series: std::cell::RefCell<crate::screens::plot_series::ResidualSeries>,
    /// MON-12: the plot export buttons' request, plot areas and result.
    pub plot_export: crate::screens::plot_export::PlotExporter,
    /// UIX-37: the run settings' search text (the panel has no advanced options).
    pub options_view: crate::option_panel::PanelView,
    /// MON-23: the saved monitoring layouts (kept in the app state file) and the Save form.
    pub saved_layouts:
        std::collections::BTreeMap<String, crate::screens::monitor_layouts::MonitorLayout>,
    pub layout_panel: crate::screens::monitor_layouts::LayoutPanel,
    /// MON-04: whether the residual plot shows initial or final residuals.
    pub residual_kind: crate::screens::plot_series::ResidualKind,
    /// MON-07: the mesh's cell count, read once per run (a redraw reads no file).
    cell_count_cache: std::cell::RefCell<Option<(PathBuf, Option<u64>)>>,
    /// MON-06: the probe point being typed, and the problem with the last add or remove.
    probe_text: String,
    probe_error: Option<String>,
    /// MON-06: the probe field plotted (`p` or `U`), and the probes output read for it.
    probe_field: ProbeField,
    probe_cache: std::cell::RefCell<Option<ProbeCache>>,
    /// MON-10: each plotted history thinned once, not on every frame.
    decimated: std::cell::RefCell<crate::screens::plot_series::DecimationCache>,
    /// MON-06: the surface-averaged values section.
    surface_averages: crate::screens::surface_averages::SurfaceAverages,
    /// REL-11: the current run's solver process is in the Run History.
    recorded_process: bool,
    /// RUN-09: the restart option, the time picked for `Selected`, and whether results written
    /// after the restart time are cleared.
    pub restart_choice: RestartChoice,
    pub restart_time: String,
    pub clear_later_results: bool,
    /// RUN-09: the case's written times, read when a run ends (offered for `Selected`).
    pub restart_times: Vec<String>,
    /// RUN-09: the restart the next `begin_run` applies (set by the Resume / Run click).
    pending_restart: Option<(RestartPoint, bool)>,
    /// PHY-39: where the next run's inputs are stored — the project folder and name — and the
    /// change-history entry the project is at. Set by the app before each start; `None` (tests
    /// that start a bare case) records no inputs.
    pub inputs_target: Option<(PathBuf, String, Option<u64>)>,
    /// RUN-09 + UX Baseline "Destructive actions": the "Clear later results?" confirmation.
    pub restart_confirm: bool,
    /// RUN-17: the in-app view of the run's `log.<solver>` file.
    pub log_view: crate::screens::log_view::LogView,
    restart_confirm_needs_initial_focus: bool,
    restart_focus: crate::widgets::modal::ModalFocus,
}

impl Default for RunMonitoring {
    fn default() -> Self {
        Self {
            state: ScreenState::Empty,
            error: None,
            run_started_at: None,
            eta: Default::default(),
            eta_end_time: None,
            session: None,
            history: RunHistory::default(),
            current_run_id: None,
            case_dir: crate::project::unsaved_case_dir(),
            history_path: std::env::temp_dir().join("orion.runs.json"),
            deleted_ids: HashSet::new(),
            cores: CoreCountField::detect(),
            decomposition: Default::default(),
            decomposition_case: None,
            decomposition_preview: DecompositionPreviewState::Empty,
            cluster: Default::default(),
            case_folder: None,
            disk: Default::default(),
            decomposition_preview_rx: None,
            convergence_criterion: None,
            convergence_quantity: MonitoredQuantity::Cd,
            convergence_tolerance_percent: "0.1".to_string(),
            report_cache: None,
            convergence_window: "100".to_string(),
            convergence_enabled: false,
            average_from_text: String::new(),
            analysis_cache: None,
            time_step_cache: None,
            divergence_guard_enabled: true,
            divergence_limit_text: format!("{}", run_control::divergence::DEFAULT_RESIDUAL_LIMIT),
            divergence_limit_error: None,
            courant_warning_text: format!("{}", run_control::run_warnings::DEFAULT_COURANT_LIMIT),
            courant_warning_error: None,
            wall_time_text: String::new(),
            wall_time_error: None,
            memory_cap_text: String::new(),
            memory_cap_error: None,
            storage_limit_text: String::new(),
            storage_limit_error: None,
            storage: None,
            storage_confirm: None,
            storage_confirm_needs_focus: true,
            storage_focus: crate::widgets::modal::ModalFocus::default(),
            storage_status: None,
            project_case_dir: None,
            convergence_error: None,
            focus_convergence_field: None,
            run_message: None,
            retry_from_banner: false,
            history_message: None,
            history_refused_action: None,
            delete_confirm: None,
            delete_confirm_needs_initial_focus: true,
            delete_focus: crate::widgets::modal::ModalFocus::default(),
            focus_after_refusal: false,
            disk_probe: project_store::disk_space::free_bytes,
            last_disk_check: None,
            disk_warning: None,
            disk_paused: false,
            live_values: Default::default(),
            live_units: ["s"; 3],
            live_error: None,
            pending_history: Vec::new(),
            hidden_residuals: Default::default(),
            value_criteria: Default::default(),
            case_targets: Default::default(),
            residual_series: Default::default(),
            plot_export: Default::default(),
            options_view: Default::default(),
            saved_layouts: Default::default(),
            layout_panel: Default::default(),
            residual_kind: Default::default(),
            cell_count_cache: Default::default(),
            probe_text: String::new(),
            probe_error: None,
            probe_field: ProbeField::Pressure,
            probe_cache: Default::default(),
            decimated: Default::default(),
            surface_averages: Default::default(),
            recorded_process: false,
            restart_choice: RestartChoice::Latest,
            restart_time: String::new(),
            clear_later_results: false,
            restart_times: Vec::new(),
            pending_restart: None,
            inputs_target: None,
            restart_confirm: false,
            log_view: Default::default(),
            restart_confirm_needs_initial_focus: true,
            restart_focus: crate::widgets::modal::ModalFocus::default(),
        }
    }
}

/// RUN-08: the id of a live run-parameter field.
pub fn live_field_id(parameter: LiveParameter) -> egui::Id {
    egui::Id::new(("live_run_parameter", parameter.keyword()))
}

/// REL-09: how often a running solve re-checks the free space.
pub const DISK_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

static RUN_COUNTER: AtomicU32 = AtomicU32::new(0);

fn next_run_id() -> String {
    let n = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("run-{n}-{}", std::process::id())
}

/// TOR-04-g5MAzhl: the banner for a run that could not start at all.
pub fn start_failure_banner(error: BackendError) -> ErrorBanner {
    match error {
        BackendError::Unreachable { distribution } => ErrorBanner::new(
            ui_text::tr!(
                "run_monitoring.could_not_start_the_solver_wsl2",
                distribution = distribution
            ),
            ui_text::tr!("run_monitoring.open_settings_openfoam_to_choose_a"),
            ui_text::tr!("run_monitoring.retry"),
        ),
        BackendError::ProcessError(message) => ErrorBanner::new(
            ui_text::tr!(
                "run_monitoring.could_not_start_the_solver",
                message = message
            ),
            ui_text::tr!("run_monitoring.click_retry_once_that_is_fixed"),
            ui_text::tr!("run_monitoring.retry"),
        ),
    }
}

/// TOR-04-g5MAzhl: the banner for a run that stopped unexpectedly — each cause named as itself.
/// Only a lost distribution gets the "WSL2 distribution became unreachable" text.
/// RUN-12: a program's own non-zero exit is explained from `log` (the run's solver log) when it
/// shows the cause.
fn failure_banner(failure: &RunFailure, log: &str) -> ErrorBanner {
    match failure {
        RunFailure::Unreachable { .. } => ErrorBanner::solver_stopped_unexpectedly(),
        RunFailure::OpenFoamNotInstalled {
            distribution,
            bashrc,
        } => ErrorBanner::openfoam_not_installed(distribution, bashrc),
        RunFailure::OpenFoamProgramMissing {
            distribution,
            program,
        } => ErrorBanner::openfoam_program_missing(distribution, program),
        RunFailure::ProgramExited { program, code } => {
            match run_control::failure_cause::diagnose(log, Some(*code)) {
                Some(cause) => ErrorBanner::solver_failed_with_cause(program, *code, &cause),
                None => ErrorBanner::solver_crashed(program, *code),
            }
        }
        RunFailure::EndedUnobserved { program } => ErrorBanner::new(
            ui_text::tr!(
                "run_monitoring.the_solver_process_stopped_unexpectedly",
                program = program
            ),
            ui_text::tr!("run_monitoring.open_the_run_s_log_from"),
            ui_text::tr!("run_monitoring.retry"),
        ),
        RunFailure::StartFailed(message) => ErrorBanner::new(
            ui_text::tr!(
                "run_monitoring.the_solver_process_stopped_unexpectedly_2",
                message = message
            ),
            ui_text::tr!("run_monitoring.click_retry_to_run_the_case"),
            ui_text::tr!("run_monitoring.retry"),
        ),
    }
}

impl RunMonitoring {
    /// TOR-04-Dlcn7iN / TOR-04-RwbAli4 / TOR-04-GAvLFt0: Run was refused before any solver
    /// started (no usable OpenFOAM installation) — shown on the Error state with its "Open
    /// Settings" action.
    pub fn show_refusal(&mut self, banner: ErrorBanner) {
        self.session = None;
        self.error = Some(banner);
        self.state = ScreenState::Error;
    }

    /// Issue #98 (TOR-04-YpbpMsh): a usable installation is now chosen, so a refusal shown
    /// earlier no longer holds — it is dropped and the Empty state offers "Run" again (with the
    /// run settings and Run History). Only a refusal (`ErrorBanner::refusal`) is cleared; any
    /// other error stays. Returns whether a refusal was cleared.
    pub fn clear_refusal(&mut self) -> bool {
        let refused = self.state == ScreenState::Error
            && self.error.as_ref().is_some_and(ErrorBanner::is_refusal);
        if refused {
            self.error = None;
            self.state = ScreenState::Empty;
        }
        refused
    }

    /// Issue #98 review (UX Baseline "Keyboard & focus"): the restored Run control takes focus
    /// the first frame it can (once Settings > OpenFOAM has closed).
    pub fn focus_restored_control(&mut self) {
        self.focus_after_refusal = true;
    }

    /// Gives `control` (the restored Run button) the focus `focus_restored_control` asked for.
    pub fn take_restored_focus(&mut self, ui: &egui::Ui, control: &egui::Response) {
        if self.focus_after_refusal && ui.is_enabled() {
            control.request_focus();
            self.focus_after_refusal = false;
        }
    }

    /// TOR-04-alxx3vv / TOR-04-g5MAzhl: starts the solver; on success enters Loading (until the
    /// first residual sample arrives), on failure (e.g. an unreachable WSL2 distribution) shows
    /// the named error directly, mirroring `MeshWorkspace::begin_mesh`'s own failure path.
    pub fn begin_run(
        &mut self,
        case_dir: &std::path::Path,
        history_path: PathBuf,
        started_at: String,
        installation: &OpenFoamInstallation,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send>,
    ) {
        self.case_dir = case_dir.to_path_buf();
        self.history_path = history_path;
        // Pick up runs a headless sweep added to the same project's history file meanwhile.
        if let Ok(loaded) = RunHistory::load(&self.history_path) {
            self.history = loaded;
        }
        self.run_message = None;
        // RUN-09 / REL-15: the run this one restarts (if the Resume / Run control started it).
        let restart = self.pending_restart.take();
        let previous = self.session.take();
        let Some(num_cores) = self.cores.value else {
            self.session = None;
            self.error = Some(ErrorBanner::new(
                ui_text::tr!("run_monitoring.could_not_start_the_solver_the"),
                ui_text::tr!("run_monitoring.enter_a_core_count_from_1"),
                ui_text::tr!("run_monitoring.retry"),
            ));
            self.state = ScreenState::Error;
            return;
        };

        // REL-09: no run starts on a disk under 1 GB; under 5 GB it starts with a warning.
        self.disk_paused = false;
        if let Some(banner) = self.check_disk_space(case_dir) {
            self.session = None;
            self.error = Some(banner);
            self.state = ScreenState::Error;
            return;
        }
        // RUN-05: the chosen method goes into the case; the session's decomposePar keeps it.
        if num_cores > 1 {
            if let Err(e) = case_writer::dict_writer::write_decompose_par_dict_with(
                case_dir,
                num_cores,
                self.decomposition,
            ) {
                tracing::warn!("could not write the decomposition method: {e}");
            }
        }
        self.decomposition_case = Some(case_dir.to_path_buf());
        // RUN-09: the chosen restart goes into the case's controlDict (and later results are
        // cleared, if asked) before the solver starts.
        let mut restart_line = None;
        let mut restart_start = None;
        let mut continues = None;
        if let Some((point, clear)) = &restart {
            match apply_restart(case_dir, point, *clear) {
                Ok(plan) => {
                    let line = restart_log_line(&plan);
                    tracing::info!("{line}");
                    restart_line = Some(line);
                    restart_start = plan.start_time.parse::<f64>().ok();
                    // REL-15: a stopped run resumed from its latest time continues the same
                    // record, plots and log.
                    continues = previous.filter(|p| {
                        *point == RestartPoint::Latest
                            && p.status == RunStatus::Stopped
                            && p.case_dir() == case_dir
                    });
                }
                Err(e) => {
                    self.session = None;
                    self.error = Some(ErrorBanner::new(
                        ui_text::tr!("run_monitoring.could_not_restart_the_solver", e = e),
                        ui_text::tr!("run_monitoring.click_retry_once_that_is_fixed"),
                        ui_text::tr!("run_monitoring.retry"),
                    ));
                    self.state = ScreenState::Error;
                    return;
                }
            }
        }
        // PHY-39: the exact inputs this run starts from, stored before the solver can touch the
        // case. A failure does not stop the run; it is logged, and the record has no inputs.
        let inputs = self.inputs_target.take().and_then(|(dir, name, entry)| {
            let captured = project_store::snapshots::SnapshotStore::open(&dir, &name)
                .map_err(|e| ui_text::tr!("run_monitoring.the_project_s_store_could_not", e = e))
                .and_then(|store| run_control::run_inputs::capture(&store, case_dir, entry));
            match captured {
                Ok(inputs) => Some(inputs),
                Err(e) => {
                    tracing::warn!("run inputs could not be stored: {e}");
                    None
                }
            }
        });
        // REL-11: the solver is detached, so it carries on if the app stops.
        match RunSession::start_with(installation, case_dir, make_backend(), num_cores, true) {
            Ok(mut session) => {
                session.convergence_criterion = self.convergence_criterion;
                session.divergence_guard = self.divergence_guard();
                session.set_courant_warning_limit(self.courant_warning_limit());
                self.cell_count_cache.replace(None);
                session.wall_time_limit = self.wall_time_limit();
                session.memory_limit = self.memory_limit_bytes();
                if let Some(line) = &restart_line {
                    session.prepend_log_line(line);
                }
                let continued_id = continues
                    .as_ref()
                    .and(self.current_run_id.clone())
                    .filter(|id| self.history.records.iter().any(|r| &r.id == id));
                if let Some(id) = continued_id {
                    if let Some(previous) = &continues {
                        session.continue_from(previous, restart_start);
                    }
                    self.history
                        .update_status(&id, RunStatusRecord::Running, None);
                } else {
                    let id = next_run_id();
                    self.current_run_id = Some(id.clone());
                    self.history.push(RunRecord {
                        inputs,
                        id,
                        started_at,
                        status: RunStatusRecord::Running,
                        source: RunSource::Interactive,
                        log_path: None,
                        locked: false,
                        case_dir: Some(case_dir.to_path_buf()),
                        final_iteration: None,
                        solver_process: None,
                        summary: Default::default(),
                    });
                }
                self.save_history();
                self.recorded_process = false;
                self.session = Some(session);
                self.error = None;
                self.load_live_values();
                self.run_started_at = Some(std::time::Instant::now());
                self.eta = Default::default();
                self.eta_end_time = None;
                self.state = ScreenState::Loading;
            }
            Err(e) => {
                tracing::error!("solver could not start");
                self.session = None;
                self.error = Some(start_failure_banner(e));
                self.state = ScreenState::Error;
            }
        }
    }

    /// TOR-04-vLvHbD1: builds the convergence criterion from the editor's text fields, storing
    /// either the parsed criterion or a validation error naming the problem and its field.
    pub fn apply_convergence_criterion(&mut self) -> Result<(), (ConvergenceField, String)> {
        if !self.convergence_enabled {
            self.convergence_criterion = None;
            return Ok(());
        }
        let tolerance_percent: f64 =
            self.convergence_tolerance_percent
                .trim()
                .parse()
                .map_err(|_| {
                    (
                        ConvergenceField::Tolerance,
                        ui_text::tr!("run_monitoring.enter_a_valid_tolerance_percentage_a")
                            .to_string(),
                    )
                })?;
        if !(tolerance_percent > 0.0 && tolerance_percent.is_finite()) {
            return Err((
                ConvergenceField::Tolerance,
                ui_text::tr!("run_monitoring.enter_a_tolerance_percentage_greater_than")
                    .to_string(),
            ));
        }
        let window: usize = self.convergence_window.trim().parse().map_err(|_| {
            (
                ConvergenceField::Window,
                ui_text::tr!("run_monitoring.enter_a_valid_iteration_window_a").to_string(),
            )
        })?;
        if window == 0 {
            return Err((
                ConvergenceField::Window,
                ui_text::tr!("run_monitoring.enter_an_iteration_window_greater_than").to_string(),
            ));
        }
        if window > MAX_CONVERGENCE_WINDOW as usize {
            return Err((
                ConvergenceField::Window,
                ui_text::tr!(
                    "run_monitoring.enter_an_iteration_window_of_at",
                    MAX_CONVERGENCE_WINDOW = MAX_CONVERGENCE_WINDOW
                ),
            ));
        }
        self.convergence_criterion = Some(ConvergenceCriterion {
            quantity: self.convergence_quantity,
            tolerance_percent,
            window,
        });
        Ok(())
    }

    /// UX Baseline "Forms": Apply — on a validation error the message is shown next to its
    /// field and focus moves to that field; on success any earlier error is cleared.
    pub fn submit_convergence_criterion(&mut self) {
        match self.apply_convergence_criterion() {
            Ok(()) => {
                self.convergence_error = None;
                self.focus_convergence_field = None;
            }
            Err((field, message)) => {
                self.convergence_error = Some((field, message));
                self.focus_convergence_field = Some(field);
            }
        }
    }

    /// TOR-04-PAzJ5Rl: every Cl/Cd/Cm sample tailed so far.
    pub fn force_coeff_samples(&self) -> &[run_control::force_coeffs::ForceCoeffSample] {
        self.session
            .as_ref()
            .map(|s| s.force_coeff_samples())
            .unwrap_or(&[])
    }

    /// TOR-04-vLvHbD1: the criterion name the run converged on, if the last convergence was a
    /// monitored-quantity one rather than the residual-based criterion.
    pub fn converged_criterion_name(&self) -> Option<String> {
        self.session
            .as_ref()
            .and_then(|s| s.converged_criterion_name.clone())
    }

    /// UIX-12: the iteration of the newest residual sample of the current (or last) run.
    pub fn latest_iteration(&self) -> Option<u64> {
        self.session
            .as_ref()
            .and_then(|s| s.samples().last())
            .map(|s| u64::from(s.iteration))
    }

    /// The current (or last) run's status, if a run has started this session.
    pub fn run_status(&self) -> Option<RunStatus> {
        self.session.as_ref().map(|s| s.status)
    }

    /// The newest finished interactive run in this project's Run History. A project that was
    /// closed and opened again has no live session, but its runs are still on disk.
    pub fn last_recorded_run(&self) -> Option<&RunRecord> {
        self.history
            .records
            .iter()
            .filter(|r| r.source == RunSource::Interactive && r.status != RunStatusRecord::Running)
            .max_by(|a, b| a.started_at.cmp(&b.started_at))
    }

    /// Full-app test item 4: the newest finished run of any other source (a Run queue or study
    /// case, a headless sweep), for a project whose own case has not been run here: after a
    /// study queue the Run step reads what the queue did, not "not started".
    pub fn last_queue_run(&self) -> Option<&RunRecord> {
        self.history
            .records
            .iter()
            .filter(|r| r.source != RunSource::Interactive && r.status != RunStatusRecord::Running)
            .max_by(|a, b| a.started_at.cmp(&b.started_at))
    }

    /// The run status the workflow bar, the Next line and the status bar show: the live
    /// session's, else (a reopened project) the newest recorded run's, so a converged run does
    /// not read as "not started" after the project is opened again.
    pub fn shown_run_status(&self) -> Option<RunStatus> {
        self.run_status().or_else(|| {
            self.last_recorded_run()
                .or_else(|| self.last_queue_run())
                .map(|r| match r.status {
                    RunStatusRecord::Running => RunStatus::Running,
                    RunStatusRecord::Converged => RunStatus::Converged,
                    RunStatusRecord::Finished => RunStatus::Finished,
                    RunStatusRecord::Failed => RunStatus::Failed,
                    RunStatusRecord::Stopped => RunStatus::Stopped,
                })
        })
    }

    /// The live session's newest iteration, else the newest recorded run's final iteration.
    pub fn shown_latest_iteration(&self) -> Option<u64> {
        self.latest_iteration().or_else(|| {
            self.last_recorded_run()
                .and_then(|r| r.final_iteration)
                .map(u64::from)
        })
    }

    /// The Empty state's first line for a reopened project: what its last run did, instead of
    /// "No run started yet.". `None` when the project has no finished run.
    pub fn last_run_text(&self) -> Option<String> {
        if self.session.is_some() {
            return None;
        }
        let (run, queued) = match self.last_recorded_run() {
            Some(run) => (run, false),
            None => (self.last_queue_run()?, true),
        };
        let status = match run.status {
            RunStatusRecord::Running => return None,
            RunStatusRecord::Converged => ui_text::tr!("run_monitoring.last_run_converged"),
            RunStatusRecord::Finished => ui_text::tr!("run_monitoring.last_run_finished"),
            RunStatusRecord::Failed => ui_text::tr!("run_monitoring.last_run_failed"),
            RunStatusRecord::Stopped => ui_text::tr!("run_monitoring.last_run_stopped"),
        };
        if queued {
            return Some(
                ui_text::tr!("run_monitoring.last_queue_run", status = status).to_string(),
            );
        }
        Some(match run.final_iteration {
            Some(i) => ui_text::tr!(
                "run_monitoring.last_run_at_iteration",
                status = status,
                i = i
            ),
            None => ui_text::tr!("run_monitoring.last_run", status = status),
        })
    }

    /// Called once per frame (whichever tab is showing) while a run is in flight. Returns the
    /// event the caller must act on.
    pub fn poll(&mut self) -> RunMonitoringEvent {
        self.poll_disk_space();
        let Some(session) = &mut self.session else {
            return RunMonitoringEvent::None;
        };
        let event = session.poll();
        // REL-11: once the solver's Linux id is known, the Run History records it, so a later
        // start of the app can reconnect to it.
        let process = (!self.recorded_process)
            .then(|| session.solver_process())
            .flatten();
        if let (Some(process), Some(id)) = (process, self.current_run_id.clone()) {
            let record =
                run_control::history::SolverProcessRecord::new(&process, session.num_cores());
            self.history.set_solver_process(&id, Some(record));
            self.recorded_process = true;
            self.save_history();
        }
        let Some(session) = &mut self.session else {
            return RunMonitoringEvent::None;
        };
        match event {
            RunEvent::Progress => {
                if self.state == ScreenState::Loading && !session.samples().is_empty() {
                    self.state = ScreenState::Populated;
                }
                RunMonitoringEvent::None
            }
            RunEvent::Converged => {
                self.state = ScreenState::Populated;
                self.finish_run(RunStatusRecord::Converged);
                RunMonitoringEvent::Converged
            }
            RunEvent::FinishedNotConverged => {
                self.state = ScreenState::Populated;
                self.finish_run(RunStatusRecord::Finished);
                RunMonitoringEvent::Finished
            }
            RunEvent::Failed(failure) => {
                tracing::error!("solver run failed: {failure}");
                let banner = failure_banner(&failure, session.log_text());
                // F30 (full-app test): a run that failed after it began iterating keeps its
                // residual plot, warnings and log on screen under the failure, because they are
                // the evidence of why it failed. Retry on the banner runs the case again.
                if session.samples().is_empty() {
                    self.error = Some(banner);
                    self.state = ScreenState::Error;
                } else {
                    self.run_message = Some(banner);
                    self.state = ScreenState::Populated;
                }
                self.finish_run(RunStatusRecord::Failed);
                RunMonitoringEvent::Failed
            }
            // Issue #101: the stopped solver has really ended — only now is the run Stopped
            // (and Resume offered).
            RunEvent::Stopped => {
                // REL-09: a disk-space stop keeps its own message (free space, then Resume).
                let note = session.stop_note.clone().filter(|_| !self.disk_paused);
                // RUN-11: a stop at the wall-time limit says so.
                if let (None, Some(limit)) = (&note, &session.wall_time_reached) {
                    self.run_message = Some(ErrorBanner::new(
                        ui_text::tr!(
                            "run_monitoring.the_run_reached_its_wall_time",
                            limit = limit
                        ),
                        ui_text::tr!("run_monitoring.click_resume_to_continue_from_that"),
                        ui_text::tr!("run_monitoring.dismiss"),
                    ));
                }
                // RUN-11: a stop at the memory cap says so.
                if let (None, Some(reached)) = (&note, &session.memory_limit_reached) {
                    self.run_message = Some(ErrorBanner::new(
                        ui_text::tr!(
                            "run_monitoring.the_run_reached_its_memory_cap",
                            reached = reached
                        ),
                        ui_text::tr!("run_monitoring.raise_the_cap_or_run_on"),
                        ui_text::tr!("run_monitoring.dismiss"),
                    ));
                }
                // RUN-13: a divergence stop says why and what to change.
                if let (Some(note), Some(_)) = (&note, &session.diverged) {
                    self.run_message = Some(ErrorBanner::new(
                        note.clone(),
                        ui_text::tr!("run_monitoring.click_resume_to_continue_from_the"),
                        ui_text::tr!("run_monitoring.dismiss"),
                    ));
                } else if let Some(note) = note {
                    self.run_message = Some(ErrorBanner::new(
                        ui_text::tr!("run_monitoring.the_run_was_stopped_but_not", note = note),
                        ui_text::tr!("run_monitoring.click_resume_to_continue_from_the_2"),
                        ui_text::tr!("run_monitoring.dismiss"),
                    ));
                }
                self.state = ScreenState::Populated;
                self.finish_run(RunStatusRecord::Stopped);
                RunMonitoringEvent::None
            }
            RunEvent::NoChange => RunMonitoringEvent::None,
        }
    }

    /// TOR-04-5XAwmFI: writes the run's full log to disk and records only the path, mirroring
    /// `gui.rs::open_mesh_log`'s write-then-open pattern.
    fn finish_run(&mut self, status: RunStatusRecord) {
        let Some(id) = self.current_run_id.clone() else {
            return;
        };
        let log_text = self
            .session
            .as_ref()
            .map(|s| s.log_text().to_string())
            .unwrap_or_default();
        let log_path = self.case_dir.join(format!("{id}.log"));
        let log_path = match std::fs::write(&log_path, &log_text) {
            Ok(()) => Some(log_path),
            Err(e) => {
                tracing::error!("solver log could not be written: {e}");
                self.history_refused_action = None;
                self.history_message = Some(ErrorBanner::new(
                    ui_text::tr!("run_monitoring.the_solver_log_could_not_be", e = e),
                    ui_text::tr!("run_monitoring.check_the_case_folder_is_writable"),
                    ui_text::tr!("run_monitoring.dismiss"),
                ));
                None
            }
        };
        self.history.update_status(&id, status, log_path);
        // REL-11: an ended run has no process to reconnect to.
        self.history.set_solver_process(&id, None);
        let final_iteration = self.samples().last().map(|s| s.iteration);
        self.history.set_final_iteration(&id, final_iteration);
        // PRJ-05: solver, mesh size, duration and final residuals, as in the log.
        let started_at = self
            .history
            .records
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.started_at.clone())
            .unwrap_or_default();
        let mut summary = run_control::history::RunSummary::from_log(
            &log_text,
            &self.case_dir,
            &started_at,
            &change_history::now_rfc3339(),
        );
        if summary.solver.is_none() {
            summary.solver = self.session.as_ref().map(|s| s.solver_label());
        }
        if summary.final_residuals.is_empty() {
            summary.final_residuals =
                run_control::history::RunSummary::final_residuals_of(self.samples());
        }
        self.history.set_summary(&id, summary);
        self.save_history();
        self.refresh_restart_times();
    }

    /// RUN-09: re-reads the case's written times for the restart list; a picked time that is
    /// no longer on disk falls back to the newest.
    pub fn refresh_restart_times(&mut self) {
        self.restart_times = written_times(&self.case_dir);
        if !self.restart_times.contains(&self.restart_time) {
            self.restart_time = self.restart_times.last().cloned().unwrap_or_default();
        }
    }

    /// RUN-09: the restart the current choice asks for.
    pub fn chosen_restart(&self) -> RestartPoint {
        match self.restart_choice {
            RestartChoice::Latest => RestartPoint::Latest,
            RestartChoice::Selected => RestartPoint::Time(self.restart_time.clone()),
            RestartChoice::Start => RestartPoint::Start,
        }
    }

    /// RUN-09: the Resume / Run click. Clearing later results is irreversible, so it asks
    /// first (`render_restart_confirm`); otherwise the restart is queued for `begin_run` and
    /// `true` says to start now.
    pub fn request_restart(&mut self) -> bool {
        if self.clear_later_results {
            self.restart_confirm = true;
            self.restart_confirm_needs_initial_focus = true;
            false
        } else {
            self.pending_restart = Some((self.chosen_restart(), false));
            true
        }
    }

    /// RUN-09: the restart options under Resume / Run — latest time, a chosen time, or the
    /// start — and "Clear results after the restart time".
    fn render_restart_options(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(ui_text::tr!("run_monitoring.restart_from"));
            ui.radio_value(
                &mut self.restart_choice,
                RestartChoice::Latest,
                ui_text::tr!("run_monitoring.latest_time"),
            )
            .on_hover_text(ui_text::tr!("run_monitoring.carry_on_from_the_last_time"));
            ui.radio_value(
                &mut self.restart_choice,
                RestartChoice::Selected,
                ui_text::tr!("run_monitoring.selected_time"),
            )
            .on_hover_text(ui_text::tr!("run_monitoring.carry_on_from_a_written_time"));
            if self.restart_choice == RestartChoice::Selected {
                egui::ComboBox::from_label(ui_text::tr!("run_monitoring.restart_time"))
                    .selected_text(if self.restart_time.is_empty() {
                        ui_text::tr!("run_monitoring.no_written_times")
                    } else {
                        self.restart_time.as_str()
                    })
                    .show_ui(ui, |ui| {
                        for time in self.restart_times.clone() {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.restart_time,
                                time.clone(),
                                time.clone(),
                            )
                            .on_hover_text(ui_text::tr!(
                                "run_monitoring.restart_the_run_from_time",
                                time = time
                            ));
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.the_written_time_the_run_restarts"
                    ));
            }
            ui.radio_value(
                &mut self.restart_choice,
                RestartChoice::Start,
                ui_text::tr!("run_monitoring.start"),
            )
            .on_hover_text(ui_text::tr!(
                "run_monitoring.begin_again_from_the_initial_fields"
            ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.restart_from");
        });
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut self.clear_later_results,
                ui_text::tr!("run_monitoring.clear_results_written_after_the_restart"),
            )
            .on_hover_text(ui_text::tr!(
                "run_monitoring.delete_the_times_written_after_the"
            ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.clear_results");
        });
    }

    /// MON-03: every field the solver has reported a residual for, sorted.
    pub fn residual_fields(&self) -> std::collections::BTreeSet<String> {
        let mut series = self.residual_series.borrow_mut();
        series.sync(self.samples());
        series.fields()
    }

    /// MON-03: the residual fields drawn in the plot — all of them except those cleared.
    pub fn plotted_residual_fields(&self) -> Vec<String> {
        self.residual_fields()
            .into_iter()
            .filter(|f| !self.hidden_residuals.contains(f))
            .collect()
    }

    /// RUN-08: fills the live run-parameter fields from the case's controlDict.
    pub fn load_live_values(&mut self) {
        for (slot, parameter) in self.live_values.iter_mut().zip(LiveParameter::ALL) {
            *slot = live_parameters::current_value(&self.case_dir, parameter).unwrap_or_default();
        }
        self.live_units = live_parameter_units(&self.case_dir);
        self.live_error = None;
    }

    /// RUN-08: writes the live fields into the running case's controlDict (the solver re-reads
    /// it at its next step) and queues each changed value for the change history. On an
    /// invalid value nothing is written and the error names the field and the fix.
    pub fn apply_live_parameters(&mut self) {
        let values: Vec<_> = LiveParameter::ALL
            .into_iter()
            .zip(self.live_values.iter().cloned())
            .collect();
        match live_parameters::apply(&self.case_dir, &values) {
            Ok(changes) => {
                self.live_error = None;
                for (parameter, old, new) in changes {
                    tracing::info!(
                        "run parameter {} changed during the run",
                        parameter.keyword()
                    );
                    self.pending_history
                        .push(change_history::ChangeEntry::field_edit(
                            parameter.label(),
                            old,
                            new,
                        ));
                }
            }
            Err(problem) => self.live_error = Some(problem),
        }
    }

    /// RUN-08: the applied run-parameter changes not yet in the change history.
    pub fn take_pending_history(&mut self) -> Vec<change_history::ChangeEntry> {
        std::mem::take(&mut self.pending_history)
    }

    /// RUN-08: the end time, write interval and time step of the running case, editable, with
    /// Apply; shown only while the solver runs.
    fn render_live_parameters(&mut self, ui: &mut egui::Ui) {
        if !self.is_running() || self.is_stopping() {
            return;
        }
        egui::CollapsingHeader::new(ui_text::tr!("run_monitoring.change_run_parameters"))
            .show_remembered(ui, "run_monitoring/change_run_parameters", |ui| {
                egui::Grid::new("live_run_parameters").show(ui, |ui| {
                    for (index, parameter) in LiveParameter::ALL.into_iter().enumerate() {
                        let label = ui.label(format!(
                            "{} ({})",
                            parameter.label(),
                            self.live_units[index]
                        ));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.live_values[index])
                                .id(live_field_id(parameter))
                                .desired_width(100.0),
                        )
                        .labelled_by(label.id)
                        .on_hover_text(crate::widgets::enter_hover(parameter.label()));
                        ui.end_row();
                    }
                });
                if let Some(error) = &self.live_error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if ui
                    .button(ui_text::tr!("run_monitoring.apply_to_solver"))
                    .on_hover_text(ui_text::tr!("run_monitoring.write_the_new_values_for_the"))
                    .clicked()
                {
                    self.apply_live_parameters();
                }
                ui.weak(ui_text::tr!(
                    "run_monitoring.the_solver_reads_the_new_values"
                ));
            });
    }

    /// What is shown above the run controls: live parameters, warnings, live values and the status.
    fn render_run_header(&mut self, ui: &mut egui::Ui) {
        self.render_live_parameters(ui);
        if let Some(warning) = &self.disk_warning {
            ui.colored_label(ui.visuals().warn_fg_color, warning);
        }
        if let Some(banner) = self.run_message.clone() {
            if ui
                .push_id("run_message", |ui| banner.ui(ui))
                .inner
                .clicked()
            {
                self.run_message = None;
                // F30: a failed run's banner keeps its Retry, which runs the case again.
                if banner.action_label == ui_text::tr!("widgets.error_banner.retry") {
                    self.retry_from_banner = true;
                }
            }
        }
        // MON-01: the live iteration panel — time step, Courant number and clock time from the
        // log's latest step (the iteration and run state are on the status line below).
        if let Some(session) = &self.session {
            let values = run_control::live_panel::LiveValues::from_log(session.log_text());
            if values != run_control::live_panel::LiveValues::default() {
                ui.label(values.panel_text());
            }
            // MON-22: the problems found in the run so far.
            ui.label(egui::RichText::new(RUN_WARNINGS_HEADING).strong());
            if session.run_warnings().is_empty() {
                ui.label(NO_RUN_WARNINGS_TEXT);
            }
            for warning in session.run_warnings() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    ui_text::tr!(
                        "run_monitoring.warning_time",
                        label = warning.kind.label(),
                        time = warning.time,
                        message = warning.message
                    ),
                );
            }
            // RUN-18: the time left, from the recent iteration speed, with its accuracy.
            if let Some(text) = self.time_remaining_text(values.time.as_deref()) {
                ui.label(text);
            }
        }
        ui.horizontal(|ui| {
            ui.label(self.status_text());
            // Issue #84 / UX Baseline "Progress feedback": a decompose or reconstruct stage
            // shows a progress indicator; Stop (below) cancels it.
            if self.stage_text().is_some() {
                ui.spinner();
            }
        });
        if let Some(note) = self
            .session
            .as_ref()
            .and_then(|s| s.final_write_note.clone())
        {
            ui.colored_label(ui.visuals().warn_fg_color, note);
        }
    }

    /// MON-12: the CSV and image export buttons under a plot. A click only records the request;
    /// the window asks where to save it (`take_plot_export`).
    fn render_plot_export_buttons(&mut self, ui: &mut egui::Ui, kind: PlotKind) {
        let (csv_label, image_label) = match kind {
            PlotKind::Residuals => (EXPORT_RESIDUALS_CSV_LABEL, EXPORT_RESIDUALS_IMAGE_LABEL),
            PlotKind::ForceCoefficients => (EXPORT_COEFFS_CSV_LABEL, EXPORT_COEFFS_IMAGE_LABEL),
            PlotKind::Continuity => (EXPORT_CONTINUITY_CSV_LABEL, EXPORT_CONTINUITY_IMAGE_LABEL),
            PlotKind::FieldRange => (EXPORT_FIELD_RANGE_CSV_LABEL, EXPORT_FIELD_RANGE_IMAGE_LABEL),
        };
        ui.horizontal(|ui| {
            if ui
                .button(csv_label)
                .on_hover_text(ui_text::tr!("run_monitoring.save_the_plotted_values_as_a"))
                .clicked()
            {
                self.plot_export.request = Some((kind, PlotFormat::Csv));
            }
            if ui
                .button(image_label)
                .on_hover_text(ui_text::tr!("run_monitoring.save_the_plot_as_a_png"))
                .clicked()
            {
                self.plot_export.request = Some((kind, PlotFormat::Image));
            }
        });
    }

    /// MON-07: the continuity-error plot, the bounded fields' minimum and maximum plot and the
    /// mesh's cell count, each with its export buttons.
    fn render_log_quantity_plots(&mut self, ui: &mut egui::Ui) {
        let quantities = self.log_quantities();
        for (kind, heading, empty, axis) in [
            (
                PlotKind::Continuity,
                ui_text::tr!("run_monitoring.continuity_errors"),
                CONTINUITY_EMPTY_TEXT,
                ui_text::tr!("run_monitoring.continuity_error"),
            ),
            (
                PlotKind::FieldRange,
                ui_text::tr!("run_monitoring.field_minimum_and_maximum"),
                FIELD_RANGE_EMPTY_TEXT,
                ui_text::tr!("run_monitoring.field_value"),
            ),
        ] {
            ui.label(heading);
            let names: Vec<&String> = quantities
                .keys()
                .filter(|n| {
                    run_control::log_quantities::QuantityTracker::is_continuity(n)
                        == (kind == PlotKind::Continuity)
                })
                .collect();
            if names.is_empty() {
                ui.label(empty);
            }
            let response = egui_plot::Plot::new(format!("log_quantity_plot_{}", kind.name()))
                .height(160.0)
                .y_axis_label(axis)
                .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
                .x_grid_spacer(
                    crate::screens::plot_series::XAxis::at_time(self.is_transient()).grid_spacer(),
                )
                .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                    ui,
                    crate::screens::plot_series::XAxis::at_time(self.is_transient()).label(),
                )])
                .show_named(
                    ui,
                    ui_text::tr!("run_monitoring.solver_quantity_plot"),
                    |plot_ui| {
                        for name in &names {
                            let series = &quantities[*name];
                            let points = self.decimated.borrow_mut().line(
                                &ui_text::tr!("run_monitoring.quantity", name = name),
                                0,
                                crate::screens::plot_series::series_mark(series),
                                || series.clone(),
                            );
                            plot_ui.line(
                                egui_plot::Line::new(egui_plot::PlotPoints::from(points))
                                    .name(name.as_str()),
                            );
                        }
                    },
                );
            self.plot_export.record_rect(kind, response.response.rect);
            self.render_plot_export_buttons(ui, kind);
        }
        // MON-07: the mesh's cell count.
        let cells = {
            let mut cache = self.cell_count_cache.borrow_mut();
            match cache.as_ref() {
                Some((dir, n)) if *dir == self.case_dir => *n,
                _ => {
                    let n = run_control::history::read_mesh_cell_count(&self.case_dir);
                    *cache = Some((self.case_dir.clone(), n));
                    n
                }
            }
        };
        ui.label(match cells {
            Some(n) => format!("{CELL_COUNT_LABEL}: {n}"),
            None => ui_text::tr!(
                "run_monitoring.not_known_the_mesh_has_no",
                CELL_COUNT_LABEL = CELL_COUNT_LABEL
            ),
        });
    }

    /// MON-06: the probes output for the plotted field, re-read when older than `PROBE_REFRESH`
    /// (or at once for another field or case).
    fn probe_history(&self) -> std::rc::Rc<Result<post_processing::probes::ProbeHistory, String>> {
        let mut cache = self.probe_cache.borrow_mut();
        let fresh = cache.as_ref().is_some_and(|c| {
            c.case_dir == self.case_dir
                && c.field == self.probe_field
                && (!self.is_running() && c.read_at.elapsed() < std::time::Duration::from_secs(30)
                    || c.read_at.elapsed() < PROBE_REFRESH)
        });
        if !fresh {
            let file = self.probe_field.file();
            let history = match post_processing::probes::probe_sets(&self.case_dir, file).first() {
                Some(set) => {
                    let now = run_control::live_probes::probe_points(&self.case_dir);
                    post_processing::probes::read_probe_set_with(set, file, Some(&now))
                }
                None => Err(ui_text::tr!(
                    "run_monitoring.no_probes_output_for_yet_add",
                    file = file
                )),
            };
            static READS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            *cache = Some(ProbeCache {
                case_dir: self.case_dir.clone(),
                field: self.probe_field,
                read_at: Instant::now(),
                history: std::rc::Rc::new(history),
                read: READS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            });
        }
        cache.as_ref().map_or_else(
            || std::rc::Rc::new(Err(String::new())),
            |c| std::rc::Rc::clone(&c.history),
        )
    }

    /// MON-10: which read of the probes output the plot is showing (it thins a probe's line again
    /// only when this changes or the line has grown).
    fn probe_read(&self) -> u64 {
        self.probe_cache.borrow().as_ref().map_or(0, |c| c.read)
    }

    /// MON-06 (tests): the pressure surface-average series as the plot reads them.
    #[cfg(test)]
    pub fn surface_series_for_test(&mut self) -> Vec<(String, Vec<[f64; 2]>)> {
        let case_dir = self.case_dir.clone();
        self.surface_averages.series(&case_dir)
    }

    /// MON-06 (tests): each probe's pressure values as the plot reads them.
    #[cfg(test)]
    pub fn probe_values_for_test(&self) -> Option<Vec<Vec<f64>>> {
        let history = self.probe_history();
        let history = history.as_ref().as_ref().ok()?;
        (0..history.probes.len())
            .map(|i| history.signal(i, None))
            .collect()
    }

    /// MON-06: adds or removes a probe in the running case's controlDict (the solver reads it at
    /// its next write step) and queues the change for the change history.
    pub fn change_probes(&mut self, add: Option<String>, remove: Option<usize>) {
        let before = run_control::live_probes::probe_points(&self.case_dir);
        let result = match (add, remove) {
            (Some(text), _) => run_control::live_probes::add_probe(&self.case_dir, &text),
            (None, Some(index)) => run_control::live_probes::remove_probe(&self.case_dir, index),
            (None, None) => return,
        };
        match result {
            Ok(after) => {
                self.probe_error = None;
                self.probe_text.clear();
                self.probe_cache.replace(None);
                let text = |points: &[[f64; 3]]| {
                    points
                        .iter()
                        .map(|p| format!("({} {} {})", p[0], p[1], p[2]))
                        .collect::<Vec<_>>()
                        .join("; ")
                };
                tracing::info!("probes changed during the run");
                self.pending_history
                    .push(change_history::ChangeEntry::field_edit(
                        // not-ui-text: change history field name
                        "Run probes",
                        text(&before),
                        text(&after),
                    ));
            }
            Err(problem) => self.probe_error = Some(problem),
        }
    }

    /// MON-23: the views as they are now.
    /// UIX-27: the probe field plotted, and a way to set it from the settings file.
    pub fn probe_field_name(&self) -> &'static str {
        self.probe_field.file()
    }

    pub fn set_probe_field_name(&mut self, name: &str) {
        self.probe_field = ProbeField::from_name(name);
        self.probe_cache.replace(None);
    }

    pub fn current_layout(&self) -> crate::screens::monitor_layouts::MonitorLayout {
        crate::screens::monitor_layouts::MonitorLayout {
            hidden_residuals: self.hidden_residuals.iter().cloned().collect(),
            residual_kind: match self.residual_kind {
                crate::screens::plot_series::ResidualKind::Initial => "initial",
                crate::screens::plot_series::ResidualKind::Final => "final",
            }
            .to_string(),
            probe_field: self.probe_field.file().to_string(),
            value_criteria: self.value_criteria.clone(),
        }
    }

    /// MON-23: shows the saved views again. Never touches a run; only what is plotted.
    pub fn apply_layout(&mut self, layout: &crate::screens::monitor_layouts::MonitorLayout) {
        self.hidden_residuals = layout.hidden_residuals.iter().cloned().collect();
        self.residual_kind = if layout.residual_kind == "final" {
            crate::screens::plot_series::ResidualKind::Final
        } else {
            crate::screens::plot_series::ResidualKind::Initial
        };
        self.probe_field = if layout.probe_field == "U" {
            ProbeField::Velocity
        } else {
            ProbeField::Pressure
        };
        self.value_criteria = layout.value_criteria.clone();
        self.probe_cache.replace(None);
    }

    /// MON-23: the Monitoring layouts section: a name field with Save, and each saved layout
    /// with a Load button.
    fn render_layouts(&mut self, ui: &mut egui::Ui) {
        use crate::screens::monitor_layouts as ml;
        ui.label(egui::RichText::new(ml::HEADING).strong());
        if self.saved_layouts.is_empty() {
            ui.label(ml::NONE_SAVED);
        }
        let mut load: Option<String> = None;
        let mut ask_delete: Option<String> = None;
        for name in self.saved_layouts.keys() {
            ui.horizontal(|ui| {
                if ui
                    .button(ui_text::tr!("run_monitoring.load_layout", name = name))
                    .on_hover_text(ui_text::tr!("run_monitoring.show_the_views_saved_in_this"))
                    .clicked()
                {
                    load = Some(name.clone());
                }
                if tool_button::action_button(
                    ui,
                    Icon::Delete,
                    &ui_text::tr!("run_monitoring.delete_layout", name = name),
                )
                .on_hover_text(ui_text::tr!("run_monitoring.remove_this_saved_layout"))
                .clicked()
                {
                    ask_delete = Some(name.clone());
                }
            });
        }
        let (mut delete, mut keep_layout) = (false, false);
        if let Some(name) = self.layout_panel.delete_pending.clone() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                ui_text::tr!("run_monitoring.delete_the_layout_it_cannot_be", name = name),
            );
            ui.horizontal(|ui| {
                let k = ui
                    .button(ml::KEEP_DELETE_LABEL)
                    .on_hover_text(ui_text::tr!("run_monitoring.keep_the_layout"));
                if self.layout_panel.focus_keep_delete {
                    k.request_focus();
                    self.layout_panel.focus_keep_delete = false;
                }
                keep_layout = k.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                delete = tool_button::action_button(ui, Icon::Delete, ml::DELETE_LABEL.get())
                    .on_hover_text(ui_text::tr!("run_monitoring.delete_the_layout_for_good"))
                    .clicked();
            });
        }
        let (mut save, mut replace, mut keep) = (false, false, false);
        ui.horizontal(|ui| {
            let label = ui.label(ml::NAME_LABEL);
            ui.add(
                egui::TextEdit::singleline(&mut self.layout_panel.name_text)
                    .id(egui::Id::new("monitor_layout_name"))
                    .desired_width(180.0),
            )
            .labelled_by(label.id)
            .on_hover_text(ui_text::tr!("run_monitoring.type_a_name_for_this_set"));
            save = tool_button::action_button(ui, Icon::Save, ml::SAVE_LABEL.get())
                .on_hover_text(ui_text::tr!(
                    "run_monitoring.save_the_current_views_under_this"
                ))
                .clicked();
        });
        if let Some(problem) = &self.layout_panel.error {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if let Some(name) = self.layout_panel.replace_pending.clone() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                ui_text::tr!(
                    "run_monitoring.a_layout_named_is_already_saved",
                    name = name
                ),
            );
            ui.horizontal(|ui| {
                let k = ui
                    .button(ml::KEEP_LABEL)
                    .on_hover_text(ui_text::tr!("run_monitoring.keep_the_layout_already_saved"));
                if self.layout_panel.focus_keep {
                    k.request_focus();
                    self.layout_panel.focus_keep = false;
                }
                keep = k.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                replace = ui
                    .button(ml::REPLACE_LABEL)
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.overwrite_the_saved_layout_with_the"
                    ))
                    .clicked();
            });
        }
        if let Some(note) = &self.layout_panel.note {
            ui.label(note.as_str());
        }
        if save {
            let layout = self.current_layout();
            self.layout_panel
                .save(&mut self.saved_layouts, layout, false);
        }
        if replace {
            let layout = self.current_layout();
            self.layout_panel
                .save(&mut self.saved_layouts, layout, true);
        }
        if keep {
            self.layout_panel.cancel_replace();
        }
        if let Some(name) = ask_delete {
            self.layout_panel.ask_delete(&name);
        }
        if delete {
            self.layout_panel.delete(&mut self.saved_layouts);
        } else if keep_layout {
            self.layout_panel.cancel_delete();
        }
        if let Some(name) = load {
            if let Some(layout) = self.saved_layouts.get(&name).cloned() {
                self.apply_layout(&layout);
                self.layout_panel.note =
                    Some(ui_text::tr!("run_monitoring.layout_loaded", name = name));
            }
        }
    }

    /// MON-06: the Probes section: the points with a Remove button each, a field to add one,
    /// and the probe values against iteration.
    fn render_probes(&mut self, ui: &mut egui::Ui) {
        ui.label(PROBES_HEADING);
        let points = run_control::live_probes::probe_points(&self.case_dir);
        if points.is_empty() {
            ui.label(PROBES_NONE_TEXT);
        }
        let mut remove = None;
        for (i, p) in points.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(ui_text::tr!(
                    "run_monitoring.probe",
                    i = i,
                    p = p[0],
                    p2 = p[1],
                    p3 = p[2]
                ));
                if ui
                    .button(ui_text::tr!("run_monitoring.remove_probe", i = i))
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.stop_recording_values_at_this_point"
                    ))
                    .clicked()
                {
                    remove = Some(i);
                }
            });
        }
        let mut add = None;
        ui.horizontal(|ui| {
            let label = ui.label(ADD_PROBE_LABEL);
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.probe_text)
                    .id(egui::Id::new("run_probe_point"))
                    .desired_width(160.0),
            );
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            response
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!("run_monitoring.type_a_point_as_three_numbers"));
            if ui
                .button(ui_text::tr!("run_monitoring.add_probe"))
                .on_hover_text(ui_text::tr!(
                    "run_monitoring.record_values_at_the_typed_point"
                ))
                .clicked()
                || enter
            {
                add = Some(self.probe_text.clone());
            }
        });
        if let Some(error) = &self.probe_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if self.is_running() {
            ui.weak(ui_text::tr!(
                "run_monitoring.the_solver_reads_a_probe_change"
            ));
        }
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.probe_field, ProbeField::Pressure, "p")
                .on_hover_text(ui_text::tr!(
                    "run_monitoring.plot_the_pressure_at_each_probe"
                ));
            ui.radio_value(
                &mut self.probe_field,
                ProbeField::Velocity,
                ui_text::tr!("run_monitoring.u_magnitude"),
            )
            .on_hover_text(ui_text::tr!("run_monitoring.plot_the_flow_speed_at_each"));
        });
        let current = points.clone();
        let probe_history = self.probe_history();
        let probe_read = self.probe_read();
        match probe_history.as_ref() {
            Ok(history) => {
                egui_plot::Plot::new("probe_plot")
                    .height(160.0)
                    .x_grid_spacer(crate::screens::plot_series::whole_number_marks)
                    .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                        ui,
                        ui_text::tr!("run_monitoring.iteration"),
                    )])
                    .y_axis_label(match self.probe_field {
                        ProbeField::Pressure => "p",
                        ProbeField::Velocity => "|U|",
                    })
                    .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
                    .show_named(
                        ui,
                        ui_text::tr!("run_monitoring.probe_history_plot"),
                        |plot_ui| {
                            for (i, series) in history.probes.iter().enumerate() {
                                // A probe added mid-run has no location in the file: use the
                                // controlDict's point of that number.
                                let location = if series.location[0].is_finite() {
                                    series.location
                                } else {
                                    current.get(i).copied().unwrap_or(series.location)
                                };
                                // A probe removed mid-run has no value from then on.
                                let removed = series
                                    .values
                                    .last()
                                    .is_some_and(|v| v.iter().any(|x| x.is_nan()));
                                // The line is thinned again only when the file has been read again
                                // or has grown (its signal is built from the rows on that frame only).
                                let end = |at: Option<&Vec<f64>>| {
                                    at.and_then(|v| v.first()).copied().unwrap_or(f64::NAN)
                                };
                                let mark = (
                                    series.values.len(),
                                    [
                                        history.times.first().copied().unwrap_or(f64::NAN),
                                        end(series.values.first()),
                                    ],
                                    [
                                        history.times.last().copied().unwrap_or(f64::NAN),
                                        end(series.values.last()),
                                    ],
                                );
                                let points = self.decimated.borrow_mut().line(
                                    &ui_text::tr!("run_monitoring.probe_2", i = i),
                                    probe_read,
                                    mark,
                                    || {
                                        let values = history.signal(i, None).unwrap_or_default();
                                        history
                                            .times
                                            .iter()
                                            .zip(&values)
                                            .filter(|(_, v)| v.is_finite() && v.abs() < 1e30)
                                            .map(|(t, v)| [*t, *v])
                                            .collect()
                                    },
                                );
                                plot_ui.line(
                                    egui_plot::Line::new(egui_plot::PlotPoints::from(points)).name(
                                        ui_text::tr!(
                                            "run_monitoring.probe_3",
                                            i = i,
                                            location = location[0],
                                            location2 = location[1],
                                            location3 = location[2],
                                            else_value = if removed {
                                                ui_text::tr!("run_monitoring.removed")
                                            } else {
                                                ""
                                            }
                                        ),
                                    ),
                                );
                            }
                        },
                    );
            }
            Err(text) => {
                ui.label(text);
            }
        }
        if self.is_running() {
            ui.ctx().request_repaint_after(PROBE_REFRESH);
        }
        if add.is_some() || remove.is_some() {
            self.change_probes(add, remove);
        }
    }

    /// MON-07: the log quantities so far (continuity errors, bounded fields' minima/maxima).
    pub fn log_quantities(&self) -> std::collections::BTreeMap<String, Vec<[f64; 2]>> {
        self.session
            .as_ref()
            .map(|s| s.log_quantities().clone())
            .unwrap_or_default()
    }

    /// MON-12: the CSV text of `kind`'s plot (every stored point) and its row count.
    pub fn plot_csv(&self, kind: PlotKind) -> (String, usize) {
        match kind {
            PlotKind::Residuals => {
                let fields = self.plotted_residual_fields();
                crate::screens::plot_export::residuals_csv(
                    &self.residual_series.borrow(),
                    &fields,
                    self.residual_kind,
                )
            }
            PlotKind::ForceCoefficients => {
                crate::screens::plot_export::force_coeffs_csv(self.force_coeff_samples())
            }
            PlotKind::Continuity | PlotKind::FieldRange => {
                let series = self.log_quantities();
                let names: Vec<String> = series
                    .keys()
                    .filter(|n| {
                        run_control::log_quantities::QuantityTracker::is_continuity(n)
                            == (kind == PlotKind::Continuity)
                    })
                    .cloned()
                    .collect();
                crate::screens::plot_export::quantities_csv(&series, &names)
            }
        }
    }

    /// MON-12: finishes an export button's request once `path` is chosen.
    pub fn export_plot_to(
        &mut self,
        ctx: &egui::Context,
        kind: PlotKind,
        format: PlotFormat,
        path: std::path::PathBuf,
        now: Instant,
    ) {
        match format {
            PlotFormat::Csv => {
                let (text, rows) = self.plot_csv(kind);
                self.plot_export.write_csv(kind, &path, &text, rows);
            }
            PlotFormat::Image => self.plot_export.begin_image(ctx, kind, path, now),
        }
    }

    /// MON-22: how many warnings the current run has raised.
    pub fn session_warning_count(&self) -> usize {
        self.session.as_ref().map_or(0, |s| s.run_warnings().len())
    }

    /// MON-22: the Courant limit a new run warns at: the typed one, or the default while the
    /// typed one is not valid (the field says so).
    pub fn courant_warning_limit(&self) -> f64 {
        self.courant_warning_text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(run_control::run_warnings::DEFAULT_COURANT_LIMIT)
    }

    /// RUN-13: the guard a new run starts with: `None` when it is off; the typed limit, or the
    /// default while the typed one is not valid (the field says so).
    pub fn divergence_guard(&self) -> Option<run_control::divergence::DivergenceGuard> {
        if !self.divergence_guard_enabled {
            return None;
        }
        let residual_limit = self
            .divergence_limit_text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(run_control::divergence::DEFAULT_RESIDUAL_LIMIT);
        Some(run_control::divergence::DivergenceGuard { residual_limit })
    }

    /// REL-16: the storage limit in bytes; `None` when empty or not valid.
    pub fn storage_limit_bytes(&self) -> Option<u64> {
        let text = self.storage_limit_text.trim();
        if text.is_empty() || storage_limit_problem(text).is_some() {
            return None;
        }
        text.parse::<f64>().ok().map(|gb| (gb * 1e9) as u64)
    }

    fn storage_case_dir(&self) -> PathBuf {
        self.project_case_dir
            .clone()
            .unwrap_or_else(|| self.case_dir.clone())
    }

    /// REL-16: what the stored times take and which may go, re-read when older than a few
    /// seconds (never while a run is writing them).
    pub fn refresh_storage(&mut self, force: bool) {
        let case_dir = self.storage_case_dir();
        if self.is_running() || !case_dir.is_dir() {
            return;
        }
        let fresh = self
            .storage
            .as_ref()
            .is_some_and(|(_, _, read)| read.elapsed() < std::time::Duration::from_secs(5));
        if fresh && !force {
            return;
        }
        let storage = run_control::storage::Storage::read(&case_dir);
        let latest = run_control::storage::latest_valid_time(&case_dir);
        self.storage = Some((storage, latest, std::time::Instant::now()));
    }

    /// REL-16: the limit field, and while the stored times are over it, the warning and the
    /// offer to remove older intermediate times.
    fn render_storage_limit(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let label = ui.label(STORAGE_LIMIT_LABEL);
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut self.storage_limit_text)
                        .desired_width(72.0)
                        .hint_text(ui_text::tr!("run_monitoring.none")),
                )
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!(
                    "run_monitoring.warns_when_the_stored_time_folders"
                ));
            if response.changed() {
                self.storage_limit_error = storage_limit_problem(&self.storage_limit_text);
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.storage_limit");
            if let Some(error) = &self.storage_limit_error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        let Some(limit) = self.storage_limit_bytes() else {
            return;
        };
        self.refresh_storage(false);
        let Some((storage, latest, _)) = &self.storage else {
            return;
        };
        let total = storage.total_bytes();
        if total > limit {
            let plan = storage.removal_plan(limit, latest.as_deref());
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    ui_text::tr!(
                        "run_monitoring.the_stored_time_folders_take_over",
                        total = run_control::storage::gb_text(total),
                        limit = run_control::storage::gb_text(limit)
                    ),
                );
                if plan.is_empty() {
                    ui.label(ui_text::tr!("run_monitoring.only_the_first_and_the_latest"));
                } else if ui.button(REMOVE_OLD_TIMES_LABEL).clicked() {
                    self.storage_confirm = Some(plan);
                    self.storage_confirm_needs_focus = true;
                }
            });
        }
        if let Some(status) = &self.storage_status {
            ui.label(status);
        }
    }

    /// REL-16 + UX Baseline "Destructive actions": "Remove older times?" — Cancel (the safe
    /// option) takes initial focus and Escape triggers it.
    pub fn render_storage_confirm(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.storage_confirm.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.storage_confirm = None;
            return;
        }
        let latest = self
            .storage
            .as_ref()
            .and_then(|(_, latest, _)| latest.clone())
            .unwrap_or_default();
        let first = self
            .storage
            .as_ref()
            .and_then(|(s, _, _)| s.times.first().map(|t| t.name.clone()))
            .unwrap_or_default();
        crate::widgets::modal::backdrop(ctx, "storage_confirm_backdrop");
        let mut cancel = None;
        let mut remove = None;
        crate::widgets::modal::dialog_window(REMOVE_OLD_TIMES_DIALOG_TITLE.get()).show(ctx, |ui| {
            ui.label(ui_text::tr!(
                "run_monitoring.remove_older_time_folder_s_the",
                plan = plan.len(),
                plan2 = plan.join(", "),
                first = first,
                latest = latest
            ));
            ui.horizontal(|ui| {
                cancel = Some(
                    ui.button(ui_text::tr!("run_monitoring.cancel"))
                        .on_hover_text(ui_text::tr!(
                            "run_monitoring.keep_the_result_folders_escape"
                        )),
                );
                remove = Some(
                    ui.button(ui_text::tr!("run_monitoring.remove"))
                        .on_hover_text(ui_text::tr!(
                            "run_monitoring.delete_the_listed_result_folders_for"
                        )),
                );
            });
        });
        let (Some(cancel), Some(remove)) = (cancel, remove) else {
            return;
        };
        if self.storage_confirm_needs_focus {
            cancel.request_focus();
            self.storage_confirm_needs_focus = false;
        }
        self.storage_focus.cycle(ctx, &[cancel.id, remove.id]);
        if cancel.clicked() {
            self.storage_confirm = None;
        } else if remove.clicked() {
            self.storage_confirm = None;
            self.remove_old_times(&plan);
        }
    }

    /// REL-16: removes the confirmed times and says what was freed (or why not).
    pub fn remove_old_times(&mut self, plan: &[String]) {
        if self.is_running() {
            self.storage_status =
                Some(ui_text::tr!("run_monitoring.nothing_was_removed_a_run_is").into());
            return;
        }
        self.storage_status = Some(
            match run_control::storage::remove_times(&self.storage_case_dir(), plan) {
                Ok(freed) => {
                    tracing::info!("removed {} older time folders", plan.len());
                    ui_text::tr!(
                        "run_monitoring.removed_older_time_folder_s_freeing",
                        plan = plan.len(),
                        freed = run_control::storage::gb_text(freed)
                    )
                }
                Err(e) => {
                    tracing::error!("older time folders could not be removed: {e}");
                    ui_text::tr!("run_monitoring.some_time_folders_could_not_be", e = e)
                }
            },
        );
        self.refresh_storage(true);
    }

    /// RUN-11: the wall-time limit a new run starts with; `None` when the field is empty or not
    /// valid (the field says so).
    pub fn wall_time_limit(&self) -> Option<std::time::Duration> {
        let text = self.wall_time_text.trim();
        if text.is_empty() || wall_time_problem(text).is_some() {
            return None;
        }
        text.parse::<f64>()
            .ok()
            .map(|minutes| std::time::Duration::from_secs_f64(minutes * 60.0))
    }

    /// RUN-11: the memory cap a new run starts with, in bytes; `None` when the field is empty
    /// or not valid (the field says so).
    pub fn memory_limit_bytes(&self) -> Option<u64> {
        let text = self.memory_cap_text.trim();
        if text.is_empty() || memory_cap_problem(text).is_some() {
            return None;
        }
        text.parse::<f64>()
            .ok()
            .map(|gb| (gb * 1_000_000_000.0) as u64)
    }

    /// RUN-18: feeds the run's latest solver time to the estimator and returns the line shown
    /// under the live values: "Time remaining: About 4 min 20 s left (± 8 %)", or that it is
    /// still being measured. `None` when no run is in progress.
    fn time_remaining_text(&mut self, time: Option<&str>) -> Option<String> {
        if !self.is_running() || self.is_stopping() {
            return None;
        }
        let started = self.run_started_at?;
        if let Some(t) = time.and_then(|t| t.trim().parse::<f64>().ok()) {
            self.eta.observe(t, started.elapsed().as_secs_f64());
        }
        let stale = self
            .eta_end_time
            .is_none_or(|(_, read, _)| read.elapsed() > std::time::Duration::from_secs(3));
        if stale {
            let end = run_control::live_parameters::current_value(
                &self.case_dir,
                run_control::live_parameters::LiveParameter::EndTime,
            )
            .and_then(|v| v.trim().parse::<f64>().ok());
            // Full-app test item 6: a steady run with residual targets usually converges well
            // before its end time, so the estimate (to the end time) is only an upper bound.
            let stops_early = !is_transient_case(&self.case_dir)
                && std::fs::read_to_string(self.case_dir.join("system").join("fvSolution"))
                    .is_ok_and(|text| text.contains("residualControl"));
            self.eta_end_time = end.map(|e| (e, std::time::Instant::now(), stops_early));
        }
        let (end, _, stops_early) = self.eta_end_time?;
        Some(match self.eta.estimate(end) {
            Some(estimate) if stops_early => ui_text::tr!(
                "run_monitoring.time_remaining_at_most",
                TIME_REMAINING_LABEL = TIME_REMAINING_LABEL,
                estimate = estimate.text()
            ),
            Some(estimate) => format!("{TIME_REMAINING_LABEL} {}", estimate.text()),
            None => ui_text::tr!(
                "run_monitoring.measuring_the_iteration_speed",
                TIME_REMAINING_LABEL = TIME_REMAINING_LABEL
            ),
        })
    }

    /// REL-09: checks the free space on `case_dir`'s drive. Under 1 GB returns the banner that
    /// refuses to write; under 5 GB sets `disk_warning`; otherwise clears it. A drive that
    /// cannot be read is not guessed at: the check is skipped (logged).
    fn check_disk_space(&mut self, case_dir: &std::path::Path) -> Option<ErrorBanner> {
        use project_store::disk_space::{format_gb, level, DiskLevel};
        let free = match (self.disk_probe)(case_dir) {
            Ok(free) => free,
            Err(e) => {
                tracing::warn!("could not read the free disk space: {e}");
                return None;
            }
        };
        match level(free) {
            DiskLevel::Ok => {
                self.disk_warning = None;
                None
            }
            DiskLevel::Low => {
                self.disk_warning = Some(ui_text::tr!(
                    "run_monitoring.low_disk_space_free_on_the",
                    free = format_gb(free)
                ));
                None
            }
            DiskLevel::Critical => Some(ErrorBanner::new(
                ui_text::tr!(
                    "run_monitoring.stopped_writing_to_protect_the_project",
                    free = format_gb(free)
                ),
                ui_text::tr!("run_monitoring.free_disk_space_on_that_drive"),
                ui_text::tr!("run_monitoring.dismiss"),
            )),
        }
    }

    /// REL-09: during a run, re-checks the free space every `DISK_CHECK_INTERVAL`; under 1 GB
    /// the run is stopped (resumable from its last written time) before the disk fills.
    fn poll_disk_space(&mut self) {
        let running = self
            .session
            .as_ref()
            .is_some_and(|s| s.status == RunStatus::Running && !s.is_stopping());
        if !running {
            return;
        }
        let due = self
            .last_disk_check
            .is_none_or(|at| at.elapsed() >= DISK_CHECK_INTERVAL);
        if !due {
            return;
        }
        self.last_disk_check = Some(std::time::Instant::now());
        let case_dir = self.case_dir.clone();
        if let Some(banner) = self.check_disk_space(&case_dir) {
            tracing::warn!("free disk space under 1 GB: stopping the run safely");
            self.disk_paused = true;
            self.stop();
            self.run_message = Some(banner);
        }
    }

    /// TOR-04-J9U9MFT / issue #101: stops the in-flight run — the solver is asked to stop, and
    /// the screen shows "Stopping the solver…" with a spinner (Stop disabled, Run and Re-run
    /// refused, since the run is still in flight) until the process has really ended. `poll`
    /// then records it Stopped: the time directories it wrote stay, the case resumes from the
    /// latest one (`startFrom latestTime;`), and Resume appears. Anything that kept the stop
    /// from being clean is shown with its next action.
    pub fn stop(&mut self) {
        // RUN-07: Stop writes the current time first, so the case restarts from where it was;
        // "Stop now" stays on offer to stop immediately instead.
        self.stop_with(true);
    }

    /// RUN-07: stops at once, with no final write — the Cancel of a solver that has not
    /// produced its first iteration yet (there is nothing to write).
    pub fn stop_now(&mut self) {
        self.stop_with(false);
    }

    fn stop_with(&mut self, final_write: bool) {
        let Some(session) = &mut self.session else {
            return;
        };
        if session.status != RunStatus::Running || session.is_stopping() {
            return;
        }
        let result = if final_write {
            session.stop_with_final_write()
        } else {
            session.cancel()
        };
        if let Err(problem) = result {
            tracing::error!("run could not be stopped cleanly");
            self.run_message = Some(ErrorBanner::new(
                ui_text::tr!("run_monitoring.the_run_is_stopping_but", problem = problem),
                ui_text::tr!("run_monitoring.fix_that_then_click_resume"),
                ui_text::tr!("run_monitoring.dismiss"),
            ));
        }
        self.state = ScreenState::Populated;
    }

    /// Issue #101 review: the stopped solver could not be confirmed ended — Resume stays off.
    pub fn process_unconfirmed(&self) -> bool {
        wsl2_bridge::unconfirmed_refusal(&self.case_dir).is_some() || self.mark_failed()
    }

    /// Issue #101 review: the stopped process could not be confirmed ended AND the case folder
    /// could not be marked (the one case the marker file cannot cover): held in memory, with its
    /// own banner and acknowledgement. The session flag `process_unconfirmed` alone gates nothing.
    pub fn mark_failed(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.mark_failed)
    }

    /// Issue #101 review: the user says the unconfirmed solver is gone; Resume is allowed again.
    pub fn acknowledge_process_gone(&mut self) {
        if let Some(session) = &mut self.session {
            session.acknowledge_process_gone();
        }
    }

    /// RUN-07: whether the run is paused (frozen, not stopped).
    pub fn is_paused(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.is_paused())
    }

    /// RUN-07: Pause a running solver, or Continue a paused one. A signal that could not be sent
    /// shows its reason and the next action in the run message; the run is left as it was.
    pub fn toggle_pause(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        if session.status != RunStatus::Running || session.is_stopping() {
            return;
        }
        let result = if session.is_paused() {
            session.unpause()
        } else {
            session.pause()
        };
        if let Err(problem) = result {
            tracing::error!("run could not be paused or continued");
            self.run_message = Some(ErrorBanner::new(
                ui_text::tr!(
                    "run_monitoring.the_run_state_did_not_change",
                    problem = problem
                ),
                ui_text::tr!("run_monitoring.try_again_or_use_stop"),
                ui_text::tr!("run_monitoring.dismiss"),
            ));
        }
    }

    /// Issue #101 review: whether "Stop now" is on offer (the run is stopping, not yet killed).
    pub fn can_kill_now(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.can_kill_now())
    }

    /// Issue #101 review: "Stop now" — ends the stopping solver and everything it started at
    /// once; the screen keeps showing "Stopping the solver…" until the process is really gone.
    pub fn kill_now(&mut self) {
        if let Some(session) = &mut self.session {
            session.kill_now();
        }
    }

    /// Issue #101: whether a stopped run is still waiting for its solver to end.
    pub fn is_stopping(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.is_stopping())
    }

    /// REL-17: whether the window may close and leave the solver running: the solve is in
    /// flight, detached, and its process is recorded in the Run History, so the next start of
    /// the app reconnects to it (`reattach_run`).
    pub fn can_leave_running(&self) -> bool {
        self.is_running() && !self.is_stopping() && self.recorded_process
    }

    /// Whether a solver run is in flight.
    /// Another project was opened: the last run shown here (its error, status and notes) was
    /// the previous project's. A run still in flight is kept (it is reattached or refused
    /// elsewhere).
    pub fn leave_project(&mut self) {
        if self.is_running() {
            return;
        }
        self.session = None;
        self.error = None;
        self.state = ScreenState::Empty;
    }

    pub fn is_running(&self) -> bool {
        self.run_status() == Some(RunStatus::Running)
    }

    /// Epic 5VCJdAl review (no silent fallback): why no residuals can be shown for this run, when
    /// the solver's time lines could not be read.
    pub fn residual_notice(&self) -> Option<&str> {
        self.session
            .as_ref()
            .and_then(|s| s.residual_notice.as_deref())
    }

    /// Issue #79: set when this run archived the `processor<N>` folders of an earlier parallel
    /// run — where they are kept, and that archives take disk space.
    pub fn archive_note(&self) -> Option<&str> {
        self.session
            .as_ref()
            .and_then(|s| s.archive_note.as_deref())
    }

    /// NUM-01 / NUM-02: the end-of-run convergence report — final residuals against the case's
    /// `residualControl` targets, and each force coefficient's variation over the last 10
    /// percent of iterations against the tolerance under "Stop on convergence" (0.1 percent
    /// when that field is not a valid number), with its estimated iterative error.
    pub fn convergence_report(&self) -> run_control::convergence_report::ConvergenceReport {
        let tolerance = self
            .convergence_tolerance_percent
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or(DEFAULT_REPORT_TOLERANCE_PERCENT);
        let report = run_control::convergence_report::convergence_report(
            self.samples().last(),
            &run_control::residual::ResidualTargets::for_case(&self.case_dir),
            self.force_coeff_samples(),
            tolerance,
        );
        if self.is_transient() || is_transient_case(&self.case_dir) {
            report.for_transient()
        } else {
            report
        }
    }

    /// `convergence_report`, recomputed only when the run's samples or the tolerance change
    /// (it reads the case's fvSolution).
    fn cached_convergence_report(
        &mut self,
    ) -> (
        run_control::convergence_report::ConvergenceReport,
        AveragingNote,
    ) {
        let key = (
            self.samples().len(),
            self.force_coeff_samples().len(),
            self.convergence_tolerance_percent.clone(),
            self.case_dir.clone(),
        );
        match &self.report_cache {
            Some((k, report, note)) if *k == key => (report.clone(), note.clone()),
            _ => {
                let report = self.convergence_report();
                let note = averaging_note(&self.case_dir, self.force_coeff_samples());
                self.report_cache = Some((key, report.clone(), note.clone()));
                (report, note)
            }
        }
    }

    /// NUM-05: the time-step check of the run's log — maximum and mean Courant number and the
    /// time step against the case's smallest physical time scale (`lRef / magUInf` of its
    /// forceCoeffs object). `None` for a steady run or before any log arrived. Recomputed only
    /// when the log grows, the Courant limit changes or the case changes.
    pub fn time_step_report(&mut self) -> Option<run_control::time_step_report::TimeStepReport> {
        let log_len = self.session.as_ref().map_or(0, |s| s.log_text().len());
        let key = (
            log_len,
            self.courant_warning_text.clone(),
            self.case_dir.clone(),
        );
        if let Some((k, report)) = &self.time_step_cache {
            if *k == key {
                return report.clone();
            }
        }
        let report = self.session.as_ref().and_then(|s| {
            run_control::time_step_report::TimeStepReport::from_log(
                s.log_text(),
                self.courant_warning_limit(),
                run_control::time_step_report::PhysicalTimeScale::for_case(&self.case_dir),
            )
        });
        self.time_step_cache = Some((key, report.clone()));
        report
    }

    /// NUM-05: the time-step check, folded, with its warnings shown outside the fold.
    fn render_time_step_report(&mut self, ui: &mut egui::Ui) {
        let Some(report) = self.time_step_report() else {
            return;
        };
        for warning in report.warnings() {
            ui.colored_label(ui.visuals().warn_fg_color, warning);
        }
        let lines = report.lines();
        egui::CollapsingHeader::new(&lines[0])
            .default_open(false)
            .show_remembered(ui, "run_monitoring/time_step_report", |ui| {
                for line in lines.iter().skip(1) {
                    ui.label(line.trim_start());
                }
            });
    }

    /// PST-09 / PST-10: `transient_analysis`, recomputed only when the samples, the start or
    /// the case change; `None` for a steady case or fewer than two coefficient samples.
    pub fn cached_transient_analysis(&mut self) -> Option<Result<Vec<String>, String>> {
        if self.force_coeff_samples().len() < 2 || !is_transient_case(&self.case_dir) {
            return None;
        }
        let key = (
            self.force_coeff_samples().len(),
            self.average_from_text.clone(),
            self.case_dir.clone(),
        );
        if let Some((k, result)) = &self.analysis_cache {
            if *k == key {
                return Some(result.clone());
            }
        }
        let result = transient_analysis(self.force_coeff_samples(), &self.average_from_text);
        self.analysis_cache = Some((key, result.clone()));
        Some(result)
    }

    /// PST-09 / PST-10: a finished transient run's averages from a start the user types, and
    /// CL's spectrum peak; folded by default like the convergence report.
    fn render_transient_analysis(&mut self, ui: &mut egui::Ui) {
        let Some(result) = self.cached_transient_analysis() else {
            return;
        };
        egui::CollapsingHeader::new(TRANSIENT_ANALYSIS_HEADING)
            .default_open(false)
            .show_remembered(ui, "run_monitoring/transient_analysis", |ui| {
                ui.horizontal(|ui| {
                    let label = ui.label(AVERAGE_FROM_LABEL);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.average_from_text)
                            .id(average_from_field_id())
                            .hint_text(ui_text::tr!("run_monitoring.suggested"))
                            .desired_width(80.0),
                    )
                    .labelled_by(label.id);
                    if let Err(message) = &result {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                });
                if let Ok(lines) = &result {
                    for line in lines {
                        ui.label(line);
                    }
                }
            });
    }

    /// MON-08: the Convergence state section: one row per plotted value with its latest value,
    /// an editable criterion (the default shown as the hint) and its state in words.
    fn render_value_states(&mut self, ui: &mut egui::Ui) {
        let rows = self.value_states();
        if rows.is_empty() {
            return;
        }
        let error = ui.visuals().error_fg_color;
        // Folded by default (open, it would push Run History down the screen); the heading
        // already says how many values are in each state.
        let count = |st| rows.iter().filter(|r| r.state == st).count();
        use run_control::value_state::ValueState as S;
        let heading = ui_text::tr!(
            "run_monitoring.converged_not_converged_diverging",
            VALUE_STATE_HEADING = VALUE_STATE_HEADING,
            value = count(S::Converged),
            value2 = count(S::NotConverged),
            value3 = count(S::Diverging)
        );
        egui::CollapsingHeader::new(heading)
            .default_open(false)
            .show_remembered(ui, "run_monitoring/value_states", |ui| {
                egui::Grid::new("run_value_states_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in [
                            ui_text::tr!("run_monitoring.value"),
                            ui_text::tr!("run_monitoring.latest"),
                            ui_text::tr!("run_monitoring.criterion"),
                            ui_text::tr!("run_monitoring.state"),
                        ] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for row in &rows {
                            let name = ui.label(&row.name);
                            ui.label(row.latest.map_or("–".to_string(), |v| format!("{v:.4e}")));
                            ui.horizontal(|ui| {
                                let text = self.value_criteria.entry(row.name.clone()).or_default();
                                let hint = match (row.criterion, row.is_coefficient) {
                                    (Some(c), true) => format!("{c} %"),
                                    (Some(c), false) => format!("{c:e}"),
                                    (None, _) => ui_text::tr!("run_monitoring.not_set").to_string(),
                                };
                                ui.add(
                                    egui::TextEdit::singleline(text)
                                        .desired_width(80.0)
                                        .hint_text(hint),
                                )
                                .labelled_by(name.id)
                                .on_hover_text(
                                    if row.is_coefficient {
                                        ui_text::tr!(
                                            "run_monitoring.tolerance_of_in_percent_over_the",
                                            row = row.name
                                        )
                                    } else {
                                        ui_text::tr!(
                                            "run_monitoring.residual_target_of",
                                            row = row.name
                                        )
                                    },
                                );
                                ui.label(if row.is_coefficient { "%" } else { "(-)" });
                            });
                            let state = row.state.label();
                            match row.state {
                                run_control::value_state::ValueState::Diverging => {
                                    ui.colored_label(error, state)
                                }
                                _ => ui.label(state),
                            };
                            ui.end_row();
                            if let Some(e) = &row.error {
                                ui.label("");
                                ui.colored_label(error, format!("{}: {e}", row.name));
                                ui.end_row();
                            }
                        }
                    });
            });
        self.value_criteria.retain(|_, t| !t.trim().is_empty());
    }

    /// MON-08: the case's residual targets, read from its fvSolution once per case folder.
    fn case_targets(&self) -> run_control::residual::ResidualTargets {
        let mut cache = self.case_targets.borrow_mut();
        match &*cache {
            Some((dir, t)) if *dir == self.case_dir => *t,
            _ => {
                let t = run_control::residual::ResidualTargets::for_case(&self.case_dir);
                *cache = Some((self.case_dir.clone(), t));
                t
            }
        }
    }

    /// MON-08: each plotted value's latest value, criterion and state (`value_state_rows`).
    pub fn value_states(&self) -> Vec<ValueStateRow> {
        let mut rows = value_state_rows(
            self.samples(),
            &self.residual_fields(),
            self.force_coeff_samples(),
            &self.value_criteria,
            self.convergence_criterion,
            &self.case_targets(),
        );
        if self.is_transient() || is_transient_case(&self.case_dir) {
            transient_value_states(&mut rows);
        }
        rows
    }

    /// MON-02: whether the run is transient, so its plots' x axes are time steps and times
    /// rather than iterations.
    pub fn is_transient(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.is_transient())
    }

    pub fn samples(&self) -> &[run_control::residual::ResidualSample] {
        self.session.as_ref().map(|s| s.samples()).unwrap_or(&[])
    }

    /// Issue #84: the stage a running parallel run is in when it is not iterating the solver
    /// ("Decomposing the case", "Reconstructing the final time").
    pub fn stage_text(&self) -> Option<&'static str> {
        self.session.as_ref().and_then(|s| s.stage_text())
    }

    /// TOR-04-TOXhzlQ / TOR-04-J9U9MFT: the status line, derived from the run's own status.
    pub fn status_text(&self) -> String {
        let iteration = self.samples().last().map(|s| s.iteration);
        match (self.run_status(), iteration) {
            (None, _) => EMPTY_STATE_TEXT.to_string(),
            // RUN-07: a frozen run says so whatever stage it was in.
            (Some(RunStatus::Running), Some(i)) if self.is_paused() => {
                ui_text::tr!("run_monitoring.iteration_status_paused", i = i)
            }
            (Some(RunStatus::Running), None) if self.is_paused() => {
                ui_text::tr!("run_monitoring.status_paused").to_string()
            }
            // Issue #84: a parallel run's decompose and reconstruct stages are named.
            (Some(RunStatus::Running), i) if self.stage_text().is_some() => {
                let stage = self.stage_text().unwrap_or_default();
                match i {
                    Some(i) => {
                        ui_text::tr!("run_monitoring.iteration_status", i = i, stage = stage)
                    }
                    None => ui_text::tr!("run_monitoring.status", stage = stage),
                }
            }
            (Some(RunStatus::Running), _) if self.converged_criterion_name().is_some() => {
                ui_text::tr!(
                    "run_monitoring.status_converged_writing_the_final_time",
                    converged_criterion_name = self.converged_criterion_name().unwrap_or_default()
                )
            }
            (Some(RunStatus::Running), Some(i)) => {
                ui_text::tr!("run_monitoring.iteration_status_running", i = i)
            }
            (Some(RunStatus::Running), None) => {
                ui_text::tr!("run_monitoring.status_running").to_string()
            }
            (Some(RunStatus::Converged), _) => match self.converged_criterion_name() {
                Some(name) => ui_text::tr!("run_monitoring.status_converged", name = name),
                None => ui_text::tr!("run_monitoring.status_converged_2").to_string(),
            },
            (Some(RunStatus::Finished), _) => {
                ui_text::tr!("run_monitoring.status_finished_not_converged").to_string()
            }
            (Some(RunStatus::Stopped), Some(i)) => {
                ui_text::tr!("run_monitoring.iteration_status_stopped_resumable", i = i)
            }
            (Some(RunStatus::Stopped), None) => {
                ui_text::tr!("run_monitoring.status_stopped_resumable").to_string()
            }
            (Some(RunStatus::Failed), _) => {
                ui_text::tr!("run_monitoring.status_failed").to_string()
            }
        }
    }
}

impl RunMonitoring {
    /// TOR-04-62vW5Nx: the Empty state's text and its one action.
    pub fn render_empty_state(
        ui: &mut egui::Ui,
        enabled: bool,
        last_run: Option<&str>,
    ) -> egui::Response {
        match last_run {
            Some(text) => ui.label(text),
            None => ui.label(EMPTY_STATE_TEXT),
        };
        crate::widgets::shell::primary_action(ui, Icon::Run, RUN_BUTTON.get(), |ui, button| {
            add_enabled_skippable(ui, enabled, button)
        })
        .on_hover_text(ui_text::tr!("run_monitoring.start_the_solver_on_the_case"))
    }

    /// UX Baseline "Progress feedback": the progress indicator is shown at once; Cancel (which
    /// stops the run) appears once the start has taken `CANCEL_AFTER`. Returns whether Cancel
    /// was clicked. `elapsed` comes from the caller's (injectable) clock.
    pub fn render_loading_state(ui: &mut egui::Ui, elapsed: Duration) -> bool {
        ui.label(ui_text::tr!("run_monitoring.starting_solver"));
        ui.spinner();
        if elapsed >= CANCEL_AFTER {
            ui.button(ui_text::tr!("run_monitoring.cancel")).clicked()
        } else {
            false
        }
    }

    /// RUN-05: when the project's case is a different folder from last time, shows the method
    /// that case's `decomposeParDict` names (Scotch when it has none).
    pub fn load_decomposition_for(&mut self, case_dir: &std::path::Path) {
        if self.decomposition_case.as_deref() == Some(case_dir) {
            return;
        }
        self.decomposition =
            case_writer::dict_writer::read_decomposition_method(case_dir).unwrap_or_default();
        self.decomposition_case = Some(case_dir.to_path_buf());
        // RUN-06: a case that was already decomposed shows its processor folders' balance.
        self.decomposition_preview =
            match run_control::decomposition_preview::read_processor_dirs(case_dir) {
                Ok(stats) => DecompositionPreviewState::Ready {
                    lines: stats.report_lines(),
                    source: ui_text::tr!("run_monitoring.from_the_case_s_processor_folders")
                        .to_string(),
                },
                Err(_) => DecompositionPreviewState::Empty,
            };
        self.decomposition_preview_rx = None;
    }

    /// RUN-06: takes a finished preview's result (called every frame while one runs).
    pub fn poll_decomposition_preview(&mut self) {
        let Some(rx) = &self.decomposition_preview_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(preview)) => {
                self.decomposition_preview = DecompositionPreviewState::Ready {
                    lines: preview_lines(&preview),
                    source: ui_text::tr!("run_monitoring.previewed_on_a_scratch_copy_of")
                        .to_string(),
                };
                self.decomposition_preview_rx = None;
            }
            Ok(Err(why)) => {
                self.decomposition_preview = DecompositionPreviewState::Failed(why);
                self.decomposition_preview_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.decomposition_preview = DecompositionPreviewState::Failed(
                    ui_text::tr!("run_monitoring.the_preview_stopped_without_a_result").to_string(),
                );
                self.decomposition_preview_rx = None;
            }
        }
    }

    /// RUN-06: starts a preview on a worker thread with `backend`; the result arrives through
    /// `poll_decomposition_preview`.
    pub fn start_decomposition_preview(
        &mut self,
        case_dir: PathBuf,
        distribution: String,
        cores: u32,
        mut backend: Box<dyn Backend + Send>,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let method = self.decomposition;
        self.decomposition_preview = DecompositionPreviewState::Loading;
        self.decomposition_preview_rx = Some(rx);
        std::thread::spawn(move || {
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let result = run_control::decomposition_preview::preview(
                backend.as_mut(),
                &distribution,
                &case_dir,
                &std::env::temp_dir(),
                cores,
                method,
                &cancel,
            );
            let _ = tx.send(result);
        });
    }

    /// RUN-05: writes a changed method into the case at once, so it is kept with the project.
    fn save_decomposition(&self) {
        let (Some(case_dir), Some(cores)) = (&self.decomposition_case, self.cores.value) else {
            return;
        };
        if !case_dir.join("system").is_dir() {
            return;
        }
        if let Err(e) = case_writer::dict_writer::write_decompose_par_dict_with(
            case_dir,
            cores,
            self.decomposition,
        ) {
            tracing::warn!("could not save the decomposition method: {e}");
        }
    }

    /// TOR-04-RGQuJRC / TOR-04-vLvHbD1: the run settings panel — the core-count field
    /// (defaulting to physical cores minus one) and the monitored-quantity convergence-criterion
    /// editor (quantity, tolerance, window). UX Baseline "Forms": every field is labelled
    /// programmatically, and Apply's validation error is shown next to its field, which takes
    /// focus.
    pub fn render_run_settings(&mut self, ui: &mut egui::Ui) -> RunSettingsAction {
        // UIX-37: the settings are grouped in collapsible sections, with a search box; each
        // option is listed in options.csv.
        // not-ui-text: panel name, matched with options.csv
        const PANEL: &str = "Run & Monitor";
        let mut action = RunSettingsAction::default();
        let mut view = std::mem::take(&mut self.options_view);
        ui.label(egui::RichText::new(ui_text::tr!("run_monitoring.run_settings")).strong());
        ui.add_space(4.0);
        view.header(ui, PANEL);
        ui.add_space(6.0);
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Parallel run", |ui| {
            self.render_parallel_run(ui, &mut action);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Guards and warnings", |ui| {
            self.render_guards_and_warnings(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Run limits", |ui| {
            self.render_run_limits(ui);
        });
        // not-ui-text: section name, matched with options.csv
        view.section_card(ui, PANEL, "Convergence", |ui| {
            self.render_convergence_settings(ui, &mut action);
        });
        self.options_view = view;
        action
    }

    /// RUN-14 / INT-18: the Cluster run and Disk use sections. They stand below the queue, at
    /// the end of the screen, so the controls above them keep their places.
    pub fn render_remote_settings(&mut self, ui: &mut egui::Ui) -> RunSettingsAction {
        // not-ui-text: panel name, matched with options.csv
        const PANEL: &str = "Run & Monitor";
        let mut action = RunSettingsAction::default();
        let view = std::mem::take(&mut self.options_view);
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Cluster run", |ui| {
            let case_ready = self
                .case_folder
                .as_ref()
                .is_some_and(|c| c.join("system").is_dir());
            action.cluster_run_clicked = self.cluster.render(ui, case_ready);
        });
        // not-ui-text: section name, matched with options.csv
        view.section(ui, PANEL, "Disk use", |ui| {
            self.disk.render(ui, self.case_folder.as_deref());
        });
        self.options_view = view;
        action
    }

    /// RUN-05 / TOR-04-RGQuJRC: the core count and the decomposition method.
    fn render_parallel_run(&mut self, ui: &mut egui::Ui, action: &mut RunSettingsAction) {
        ui.horizontal(|ui| {
            self.cores.ui(
                ui,
                ui_text::tr!("run_monitoring.core_count"),
                run_core_count_field_id(),
            );
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.cores");
        });
        // RUN-05: the decomposition method, used whenever the run has more than one core.
        let before = self.decomposition;
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("run_monitoring.decomposition_method"));
            egui::ComboBox::from_id_source("decomposition_method")
                .selected_text(self.decomposition.label())
                .show_ui(ui, |ui| {
                    for method in case_writer::dict_writer::DecompositionMethod::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.decomposition,
                            method,
                            method.label(),
                        )
                        .on_hover_text(crate::option_hints::decomposition(method));
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!("run_monitoring.used_when_the_core_count_is"));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.decomposition");
        });
        if self.decomposition != before {
            self.save_decomposition();
        }
        self.render_decomposition_preview(ui, action);
    }

    /// RUN-06: the "Preview decomposition" button and its result: the cells on each core, the
    /// load imbalance and the faces at processor boundaries. Loading, empty, failed and ready
    /// states each say so in text.
    fn render_decomposition_preview(&mut self, ui: &mut egui::Ui, action: &mut RunSettingsAction) {
        self.poll_decomposition_preview();
        let cores = self.cores.value.unwrap_or(1);
        let running = self.decomposition_preview == DecompositionPreviewState::Loading;
        ui.horizontal(|ui| {
            let response = ui
                .button(DECOMPOSITION_PREVIEW_LABEL)
                .on_hover_text(ui_text::tr!("run_monitoring.splits_a_scratch_copy_of_the"));
            if response.clicked() && !running {
                action.preview_decomposition_clicked = true;
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.decomposition_preview");
        });
        match &self.decomposition_preview {
            DecompositionPreviewState::Empty if cores < 2 => {
                ui.label(ui_text::tr!(
                    "run_monitoring.no_decomposition_preview_set_the_core"
                ));
            }
            DecompositionPreviewState::Empty => {
                ui.label(ui_text::tr!(
                    "run_monitoring.no_decomposition_preview_yet_click"
                ));
            }
            DecompositionPreviewState::Loading => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(ui_text::tr!(
                        "run_monitoring.previewing_the_decomposition_on_a_scratch"
                    ));
                });
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
            DecompositionPreviewState::Failed(why) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    ui_text::tr!(
                        "run_monitoring.could_not_preview_the_decomposition",
                        why = why
                    ),
                );
            }
            DecompositionPreviewState::Ready { lines, source } => {
                ui.label(ui_text::tr!(
                    "run_monitoring.decomposition",
                    source = source
                ));
                for line in lines {
                    ui.label(line);
                }
            }
        }
    }

    /// RUN-13 / MON-22: the divergence guard and the Courant warning.
    fn render_guards_and_warnings(&mut self, ui: &mut egui::Ui) {
        // RUN-13: the divergence guard, on one line.
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.divergence_guard_enabled, DIVERGENCE_GUARD_LABEL)
                .on_hover_text(ui_text::tr!(
                    "run_monitoring.stops_the_solver_without_a_write"
                ));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.divergence_guard");
            if self.divergence_guard_enabled {
                let label = ui.label(DIVERGENCE_LIMIT_LABEL);
                let response = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.divergence_limit_text)
                            .desired_width(60.0),
                    )
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.the_residual_above_which_the_run"
                    ))
                    .labelled_by(label.id);
                if response.changed() {
                    self.divergence_limit_error =
                        divergence_limit_problem(&self.divergence_limit_text);
                }
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "run.divergence_limit");
                if let Some(error) = &self.divergence_limit_error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            }
        });
        // MON-22: the Courant number the run warns above.
        ui.horizontal(|ui| {
            let label = ui.label(COURANT_WARNING_LABEL);
            let response = ui
                .add(egui::TextEdit::singleline(&mut self.courant_warning_text).desired_width(60.0))
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!(
                    "run_monitoring.the_monitoring_view_warns_when_the"
                ));
            if response.changed() {
                self.courant_warning_error = courant_warning_problem(&self.courant_warning_text);
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.courant_warning");
            if let Some(error) = &self.courant_warning_error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
    }

    /// RUN-11 / REL-16: the wall-time limit, the memory cap, and the results storage limit.
    fn render_run_limits(&mut self, ui: &mut egui::Ui) {
        // RUN-11: the wall-time limit (empty: none).
        ui.horizontal(|ui| {
            let label = ui.label(WALL_TIME_LABEL);
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut self.wall_time_text)
                        .desired_width(72.0)
                        .hint_text(ui_text::tr!("run_monitoring.none")),
                )
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!("run_monitoring.the_run_stops_with_a_final"));
            if response.changed() {
                self.wall_time_error = wall_time_problem(&self.wall_time_text);
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.wall_time");
            if let Some(error) = &self.wall_time_error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        // RUN-11: the memory cap (empty: none).
        ui.horizontal(|ui| {
            let label = ui.label(MEMORY_CAP_LABEL);
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut self.memory_cap_text)
                        .desired_width(72.0)
                        .hint_text(ui_text::tr!("run_monitoring.none")),
                )
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!("run_monitoring.the_run_stops_with_a_final_2"));
            if response.changed() {
                self.memory_cap_error = memory_cap_problem(&self.memory_cap_text);
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.memory_cap");
            if let Some(error) = &self.memory_cap_error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        self.render_storage_limit(ui);
    }

    /// TOR-04-vLvHbD1: stop on a monitored quantity.
    fn render_convergence_settings(&mut self, ui: &mut egui::Ui, action: &mut RunSettingsAction) {
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut self.convergence_enabled,
                ui_text::tr!("run_monitoring.stop_on_monitored_quantity"),
            )
            .on_hover_text(ui_text::tr!("run_monitoring.stop_the_run_when_a_force"));
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.stop_on_quantity");
        });
        if self.convergence_enabled {
            let focus = self.focus_convergence_field.take();
            let error = self.convergence_error.clone();
            egui::Grid::new("convergence_criterion_grid").show(ui, |ui| {
                let label = ui.label(ui_text::tr!("run_monitoring.quantity_2"));
                egui::ComboBox::from_id_source("convergence_quantity")
                    .selected_text(self.convergence_quantity.label())
                    .show_ui(ui, |ui| {
                        for q in [
                            MonitoredQuantity::Cl,
                            MonitoredQuantity::Cd,
                            MonitoredQuantity::Cm,
                        ] {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.convergence_quantity,
                                q,
                                q.label(),
                            )
                            .on_hover_text(crate::option_hints::monitored(q));
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.the_coefficient_whose_change_decides_when"
                    ))
                    .labelled_by(label.id);
                ui.end_row();
                for (field, text, caption) in [
                    (
                        ConvergenceField::Tolerance,
                        &mut self.convergence_tolerance_percent,
                        ui_text::tr!("run_monitoring.tolerance"),
                    ),
                    (
                        ConvergenceField::Window,
                        &mut self.convergence_window,
                        ui_text::tr!("run_monitoring.window_iterations"),
                    ),
                ] {
                    let label = ui.label(caption);
                    ui.horizontal(|ui| {
                        let response = ui
                            .add(
                                egui::TextEdit::singleline(text)
                                    .id(convergence_field_id(field))
                                    // Narrow, so the help button beside it is not drawn over it.
                                    .desired_width(120.0),
                            )
                            .on_hover_text(ui_text::tr!(
                                "run_monitoring.a_number_a_problem_with_it",
                                caption = caption
                            ))
                            .labelled_by(label.id);
                        if focus == Some(field) {
                            response.request_focus();
                        }
                        crate::option_help::button(
                            ui,
                            match field {
                                ConvergenceField::Tolerance => "run.tolerance",
                                ConvergenceField::Window => "run.window",
                            },
                        );
                        if let Some((error_field, message)) = &error {
                            if *error_field == field {
                                ui.colored_label(ui.visuals().error_fg_color, message);
                            }
                        }
                    });
                    ui.end_row();
                }
            });
            if ui
                .button(ui_text::tr!("run_monitoring.apply"))
                .on_hover_text(ui_text::tr!(
                    "run_monitoring.use_these_stopping_criteria_for_the"
                ))
                .clicked()
            {
                action.apply_convergence_clicked = true;
            }
        }
    }

    /// TOR-04-alxx3vv / TOR-04-J9U9MFT / TOR-04-TOXhzlQ / TOR-04-PAzJ5Rl / TOR-04-vLvHbD1: the
    /// status line (from the run's own status), the live residual plot, the Cl/Cd/Cm
    /// force-coefficient plot, and the run control — Stop while running, Resume once stopped,
    /// Run once a run has ended.
    pub fn render_populated_state(&mut self, ui: &mut egui::Ui) -> PopulatedAction {
        let mut action = PopulatedAction::default();

        // In one scope, so that a line appearing or going away up here (the live parameters go as
        // soon as Stop is pressed) does not renumber the buttons below: egui keeps the keyboard
        // focus by that number, and it would land on a different button.
        crate::widgets::shell::card(ui, Some(ui_text::tr!("run_monitoring.run_button")), |ui| {
            ui.scope(|ui| self.render_run_header(ui));
            if std::mem::take(&mut self.retry_from_banner) && self.request_restart() {
                action.run_clicked = true;
            }
            // Issue #101 review: a stopped process that could not be confirmed ended keeps Run and
            // Resume off in every state, with the reason; the way back is explicit.
            let unconfirmed = self.process_unconfirmed() && !self.is_running();
            match self.run_status() {
                Some(RunStatus::Running) => {
                    // Issue #101: Stop is not offered again while the solver is already stopping.
                    let stop = tool_button::with_icon(
                        ui,
                        Icon::Stop,
                        STOP_BUTTON.get(),
                        None,
                        |ui, text| {
                            add_enabled_skippable(ui, !self.is_stopping(), egui::Button::new(text))
                        },
                    )
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.stop_the_solver_after_it_writes"
                    ));
                    if stop.clicked() {
                        action.stop_clicked = true;
                    }
                    // RUN-07: Pause freezes the solver where it is; Continue lets it go on.
                    if !self.is_stopping() {
                        let (label, hint) = if self.is_paused() {
                            (
                                CONTINUE_BUTTON,
                                ui_text::tr!("run_monitoring.let_the_paused_solver_go_on"),
                            )
                        } else {
                            (
                                PAUSE_BUTTON,
                                ui_text::tr!("run_monitoring.freeze_the_solver_where_it_is"),
                            )
                        };
                        let toggle = if self.is_paused() {
                            ui.button(label)
                        } else {
                            tool_button::action_button(ui, Icon::Pause, label.get())
                        };
                        if toggle.on_hover_text(hint).clicked() {
                            action.pause_toggle_clicked = true;
                        }
                    }
                    // Issue #101 review / RUN-07: Stop waits for the solver's final write; it can be
                    // cut short with an immediate stop.
                    if self.can_kill_now() {
                        let kill_now =
                            tool_button::action_button(ui, Icon::Stop, KILL_NOW_BUTTON.get())
                                .on_hover_text(ui_text::tr!(
                                    "run_monitoring.stop_the_solver_at_once_without"
                                ));
                        // #169 review (#177 rule): Stop disables itself once pressed; a keyboard
                        // user's focus moves on to Stop now instead of being lost.
                        crate::widgets::skippable::hand_focus_to(&stop, &kill_now);
                        if kill_now.clicked() {
                            action.kill_now_clicked = true;
                        }
                    }
                }
                Some(RunStatus::Stopped) => {
                    self.render_restart_options(ui);
                    if add_enabled_skippable(ui, !unconfirmed, egui::Button::new(RESUME_BUTTON))
                        .on_hover_text(ui_text::tr!("run_monitoring.carry_on_the_stopped_run_from"))
                        .clicked()
                        && self.request_restart()
                    {
                        action.run_clicked = true;
                    }
                }
                // Full-app test: a failed run whose banner offers Retry shows one way to run
                // again, not Retry and Run side by side (both did the same).
                Some(RunStatus::Failed)
                    if self.run_message.as_ref().is_some_and(|banner| {
                        banner.action_label == ui_text::tr!("widgets.error_banner.retry")
                    }) =>
                {
                    self.render_restart_options(ui);
                }
                _ => {
                    self.render_restart_options(ui);
                    if tool_button::with_icon(ui, Icon::Run, RUN_BUTTON.get(), None, |ui, text| {
                        add_enabled_skippable(ui, !unconfirmed, egui::Button::new(text))
                    })
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.start_the_solver_again_on_this"
                    ))
                    .clicked()
                        && self.request_restart()
                    {
                        action.run_clicked = true;
                    }
                }
            }
        });
        ui.add_space(8.0);

        // NUM-01: once a run has ended, its convergence report — the verdict in the heading,
        // the details folded (open, they would push Run History down the screen).
        if matches!(
            self.run_status(),
            Some(
                RunStatus::Converged | RunStatus::Finished | RunStatus::Stopped | RunStatus::Failed
            )
        ) && !self.samples().is_empty()
        {
            crate::widgets::shell::card(ui, None, |ui| {
                ui.visuals_mut().indent_has_left_vline = false;
                let (report, averaging) = self.cached_convergence_report();
                if let Some(warning) = &averaging.warning {
                    ui.colored_label(ui.visuals().warn_fg_color, warning);
                }
                let heading = format!("{CONVERGENCE_REPORT_HEADING}: {}", report.verdict());
                egui::CollapsingHeader::new(heading)
                    .default_open(false)
                    .show_remembered(ui, "run_monitoring/convergence_report", |ui| {
                        for line in report.lines().into_iter().skip(1) {
                            ui.label(line);
                        }
                        for line in &averaging.lines {
                            ui.label(line);
                        }
                    });
                self.render_time_step_report(ui);
                self.render_transient_analysis(ui);
            });
            ui.add_space(8.0);
        }

        crate::widgets::shell::card(ui, Some(ui_text::tr!("run_monitoring.residuals")), |ui| {
            // MON-03: one checkbox per field the solver solves; a cleared field's line is gone
            // from this same frame on.
            let fields = self.residual_fields();
            if !fields.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(ui_text::tr!("run_monitoring.show_residuals"));
                    let dark = ui.visuals().dark_mode;
                    for (i, field) in fields.iter().enumerate() {
                        // UIX-18: the key, a sample of the field's line beside its name, so a
                        // line is told apart by its lightness and dash, not by hover alone.
                        crate::screens::plot_series::line_key(ui, i, dark);
                        let mut shown = !self.hidden_residuals.contains(field);
                        if ui
                            .checkbox(&mut shown, field)
                            .on_hover_text(ui_text::tr!(
                                "run_monitoring.show_or_hide_the_residual_line",
                                field = field
                            ))
                            .changed()
                        {
                            if shown {
                                self.hidden_residuals.remove(field);
                            } else {
                                self.hidden_residuals.insert(field.clone());
                            }
                        }
                    }
                });
            }
            // MON-08: each plotted value's state against the criterion set for it.
            self.render_value_states(ui);
            let plotted = self.plotted_residual_fields();
            // Full-app test item 1: an explicit density-based solver (rhoCentralFoam) prints an
            // Initial residual of 0 every step, which a log-scale plot cannot draw. Say so
            // instead of showing an empty plot.
            if reports_no_residuals(self.samples()) {
                ui.label(NO_RESIDUALS_TEXT);
            } else {
                // MON-04: the switch between the initial and the final residual.
                let mut kind = self.residual_kind;
                egui::ComboBox::from_label(crate::screens::plot_series::RESIDUAL_KIND_LABEL)
                    .selected_text(kind.label())
                    .show_ui(ui, |ui| {
                        for k in crate::screens::plot_series::ResidualKind::ALL {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut kind,
                                k,
                                k.label(),
                            )
                            .on_hover_text(crate::option_hints::residual_kind(k));
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.plot_the_residual_before_each_solve"
                    ));
                self.residual_kind = kind;
                let series = self.residual_series.borrow();
                // MON-11: drag pans, Ctrl+scroll zooms, double-click or this button resets.
                let reset_residuals = ui
                    .push_id("reset_residual_view", |ui| {
                        ui.button(crate::screens::plot_series::RESET_VIEW_LABEL)
                            .on_hover_text(ui_text::tr!("run_monitoring.fit_the_plot_to_all_the"))
                    })
                    .inner
                    .clicked();
                // MON-02: logarithmic residual axis (log10 drawn, real values labelled).
                let mut residual_plot = egui_plot::Plot::new("residual_plot");
                if reset_residuals {
                    residual_plot = residual_plot.reset();
                }
                let residual_axis =
                    crate::screens::plot_series::XAxis::residuals(self.is_transient());
                let residual_response = residual_plot
                    .height(220.0)
                    .y_axis_label(ui_text::tr!(
                        "run_monitoring.log_scale",
                        label = kind.label()
                    ))
                    .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
                    .x_grid_spacer(residual_axis.grid_spacer())
                    .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                        ui,
                        residual_axis.label(),
                    )])
                    .y_grid_spacer(|input| {
                        crate::screens::plot_series::log_decade_marks(
                            input.bounds.0,
                            input.bounds.1,
                        )
                    })
                    .y_axis_formatter(|mark, _range| {
                        crate::screens::plot_series::log_tick_label(mark.value)
                    })
                    .label_formatter(|name, point| {
                        // MON-11: on a line, the stored residual at that iteration, exactly.
                        match crate::screens::plot_series::nearest_sample(
                            series.full_kind(kind, name),
                            point.x,
                        ) {
                            Some(sample) if !name.is_empty() => {
                                crate::screens::plot_series::exact_cursor_label(
                                    name,
                                    match kind {
                                        crate::screens::plot_series::ResidualKind::Initial => {
                                            ui_text::tr!("run_monitoring.residual")
                                        }
                                        crate::screens::plot_series::ResidualKind::Final => {
                                            ui_text::tr!("run_monitoring.final_residual")
                                        }
                                    },
                                    residual_axis,
                                    sample,
                                )
                            }
                            _ => crate::screens::plot_series::residual_cursor_label(
                                name,
                                residual_axis,
                                point.x,
                                point.y,
                            ),
                        }
                    })
                    .show_named(
                        ui,
                        ui_text::tr!("run_monitoring.residual_plot"),
                        |plot_ui| {
                            let dark = plot_ui.ctx().style().visuals.dark_mode;
                            // A field keeps its line (by its place among all the fields) when another
                            // is hidden, so the key stays true.
                            for field in plotted.iter() {
                                let i = fields.iter().position(|f| f == field).unwrap_or(0);
                                let log = crate::screens::plot_series::to_log10(
                                    series.plotted_kind(kind, field),
                                );
                                // UIX-18: lines differ in style, lightness and marker shape, not only in
                                // hue.
                                let (colour, style) =
                                    crate::screens::plot_series::residual_line(i, dark);
                                plot_ui.points(
                                    crate::screens::plot_series::residual_markers(&log, i, dark)
                                        .name(field),
                                );
                                plot_ui.line(
                                    egui_plot::Line::new(egui_plot::PlotPoints::from(log))
                                        .name(field)
                                        .color(colour)
                                        .style(style),
                                );
                            }
                        },
                    );
                drop(series);
                self.plot_export
                    .record_rect(PlotKind::Residuals, residual_response.response.rect);
                self.render_plot_export_buttons(ui, PlotKind::Residuals);
            }
        });
        ui.add_space(8.0);

        crate::widgets::shell::card(ui, None, |ui| {
            let force_coeffs = self.force_coeff_samples();
            ui.label(ui_text::tr!("run_monitoring.force_coefficients"));
            if force_coeffs.is_empty() {
                ui.label(FORCE_COEFFS_EMPTY_TEXT);
            }
            let reset_coeffs = ui
                .push_id("reset_force_coeffs_view", |ui| {
                    ui.button(crate::screens::plot_series::RESET_VIEW_LABEL)
                        .on_hover_text(ui_text::tr!("run_monitoring.fit_the_plot_to_all_the"))
                })
                .inner
                .clicked();
            let coeff_series = |name: &str| -> Vec<[f64; 2]> {
                let pick: fn(&run_control::force_coeffs::ForceCoeffSample) -> f64 = match name {
                    "Cl" => |s| s.cl,
                    "Cd" => |s| s.cd,
                    "Cm" => |s| s.cm,
                    _ => return Vec::new(),
                };
                force_coeffs
                    .iter()
                    .map(|s| [s.iteration as f64, pick(s)])
                    .collect()
            };
            let mut coeffs_plot = egui_plot::Plot::new("force_coeffs_plot");
            if reset_coeffs {
                coeffs_plot = coeffs_plot.reset();
            }
            let coeffs_axis = crate::screens::plot_series::XAxis::at_time(self.is_transient());
            let coeffs_response = coeffs_plot
                .height(220.0)
                .y_axis_label(ui_text::tr!("run_monitoring.coefficient"))
                .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
                .x_grid_spacer(coeffs_axis.grid_spacer())
                .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                    ui,
                    coeffs_axis.label(),
                )])
                .label_formatter(|name, point| {
                    // MON-11: on a line, the stored coefficient at that iteration, exactly.
                    match crate::screens::plot_series::nearest_sample(&coeff_series(name), point.x)
                    {
                        Some(sample) => crate::screens::plot_series::exact_cursor_label(
                            name,
                            name,
                            coeffs_axis,
                            sample,
                        ),
                        None => ui_text::tr!(
                            "run_monitoring.value_2",
                            label = coeffs_axis.label(),
                            point_x = coeffs_axis.value_text(point.x),
                            point_y = format!("{:.4e}", point.y)
                        ),
                    }
                })
                .show_named(
                    ui,
                    ui_text::tr!("run_monitoring.force_coefficient_plot"),
                    |plot_ui| {
                        for (label, pick) in [
                            (
                                ui_text::tr!("run_monitoring.cl"),
                                (|s: &run_control::force_coeffs::ForceCoeffSample| s.cl)
                                    as fn(&run_control::force_coeffs::ForceCoeffSample) -> f64,
                            ),
                            (ui_text::tr!("run_monitoring.cd"), |s| s.cd),
                            (ui_text::tr!("run_monitoring.cm"), |s| s.cm),
                        ] {
                            // MON-09/MON-10: a long run's coefficients are drawn decimated too, thinned
                            // again only when a sample has been added.
                            let at = |s: &run_control::force_coeffs::ForceCoeffSample| {
                                [s.iteration as f64, pick(s)]
                            };
                            let mark = (
                                force_coeffs.len(),
                                force_coeffs.first().map_or([f64::NAN; 2], at),
                                force_coeffs.last().map_or([f64::NAN; 2], at),
                            );
                            let points = self.decimated.borrow_mut().line(
                                &ui_text::tr!("run_monitoring.coefficient_2", label = label),
                                0,
                                mark,
                                || force_coeffs.iter().map(at).collect(),
                            );
                            plot_ui.line(
                                egui_plot::Line::new(egui_plot::PlotPoints::from(points))
                                    .name(label),
                            );
                        }
                    },
                );
            self.plot_export
                .record_rect(PlotKind::ForceCoefficients, coeffs_response.response.rect);
            self.render_plot_export_buttons(ui, PlotKind::ForceCoefficients);
            if let Some(note) = self.plot_export.note.clone() {
                match note {
                    Ok(text) => ui.label(text),
                    Err(text) => ui.colored_label(ui.visuals().error_fg_color, text),
                };
            }
        });
        ui.add_space(8.0);

        crate::widgets::shell::card(ui, None, |ui| self.render_log_quantity_plots(ui));
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_probes(ui));
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_layouts(ui));
        ui.add_space(8.0);
        let running = self.is_running();
        let case_dir = self.case_dir.clone();
        crate::widgets::shell::card(ui, None, |ui| {
            ui.visuals_mut().indent_has_left_vline = false;
            self.surface_averages.render(ui, &case_dir, running)
        });
        ui.add_space(8.0);

        // RUN-17: the solver log as written in the case folder, with search and filter.
        crate::widgets::shell::card(ui, None, |ui| {
            ui.label(egui::RichText::new(ui_text::tr!("run_monitoring.solver_log")).strong());
            let log_file = self.session.as_ref().map(|s| s.solver_log_file());
            let earlier = self.session.as_ref().map(|s| s.earlier_log());
            self.log_view.set_source(log_file, earlier);
            self.log_view.refresh_if_due(false);
            if self.is_running() {
                ui.ctx()
                    .request_repaint_after(crate::screens::log_view::LOG_REFRESH_INTERVAL);
            }
            self.log_view.ui(ui);
        });

        action
    }

    /// TOR-04-5XAwmFI / TOR-08-HqCeiax: the Run History table, shown on every state but
    /// Loading. Each row shows when the run started, its status, and its source (Interactive
    /// or Headless — a headless row's sweep script is its tooltip); clicking the row's id opens
    /// its solver log. Each row has "Lock"/"Unlock", "Re-run" and "Delete" controls; a locked
    /// run's Re-run and Delete are refused with the reason "this run is locked", and an
    /// unlocked run's Delete asks for confirmation first (`render_delete_confirm`).
    pub fn render_run_history(&mut self, ui: &mut egui::Ui) -> HistoryAction {
        let mut action = HistoryAction::default();
        ui.label(egui::RichText::new(ui_text::tr!("run_monitoring.run_history")).strong());
        if let Some(banner) = self.history_message.clone() {
            if let Some(refused) = &self.history_refused_action {
                ui.colored_label(ui.visuals().error_fg_color, refused);
            }
            if ui
                .push_id("history_message", |ui| banner.ui(ui))
                .inner
                .clicked()
            {
                self.history_message = None;
                self.history_refused_action = None;
            }
        }
        if self.history.records.is_empty() {
            ui.label(ui_text::tr!("run_monitoring.no_runs_recorded_yet"));
            return action;
        }
        let mut clicked: Option<(usize, RowControl)> = None;
        // Full-app test item 5: the status column is as wide as its widest status from the
        // start, so a run that ends does not overlap the next column for a frame.
        let status_width = crate::widgets::steady_label::widest(
            ui,
            [
                RunStatusRecord::Running,
                RunStatusRecord::Converged,
                RunStatusRecord::Finished,
                RunStatusRecord::Failed,
                RunStatusRecord::Stopped,
            ]
            .map(|s| s.label().to_string()),
        );
        // Twelve columns do not fit a narrow window: the table scrolls sideways inside its card
        // instead of pushing the whole screen wider.
        egui::ScrollArea::horizontal()
            .id_source("run_history_scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("run_history_table")
                    .striped(false)
                    .show(ui, |ui| {
                        for heading in [
                            ui_text::tr!("run_monitoring.run_id"),
                            ui_text::tr!("run_monitoring.started"),
                            ui_text::tr!("run_monitoring.status_2"),
                            ui_text::tr!("run_monitoring.source"),
                            ui_text::tr!("run_monitoring.solver"),
                            ui_text::tr!("run_monitoring.cells"),
                            ui_text::tr!("run_monitoring.duration"),
                            ui_text::tr!("run_monitoring.final_residual_max"),
                            "",
                            "",
                            "",
                            "",
                        ] {
                            ui.label(heading);
                        }
                        ui.end_row();
                        for (i, record) in self.history.records.iter().enumerate() {
                            if crate::widgets::selectable::selectable_label(ui, false, &record.id)
                                .on_hover_text(ui_text::tr!(
                                    "run_monitoring.open_this_run_s_solver_log"
                                ))
                                .clicked()
                            {
                                clicked = Some((i, RowControl::OpenLog));
                            }
                            ui.label(&record.started_at);
                            crate::widgets::steady_label::label(
                                ui,
                                record.status.label(),
                                status_width,
                            );
                            match &record.source {
                                RunSource::Interactive => {
                                    ui.label(ui_text::tr!("run_monitoring.interactive"));
                                }
                                RunSource::Headless(script) => {
                                    ui.label(ui_text::tr!("run_monitoring.headless"))
                                        .on_hover_text(ui_text::tr!(
                                            "run_monitoring.sweep",
                                            script = script
                                        ));
                                }
                            }
                            // PRJ-05: solver, mesh size, duration and final residuals.
                            let summary = &record.summary;
                            ui.label(summary.solver.as_deref().unwrap_or("—"));
                            ui.label(
                                summary
                                    .mesh_cells
                                    .map_or_else(|| "—".to_string(), |n| n.to_string()),
                            );
                            ui.label(summary.duration_text());
                            let largest = summary.largest_residual_text();
                            if largest.is_empty() {
                                ui.label("—");
                            } else {
                                ui.label(largest).on_hover_text(summary.residuals_text());
                            }
                            let lock_label = if record.locked {
                                ui_text::tr!("run_monitoring.unlock")
                            } else {
                                ui_text::tr!("run_monitoring.lock")
                            };
                            let lock = ui
                                .push_id(("run_lock", i), |ui| ui.button(lock_label))
                                .inner
                                .on_hover_text(ui_text::tr!(
                                    "run_monitoring.protect_this_run_from_deletion_or"
                                ));
                            if lock.clicked() {
                                clicked = Some((i, RowControl::ToggleLock));
                            }
                            let rerun = ui
                                .push_id(("run_rerun", i), |ui| {
                                    ui.button(ui_text::tr!("run_monitoring.re_run"))
                                })
                                .inner
                                .on_hover_text(ui_text::tr!(
                                    "run_monitoring.solve_this_run_s_case_again"
                                ));
                            if rerun.clicked() {
                                clicked = Some((i, RowControl::Rerun));
                            }
                            let delete = ui
                                .push_id(("run_delete", i), |ui| {
                                    tool_button::action_button(
                                        ui,
                                        Icon::Delete,
                                        ui_text::tr!("run_monitoring.delete"),
                                    )
                                })
                                .inner
                                .on_hover_text(ui_text::tr!(
                                    "run_monitoring.delete_this_run_from_the_history"
                                ));
                            // BAS-05: the Delete key on a focused row control asks to delete that run
                            // (the same "Delete run?" confirmation as the button).
                            let row_focused =
                                lock.has_focus() || rerun.has_focus() || delete.has_focus();
                            if delete.clicked()
                                || (row_focused
                                    && ui.input(|inp| inp.key_pressed(egui::Key::Delete)))
                            {
                                clicked = Some((i, RowControl::Delete));
                            }
                            // PHY-39: the run's exact inputs can be written out again.
                            match &record.inputs {
                                Some(inputs) => {
                                    let entry = inputs.history_entry.map_or(
                                        ui_text::tr!("run_monitoring.no_recorded_change")
                                            .to_string(),
                                        |n| ui_text::tr!("run_monitoring.change", n = n),
                                    );
                                    if ui
                                        .push_id(("run_inputs", i), |ui| {
                                            ui.button(REBUILD_INPUTS_LABEL)
                                        })
                                        .inner
                                        .on_hover_text(ui_text::tr!(
                                            "run_monitoring.write_this_run_s_input_files",
                                            files = inputs.files,
                                            entry = entry,
                                            inputs_sha256 = &inputs.inputs_sha256
                                                [..12.min(inputs.inputs_sha256.len())]
                                        ))
                                        .clicked()
                                    {
                                        clicked = Some((i, RowControl::RebuildInputs));
                                    }
                                }
                                None => {
                                    ui.label("—").on_hover_text(ui_text::tr!(
                                        "run_monitoring.this_run_s_inputs_were_not"
                                    ));
                                }
                            }
                            ui.end_row();
                        }
                    });
            });

        let Some((index, control)) = clicked else {
            return action;
        };
        let Some(record) = self.history.records.get(index).cloned() else {
            return action;
        };
        match control {
            RowControl::OpenLog => action.open_log = Some(index),
            RowControl::RebuildInputs => action.rebuild_inputs = Some(index),
            RowControl::ToggleLock => {
                self.history.set_locked(&record.id, !record.locked);
                self.save_history();
            }
            RowControl::Rerun => match record.lock_state().attempt_rerun() {
                Ok(()) => action.rerun = Some(record.id),
                Err(reason) => self.refuse("Re-run", &record.id, reason),
            },
            RowControl::Delete => match record.lock_state().attempt_delete() {
                Ok(()) => {
                    self.delete_confirm = Some(record.id);
                    self.delete_confirm_needs_initial_focus = true;
                }
                Err(reason) => {
                    self.refuse(ui_text::tr!("run_monitoring.delete"), &record.id, reason)
                }
            },
        }
        action
    }

    /// Shows why `verb` on run `id` was refused: the exact reason, and what to do next.
    fn refuse(&mut self, verb: &str, id: &str, reason: project_store::run_lock::RunLockedError) {
        tracing::warn!("run history: {verb} refused for a locked run");
        self.history_refused_action = Some(ui_text::tr!(
            "run_monitoring.refused_for",
            verb = verb,
            id = id
        ));
        self.history_message = Some(ErrorBanner::new(
            reason.to_string(),
            ui_text::tr!(
                "run_monitoring.click_unlock_on_s_row_to",
                id = id,
                verb = verb.to_lowercase()
            ),
            ui_text::tr!("run_monitoring.dismiss"),
        ));
    }

    /// Shows a Run History problem (problem + next action) above the table.
    pub fn show_history_problem(&mut self, banner: ErrorBanner) {
        self.history_refused_action = None;
        self.history_message = Some(banner);
    }

    /// F22: adds a run the Run queue finished to the Run History and saves it.
    pub fn record_headless_run(&mut self, record: RunRecord) {
        if self.history.records.iter().any(|r| r.id == record.id) {
            return;
        }
        self.history.records.push(record);
        self.save_history();
    }

    /// Persists the Run History, showing a banner (problem + next action) if it can't be. Runs
    /// a headless sweep appended to the same file since it was last read are merged back in
    /// first, so saving never drops them.
    fn save_history(&mut self) {
        if let Ok(on_disk) = RunHistory::load(&self.history_path) {
            for record in on_disk.records {
                let known = self.history.records.iter().any(|r| r.id == record.id);
                if !known && !self.deleted_ids.contains(&record.id) {
                    self.history.records.push(record);
                }
            }
        }
        if let Err(e) = self.history.save(&self.history_path) {
            tracing::error!("run history: could not be saved: {e}");
            self.show_history_problem(ErrorBanner::new(
                ui_text::tr!("run_monitoring.the_run_history_could_not_be", e = e),
                ui_text::tr!("run_monitoring.check_the_project_folder_is_writable"),
                ui_text::tr!("run_monitoring.dismiss"),
            ));
        }
    }

    /// REL-11: reconnects to the solver of this case's newest Running run that recorded one — a
    /// solve that kept running while the app was closed. The run continues under its own Run
    /// History row, its residuals rebuilt from the solver's whole log (no gap). Returns whether
    /// a run was reconnected. If the reconnect itself fails, the row stays Running (a later
    /// open tries again) and the screen says why.
    pub fn reattach_run(
        &mut self,
        case_dir: &std::path::Path,
        installation: &OpenFoamInstallation,
        make_backend: impl FnOnce() -> Box<dyn Backend + Send>,
    ) -> bool {
        if self
            .session
            .as_ref()
            .is_some_and(|s| s.status == RunStatus::Running)
        {
            return false;
        }
        let Some(record) = self.history.reattachable(case_dir).cloned() else {
            return false;
        };
        let Some(saved) = record.solver_process.clone() else {
            return false;
        };
        self.case_dir = case_dir.to_path_buf();
        match RunSession::reattach(
            installation,
            case_dir,
            make_backend(),
            saved.num_cores,
            &saved.process(),
        ) {
            Ok(mut session) => {
                tracing::info!(
                    "reconnected to a solver that kept running while the app was closed"
                );
                session.convergence_criterion = self.convergence_criterion;
                session.divergence_guard = self.divergence_guard();
                session.set_courant_warning_limit(self.courant_warning_limit());
                self.cell_count_cache.replace(None);
                session.wall_time_limit = self.wall_time_limit();
                session.memory_limit = self.memory_limit_bytes();
                self.current_run_id = Some(record.id.clone());
                self.recorded_process = true;
                self.session = Some(session);
                self.error = None;
                self.run_message = None;
                self.load_live_values();
                self.run_started_at = Some(std::time::Instant::now());
                self.eta = Default::default();
                self.eta_end_time = None;
                self.state = ScreenState::Loading;
                true
            }
            Err(e) => {
                tracing::error!("could not reconnect to the running solver");
                self.session = None;
                self.error = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "run_monitoring.could_not_reconnect_to_the_solver",
                        id = record.id,
                        describe = e.describe()
                    ),
                    ui_text::tr!("run_monitoring.check_wsl2_is_running_then_reopen"),
                    ui_text::tr!("run_monitoring.dismiss"),
                ));
                self.state = ScreenState::Error;
                false
            }
        }
    }

    /// Loads the project's Run History from `history_path` (a missing file is an empty
    /// history). Every later change is saved back there.
    pub fn load_history(&mut self, history_path: PathBuf) -> Result<(), String> {
        self.history_path = history_path;
        self.history = RunHistory::default();
        self.deleted_ids.clear();
        match RunHistory::load(&self.history_path) {
            Ok(history) => {
                self.history = history;
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(ui_text::tr!(
                "run_monitoring.the_run_history_could_not_be_2",
                e = e
            )),
        }
    }

    /// TOR-04-5XAwmFI: re-reads the Run History file when the screen is opened, so runs a
    /// headless sweep recorded since are listed. Skipped while a run is in flight (its record
    /// is being updated in memory).
    pub fn reload_history(&mut self) -> Result<(), String> {
        if self.is_running() {
            return Ok(());
        }
        let deleted = std::mem::take(&mut self.deleted_ids);
        let result = self.load_history(self.history_path.clone());
        self.history.records.retain(|r| !deleted.contains(&r.id));
        self.deleted_ids = deleted;
        result
    }

    /// Keyboard & focus: the Delete confirmation is modal.
    pub fn modal_open(&self) -> bool {
        self.delete_confirm.is_some() || self.restart_confirm || self.storage_confirm.is_some()
    }

    /// Call before the frame runs (`eframe::App::raw_input_hook`).
    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.delete_confirm.is_some() {
            self.delete_focus.filter_input(raw_input);
        } else if self.restart_confirm {
            self.restart_focus.filter_input(raw_input);
        } else if self.storage_confirm.is_some() {
            self.storage_focus.filter_input(raw_input);
        }
    }

    /// RUN-09 + UX Baseline "Destructive actions": the modal "Clear later results?"
    /// confirmation. "Cancel" (the safe option) takes initial focus and Escape triggers it;
    /// only "Clear and restart" removes the results. Returns `true` when the run should start.
    pub fn render_restart_confirm(&mut self, ctx: &egui::Context) -> bool {
        if !self.restart_confirm {
            return false;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.restart_confirm = false;
            return false;
        }
        let point = self.chosen_restart();
        let from = match &point {
            RestartPoint::Latest => ui_text::tr!("run_monitoring.the_latest_time").to_string(),
            RestartPoint::Time(t) => ui_text::tr!("run_monitoring.time", t = t),
            RestartPoint::Start => ui_text::tr!("run_monitoring.the_start").to_string(),
        };
        crate::widgets::modal::backdrop(ctx, "restart_clear_backdrop");
        let mut cancel = None;
        let mut clear = None;
        crate::widgets::modal::dialog_window(CLEAR_RESULTS_DIALOG_TITLE.get()).show(ctx, |ui| {
            ui.label(ui_text::tr!(
                "run_monitoring.restart_from_and_delete_every_result",
                from = from
            ));
            ui.horizontal(|ui| {
                cancel = Some(
                    ui.button(ui_text::tr!("run_monitoring.cancel"))
                        .on_hover_text(ui_text::tr!("run_monitoring.keep_the_results_and_do_not")),
                );
                clear = Some(
                    ui.button(ui_text::tr!("run_monitoring.clear_and_restart"))
                        .on_hover_text(ui_text::tr!(
                            "run_monitoring.delete_the_later_results_and_restart"
                        )),
                );
            });
        });
        let (Some(cancel), Some(clear)) = (cancel, clear) else {
            return false;
        };
        if self.restart_confirm_needs_initial_focus {
            cancel.request_focus();
            self.restart_confirm_needs_initial_focus = false;
        }
        self.restart_focus.cycle(ctx, &[cancel.id, clear.id]);
        if cancel.clicked() {
            self.restart_confirm = false;
        } else if clear.clicked() {
            self.restart_confirm = false;
            self.pending_restart = Some((point, true));
            return true;
        }
        false
    }

    /// TOR-08-HqCeiax + UX Baseline "Destructive actions": the modal "Delete run?"
    /// confirmation. "Cancel" (the safe option) takes initial focus and Escape triggers it;
    /// only an explicit "Delete" removes the run.
    pub fn render_delete_confirm(&mut self, ctx: &egui::Context) {
        let Some(id) = self.delete_confirm.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.delete_confirm = None;
            return;
        }
        crate::widgets::modal::backdrop(ctx, "run_delete_backdrop");
        let mut cancel = None;
        let mut delete = None;
        crate::widgets::modal::dialog_window(DELETE_RUN_DIALOG_TITLE.get()).show(ctx, |ui| {
            ui.label(ui_text::tr!(
                "run_monitoring.delete_from_the_run_history_this",
                id = id
            ));
            ui.horizontal(|ui| {
                cancel = Some(
                    ui.button(ui_text::tr!("run_monitoring.cancel"))
                        .on_hover_text(ui_text::tr!("run_monitoring.keep_the_run_escape")),
                );
                delete = Some(
                    tool_button::action_button(
                        ui,
                        Icon::Delete,
                        ui_text::tr!("run_monitoring.delete_run"),
                    )
                    .on_hover_text(ui_text::tr!(
                        "run_monitoring.delete_this_run_from_the_history_2"
                    )),
                );
            });
        });
        let (Some(cancel), Some(delete)) = (cancel, delete) else {
            return;
        };
        if self.delete_confirm_needs_initial_focus {
            cancel.request_focus();
            self.delete_confirm_needs_initial_focus = false;
        }
        self.delete_focus.cycle(ctx, &[cancel.id, delete.id]);
        if cancel.clicked() {
            self.delete_confirm = None;
        } else if delete.clicked() {
            self.delete_confirm = None;
            match self.history.delete(&id) {
                Ok(()) => {
                    self.deleted_ids.insert(id);
                    self.save_history();
                }
                Err(reason) => self.refuse(ui_text::tr!("run_monitoring.delete"), &id, reason),
            }
        }
    }
}

/// TOR-08-HqCeiax: the Delete confirmation's title.
pub const DELETE_RUN_DIALOG_TITLE: ui_text::Text =
    ui_text::text!("run_monitoring.delete_run_dialog_title");

#[derive(Clone, Copy, Debug)]
enum RowControl {
    OpenLog,
    ToggleLock,
    Rerun,
    Delete,
    RebuildInputs,
}

/// MON-06: which probe field the plot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeField {
    Pressure,
    Velocity,
}

impl ProbeField {
    /// UIX-27: the setting's value for this field.
    pub fn from_name(name: &str) -> Self {
        if name == "U" {
            Self::Velocity
        } else {
            Self::Pressure
        }
    }

    pub fn file(self) -> &'static str {
        match self {
            Self::Pressure => "p",
            Self::Velocity => "U",
        }
    }
}

/// MON-06: the probes output as last read, with when (re-read at most every
/// `PROBE_REFRESH` while the run is going).
pub struct ProbeCache {
    case_dir: PathBuf,
    field: ProbeField,
    read_at: Instant,
    history: std::rc::Rc<Result<post_processing::probes::ProbeHistory, String>>,
    /// Which read this is (counted up from 1); a thinned line is kept until it changes.
    read: u64,
}

/// MON-06: how often the probes output is read again during a run.
pub const PROBE_REFRESH: std::time::Duration = std::time::Duration::from_secs(1);
pub const PROBES_HEADING: ui_text::Text = ui_text::text!("run_monitoring.probes_heading");
pub const ADD_PROBE_LABEL: ui_text::Text = ui_text::text!("run_monitoring.add_probe_label");
pub const PROBES_NONE_TEXT: ui_text::Text = ui_text::text!("run_monitoring.probes_none_text");

/// RUN-13: the divergence guard's controls.
pub const DIVERGENCE_GUARD_LABEL: ui_text::Text =
    ui_text::text!("run_monitoring.divergence_guard_label");
pub const DIVERGENCE_LIMIT_LABEL: ui_text::Text =
    ui_text::text!("run_monitoring.divergence_limit_label");
/// MON-22: the Courant warning limit's label, the heading over the run's warnings and the text
/// when there are none.
pub const COURANT_WARNING_LABEL: ui_text::Text =
    ui_text::text!("run_monitoring.courant_warning_label");
pub const RUN_WARNINGS_HEADING: ui_text::Text =
    ui_text::text!("run_monitoring.run_warnings_heading");
pub const NO_RUN_WARNINGS_TEXT: ui_text::Text =
    ui_text::text!("run_monitoring.no_run_warnings_text");
/// MON-07: the text shown in place of an empty plot, and the cell count's label.
pub const CONTINUITY_EMPTY_TEXT: ui_text::Text =
    ui_text::text!("run_monitoring.continuity_empty_text");
pub const FIELD_RANGE_EMPTY_TEXT: ui_text::Text =
    ui_text::text!("run_monitoring.field_range_empty_text");
pub const CELL_COUNT_LABEL: ui_text::Text = ui_text::text!("run_monitoring.cell_count_label");

/// MON-22: what is wrong with a typed Courant warning limit; `None` when valid.
pub fn courant_warning_problem(text: &str) -> Option<String> {
    match text.trim().parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => None,
        _ => Some(ui_text::tr!(
            "run_monitoring.enter_a_positive_number_such_as",
            run_warnings = run_control::run_warnings::DEFAULT_COURANT_LIMIT
        )),
    }
}

/// RUN-13: what is wrong with a typed residual limit, with the fix; `None` when it is valid.
pub fn divergence_limit_problem(text: &str) -> Option<String> {
    match text.trim().parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => None,
        _ => Some(ui_text::tr!(
            "run_monitoring.enter_a_positive_number_such_as_2",
            divergence = run_control::divergence::DEFAULT_RESIDUAL_LIMIT
        )),
    }
}

/// REL-16: the storage limit's label, the removal button and its confirmation's title.
pub const STORAGE_LIMIT_LABEL: ui_text::Text = ui_text::text!("run_monitoring.storage_limit_label");
pub const REMOVE_OLD_TIMES_LABEL: ui_text::Text =
    ui_text::text!("run_monitoring.remove_old_times_label");
pub const REMOVE_OLD_TIMES_DIALOG_TITLE: ui_text::Text =
    ui_text::text!("run_monitoring.remove_old_times_dialog_title");

/// REL-16: what is wrong with a typed storage limit; `None` when empty (no limit) or valid.
pub fn storage_limit_problem(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    match text.parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => None,
        _ => Some(ui_text::tr!("run_monitoring.enter_the_limit_in_gb_as").to_string()),
    }
}

/// RUN-11: the longest wall-time limit accepted, minutes (365 days).
pub const MAX_WALL_TIME_MINUTES: f64 = 525_600.0;
/// RUN-11: the range of the memory cap, GB.
pub const MIN_MEMORY_CAP_GB: f64 = 0.1;
pub const MAX_MEMORY_CAP_GB: f64 = 100_000.0;
/// TOR-04-vLvHbD1: the longest convergence window accepted, iterations (the run panel and
/// Settings share it).
pub const MAX_CONVERGENCE_WINDOW: u32 = 1_000_000;

/// RUN-11: the wall-time limit's label.
pub const WALL_TIME_LABEL: ui_text::Text = ui_text::text!("run_monitoring.wall_time_label");

/// RUN-11: what is wrong with a typed wall-time limit, with the fix; `None` when it is empty
/// (no limit) or valid.
pub fn wall_time_problem(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    match text.parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 && v <= MAX_WALL_TIME_MINUTES => None,
        _ => Some(ui_text::tr!("run_monitoring.enter_the_minutes_as_a_positive").to_string()),
    }
}

/// RUN-11: the memory cap field's label.
pub const MEMORY_CAP_LABEL: ui_text::Text = ui_text::text!("run_monitoring.memory_cap_label");

/// RUN-11: what is wrong with a typed memory cap, with the fix; `None` when it is empty (no
/// cap) or valid.
pub fn memory_cap_problem(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    match text.parse::<f64>() {
        Ok(v) if v.is_finite() && (MIN_MEMORY_CAP_GB..=MAX_MEMORY_CAP_GB).contains(&v) => None,
        _ => Some(ui_text::tr!("run_monitoring.enter_the_gb_as_a_number").to_string()),
    }
}

/// RUN-18: the start of the time-remaining line.
pub const TIME_REMAINING_LABEL: ui_text::Text =
    ui_text::text!("run_monitoring.time_remaining_label");

/// PHY-39: the Run History control that writes a run's exact inputs into a new folder.
pub const REBUILD_INPUTS_LABEL: ui_text::Text =
    ui_text::text!("run_monitoring.rebuild_inputs_label");

/// What a click on the Run History table asked the caller (`gui.rs`) to do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryAction {
    /// Index into `history.records` of a row whose log should open.
    pub open_log: Option<usize>,
    /// An unlocked run the user asked to re-run.
    pub rerun: Option<String>,
    /// PHY-39: index into `history.records` of a run whose inputs should be rebuilt.
    pub rebuild_inputs: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use stub_backend::StubBackend;

    /// The bridge wrapper's own exits — no OpenFOAM environment (120), program missing from it
    /// (121) — become named failures through a real `RunSession`, naming the chosen
    /// installation and pointing at Settings > OpenFOAM (Epic 5VCJdAl). A 127 from the program
    /// itself stays its exit code.
    #[test]
    fn test_wrapper_exit_codes_name_missing_openfoam_and_127_stays_an_exit_code() {
        let failure_for = |code: i32| {
            let dir = std::env::temp_dir()
                .join(format!("orion-wrapper-exit-{code}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let backend = StubBackend::new().with_exit_code(code);
            let mut session = run_control::session::RunSession::start(
                &test_install(),
                &dir,
                Box::new(backend),
                1,
            )
            .unwrap();
            let event = loop {
                match session.poll() {
                    run_control::session::RunEvent::Failed(f) => break f,
                    run_control::session::RunEvent::Progress
                    | run_control::session::RunEvent::NoChange => continue,
                    other => panic!("exit {code}: unexpected {other:?}"),
                }
            };
            let _ = std::fs::remove_dir_all(&dir);
            event
        };

        let not_installed = failure_for(wsl2_bridge::OPENFOAM_ENV_MISSING_EXIT_CODE);
        assert_eq!(
            not_installed,
            RunFailure::OpenFoamNotInstalled {
                distribution: "Ubuntu".to_string(),
                bashrc: "/usr/lib/openfoam/openfoam2406/etc/bashrc".to_string(),
            }
        );
        let banner = failure_banner(&not_installed, "").display_text();
        assert_eq!(
            banner,
            "Could not start the solver: the chosen OpenFOAM installation is missing from WSL2 \
             distribution 'Ubuntu' (no /usr/lib/openfoam/openfoam2406/etc/bashrc). Open \
             Settings > OpenFOAM to choose another installation, then click Retry."
        );
        let headless = not_installed.to_string();
        assert!(
            headless.contains("missing from WSL2 distribution 'Ubuntu'"),
            "{headless}"
        );
        assert!(!headless.contains("v2406 in"), "{headless}");

        let missing = failure_for(wsl2_bridge::OPENFOAM_PROGRAM_MISSING_EXIT_CODE);
        assert_eq!(
            missing,
            RunFailure::OpenFoamProgramMissing {
                distribution: "Ubuntu".to_string(),
                program: "simpleFoam".to_string()
            }
        );
        let banner = failure_banner(&missing, "").display_text();
        assert!(banner.contains("simpleFoam was not found in the OpenFOAM installation"));
        assert!(
            banner.contains("Reinstall that OpenFOAM installation in full"),
            "{banner}"
        );

        // 127 is the program's (or bash's) own — never guessed to mean "OpenFOAM missing".
        let own = failure_for(127);
        assert_eq!(
            own,
            RunFailure::ProgramExited {
                program: "simpleFoam".to_string(),
                code: 127
            }
        );
        assert_eq!(own.to_string(), "simpleFoam exited with code 127");
        assert!(failure_banner(&own, "")
            .display_text()
            .contains("exited with code 127"));

        // TOR-04-WPrADCJ: the two installation failures name the screen that fixes them; the
        // program's own exit does not.
        assert!(failure_banner(&not_installed, "").names_openfoam_settings());
        assert!(failure_banner(&missing, "").names_openfoam_settings());
        assert!(!failure_banner(&own, "").names_openfoam_settings());
    }

    /// RUN-12: a solver exit whose log shows the cause names it in plain words with a fix; one
    /// whose log shows nothing keeps the plain exit-code banner.
    #[test]
    fn test_run_12_failure_banner_names_the_cause_and_fix_from_the_log() {
        let failure = RunFailure::ProgramExited {
            program: "simpleFoam".to_string(),
            code: 136,
        };
        let log = "Time = 41\n\nsmoothSolver:  Solving for Ux, Initial residual = nan, \
                   Final residual = nan, No Iterations 1000\nFloating point exception\n";
        let banner = failure_banner(&failure, log);
        let text = banner.display_text();
        assert!(text.contains("simpleFoam exited with code 136"), "{text}");
        assert!(text.contains("the solution diverged"), "{text}");
        assert!(text.contains("at iteration 41"), "{text}");
        assert!(banner.next_action.contains("relaxation factors"), "{text}");

        let exit_1 = RunFailure::ProgramExited {
            program: "simpleFoam".to_string(),
            code: 1,
        };
        let plain = failure_banner(&exit_1, "Time = 1\n").display_text();
        assert!(plain.contains("open its solver log"), "{plain}");
    }

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(|l| l.to_string()).collect()
    }

    fn test_install() -> OpenFoamInstallation {
        crate::screens::mesh_workspace::tests::test_install()
    }

    fn unique_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-run-monitoring-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// A distribution that cannot be reached when the run *starts* is named as a start failure
    /// (problem + next action, with Retry) — the mid-run "became unreachable" text of
    /// TOR-04-g5MAzhl is for a run that was already going (see the app-level test).
    #[test]
    fn test_unreachable_backend_at_start_shows_named_error_with_retry() {
        let mut screen = RunMonitoring::default();
        let dir = unique_dir("unreachable");
        let history_path = dir.join("test.runs.json");
        screen.begin_run(
            &dir,
            history_path,
            "2026-11-17T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(StubBackend::forced_unreachable("Ubuntu")),
        );

        assert_eq!(screen.state, ScreenState::Error);
        let banner = screen.error.expect("error banner should be set");
        assert_eq!(
            banner.display_text(),
            "Could not start the solver: WSL2 distribution 'Ubuntu' was not found. Open \
             Settings > OpenFOAM to choose a distribution, then click Retry."
        );
        assert_eq!(banner.action_label, "Retry");
    }

    /// PST-09 / PST-10 — Given a finished transient run whose CD has a 2 s start-up transient
    /// and whose CL sheds at 4 Hz, When the averages are shown with an empty start, Then they
    /// start at the suggested start and give CD's mean 0.4 and RMS 0.02 / sqrt(2) and a CL
    /// peak at 4 Hz; a typed start is used as typed, and a bad one is the field's error.
    #[test]
    fn test_pst_09_10_transient_averages_and_cl_spectrum() {
        use run_control::force_coeffs::ForceCoeffSample;
        let tau = 2.0 * std::f64::consts::PI;
        let samples: Vec<ForceCoeffSample> = (0..=5000)
            .map(|i| {
                let t = i as f64 * 2e-3;
                let transient = if t < 2.0 {
                    0.8 * (1.0 - t / 2.0).powi(2)
                } else {
                    0.0
                };
                ForceCoeffSample {
                    iteration: t as u32,
                    time: t,
                    cl: 0.3 * (tau * 4.0 * t).sin(),
                    cd: 0.4 + 0.02 * (tau * 8.0 * t).sin() + transient,
                    cm: -0.05,
                }
            })
            .collect();
        let number = |line: &str, key: &str| -> f64 {
            line.split(key)
                .nth(1)
                .unwrap()
                .split([',', ' ', ')'])
                .next()
                .unwrap()
                .parse()
                .unwrap()
        };
        let lines = transient_analysis(&samples, "").unwrap();
        assert!(lines[0].contains("suggested averaging start"), "{lines:?}");
        let from = number(&lines[0], "From ");
        assert!((2.0..4.0).contains(&from), "{from}");
        let cd = lines.iter().find(|l| l.starts_with("CD:")).unwrap();
        assert!((number(cd, "mean ") - 0.4).abs() < 4e-4, "{cd}");
        assert!(
            (number(cd, "RMS ") - 0.02 / 2f64.sqrt()).abs() < 3e-4,
            "{cd}"
        );
        let cm = lines.iter().find(|l| l.starts_with("Cm:")).unwrap();
        assert_eq!(cm, "Cm: mean -0.05, RMS 0");
        // MSH-42: each coefficient also gets its standard error and independent sample count.
        let stat = lines
            .iter()
            .find(|l| l.starts_with("CD statistical convergence"))
            .unwrap();
        assert!(stat.contains("standard error "), "{stat}");
        assert!(stat.contains("95 % interval ± "), "{stat}");
        assert!(stat.contains(" independent samples of "), "{stat}");
        assert!(lines
            .iter()
            .any(|l| l.starts_with("Cm statistical convergence")));
        let peak = lines.iter().find(|l| l.starts_with("CL spectrum")).unwrap();
        assert!((number(peak, "peak at ") - 4.0).abs() < 0.04, "{peak}");

        let typed = transient_analysis(&samples, " 6 ").unwrap();
        assert_eq!(typed[0], "From 6 s.");
        assert_eq!(
            transient_analysis(&samples, "soon").unwrap_err(),
            "Enter a start time in seconds (a number such as 2.5)."
        );
        assert!(transient_analysis(&samples, "20")
            .unwrap_err()
            .contains("Choose an earlier start."));
    }

    /// NUM-07: a transient run whose CD has a 2 s start-up transient gets an averaging start
    /// between 2 and 3 s; the case's own fieldAverage entry (as Case Setup writes it, averaging
    /// from the first step) is warned about, a timeStart after the suggestion is not, and a
    /// steady case gets no note.
    #[test]
    fn test_num_07_transient_run_gets_an_averaging_start_and_a_field_average_warning() {
        use run_control::force_coeffs::ForceCoeffSample;
        let case_dir = unique_dir("num07");
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::write(
            case_dir.join("system/fvSchemes"),
            "ddtSchemes\n{\n    default         Euler;\n}\n",
        )
        .unwrap();
        let control = |entry: String| {
            std::fs::write(
                case_dir.join("system/controlDict"),
                format!("application pimpleFoam;\nfunctions\n{{\n{entry}\n}}\n"),
            )
            .unwrap();
        };
        control(case_writer::function_objects::field_average_text());
        let samples: Vec<ForceCoeffSample> = (0..=5000)
            .map(|i| {
                let t = i as f64 * 2e-3;
                let transient = if t < 2.0 {
                    0.8 * (1.0 - t / 2.0).powi(2)
                } else {
                    0.0
                };
                ForceCoeffSample {
                    iteration: t as u32,
                    time: t,
                    cl: 0.0,
                    cd: 0.4 + 0.02 * (2.0 * std::f64::consts::PI * 4.0 * t).sin() + transient,
                    cm: 0.0,
                }
            })
            .collect();

        let note = averaging_note(&case_dir, &samples);
        assert_eq!(note.lines.len(), 1, "{note:?}");
        assert!(
            note.lines[0].starts_with(AVERAGING_HEADING.get()),
            "{note:?}"
        );
        let start: f64 = note.lines[0]
            .split("start averaging at ")
            .nth(1)
            .and_then(|r| r.split(' ').next())
            .and_then(|n| n.parse().ok())
            .expect("a start time in the line");
        assert!((2.0..=3.0).contains(&start), "{start}");
        let warning = note
            .warning
            .expect("averaging from 0 s is inside the transient");
        assert!(warning.contains("starts at 0 s"), "{warning}");
        assert!(
            warning.contains(&format!("timeStart {start};")),
            "{warning}"
        );

        // A timeStart after the suggestion: no warning.
        control(
            case_writer::function_objects::field_average_text().replacen(
                "type ",
                "timeStart       2.9;\n    type ",
                1,
            ),
        );
        assert_eq!(field_average_start(&case_dir), Some(Some(2.9)));
        assert!(averaging_note(&case_dir, &samples).warning.is_none());

        // A steady case: no note at all.
        std::fs::write(
            case_dir.join("system/fvSchemes"),
            "ddtSchemes\n{\n    default         steadyState;\n}\n",
        )
        .unwrap();
        assert_eq!(
            averaging_note(&case_dir, &samples),
            AveragingNote::default()
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// NUM-01: once a run converges, the screen shows its convergence report with a PASS
    /// verdict and each field's final residual against its target; a finished run whose
    /// pressure residual is above target reports FAIL and names it.
    #[test]
    fn test_num_01_ended_run_shows_its_convergence_report() {
        for (p_residual, verdict) in [("0.00005", "PASS"), ("0.003", "FAIL")] {
            let mut screen = RunMonitoring {
                cores: CoreCountField::fixed(1),
                ..RunMonitoring::default()
            };
            let dir = unique_dir("num01");
            std::fs::create_dir_all(&dir).unwrap();
            let backend = StubBackend::new()
                .with_output_per_poll(vec![lines(&format!(
                    "Time = 1
smoothSolver:  Solving for Ux, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
smoothSolver:  Solving for Uy, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
GAMG:  Solving for p, Initial residual = {p_residual}, Final residual = 0.000005, No Iterations 5"
                ))])
                .with_exit_code(0);
            screen.begin_run(
                &dir,
                dir.join("test.runs.json"),
                "2026-12-13T09:14:00Z".to_string(),
                &test_install(),
                || Box::new(backend),
            );
            for _ in 0..50 {
                if screen.run_status() != Some(RunStatus::Running) {
                    break;
                }
                screen.poll();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let report = screen.convergence_report();
            assert_eq!(report.passes, verdict == "PASS", "{:?}", report.lines());
            let ctx = egui::Context::default();
            let mut texts = Vec::new();
            for _ in 0..2 {
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        screen.render_populated_state(ui);
                    });
                });
                texts = output
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                        _ => None,
                    })
                    .collect();
            }
            let heading = format!("{CONVERGENCE_REPORT_HEADING}: {verdict}");
            assert!(texts.contains(&heading), "{texts:?}");
            assert!(
                report
                    .lines()
                    .iter()
                    .any(|t| t.starts_with("  p final residual")),
                "{:?}",
                report.lines()
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// TOR-04-5XAwmFI: a converged run is recorded in history with its log path, and the
    /// caller is told to switch to Post-Processing.
    #[test]
    fn test_converged_run_is_recorded_in_history_with_log_path() {
        // Single-process: this test is about history recording, not TOR-04-RGQuJRC's parallel
        // core count.
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("converged");
        std::fs::create_dir_all(&dir).unwrap();
        let history_path = dir.join("test.runs.json");

        let backend = StubBackend::new()
            .with_output_per_poll(vec![lines(
                "Time = 1
smoothSolver:  Solving for Ux, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
smoothSolver:  Solving for Uy, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
smoothSolver:  Solving for Uz, Initial residual = 0.000005, Final residual = 0.0000005, No Iterations 3
GAMG:  Solving for p, Initial residual = 0.00005, Final residual = 0.000005, No Iterations 5",
            )])
            .with_exit_code(0);
        screen.begin_run(
            &dir,
            history_path.clone(),
            "2026-11-17T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        assert_eq!(screen.state, ScreenState::Loading);

        let event = screen.poll();
        assert_eq!(event, RunMonitoringEvent::Converged);
        assert_eq!(screen.state, ScreenState::Populated);
        assert_eq!(screen.history.records.len(), 1);
        assert_eq!(screen.history.records[0].status, RunStatusRecord::Converged);
        let log_path = screen.history.records[0]
            .log_path
            .clone()
            .expect("log path should be set");
        assert!(log_path.exists());

        let reloaded = RunHistory::load(&history_path).unwrap();
        assert_eq!(reloaded.records.len(), 1);
        // PRJ-05: the solver, duration and final residuals are recorded and saved.
        let summary = &reloaded.records[0].summary;
        assert_eq!(summary.solver.as_deref(), Some("simpleFoam"));
        assert!(summary.duration_s.is_some(), "{summary:?}");
        // The last iteration's Initial residuals (what the app plots and judges).
        assert_eq!(summary.final_residuals["p"], 0.00005);
        assert_eq!(summary.final_residuals["Ux"], 0.000005);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #169 review (WCAG 2.4.3, the #177 rule): Stop pressed from the keyboard disables itself;
    /// focus moves on to "Stop now" instead of being dropped (which would send the next Tab back
    /// to the menu bar).
    #[test]
    fn test_issue_101_stop_pressed_by_keyboard_hands_focus_to_kill_now() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("stop-focus");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_delay_polls(1_000_000)
            .with_ignores_cancel();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-23T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        let ctx = egui::Context::default();
        let key = |key: egui::Key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let frame = |screen: &mut RunMonitoring, events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut action = None;
            let output = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    action = Some(screen.render_populated_state(ui));
                });
            });
            (output, action.unwrap())
        };
        let gained = |output: &egui::FullOutput, label: &str| {
            output.platform_output.events.iter().any(|e| {
                matches!(e, egui::output::OutputEvent::FocusGained(info)
                    if info.label.as_deref() == Some(label))
            })
        };
        frame(&mut screen, vec![]);
        // Tab until Stop has focus.
        let mut stop_id = None;
        let mut on_stop = false;
        for _ in 0..40 {
            let (output, _) = frame(&mut screen, vec![key(egui::Key::Tab)]);
            if gained(&output, STOP_BUTTON.get()) {
                stop_id = ctx.memory(|m| m.focused());
                on_stop = true;
                break;
            }
        }
        assert!(on_stop, "Stop is reachable by Tab");
        let (_, action) = frame(&mut screen, vec![key(egui::Key::Enter)]);
        assert!(action.stop_clicked, "Enter pressed Stop");
        screen.stop();
        for _ in 0..3 {
            frame(&mut screen, vec![]);
        }
        let now = ctx.memory(|m| m.focused());
        assert!(
            now.is_some(),
            "focus is not dropped when Stop disables itself"
        );
        assert_ne!(now, stop_id, "focus moved off the disabled Stop");
        // The focused control is Stop now: Enter on it asks to kill.
        let (_, action) = frame(&mut screen, vec![key(egui::Key::Enter)]);
        assert!(action.kill_now_clicked, "focus landed on Stop now");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-07: Pause and Continue are on offer while the run is running; Pause freezes the
    /// solver (the status line says Paused and the button turns into Continue), Continue lets it
    /// go on, Stop on a paused run still ends it, and neither is on offer once the run has
    /// ended. A pause that cannot be sent shows its reason and the next action.
    #[test]
    fn test_run_07_pause_and_continue_buttons_follow_the_run() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("run07-pause");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new().with_delay_polls(1_000_000);
        let pauses = backend.pauses();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-23T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        let drawn = |screen: &mut RunMonitoring| -> Vec<String> {
            let ctx = egui::Context::default();
            let mut texts = Vec::new();
            for _ in 0..2 {
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        screen.render_populated_state(ui);
                    });
                });
                texts = output
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                        _ => None,
                    })
                    .collect();
            }
            texts
        };
        let texts = drawn(&mut screen);
        assert!(
            texts.iter().any(|t| t == PAUSE_BUTTON),
            "Pause while running"
        );
        assert!(!texts.iter().any(|t| t == CONTINUE_BUTTON));

        screen.toggle_pause();
        assert!(screen.is_paused());
        assert_eq!(screen.status_text(), "Status: Paused");
        let texts = drawn(&mut screen);
        assert!(
            texts.iter().any(|t| t == CONTINUE_BUTTON),
            "Continue while paused"
        );
        assert!(!texts.iter().any(|t| t == PAUSE_BUTTON));
        assert!(
            texts.iter().any(|t| t == STOP_BUTTON),
            "Stop stays on offer"
        );

        screen.toggle_pause();
        assert!(!screen.is_paused());
        assert_eq!(*pauses.lock().unwrap(), vec![true, false]);

        // Stop on a paused run resumes the solver first, then ends it.
        screen.toggle_pause();
        screen.stop();
        assert!(!screen.is_paused());
        assert_eq!(*pauses.lock().unwrap(), vec![true, false, true, false]);
        let texts = drawn(&mut screen);
        assert!(
            !texts
                .iter()
                .any(|t| t == PAUSE_BUTTON || t == CONTINUE_BUTTON),
            "neither is on offer while stopping"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // A pause that cannot be sent: the run goes on, with the reason and the next action.
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("run07-pause-fails");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_delay_polls(1_000_000)
            .with_pause_failing("wsl.exe could not run");
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-23T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        screen.toggle_pause();
        assert!(!screen.is_paused());
        let message = screen.run_message.as_ref().expect("a message");
        assert!(
            message.problem.contains("could not be paused"),
            "{}",
            message.problem
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review (BAS-08): while the solver is stopping, "Stop now" is on offer; using
    /// it ends the solver at once (without waiting for the stop timeout) and the screen goes
    /// Stopped. It is not on offer before Stop, or after it has been used.
    #[test]
    fn test_issue_101_kill_now_is_offered_while_stopping_and_ends_the_solver() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("kill-now");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_delay_polls(1_000_000)
            .with_ignores_cancel();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-23T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        assert!(!screen.can_kill_now(), "not before Stop");
        screen.stop();
        assert!(screen.can_kill_now());
        // The control is drawn while it is on offer.
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        for _ in 0..2 {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    screen.render_populated_state(ui);
                });
            });
            texts = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        assert!(
            texts.iter().any(|t| t == KILL_NOW_BUTTON),
            "drawn while stopping"
        );
        screen.poll();
        assert!(
            screen.is_stopping(),
            "a solver that ignores Stop is still running"
        );
        screen.kill_now();
        assert!(!screen.can_kill_now(), "offered once");
        let mut polls = 0;
        while screen.run_status() == Some(RunStatus::Running) {
            screen.poll();
            std::thread::sleep(std::time::Duration::from_millis(1));
            polls += 1;
            assert!(polls < 2000, "Stop now did not end the run");
        }
        assert_eq!(screen.run_status(), Some(RunStatus::Stopped));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: a stopped solver that could not be confirmed ended keeps Resume off and
    /// says why; "Solver is gone" is the way back.
    #[test]
    fn test_issue_101_an_unconfirmed_solver_keeps_resume_off_until_acknowledged() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("unconfirmed");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_delay_polls(1_000_000)
            .with_force_stop_error();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-23T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        if let Some(s) = screen.session.as_mut() {
            s.force_stop_grace = std::time::Duration::from_millis(20);
        }
        screen.stop();
        screen.kill_now();
        let mut polls = 0;
        while screen.is_running() {
            screen.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
            polls += 1;
            assert!(polls < 2000);
        }
        assert!(screen.process_unconfirmed());
        assert!(
            wsl2_bridge::unconfirmed_refusal(&dir).is_some(),
            "marked on disk"
        );
        wsl2_bridge::clear_unconfirmed(&dir).unwrap();
        screen.acknowledge_process_gone();
        assert!(!screen.process_unconfirmed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: the reason and the way back are shown in every state that offers Run —
    /// here a finished run (the `Run` arm), not only a stopped one (`Resume`).
    #[test]
    fn test_issue_101_the_unconfirmed_reason_is_shown_for_a_finished_run_too() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("unconfirmed-finished");
        std::fs::create_dir_all(&dir).unwrap();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-23T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(StubBackend::new().with_exit_code(0)),
        );
        let mut polls = 0;
        while screen.is_running() {
            screen.poll();
            polls += 1;
            assert!(polls < 200);
        }
        assert_ne!(screen.run_status(), Some(RunStatus::Stopped));
        // The in-memory flag alone gates nothing; the marker on disk does.
        screen.session.as_mut().unwrap().process_unconfirmed = true;
        assert!(!screen.process_unconfirmed());
        wsl2_bridge::mark_unconfirmed(&dir).unwrap();
        assert!(screen.process_unconfirmed());
        // A finished run is the `Run` arm: Run is disabled there too, with no way to click it.
        let ctx = egui::Context::default();
        let mut run_clicked = false;
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    run_clicked |= screen.render_populated_state(ui).run_clicked;
                });
            });
        }
        assert!(!run_clicked);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #101 review: the unconfirmed state comes from the marker on disk — a fresh screen
    /// with no session (a restart, a reopened project, a mark the mesher set) still has Run off,
    /// and clearing the marker is what turns it back on.
    /// Issue #101 review: a marker deleted by hand (the command-line way back) turns Run back on
    /// even though the session still remembers the stop, and a mark that could not be written
    /// is gated in memory with its own acknowledgement.
    #[test]
    fn test_issue_101_the_marker_is_the_only_gate_and_a_failed_mark_is_held_in_memory() {
        let dir = unique_dir("marker-gate");
        std::fs::create_dir_all(&dir).unwrap();
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-23T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(StubBackend::new().with_exit_code(0)),
        );
        let session = screen.session.as_mut().unwrap();
        session.process_unconfirmed = true;
        assert!(!screen.process_unconfirmed(), "flag only: Run stays on");
        wsl2_bridge::mark_unconfirmed(&dir).unwrap();
        assert!(screen.process_unconfirmed());
        std::fs::remove_file(dir.join(wsl2_bridge::UNCONFIRMED_MARKER)).unwrap();
        assert!(
            !screen.process_unconfirmed(),
            "deleted by hand: Run is back"
        );
        screen.session.as_mut().unwrap().mark_failed = true;
        assert!(
            screen.process_unconfirmed(),
            "could not be marked: held in memory"
        );
        screen.acknowledge_process_gone();
        assert!(!screen.process_unconfirmed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_issue_101_a_marker_on_disk_keeps_run_off_for_a_fresh_screen() {
        let dir = unique_dir("marker-fresh");
        std::fs::create_dir_all(&dir).unwrap();
        let screen = RunMonitoring {
            case_dir: dir.clone(),
            ..RunMonitoring::default()
        };
        assert!(!screen.process_unconfirmed());
        wsl2_bridge::mark_unconfirmed(&dir).unwrap();
        assert!(screen.process_unconfirmed(), "no session needed");
        wsl2_bridge::clear_unconfirmed(&dir).unwrap();
        assert!(!screen.process_unconfirmed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-J9U9MFT / RUN-07: stopping writes the reached time, marks the run Stopped, and never deletes the case directory's
    /// contents.
    #[test]
    fn test_stop_marks_run_stopped_and_preserves_case_directory() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("stop");
        std::fs::create_dir_all(dir.join("500")).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        std::fs::write(dir.join("500/U"), b"time directory data").unwrap();
        let history_path = dir.join("test.runs.json");

        let backend = StubBackend::new()
            .with_keeps_running()
            .with_write_now_final_time("501");
        screen.begin_run(
            &dir,
            history_path,
            "2026-11-17T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        assert_eq!(screen.state, ScreenState::Loading);

        screen.stop();
        // Issue #101: Stopping until the solver has ended, then Stopped.
        assert_eq!(screen.status_text(), "Status: Stopping the solver…");
        assert!(screen.is_running() && screen.is_stopping());
        screen.poll();
        assert_eq!(screen.history.records[0].status, RunStatusRecord::Stopped);
        assert_eq!(screen.state, ScreenState::Populated);
        assert!(screen.run_message.is_none());
        assert!(dir.join("500/U").exists());
        assert!(
            dir.join("501/U").exists(),
            "RUN-07: the reached time was written"
        );
        assert_eq!(screen.status_text(), "Status: Stopped (resumable)");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- RUN-09 / REL-15 --------------------------------------------------------------------

    fn residual_lines(time: u32, p: f64) -> String {
        format!(
            "Time = {time}\nsmoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = {p}, No Iterations 3\n\
             GAMG:  Solving for p, Initial residual = 0.5, Final residual = {p}, No Iterations 5"
        )
    }

    /// REL-15 + RUN-09: a stopped run resumed from the latest time continues the same Run
    /// History record, its residual plot carries on with no gap in the iteration numbers, and
    /// the one log continues with the restart line naming the time it starts from.
    #[test]
    fn test_rel_15_resume_continues_the_same_record_plot_and_log() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("rel15");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        let history_path = dir.join("test.runs.json");
        let first = StubBackend::new()
            .with_output_per_poll(vec![
                lines(&residual_lines(1, 0.1)),
                lines(&residual_lines(2, 0.05)),
            ])
            .with_keeps_running()
            // RUN-07: Stop writes the reached time first.
            .with_write_now_final_time("2");
        screen.begin_run(
            &dir,
            history_path.clone(),
            "2026-12-11T09:00:00Z".to_string(),
            &test_install(),
            || Box::new(first),
        );
        for _ in 0..4 {
            screen.poll();
        }
        assert!(!screen.samples().is_empty());
        screen.stop();
        for _ in 0..4 {
            screen.poll();
        }
        assert_eq!(screen.run_status(), Some(RunStatus::Stopped));
        // The stop wrote time 2; Latest restarts from it.
        std::fs::create_dir_all(dir.join("2")).unwrap();
        let before: Vec<u32> = screen.samples().iter().map(|s| s.iteration).collect();
        assert_eq!(before, [1, 2]);

        assert!(screen.request_restart(), "no clear: starts at once");
        let second = StubBackend::new()
            .with_output_per_poll(vec![
                lines(&residual_lines(3, 0.01)),
                lines(&residual_lines(4, 0.005)),
            ])
            .with_keeps_running();
        screen.begin_run(
            &dir,
            history_path.clone(),
            "2026-12-11T09:30:00Z".to_string(),
            &test_install(),
            || Box::new(second),
        );
        for _ in 0..3 {
            screen.poll();
        }
        assert_eq!(screen.history.records.len(), 1, "the same record continues");
        assert_eq!(screen.history.records[0].started_at, "2026-12-11T09:00:00Z");
        let after: Vec<u32> = screen.samples().iter().map(|s| s.iteration).collect();
        assert_eq!(after, [1, 2, 3], "continues with no gap");
        let log = screen.session.as_ref().unwrap().log_text();
        assert!(
            log.contains("ORION: restarting from the latest time: time 2 (earlier results kept)"),
            "{log}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-09: restarting from a chosen time or the start writes that time into controlDict
    /// and starts a new record; clearing later results asks first, Escape keeps them, and
    /// "Clear and restart" removes only the later folders.
    #[test]
    fn test_run_09_restart_options_and_clear_confirmation() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("run09");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        for t in ["0", "100", "200"] {
            std::fs::create_dir_all(dir.join(t)).unwrap();
        }
        std::fs::write(dir.join("system/controlDict"), "startFrom latestTime;\n").unwrap();
        let history_path = dir.join("test.runs.json");
        let done = || StubBackend::new().with_exit_code(0);
        screen.begin_run(
            &dir,
            history_path.clone(),
            "2026-12-11T09:00:00Z".to_string(),
            &test_install(),
            || Box::new(done()),
        );
        screen.poll();
        assert_eq!(screen.restart_times, ["0", "100", "200"]);

        // A chosen time.
        screen.restart_choice = RestartChoice::Selected;
        screen.restart_time = "100".into();
        assert!(screen.request_restart());
        screen.begin_run(
            &dir,
            history_path.clone(),
            "2026-12-11T09:10:00Z".to_string(),
            &test_install(),
            || Box::new(done()),
        );
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("startTime       100;"), "{control}");
        assert_eq!(screen.history.records.len(), 2, "a new record");
        let log = screen.session.as_ref().unwrap().log_text();
        assert!(
            log.starts_with("ORION: restarting from the selected time: time 100"),
            "{log}"
        );
        screen.poll();

        // The start, clearing later results: asks first; Escape keeps everything.
        screen.restart_choice = RestartChoice::Start;
        screen.clear_later_results = true;
        assert!(!screen.request_restart(), "waits for the confirmation");
        assert!(screen.restart_confirm && screen.modal_open());
        let ctx = egui::Context::default();
        let escape = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let mut start = false;
        let _ = ctx.run(escape, |ctx| start = screen.render_restart_confirm(ctx));
        assert!(!start && !screen.restart_confirm);
        assert!(dir.join("200").exists(), "Escape is the safe option");

        // Confirmed: only the later folders go, and the run starts from 0.
        screen.request_restart();
        let mut cancel_focused = false;
        let _ = ctx.run(Default::default(), |ctx| {
            screen.render_restart_confirm(ctx);
        });
        let _ = ctx.run(Default::default(), |ctx| {
            screen.render_restart_confirm(ctx);
            cancel_focused = ctx.memory(|m| m.focused()).is_some();
        });
        assert!(cancel_focused, "the safe option takes focus");
        screen.pending_restart = Some((screen.chosen_restart(), true));
        screen.restart_confirm = false;
        screen.begin_run(
            &dir,
            history_path,
            "2026-12-11T09:20:00Z".to_string(),
            &test_install(),
            || Box::new(done()),
        );
        assert_eq!(written_times(&dir), ["0"]);
        let log = screen.session.as_ref().unwrap().log_text();
        assert!(
            log.starts_with(
                "ORION: restarting from the start: time 0 (2 later result folder(s) cleared)"
            ),
            "{log}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MON-23: the views a layout saves are the views a load shows again, including after
    /// the views were changed in between.
    #[test]
    fn test_mon_23_a_saved_layout_loads_to_the_same_views() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        screen.hidden_residuals.insert("Ux".to_string());
        screen.residual_kind = crate::screens::plot_series::ResidualKind::Final;
        screen.probe_field = ProbeField::Velocity;
        screen
            .value_criteria
            .insert("Cl".to_string(), "0.001".to_string());
        let layout = screen.current_layout();
        assert_eq!(layout.residual_kind, "final");
        assert_eq!(layout.probe_field, "U");
        screen.layout_panel.name_text = "Forces and U".to_string();
        assert!(screen
            .layout_panel
            .save(&mut screen.saved_layouts, layout.clone(), false));

        // The views change; loading the layout brings them back exactly.
        screen.hidden_residuals.clear();
        screen.residual_kind = crate::screens::plot_series::ResidualKind::Initial;
        screen.probe_field = ProbeField::Pressure;
        screen.value_criteria.clear();
        let saved = screen.saved_layouts["Forces and U"].clone();
        screen.apply_layout(&saved);
        assert_eq!(screen.current_layout(), layout);
    }

    /// RUN-17: Run & Monitor shows the run's own `log.<solver>` from the case folder, and a
    /// search filters it to the matching lines.
    #[test]
    fn test_run_17_run_screen_shows_the_case_log_with_search() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("run17");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom latestTime;\n").unwrap();
        let backend = StubBackend::new()
            .with_output_per_poll(vec![
                lines(&residual_lines(1, 0.1)),
                lines(&residual_lines(2, 0.05)),
            ])
            .with_keeps_running();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-12-11T09:00:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        for _ in 0..3 {
            screen.poll();
        }
        assert_eq!(screen.state, ScreenState::Populated);
        std::fs::write(
            dir.join("log.simpleFoam"),
            "Time = 1\nGAMG:  Solving for p, Final residual = 0.1\nTime = 2\n",
        )
        .unwrap();
        let ctx = egui::Context::default();
        let mut shown = String::new();
        for query in ["", "solving"] {
            screen.log_view.query = query.into();
            screen.log_view.only_matching = true;
            screen.log_view.refresh_if_due(true);
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    screen.render_populated_state(ui);
                });
            });
            shown = format!("{:?}", output.shapes);
        }
        assert!(shown.contains("log.simpleFoam — 3 lines"), "{shown}");
        assert!(shown.contains("1 matching lines"));
        assert!(shown.contains("Solving for p"));
        assert!(!shown.contains("Time = 2"), "filtered out");
        screen.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- MON-03 ---------------------------------------------------------------------------

    /// MON-03: every field the solver solves can be chosen; a cleared field is not plotted,
    /// the others still are, and ticking it again brings it back.
    #[test]
    fn test_mon_03_cleared_residual_is_not_plotted() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("mon03");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-12-11T10:00:00Z".to_string(),
            &test_install(),
            || {
                let mut lines = Vec::new();
                for t in 1..=3 {
                    lines.push(format!("Time = {t}"));
                    for field in ["Ux", "p", "k"] {
                        lines.push(format!(
                            "smoothSolver:  Solving for {field}, Initial residual = 0.5, Final residual = 0.01, No Iterations 2"
                        ));
                    }
                }
                lines.push("Time = 4".to_string());
                let mut batches = vec![lines];
                batches.extend(std::iter::repeat_n(Vec::new(), 1000));
                Box::new(StubBackend::new().with_output_per_poll(batches))
            },
        );
        for _ in 0..200 {
            if screen.samples().len() > 1 {
                break;
            }
            screen.poll();
        }
        let fields = screen.residual_fields();
        assert!(
            fields.len() > 1,
            "the stub solves several fields: {fields:?}"
        );
        let first = fields.iter().next().unwrap().clone();
        screen.hidden_residuals.insert(first.clone());
        let plotted = screen.plotted_residual_fields();
        assert!(!plotted.contains(&first));
        assert_eq!(plotted.len(), fields.len() - 1);
        screen.hidden_residuals.remove(&first);
        assert_eq!(screen.plotted_residual_fields().len(), fields.len());
        screen.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- RUN-08 ---------------------------------------------------------------------------

    /// RUN-08: while a run runs, its end time is prefilled from controlDict; a new value is
    /// written to controlDict (for the solver's re-read) and queued for the change history with
    /// its old and new values; an invalid one writes nothing and says why.
    #[test]
    fn test_run_08_end_time_changed_mid_run_is_written_and_recorded() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("run08");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "startFrom startTime;\nendTime         1000;\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   100;\n",
        )
        .unwrap();
        let backend = StubBackend::new().with_delay_polls(1_000_000);
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-12-11T10:00:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        assert!(screen.is_running());
        assert_eq!(screen.live_values, ["1000", "100", "1"].map(String::from));

        screen.live_values[0] = "-1".into();
        screen.apply_live_parameters();
        assert!(screen
            .live_error
            .as_deref()
            .unwrap()
            .contains("greater than 0"));
        assert!(screen.take_pending_history().is_empty());

        screen.live_values[0] = "2500".into();
        screen.apply_live_parameters();
        assert_eq!(screen.live_error, None);
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("endTime         2500;"), "{control}");
        let history = screen.take_pending_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].field.as_deref(), Some("Run end time"));
        assert_eq!(history[0].old_value.as_deref(), Some("1000"));
        assert_eq!(history[0].new_value.as_deref(), Some("2500"));
        screen.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- REL-09 ---------------------------------------------------------------------------

    static PROBE_FREE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    fn fake_probe(_: &std::path::Path) -> std::io::Result<u64> {
        Ok(PROBE_FREE.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// REL-09.2: under 1 GB free no run starts: the banner names the free space and the fix,
    /// and nothing is written to the case.
    #[test]
    fn test_rel_09_run_refused_under_1_gb() {
        fn half_gb(_: &std::path::Path) -> std::io::Result<u64> {
            Ok(project_store::disk_space::GB / 2)
        }
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            disk_probe: half_gb,
            ..RunMonitoring::default()
        };
        let dir = unique_dir("rel09-refused");
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-12-11T09:00:00Z".to_string(),
            &test_install(),
            || Box::new(StubBackend::new()),
        );
        assert_eq!(screen.state, ScreenState::Error);
        let text = screen.error.as_ref().unwrap().display_text();
        assert!(text.contains("only 0.5 GB is free"), "{text}");
        assert!(text.contains("Free disk space"), "{text}");
        assert!(screen.history.records.is_empty());
        assert!(!dir.exists(), "nothing written");
    }

    /// REL-09.1 / REL-09.2: a run under 5 GB shows the warning; when the drive falls under
    /// 1 GB mid-run the run is stopped safely (resumable) with its own message.
    #[test]
    fn test_rel_09_warns_under_5_gb_and_stops_safely_under_1_gb() {
        use project_store::disk_space::GB;
        use std::sync::atomic::Ordering;
        PROBE_FREE.store(3 * GB, Ordering::SeqCst);
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            disk_probe: fake_probe,
            ..RunMonitoring::default()
        };
        let dir = unique_dir("rel09-stop");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        // RUN-07: the safe stop asks for a final write, which this solver makes at once.
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_write_now_final_time("1");
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-12-11T09:00:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        assert_eq!(screen.state, ScreenState::Loading);
        let warning = screen.disk_warning.clone().expect("low-space warning");
        assert!(warning.contains("3.0 GB free"), "{warning}");

        PROBE_FREE.store(GB / 4, Ordering::SeqCst);
        screen.last_disk_check = None;
        // The stop is asked in this poll; the stub solver writes its final time and ends.
        screen.poll();
        for _ in 0..2000 {
            if !screen.is_stopping() {
                break;
            }
            screen.poll();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(screen.history.records[0].status, RunStatusRecord::Stopped);
        let message = screen.run_message.as_ref().unwrap().display_text();
        assert!(message.contains("only 0.2 GB is free"), "{message}");
        assert!(message.contains("Resume"), "{message}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-16: with a limit typed, stored times over it are warned about and the removal
    /// (confirmed, Cancel by default, Escape cancels) keeps the first and latest valid time.
    #[test]
    fn test_rel_16_storage_warning_and_confirmed_removal() {
        let case = unique_dir("rel16-storage");
        for t in ["0", "100", "200", "300"] {
            std::fs::create_dir_all(case.join(t)).unwrap();
            std::fs::write(case.join(t).join("U"), vec![b'x'; 1000]).unwrap();
        }
        let mut screen = RunMonitoring {
            project_case_dir: Some(case.clone()),
            storage_limit_text: "0.0000025".into(),
            ..RunMonitoring::default()
        };
        assert_eq!(screen.storage_limit_bytes(), Some(2500));
        let ctx = egui::Context::default();
        let texts = |screen: &mut RunMonitoring, events: Vec<egui::Event>| {
            let out = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| screen.render_storage_limit(ui));
                    screen.render_storage_confirm(ctx);
                },
            );
            let mut all = Vec::new();
            for shape in &out.shapes {
                if let egui::epaint::Shape::Text(t) = &shape.shape {
                    all.push(t.galley.text().to_string());
                }
            }
            all
        };
        let shown = texts(&mut screen, vec![]);
        assert!(
            shown
                .iter()
                .any(|t| t == "The stored time folders take 4 KB, over your 3 KB limit."),
            "{shown:?}"
        );
        assert!(
            shown.iter().any(|t| t == REMOVE_OLD_TIMES_LABEL),
            "{shown:?}"
        );
        // The plan removes just enough, oldest first: 100 and 200 (300 is the latest valid).
        screen.storage_confirm = screen
            .storage
            .as_ref()
            .map(|(s, latest, _)| s.removal_plan(2500, latest.as_deref()));
        assert_eq!(
            screen.storage_confirm.as_deref(),
            Some(&["100".to_string(), "200".to_string()][..])
        );
        assert!(screen.modal_open());
        texts(&mut screen, vec![]);
        let shown = texts(&mut screen, vec![]);
        assert!(
            shown.iter().any(|t| t.starts_with("Remove 2 older time folder(s): 100, 200? The first time (0) and the latest valid time (300) are kept.")),
            "{shown:?}"
        );
        // Escape is Cancel: nothing removed.
        texts(
            &mut screen,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(screen.storage_confirm.is_none());
        assert!(case.join("100").is_dir());
        screen.remove_old_times(&["100".to_string(), "200".to_string()]);
        assert_eq!(
            screen.storage_status.as_deref(),
            Some("Removed 2 older time folder(s), freeing 2 KB.")
        );
        for kept in ["0", "300"] {
            assert!(case.join(kept).is_dir(), "{kept}");
        }
        assert!(!case.join("100").exists() && !case.join("200").exists());
        assert!(storage_limit_problem("ten").is_some());
        assert_eq!(storage_limit_problem(""), None);
        let _ = std::fs::remove_dir_all(&case);
    }

    /// RUN-11: with a wall-time limit typed, a run that goes past it is stopped with a final
    /// write and the screen says why; an invalid limit is named next to its field and means no
    /// limit; empty means no limit.
    /// RUN-11: the memory cap field: empty is no cap; a number of GB becomes bytes; anything
    /// else names the fix and sets no cap.
    #[test]
    fn test_run_11_memory_cap_field() {
        let mut screen = RunMonitoring::default();
        assert_eq!(screen.memory_limit_bytes(), None, "empty: no cap");
        screen.memory_cap_text = "16".into();
        assert_eq!(screen.memory_limit_bytes(), Some(16_000_000_000));
        screen.memory_cap_text = "lots".into();
        assert_eq!(screen.memory_limit_bytes(), None);
        assert!(memory_cap_problem("lots")
            .unwrap()
            .contains("leave it empty for no cap"));
        assert!(memory_cap_problem("0").is_some());
        assert_eq!(memory_cap_problem(" "), None);
    }

    /// RUN-06: a backend that, like `decomposePar`, leaves `processorN` folders (with their
    /// owner and boundary files) in the `-case` folder.
    struct DecomposingBackend {
        cells: Vec<u64>,
        started: bool,
    }

    impl Backend for DecomposingBackend {
        fn start(
            &mut self,
            _distribution: &str,
            program: &str,
            args: &[String],
        ) -> Result<(), wsl2_bridge::BackendError> {
            assert_eq!(program, "decomposePar");
            let at = args.iter().position(|a| a == "-case").unwrap();
            // The screen hands the backend a WSL path (/mnt/c/...); on Windows the test writes
            // the processor folders to the same place by its drive path.
            let case = match args[at + 1].strip_prefix("/mnt/") {
                Some(rest) if cfg!(windows) && rest.len() > 1 => {
                    PathBuf::from(format!("{}:{}", rest[..1].to_uppercase(), &rest[1..]))
                }
                _ => PathBuf::from(&args[at + 1]),
            };
            for (n, cells) in self.cells.iter().enumerate() {
                let mesh = case.join(format!("processor{n}/constant/polyMesh"));
                std::fs::create_dir_all(&mesh).unwrap();
                std::fs::write(
                    mesh.join("owner"),
                    format!(
                        "FoamFile\n{{\n    note \"nPoints:1  nCells:{cells}  nFaces:1\";\n}}\n"
                    ),
                )
                .unwrap();
                std::fs::write(
                    mesh.join("boundary"),
                    "1\n(\n    procBoundary0to1\n    {\n        type processor;\n        \
                     nFaces 20;\n    }\n)\n",
                )
                .unwrap();
            }
            self.started = true;
            Ok(())
        }
        fn poll_output(&mut self) -> Vec<String> {
            Vec::new()
        }
        fn try_wait(&mut self) -> Option<Result<i32, wsl2_bridge::BackendError>> {
            self.started.then_some(Ok(0))
        }
        fn cancel(&mut self) -> Result<(), wsl2_bridge::BackendError> {
            Ok(())
        }
    }

    fn preview_screen_text(screen: &mut RunMonitoring) -> String {
        let ctx = egui::Context::default();
        let mut text = String::new();
        for _ in 0..2 {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    screen.render_decomposition_preview(ui, &mut RunSettingsAction::default());
                });
            });
            text = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        text
    }

    /// RUN-06: the preview area has an empty, a loading, a failed and a ready state, each said
    /// in text; a finished preview shows the cells on each processor, the load imbalance and the
    /// faces at processor boundaries, equal to a count made from the same numbers; a high
    /// imbalance is warned about.
    #[test]
    fn test_run_06_preview_states_and_numbers() {
        let case = unique_dir("run06");
        std::fs::create_dir_all(case.join("constant/polyMesh")).unwrap();
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(4),
            ..RunMonitoring::default()
        };
        assert!(preview_screen_text(&mut screen).contains("No decomposition preview yet"));
        screen.cores = CoreCountField::fixed(1);
        assert!(preview_screen_text(&mut screen).contains("set the core count to 2 or more"));
        screen.cores = CoreCountField::fixed(4);

        screen.decomposition_preview = DecompositionPreviewState::Loading;
        assert!(preview_screen_text(&mut screen).contains("Previewing the decomposition"));
        screen.decomposition_preview =
            DecompositionPreviewState::Failed("the case has no mesh".to_string());
        assert!(preview_screen_text(&mut screen)
            .contains("Could not preview the decomposition: the case has no mesh."));

        // Without a boundary file the preview refuses, naming the next action.
        screen.start_decomposition_preview(
            case.clone(),
            "Ubuntu".to_string(),
            4,
            Box::new(DecomposingBackend {
                cells: vec![],
                started: false,
            }),
        );
        for _ in 0..500 {
            screen.poll_decomposition_preview();
            if screen.decomposition_preview != DecompositionPreviewState::Loading {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(matches!(
            &screen.decomposition_preview,
            DecompositionPreviewState::Failed(w) if w.contains("run the mesh first")
        ));

        std::fs::write(case.join("constant/polyMesh/boundary"), "0\n(\n)\n").unwrap();
        let cells = vec![108u64, 92, 100, 100];
        screen.start_decomposition_preview(
            case.clone(),
            "Ubuntu".to_string(),
            4,
            Box::new(DecomposingBackend {
                cells: cells.clone(),
                started: false,
            }),
        );
        assert_eq!(
            screen.decomposition_preview,
            DecompositionPreviewState::Loading
        );
        for _ in 0..1000 {
            screen.poll_decomposition_preview();
            if screen.decomposition_preview != DecompositionPreviewState::Loading {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let text = preview_screen_text(&mut screen);
        assert!(
            text.contains("4 processors, 400 cells, load imbalance 8.00 %"),
            "{text}"
        );
        assert!(
            text.contains("processor 0: 108 cells, 20 processor faces"),
            "{text}"
        );
        assert!(
            !text.contains("Warning"),
            "8 % is not above the warning limit: {text}"
        );
        // The case itself is untouched: the preview ran on a scratch copy.
        assert!(!case.join("processor0").exists());

        let skewed = run_control::decomposition_preview::DecompositionPreview {
            stats: run_control::decomposition_preview::DecompositionStats {
                processors: [150u64, 50]
                    .iter()
                    .map(|c| run_control::decomposition_preview::ProcessorStats {
                        cells: *c,
                        processor_faces: 10,
                        neighbours: 1,
                    })
                    .collect(),
            },
            independent_imbalance_percent: None,
            reported_imbalance_percent: None,
        };
        let lines = preview_lines(&skewed);
        assert!(lines[1].starts_with("Warning: the busiest processor has 50.0 % more cells"));
        let _ = std::fs::remove_dir_all(&case);
    }

    /// RUN-06: a case that was already decomposed shows its processor folders' balance when it
    /// is opened.
    #[test]
    fn test_run_06_existing_processor_folders_are_shown_on_open() {
        let case = unique_dir("run06-open");
        for (n, cells) in [100u64, 100].iter().enumerate() {
            let mesh = case.join(format!("processor{n}/constant/polyMesh"));
            std::fs::create_dir_all(&mesh).unwrap();
            std::fs::write(mesh.join("owner"), format!("note \"nCells:{cells}\";\n")).unwrap();
            std::fs::write(mesh.join("boundary"), "0\n(\n)\n").unwrap();
        }
        let mut screen = RunMonitoring::default();
        screen.load_decomposition_for(&case);
        assert!(matches!(
            &screen.decomposition_preview,
            DecompositionPreviewState::Ready { lines, source }
                if lines[0].contains("2 processors, 200 cells, load imbalance 0.00 %")
                    && source.contains("processor folders")
        ));
        let _ = std::fs::remove_dir_all(&case);
    }

    #[test]
    fn test_run_11_wall_time_limit_stops_the_run_and_says_why() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        assert_eq!(screen.wall_time_limit(), None, "empty: no limit");
        screen.wall_time_text = "0.001".into();
        assert_eq!(
            screen.wall_time_limit(),
            Some(std::time::Duration::from_millis(60))
        );
        let dir = unique_dir("run11-wall");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        let backend = StubBackend::new()
            .with_keeps_running()
            .with_write_now_final_time("12");
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-12-13T10:00:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        for _ in 0..3000 {
            screen.poll();
            if screen.history.records[0].status == RunStatusRecord::Stopped {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(screen.history.records[0].status, RunStatusRecord::Stopped);
        let message = screen.run_message.as_ref().unwrap().display_text();
        assert!(
            message.starts_with(
                "The run reached its wall-time limit of 0 s and was stopped with a final write."
            ),
            "{message}"
        );
        assert!(dir.join("12").is_dir(), "final write made");
        assert!(wall_time_problem("ninety")
            .unwrap()
            .starts_with("Enter the minutes"));
        assert_eq!(wall_time_problem(" "), None);
        screen.wall_time_text = "-5".into();
        assert_eq!(screen.wall_time_limit(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-13: the guard is on by default; a run that blows up is stopped by it, the screen
    /// says why and that the last good time is kept, and the run is recorded Stopped. An
    /// invalid limit is named next to its field and the default is used meanwhile; off means
    /// no guard.
    #[test]
    fn test_run_13_guard_stops_a_diverging_run_and_says_why() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        assert_eq!(
            screen.divergence_guard(),
            Some(run_control::divergence::DivergenceGuard::default())
        );
        let dir = unique_dir("run13-guard");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "startFrom startTime;\n").unwrap();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::write(dir.join("0/U"), "internalField uniform (1 0 0);\n").unwrap();
        let line = |i: u32, r: &str| {
            vec![
                format!("Time = {i}"),
                format!(
                    "smoothSolver:  Solving for Ux, Initial residual = {r}, Final residual = {r}, No Iterations 2"
                ),
            ]
        };
        let backend = StubBackend::new()
            .with_output_per_poll(vec![line(1, "0.5"), line(2, "4e3"), line(3, "nan")])
            .with_keeps_running();
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-12-13T09:00:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        for _ in 0..2000 {
            screen.poll();
            if !screen.is_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(screen.history.records[0].status, RunStatusRecord::Stopped);
        let message = screen.run_message.as_ref().unwrap().display_text();
        assert!(
            message.starts_with(
                "Stopped by the divergence guard: the Ux initial residual reached 4.000e3"
            ),
            "{message}"
        );
        assert!(
            message.contains("resumes from time 0, the last good one."),
            "{message}"
        );
        assert!(message.contains("Resume"), "{message}");

        screen.divergence_limit_text = "-1".into();
        assert!(divergence_limit_problem("-1")
            .unwrap()
            .starts_with("Enter a positive number"));
        assert_eq!(divergence_limit_problem("100"), None);
        assert_eq!(
            screen.divergence_guard().map(|g| g.residual_limit),
            Some(run_control::divergence::DEFAULT_RESIDUAL_LIMIT)
        );
        screen.divergence_limit_text = "100".into();
        assert_eq!(
            screen.divergence_guard().map(|g| g.residual_limit),
            Some(100.0)
        );
        screen.divergence_guard_enabled = false;
        assert_eq!(screen.divergence_guard(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// UX Baseline "Forms": Apply with an invalid window names the problem next to the Window
    /// field (not the Tolerance one) and moves focus there.
    #[test]
    fn test_invalid_convergence_window_is_shown_next_to_its_field_with_focus() {
        let mut screen = RunMonitoring {
            convergence_enabled: true,
            convergence_window: "ten".to_string(),
            ..RunMonitoring::default()
        };
        screen.submit_convergence_criterion();
        assert_eq!(
            screen.convergence_error,
            Some((
                ConvergenceField::Window,
                "Enter a valid iteration window (a whole number such as 100).".to_string()
            ))
        );

        let ctx = egui::Context::default();
        let mut painted = Vec::new();
        for _ in 0..2 {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    screen.render_run_settings(ui);
                });
            });
            painted = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos.y)),
                    _ => None,
                })
                .collect();
        }
        let y_of = |text: &str| {
            painted
                .iter()
                .find(|(t, _)| t == text)
                .unwrap_or_else(|| panic!("{text:?} not painted: {painted:?}"))
                .1
        };
        let error_y = y_of("Enter a valid iteration window (a whole number such as 100).");
        assert!(
            (error_y - y_of("Window (iterations)")).abs() < 4.0,
            "beside its field"
        );
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(convergence_field_id(ConvergenceField::Window))
        );

        // Fixed and applied again: the error is gone and the criterion is set.
        screen.convergence_window = "100".to_string();
        screen.submit_convergence_criterion();
        assert!(screen.convergence_error.is_none());
        assert_eq!(screen.convergence_criterion.map(|c| c.window), Some(100));
    }

    /// TOR-04-RGQuJRC: the literal example the TOR names — on a machine the test tells it has 8
    /// physical cores, the core-count field defaults to 7.
    #[test]
    fn test_default_core_count_field_is_physical_cores_minus_one() {
        let screen = RunMonitoring {
            cores: CoreCountField::from_detection(Ok(8)),
            ..RunMonitoring::default()
        };
        assert_eq!(screen.cores.value, Some(7));
        assert_eq!(screen.cores.text, "7");
    }

    /// TOR-04-RGQuJRC: no detected core count means no run — refused with the fix named, and no
    /// solver process is started.
    #[test]
    fn test_run_refused_without_core_count() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::from_detection(Err("test".to_string())),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("no-cores");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new();
        let started = backend.observations();
        screen.begin_run(
            &dir,
            dir.join("h.runs.json"),
            "t".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        assert_eq!(screen.state, ScreenState::Error);
        assert!(screen
            .error
            .unwrap()
            .display_text()
            .contains("Enter a core count"));
        assert!(started.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-RGQuJRC: a core count above 1 decomposes the case before the solver starts, and
    /// the final time directory is reconstructed at the case root once the run ends.
    #[test]
    fn test_begin_run_with_core_count_decomposes_and_reconstructs() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(4),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("parallel");
        std::fs::create_dir_all(&dir).unwrap();
        let history_path = dir.join("test.runs.json");

        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(4, "1000");
        screen.begin_run(
            &dir,
            history_path,
            "2026-11-17T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        for i in 0..4 {
            assert!(dir.join(format!("processor{i}")).exists());
        }

        // Decomposing -> Solving -> Reconstructing -> done.
        for _ in 0..3 {
            screen.poll();
        }
        assert!(dir.join("1000").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-05: the chosen decomposition method is what the parallel run's decomposeParDict
    /// names, and a later screen reading the same case shows it again.
    #[test]
    fn test_run_05_parallel_run_uses_the_chosen_decomposition_method() {
        use case_writer::dict_writer::DecompositionMethod;
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(4),
            decomposition: DecompositionMethod::Hierarchical,
            ..RunMonitoring::default()
        };
        let dir = unique_dir("decomposition-method");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_exit_code(0)
            .with_simulated_decomposition(4, "1000");
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-17T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        let text = std::fs::read_to_string(dir.join("system/decomposeParDict")).unwrap();
        assert!(text.contains("numberOfSubdomains 4;"), "{text}");
        assert!(text.contains("method          hierarchical;"), "{text}");
        assert!(text.contains("(2 2 1)"), "{text}");

        let mut reopened = RunMonitoring::default();
        reopened.load_decomposition_for(&dir);
        assert_eq!(reopened.decomposition, DecompositionMethod::Hierarchical);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #84 / UX Baseline "Progress feedback": a parallel run names its decompose and
    /// reconstruct stages in the status line (not a bare "Running"), and Stop cancels the run
    /// while it reconstructs.
    #[test]
    fn test_parallel_run_names_its_reconstruct_stage_and_stop_cancels_it() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(2),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("reconstruct-stage");
        std::fs::create_dir_all(&dir).unwrap();
        let backend = StubBackend::new()
            .with_delay_polls(3)
            .with_simulated_decomposition(2, "1000");
        screen.begin_run(
            &dir,
            dir.join("test.runs.json"),
            "2026-11-22T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        assert_eq!(screen.status_text(), "Status: Decomposing the case…");
        let mut polls = 0;
        while screen.stage_text() != Some("Reconstructing the final time") {
            screen.poll();
            polls += 1;
            assert!(polls < 50, "never reached the reconstruct stage");
        }
        assert_eq!(
            screen.status_text(),
            "Status: Reconstructing the final time…"
        );
        assert!(screen.is_running());
        screen.stop();
        assert_eq!(screen.status_text(), "Status: Stopping the solver…");
        screen.poll();
        assert_eq!(screen.run_status(), Some(RunStatus::Stopped));
        assert_eq!(screen.stage_text(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-vLvHbD1: a Cd convergence criterion of 0.1% over 100 iterations marks the run
    /// "Converged — Cd" and stops the backend.
    #[test]
    fn test_monitored_convergence_marks_converged_with_criterion_name() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        screen.convergence_enabled = true;
        screen.convergence_quantity = MonitoredQuantity::Cd;
        screen.convergence_tolerance_percent = "0.1".to_string();
        screen.convergence_window = "100".to_string();
        screen.apply_convergence_criterion().expect("should apply");

        let dir = unique_dir("monitored");
        let post = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&post).unwrap();
        let mut text = String::from("# Time Cm Cd Cl\n");
        for t in 1..=100 {
            let cd = if t == 100 { 1.0005 } else { 1.0 };
            text.push_str(&format!("{t} 0.0 {cd} 0.0\n"));
        }
        std::fs::write(post.join("forceCoeffs.dat"), text).unwrap();

        let history_path = dir.join("test.runs.json");
        let backend = StubBackend::new().with_delay_polls(1_000_000);
        screen.begin_run(
            &dir,
            history_path,
            "2026-11-17T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );

        // No controlDict, so no final write can be requested: the solver is stopped instead
        // (issue #101: Converged once it has ended).
        let mut event = screen.poll();
        for _ in 0..3 {
            if event == RunMonitoringEvent::Converged {
                break;
            }
            event = screen.poll();
        }
        assert_eq!(event, RunMonitoringEvent::Converged);
        assert_eq!(screen.converged_criterion_name(), Some("Cd".to_string()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-PAzJ5Rl: the last plotted Cl/Cd/Cm values equal the last row of the forceCoeffs
    /// output file once the run ends.
    #[test]
    fn test_force_coeffs_last_sample_matches_last_file_row_at_run_end() {
        let mut screen = RunMonitoring {
            cores: CoreCountField::fixed(1),
            ..RunMonitoring::default()
        };
        let dir = unique_dir("force-coeffs-ui");
        let post = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&post).unwrap();
        std::fs::write(
            post.join("forceCoeffs.dat"),
            "# Time Cm Cd Cl\n1 0.01 0.02 0.03\n2 0.012 0.019 0.031\n",
        )
        .unwrap();

        let history_path = dir.join("test.runs.json");
        let backend = StubBackend::new().with_exit_code(0);
        screen.begin_run(
            &dir,
            history_path,
            "2026-11-17T09:14:00Z".to_string(),
            &test_install(),
            || Box::new(backend),
        );
        screen.poll();

        let last = screen
            .force_coeff_samples()
            .last()
            .expect("should have a last sample");
        assert_eq!(last.iteration, 2);
        assert_eq!(last.cl, 0.031);
        assert_eq!(last.cd, 0.019);
        assert_eq!(last.cm, 0.012);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An invalid convergence editor field is rejected rather than silently applied.
    #[test]
    fn test_apply_convergence_criterion_rejects_invalid_tolerance() {
        let mut screen = RunMonitoring {
            convergence_enabled: true,
            convergence_tolerance_percent: "not a number".to_string(),
            ..RunMonitoring::default()
        };
        assert!(screen.apply_convergence_criterion().is_err());
        assert!(screen.convergence_criterion.is_none());
    }
}

/// Issue #98: only an installation refusal is cleared; a solver failure stays on screen.
#[cfg(test)]
mod refusal_tests {
    use super::*;

    #[test]
    fn test_issue_98_run_refusal_clears_but_a_solver_failure_stays() {
        let mut screen = RunMonitoring::default();
        screen.show_refusal(ErrorBanner::open_settings(
            "No OpenFOAM installation was found in WSL2.",
            "Open Settings > OpenFOAM to add one.",
        ));
        assert!(screen.clear_refusal());
        assert_eq!(screen.state, ScreenState::Empty);
        assert!(screen.error.is_none());

        let crash = ErrorBanner::solver_crashed("simpleFoam", 1);
        screen.error = Some(crash.clone());
        screen.state = ScreenState::Error;
        assert!(!screen.clear_refusal());
        assert_eq!(screen.state, ScreenState::Error);
        assert_eq!(screen.error, Some(crash));
    }
}

#[cfg(test)]
mod value_state_tests {
    use super::*;
    use run_control::residual::{ResidualSample, ResidualTargets};
    use run_control::value_state::ValueState;

    fn log(f: impl Fn(u32) -> (f64, f64)) -> Vec<ResidualSample> {
        (1..=150)
            .map(|i| {
                let (p, ux) = f(i);
                ResidualSample {
                    iteration: i,
                    fields: [("p".to_string(), p), ("Ux".to_string(), ux)].into(),
                    ..Default::default()
                }
            })
            .collect()
    }

    fn fields() -> std::collections::BTreeSet<String> {
        ["p".to_string(), "Ux".to_string()].into()
    }

    /// Q3 (full-app test): in a transient run, a residual that climbs but stays under 1 is
    /// not converged, not diverging; one that climbs past 1 is still diverging.
    #[test]
    fn a_transient_climb_under_one_is_not_diverging() {
        let row = |latest: f64| ValueStateRow {
            name: "p".into(),
            latest: Some(latest),
            criterion: None,
            is_coefficient: false,
            state: ValueState::Diverging,
            error: None,
        };
        let mut rows = vec![row(0.4), row(3.0)];
        transient_value_states(&mut rows);
        assert_eq!(rows[0].state, ValueState::NotConverged);
        assert_eq!(rows[1].state, ValueState::Diverging);
    }

    /// MON-08 — Given a scripted converging log and the case's targets, Then p shows Not
    /// converged up to the iteration before it reaches its target and Converged in that same
    /// iteration; a typed target replaces the case's, and a typed criterion that is not a
    /// number is reported (the value falls back to its default).
    #[test]
    fn test_mon_08_rows_show_converged_in_the_iteration_the_target_is_reached() {
        let samples = log(|i| (0.9f64.powi(i as i32), 0.5 * 0.9f64.powi(i as i32)));
        let targets = ResidualTargets::default();
        let first = samples
            .iter()
            .position(|s| s.fields["p"] <= targets.p)
            .unwrap();
        let none = Default::default();
        for i in 0..samples.len() {
            let rows = value_state_rows(&samples[..=i], &fields(), &[], &none, None, &targets);
            let p = rows.iter().find(|r| r.name == "p").unwrap();
            assert_eq!(p.criterion, Some(targets.p));
            let want = if i >= first {
                ValueState::Converged
            } else {
                ValueState::NotConverged
            };
            assert_eq!(p.state, want, "iteration {}", i + 1);
        }
        let typed: std::collections::BTreeMap<_, _> = [
            ("p".to_string(), "1e-12".to_string()),
            ("Ux".to_string(), "abc".to_string()),
        ]
        .into();
        let rows = value_state_rows(&samples, &fields(), &[], &typed, None, &targets);
        assert_eq!(rows[0].name, "Ux");
        assert!(rows[0]
            .error
            .as_deref()
            .unwrap()
            .contains("'abc' is not a number"));
        assert_eq!(rows[0].criterion, Some(targets.u));
        assert_eq!(rows[1].criterion, Some(1e-12));
        assert_eq!(rows[1].state, ValueState::NotConverged);
    }

    /// MON-08 — Given a scripted log whose residuals grow by 10 % per iteration after 100
    /// falling ones, Then the rows show Diverging within 20 iterations of the growth starting;
    /// a coefficient row follows the monitored criterion.
    #[test]
    fn test_mon_08_rows_show_diverging_within_20_iterations() {
        let at = |i: u32| {
            if i <= 100 {
                0.97f64.powi(i as i32)
            } else {
                0.97f64.powi(100) * 1.1f64.powi((i - 100) as i32)
            }
        };
        let samples = log(|i| (at(i), at(i)));
        let none = Default::default();
        let t = ResidualTargets::default();
        let flagged = (100..samples.len())
            .find(|&i| {
                value_state_rows(&samples[..=i], &fields(), &[], &none, None, &t)
                    .iter()
                    .all(|r| r.state == ValueState::Diverging)
            })
            .unwrap();
        assert!(
            flagged + 1 - 100 <= 20,
            "after {} iterations",
            flagged + 1 - 100
        );
        let coeffs: Vec<_> = (1..=120)
            .map(|i| run_control::force_coeffs::ForceCoeffSample {
                iteration: i,
                time: i as f64,
                cl: 0.4,
                cd: 0.02 + 1e-3 / i as f64,
                cm: -0.05,
            })
            .collect();
        let monitored = Some(ConvergenceCriterion {
            quantity: run_control::force_coeffs::MonitoredQuantity::Cl,
            tolerance_percent: 0.1,
            window: 100,
        });
        let rows = value_state_rows(&[], &Default::default(), &coeffs, &none, monitored, &t);
        let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Cl", "Cd", "Cm"]);
        assert_eq!(rows[0].state, ValueState::Converged);
        assert_eq!(
            rows[1].state,
            ValueState::NotConverged,
            "Cd has no criterion"
        );
    }
}

#[cfg(test)]
mod full_app_test_oddities {
    use super::*;

    fn record(id: &str, at: &str, status: RunStatusRecord, source: RunSource) -> RunRecord {
        RunRecord {
            inputs: None,
            id: id.to_string(),
            started_at: at.to_string(),
            status,
            source,
            log_path: None,
            locked: false,
            case_dir: None,
            final_iteration: Some(40),
            solver_process: None,
            summary: Default::default(),
        }
    }

    fn write(path: &std::path::Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Item 2: a chtMultiRegionSimpleFoam case's top-level fvSchemes has an empty ddtSchemes;
    /// its regions say steadyState, so it is steady. A region naming Euler makes it transient.
    #[test]
    fn a_multi_region_case_is_judged_by_its_regions_schemes() {
        let dir = std::env::temp_dir().join(format!("orion-cht-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(
            &dir.join("system/fvSchemes"),
            "ddtSchemes {}\ngradSchemes {}\n",
        );
        write(
            &dir.join("system/fluid/fvSchemes"),
            "ddtSchemes { default steadyState; }\n",
        );
        write(
            &dir.join("system/solid/fvSchemes"),
            "ddtSchemes { default steadyState; }\n",
        );
        assert!(!is_transient_case(&dir));
        write(
            &dir.join("system/solid/fvSchemes"),
            "ddtSchemes { default Euler; }\n",
        );
        assert!(is_transient_case(&dir));
        // A single-region case is read as before.
        write(
            &dir.join("system/fvSchemes"),
            "ddtSchemes { default steadyState; }\n",
        );
        assert!(!is_transient_case(&dir));
        write(
            &dir.join("system/fvSchemes"),
            "ddtSchemes\n{\n    default Euler;\n}\n",
        );
        assert!(is_transient_case(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Item 1: rhoCentralFoam's residuals are all 0 (explicit solver): there is nothing for a
    /// log-scale plot, so the screen says so. Any residual above 0 is plotted.
    #[test]
    fn an_explicit_solver_reports_no_residuals() {
        let sample = |rho: f64| run_control::residual::ResidualSample {
            iteration: 1,
            fields: [("rho".to_string(), rho), ("rhoUx".to_string(), 0.0)].into(),
            final_fields: [("rho".to_string(), 0.0)].into(),
        };
        assert!(!reports_no_residuals(&[]));
        assert!(reports_no_residuals(&[sample(0.0), sample(0.0)]));
        assert!(!reports_no_residuals(&[sample(0.0), sample(1e-6)]));
    }

    /// Item 4: after a Run queue (study) ran cases, the project's own case never run here reads
    /// what the queue did, not "not started"; the project's own run still wins when there is one.
    #[test]
    fn a_finished_queue_run_is_the_shown_status_when_the_case_was_not_run_here() {
        let mut screen = RunMonitoring::default();
        assert_eq!(screen.shown_run_status(), None);
        screen.history.push(record(
            "queue-case-001",
            "2027-01-02T04:36:47Z",
            RunStatusRecord::Finished,
            RunSource::Headless("Run queue".into()),
        ));
        assert_eq!(screen.shown_run_status(), Some(RunStatus::Finished));
        let text = screen.last_run_text().expect("a line");
        assert!(
            text.contains("Run queue") && text.contains("finished (not converged)"),
            "{text}"
        );
        screen.history.push(record(
            "run-1",
            "2027-01-02T04:30:00Z",
            RunStatusRecord::Converged,
            RunSource::Interactive,
        ));
        assert_eq!(screen.shown_run_status(), Some(RunStatus::Converged));
        assert!(screen
            .last_run_text()
            .unwrap()
            .starts_with("Last run: converged"));
    }
}
