//! NUM-08 / NUM-10: a comparison study over one categorical setting of a written case — the
//! discretization scheme (first-order, second-order, limited) or the turbulence model.
//!
//! One case folder is made per option from the base case (mesh included): the base case's Case
//! Setup is changed in that one setting and written again with `case_writer::dict_writer::
//! write_case`, so the schemes are the Case Setup presets (PHY-18) and a model's extra fields
//! (`0/omega`, `0/nuTilda`, …) are the ones the Case Setup writer writes. Each case records its
//! option in `study_case.json` (so Study results reads the folder like any study). After the
//! runs the final force coefficients are tabulated with their spread (max - min, and that as a
//! percent of the mean) and plotted, one chart per coefficient.

use crate::study_results::{StudyResults, UNQUANTIFIED};
use case_writer::units::LengthUnit;
use case_writer::wizard_state::{SchemePreset, TurbulenceModel, WizardState};
use post_processing::pdf_chart::{Chart, ChartSeries};
use std::path::{Path, PathBuf};

/// The file the comparison table is written to, in the study folder.
pub const TABLE_FILE: &str = "comparison-table.csv";
/// The file the comparison plot (the table and one chart per coefficient) is written to.
pub const PLOT_FILE: &str = "comparison-plot.pdf";
/// The record key naming the compared setting (`scheme` or `turbulence_model`).
pub const SETTING_KEY: &str = "setting";
/// The record key naming the option the case was made with.
pub const OPTION_KEY: &str = "option";

/// The setting a comparison varies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareKind {
    /// NUM-08: first-order, second-order and limited convection schemes.
    Schemes,
    /// NUM-10: the RANS turbulence model.
    Turbulence,
}

impl CompareKind {
    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "schemes" | "scheme" => Some(Self::Schemes),
            "turbulence" | "turbulence-model" => Some(Self::Turbulence),
            _ => None,
        }
    }

    /// The study folder's name stem and the record's setting name.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Schemes => "scheme",
            Self::Turbulence => "turbulence_model",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Schemes => ui_text::tr!("compare_study.discretization_scheme_comparison"),
            Self::Turbulence => ui_text::tr!("compare_study.turbulence_model_sensitivity"),
        }
    }

    /// The options, each with the label shown in the table and the setup change that makes it.
    pub fn options(self) -> Vec<CompareOption> {
        match self {
            Self::Schemes => [
                (
                    SchemePreset::Robust,
                    ui_text::tr!("compare_study.first_order_upwind"),
                ),
                (
                    SchemePreset::Balanced,
                    ui_text::tr!("compare_study.second_order_linearupwind"),
                ),
                (
                    SchemePreset::Accurate,
                    ui_text::tr!("compare_study.limited_limitedlinear"),
                ),
            ]
            .into_iter()
            .map(|(preset, label)| CompareOption {
                key: preset.label().to_string(),
                label: label.to_string(),
                change: Change::Scheme(preset),
            })
            .collect(),
            Self::Turbulence => TurbulenceModel::ALL
                .into_iter()
                .map(|model| CompareOption {
                    key: model.name().to_string(),
                    label: model.name().to_string(),
                    change: Change::Model(model),
                })
                .collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Scheme(SchemePreset),
    Model(TurbulenceModel),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompareOption {
    pub key: String,
    pub label: String,
    pub change: Change,
}

impl CompareOption {
    /// `base` with this option's one setting changed.
    pub fn apply(&self, base: &WizardState) -> WizardState {
        let mut state = base.clone();
        match self.change {
            Change::Scheme(preset) => state.schemes.apply_preset(preset, state.family()),
            Change::Model(model) => state.schemes.turbulence_model = model,
        }
        state
    }
}

/// One made case.
#[derive(Clone, Debug)]
pub struct MadeCase {
    pub dir: PathBuf,
    pub folder: String,
    pub option: CompareOption,
}

/// The next free `compare-<setting>-<n>.study` folder beside `base_case`.
pub fn next_study_folder(base_case: &Path, kind: CompareKind) -> PathBuf {
    let parent = base_case.parent().unwrap_or(Path::new("."));
    (1..)
        .map(|n| parent.join(format!("compare-{}-{n}.study", kind.setting())))
        .find(|p| !p.exists())
        .expect("an unused folder name")
}

/// Makes one case per option in `study_dir` from `base_case` (mesh kept), each written from
/// `setup` with the option applied. The error names the problem and the next action.
pub fn prepare(
    base_case: &Path,
    setup: &WizardState,
    unit: Option<LengthUnit>,
    kind: CompareKind,
    study_dir: &Path,
) -> Result<Vec<MadeCase>, String> {
    if !base_case.join("system/controlDict").is_file() {
        return Err(ui_text::tr!("compare_study.the_case_has_no_system_controldict").to_string());
    }
    if !base_case.join("constant/polyMesh").is_dir() {
        return Err(ui_text::tr!("compare_study.the_case_has_no_mesh_in").to_string());
    }
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    let mut made = Vec::new();
    for (i, option) in kind.options().into_iter().enumerate() {
        let folder = format!("case-{:03}", i + 1);
        let dir = study_dir.join(&folder);
        numerical_trust::study::copy_case(base_case, &dir, true, &cancelled).map_err(|e| {
            ui_text::tr!(
                "compare_study.could_not_copy_the_case_for",
                folder = folder,
                e = e
            )
        })?;
        let state = option.apply(setup);
        case_writer::dict_writer::write_case(&dir, &state, unit).map_err(|errors| {
            ui_text::tr!(
                "compare_study.case_setup_does_not_write_for",
                label = option.label,
                value = errors
                    .iter()
                    .map(|e| e.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        })?;
        let record = serde_json::json!({
            "case": i + 1,
            "folder": folder,
            "label": format!("{} = {}", kind.setting(), option.label),
            "parameters": { kind.setting(): (i + 1) as f64 },
            SETTING_KEY: kind.setting(),
            OPTION_KEY: option.label,
        });
        std::fs::write(dir.join(crate::study_run::CASE_RECORD), record.to_string()).map_err(
            |e| {
                ui_text::tr!(
                    "compare_study.could_not_write_the_record_of",
                    folder = folder,
                    e = e
                )
            },
        )?;
        made.push(MadeCase {
            dir,
            folder,
            option,
        });
    }
    Ok(made)
}

/// The coefficient columns the table shows: the force and moment coefficients, in file order.
fn shown_coefficients(results: &StudyResults) -> Vec<String> {
    let main: Vec<String> = results
        .coefficient_names
        .iter()
        .filter(|n| matches!(n.as_str(), "Cd" | "Cl" | "Cm" | "CmPitch" | "Cs"))
        .cloned()
        .collect();
    if main.is_empty() {
        results.coefficient_names.clone()
    } else {
        main
    }
}

/// One coefficient's spread over the cases that have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spread {
    pub coefficient: String,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    /// `max - min`.
    pub range: f64,
    /// `range` as a percent of the magnitude of the mean (`None` when the mean is 0).
    pub percent_of_mean: Option<f64>,
}

/// The spread of `values` (`None` for no values).
pub fn spread(coefficient: &str, values: &[f64]) -> Option<Spread> {
    if values.is_empty() {
        return None;
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let range = max - min;
    Some(Spread {
        coefficient: coefficient.to_string(),
        min,
        max,
        mean,
        range,
        percent_of_mean: (mean != 0.0).then(|| range / mean.abs() * 100.0),
    })
}

/// The comparison of a read study: the coefficients shown and each one's spread.
pub fn spreads(results: &StudyResults) -> Vec<Spread> {
    shown_coefficients(results)
        .iter()
        .filter_map(|name| {
            let values: Vec<f64> = results
                .cases
                .iter()
                .filter_map(|c| c.outcome.as_ref().ok()?.get(name))
                .collect();
            spread(name, &values)
        })
        .collect()
}

fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn number(v: f64) -> String {
    format!("{v:.6e}")
}

/// The comparison table as CSV: a row per case (`case,option,<coefficients>`, the values as the
/// solver wrote them), then the `max-min` and `percent-of-mean` rows. A case without results
/// reads `no results`. NUM-08 / NUM-10: the spread of the results is shown as this table.
pub fn table_csv(results: &StudyResults, kind: CompareKind) -> String {
    let names = shown_coefficients(results);
    let mut out = format!("case,{}", kind.setting());
    for n in &names {
        out.push(',');
        out.push_str(&csv_cell(n));
    }
    out.push('\n');
    for case in &results.cases {
        let option = case
            .label
            .split_once(" = ")
            .map_or(case.label.as_str(), |(_, o)| o);
        out.push_str(&format!("{},{}", case.folder, csv_cell(option)));
        for n in &names {
            out.push(',');
            match &case.outcome {
                Ok(c) => out.push_str(c.text(n).unwrap_or(UNQUANTIFIED)),
                // not-ui-text: CSV cell
                Err(_) => out.push_str("no results"),
            }
        }
        out.push('\n');
    }
    let all = spreads(results);
    let row = |label: &str, f: &dyn Fn(&Spread) -> String| {
        let mut line = format!("{label},");
        for n in &names {
            line.push(',');
            if let Some(s) = all.iter().find(|s| &s.coefficient == n) {
                line.push_str(&f(s));
            }
        }
        line.push('\n');
        line
    };
    out.push_str(&row("max-min", &|s| number(s.range)));
    out.push_str(&row("percent-of-mean", &|s| {
        s.percent_of_mean
            .map_or("n/a".to_string(), |p| format!("{p:.4}"))
    }));
    out
}

/// One chart per coefficient: each option is a short bar at its number (1, 2, 3 …), named in
/// the legend.
pub fn charts(results: &StudyResults, kind: CompareKind) -> Vec<Chart> {
    shown_coefficients(results)
        .iter()
        .map(|name| Chart {
            title: ui_text::tr!(
                "compare_study.by",
                name = name,
                replace = kind.setting().replace('_', " ")
            ),
            x_label: ui_text::tr!(
                "compare_study.option_number",
                replace = kind.setting().replace('_', " ")
            ),
            y_label: name.clone(),
            log_y: false,
            series: results
                .cases
                .iter()
                .enumerate()
                .filter_map(|(i, case)| {
                    let v = case.outcome.as_ref().ok()?.get(name)?;
                    let x = (i + 1) as f64;
                    Some(ChartSeries {
                        name: case
                            .label
                            .split_once(" = ")
                            .map_or(case.label.clone(), |(_, o)| o.to_string()),
                        points: vec![[x - 0.25, v], [x + 0.25, v]],
                    })
                })
                .collect(),
        })
        .collect()
}

/// Reads the finished study in `study_dir` and writes `TABLE_FILE` and `PLOT_FILE` there;
/// returns the results and the table text. The error names the problem and the next action.
pub fn write_outputs(
    study_dir: &Path,
    kind: CompareKind,
) -> Result<(StudyResults, String), String> {
    let results = crate::study_results::read_study(study_dir)?;
    if let Some(bad) = results.cases.iter().find(|c| c.outcome.is_err()) {
        return Err(ui_text::tr!(
            "compare_study.has_no_coefficients_fix_that_case",
            folder = bad.folder,
            err = bad.outcome.as_ref().err().cloned().unwrap_or_default()
        ));
    }
    let table = table_csv(&results, kind);
    std::fs::write(study_dir.join(TABLE_FILE), &table).map_err(|e| {
        ui_text::tr!(
            "compare_study.could_not_write_check_the_folder",
            TABLE_FILE = TABLE_FILE,
            e = e
        )
    })?;
    let text = format!("{}\n\n{}", kind.title(), table.replace(',', "  "));
    let pdf = post_processing::pdf::report_pdf(kind.title(), &text, &charts(&results, kind));
    std::fs::write(study_dir.join(PLOT_FILE), pdf).map_err(|e| {
        ui_text::tr!(
            "compare_study.could_not_write_check_the_folder_2",
            PLOT_FILE = PLOT_FILE,
            e = e
        )
    })?;
    Ok((results, table))
}

/// Runs the made cases through the run queue (the cases hold the base mesh, so nothing is
/// meshed), `parallel` at once. The error names the first case that did not finish.
pub fn run(
    made: &[MadeCase],
    installation: &wsl2_bridge::OpenFoamInstallation,
    parallel: usize,
    timeout: std::time::Duration,
) -> Result<(), String> {
    use run_control::queue::{QueueState, RunQueue};
    use run_control::sweep::{PreSolve, SweepControl};
    use std::sync::Arc;
    let queue = RunQueue::new();
    for m in made {
        queue.add_with_name(m.dir.clone(), m.folder.clone());
    }
    let bridge_installation = installation.clone();
    let pre_solve: PreSolve = Arc::new(|case_dir, installation, backend, stop| {
        crate::cli::headless_mesh(case_dir, installation, backend, 1, stop)
    });
    let started = queue.start_parallel(
        installation.clone(),
        Arc::new(move || {
            Box::new(wsl2_bridge::Wsl2Bridge::for_installation(
                &bridge_installation,
            )) as Box<dyn wsl2_bridge::Backend + Send>
        }),
        pre_solve,
        Arc::new(|| {}),
        SweepControl::default(),
        parallel,
    );
    if !started {
        return Err(ui_text::tr!("compare_study.the_run_queue_is_busy_wait").into());
    }
    if !queue.wait_idle(timeout) {
        return Err(ui_text::tr!("compare_study.the_runs_did_not_finish_in").into());
    }
    for e in queue.entries() {
        if !matches!(e.state, QueueState::Converged | QueueState::Finished) {
            return Err(ui_text::tr!(
                "compare_study.did_not_finish_open_its_run",
                e = e.name,
                state = format!("{:?}", e.state)
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study_results::{CaseResult, Coefficients};
    use std::collections::BTreeMap;

    fn results(rows: &[(&str, &[(&str, f64)])]) -> StudyResults {
        let mut r = StudyResults::default();
        for (i, (label, values)) in rows.iter().enumerate() {
            for (n, _) in values.iter() {
                if !r.coefficient_names.contains(&n.to_string()) {
                    r.coefficient_names.push(n.to_string());
                }
            }
            r.cases.push(CaseResult {
                folder: format!("case-{:03}", i + 1),
                label: format!("scheme = {label}"),
                parameters: BTreeMap::new(),
                outcome: Ok(Coefficients {
                    file_name: "coefficient.dat".into(),
                    time: "100".into(),
                    values: values
                        .iter()
                        .map(|(n, v)| (n.to_string(), format!("{v}"), *v))
                        .collect(),
                }),
                case_setup: None,
            });
        }
        r
    }

    #[test]
    fn test_num_08_spread_equals_hand_calculation() {
        // Cd 0.30, 0.27, 0.27: range 0.03, mean 0.28, percent 0.03 / 0.28 * 100 = 10.714...
        let s = spread("Cd", &[0.30, 0.27, 0.27]).unwrap();
        assert!((s.range - 0.03).abs() < 1e-12);
        assert!((s.mean - 0.28).abs() < 1e-12);
        assert!((s.percent_of_mean.unwrap() - 10.714285714).abs() < 1e-6);
        assert_eq!(spread("Cl", &[0.0, 0.0]).unwrap().percent_of_mean, None);
        assert_eq!(spread("Cl", &[]), None);
    }

    #[test]
    fn test_num_08_table_has_a_row_per_case_and_the_spread_rows() {
        let r = results(&[
            ("a", &[("Cd", 0.30), ("Cl", 1.0)]),
            ("b", &[("Cd", 0.27), ("Cl", 1.1)]),
            ("c", &[("Cd", 0.27), ("Cl", 0.9)]),
        ]);
        let csv = table_csv(&r, CompareKind::Schemes);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "case,scheme,Cd,Cl");
        assert_eq!(lines[1], "case-001,a,0.3,1");
        assert_eq!(lines.len(), 6);
        assert!(lines[4].starts_with("max-min,,3.0000"), "{}", lines[4]);
        assert!(
            lines[5].starts_with("percent-of-mean,,10.7143"),
            "{}",
            lines[5]
        );
        // One chart per coefficient, one series per case.
        let c = charts(&r, CompareKind::Schemes);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|c| c.series.len() == 3));
    }

    #[test]
    fn test_num_08_num_10_options_are_three_each() {
        assert_eq!(CompareKind::Schemes.options().len(), 3);
        assert_eq!(CompareKind::Turbulence.options().len(), 3);
        assert_eq!(CompareKind::parse("schemes"), Some(CompareKind::Schemes));
        assert_eq!(CompareKind::parse("nope"), None);
    }

    #[test]
    fn test_num_08_num_10_option_changes_only_its_setting() {
        let base = WizardState::default();
        for o in CompareKind::Schemes.options() {
            let s = o.apply(&base);
            assert_eq!(s.schemes.turbulence_model, base.schemes.turbulence_model);
        }
        let divs: Vec<String> = CompareKind::Schemes
            .options()
            .iter()
            .map(|o| o.apply(&base).schemes.div_scheme)
            .collect();
        assert_eq!(divs.len(), 3);
        assert!(divs[0] != divs[1] && divs[1] != divs[2] && divs[0] != divs[2]);
        let models: Vec<_> = CompareKind::Turbulence
            .options()
            .iter()
            .map(|o| o.apply(&base).schemes.turbulence_model)
            .collect();
        assert_eq!(models, TurbulenceModel::ALL.to_vec());
        for o in CompareKind::Turbulence.options() {
            assert_eq!(o.apply(&base).schemes.div_scheme, base.schemes.div_scheme);
        }
    }
}
