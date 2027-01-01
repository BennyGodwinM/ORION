//! PST-14: the charts the PDF report carries after its text: the run's initial residuals by
//! iteration (logarithmic), the force coefficients when the case has them and, when the case
//! has probe output, each probe's pressure.

use post_processing::pdf_chart::{Chart, ChartSeries};
use run_control::force_coeffs::ForceCoeffSample;
use run_control::history::RunRecord;
use std::path::Path;

/// The report's charts for the case at `case_dir` and its latest `record`; a chart whose data
/// is not there is left out (the text sections say what is missing).
pub fn report_charts(case_dir: &Path, record: Option<&RunRecord>) -> Vec<Chart> {
    let mut charts = Vec::new();
    let residuals = run_control::report_sections::residual_series(case_dir, record);
    if !residuals.is_empty() {
        charts.push(Chart {
            title: ui_text::tr!("report_charts.initial_residuals_by_iteration").into(),
            x_label: ui_text::tr!("report_charts.iteration").into(),
            y_label: ui_text::tr!("report_charts.initial_residual").into(),
            log_y: true,
            series: residuals
                .into_iter()
                .map(|(name, points)| ChartSeries { name, points })
                .collect(),
        });
    }
    charts.extend(force_coefficient_charts(case_dir));
    if let Some(chart) = probe_chart(case_dir) {
        charts.push(chart);
    }
    charts.extend(surface_average_charts(case_dir));
    charts
}

/// The most surface-value charts one report carries (a case with many patches and fields would
/// otherwise run to dozens of pages).
const MAX_SURFACE_CHARTS: usize = 8;

/// MON-06: each surface-value column (an area average of a field over a patch) against time, one
/// chart per column: the fields differ in unit and size, so they do not share an axis.
fn surface_average_charts(case_dir: &Path) -> Vec<Chart> {
    let mut charts = Vec::new();
    for set in post_processing::surface_values::surface_value_sets(case_dir) {
        let Ok(history) = post_processing::surface_values::read_surface_values(&set) else {
            continue;
        };
        for column in &history.columns {
            let points: Vec<[f64; 2]> = history
                .times
                .iter()
                .zip(column.signal())
                .filter(|(t, v)| t.is_finite() && v.is_finite())
                .map(|(t, v)| [*t, v])
                .collect();
            if points.is_empty() {
                continue;
            }
            let label = column.label();
            charts.push(Chart {
                title: ui_text::tr!(
                    "report_charts.of_over",
                    operation = column.operation,
                    label = label,
                    region = history.region
                ),
                x_label: ui_text::tr!("report_charts.time_or_iteration").into(),
                y_label: label.clone(),
                log_y: false,
                series: vec![ChartSeries {
                    name: format!("{} ({})", label, history.name),
                    points,
                }],
            });
            if charts.len() == MAX_SURFACE_CHARTS {
                return charts;
            }
        }
    }
    charts
}

/// The case's force coefficients against iteration (or time): lift and moment on one chart, drag
/// on its own (its value is usually a tenth or less of the lift, which would flatten it).
/// (MON-05: force and moment coefficients against iteration.)
fn force_coefficient_charts(case_dir: &Path) -> Vec<Chart> {
    let Some(samples) = run_control::force_coeffs::find_force_coeffs_file(case_dir)
        .and_then(|file| run_control::force_coeffs::read_force_coeffs_samples(&file))
    else {
        return Vec::new();
    };
    force_charts_from(&samples)
}

/// The chart(s) for `samples`; empty when there are none.
pub fn force_charts_from(samples: &[ForceCoeffSample]) -> Vec<Chart> {
    let series = |name: &str, value: fn(&ForceCoeffSample) -> f64| ChartSeries {
        name: name.into(),
        points: samples
            .iter()
            .map(|s| [s.time, value(s)])
            .filter(|p| p[0].is_finite() && p[1].is_finite())
            .collect(),
    };
    let chart = |title: &str, y_label: &str, series: Vec<ChartSeries>| Chart {
        title: title.into(),
        x_label: ui_text::tr!("report_charts.time_or_iteration").into(),
        y_label: y_label.into(),
        log_y: false,
        series,
    };
    // not-ui-text: coefficient symbols
    let lift = series("Cl", |s| s.cl);
    // not-ui-text: coefficient symbols
    let moment = series("Cm", |s| s.cm);
    // not-ui-text: coefficient symbols
    let drag = series("Cd", |s| s.cd);
    let mut charts = Vec::new();
    if !lift.points.is_empty() {
        charts.push(chart(
            ui_text::tr!("report_charts.lift_and_moment_coefficients"),
            ui_text::tr!("report_charts.coefficient"),
            vec![lift, moment],
        ));
        charts.push(chart(
            ui_text::tr!("report_charts.drag_coefficient"),
            ui_text::tr!("report_charts.cd"),
            vec![drag],
        ));
    }
    charts
}

/// Every probe's pressure against time, from the case's probes output.
fn probe_chart(case_dir: &Path) -> Option<Chart> {
    let set = post_processing::probes::probe_sets(case_dir, "p")
        .into_iter()
        .next()?;
    let now = run_control::live_probes::probe_points(case_dir);
    let history = post_processing::probes::read_probe_set_with(&set, "p", Some(&now)).ok()?;
    let series = (0..history.probes.len())
        .filter_map(|i| {
            let values = history.signal(i, None)?;
            let at = history.probes[i].location;
            Some(ChartSeries {
                name: ui_text::tr!(
                    "report_charts.probe",
                    i = i,
                    at = at[0],
                    at2 = at[1],
                    at3 = at[2]
                ),
                // A probe outside the mesh is written as a huge number: not drawn.
                points: history
                    .times
                    .iter()
                    .zip(values)
                    .filter(|(_, v)| v.abs() < 1e30)
                    .map(|(t, v)| [*t, v])
                    .collect(),
            })
        })
        .collect();
    Some(Chart {
        title: ui_text::tr!("report_charts.probe_pressure").into(),
        x_label: ui_text::tr!("report_charts.time_or_iteration").into(),
        y_label: "p".into(),
        log_y: false,
        series,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_case_with_no_run_and_no_probes_has_no_charts() {
        let dir = std::env::temp_dir().join(format!("orion_rc_empty_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(report_charts(&dir, None).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn probe_output_makes_a_pressure_chart_per_probe() {
        let dir = std::env::temp_dir().join(format!("orion_rc_probe_{}", std::process::id()));
        let set = dir.join("postProcessing/probes/0");
        std::fs::create_dir_all(&set).unwrap();
        std::fs::write(
            set.join("p"),
            "# Probe 0 (0.1 0 0)\n# Probe 1 (0.2 0 0)\n# Time 0 1\n1 5 6\n2 4 1e300\n3 3 4\n",
        )
        .unwrap();
        let charts = report_charts(&dir, None);
        assert_eq!(charts.len(), 1);
        assert_eq!(charts[0].series.len(), 2);
        assert_eq!(
            charts[0].series[0].points,
            vec![[1.0, 5.0], [2.0, 4.0], [3.0, 3.0]]
        );
        // The probe outside the mesh (huge value) is not drawn.
        assert_eq!(charts[0].series[1].points.len(), 2);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn surface_value_output_makes_a_chart_per_column() {
        let dir = std::env::temp_dir().join(format!("orion_rc_surface_{}", std::process::id()));
        let set = dir.join("postProcessing/surfaceAverage_outlet/0");
        std::fs::create_dir_all(&set).unwrap();
        std::fs::write(
            set.join(post_processing::surface_values::FILE_NAME),
            "# Region type : patch outlet\n# Time\tareaAverage(p)\tareaAverage(U)\n\
             1\t0.5\t(3 4 0)\n2\t0.75\t(6 8 0)\n",
        )
        .unwrap();
        let charts = report_charts(&dir, None);
        assert_eq!(charts.len(), 2);
        assert_eq!(charts[0].title, "areaAverage of p over patch outlet");
        assert_eq!(charts[0].series[0].points, vec![[1.0, 0.5], [2.0, 0.75]]);
        // A vector is drawn as its magnitude.
        assert_eq!(charts[1].y_label, "|U|");
        assert_eq!(charts[1].series[0].points, vec![[1.0, 5.0], [2.0, 10.0]]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn force_samples_make_a_lift_and_a_drag_chart() {
        let samples = [
            ForceCoeffSample {
                iteration: 1,
                time: 1.0,
                cl: 0.5,
                cd: 0.05,
                cm: -0.1,
            },
            ForceCoeffSample {
                iteration: 2,
                time: 2.0,
                cl: 0.6,
                cd: f64::NAN,
                cm: -0.2,
            },
        ];
        let charts = force_charts_from(&samples);
        assert_eq!(charts.len(), 2);
        assert_eq!(charts[0].series.len(), 2);
        assert_eq!(charts[0].series[0].points, vec![[1.0, 0.5], [2.0, 0.6]]);
        // The NaN drag row is not drawn.
        assert_eq!(charts[1].series[0].points, vec![[1.0, 0.05]]);
        assert!(force_charts_from(&[]).is_empty());
    }

    #[test]
    fn a_case_with_a_force_coefficient_file_gets_the_charts() {
        let dir = std::env::temp_dir().join(format!("orion_rc_force_{}", std::process::id()));
        let set = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&set).unwrap();
        std::fs::write(
            set.join("forceCoeffs.dat"),
            "# Time Cm Cd Cl Cl(f) Cl(r)\n1 0.1 0.02 0.5 0.25 0.25\n2 0.1 0.03 0.6 0.3 0.3\n",
        )
        .unwrap();
        let charts = report_charts(&dir, None);
        assert_eq!(charts.len(), 2);
        assert_eq!(charts[1].series[0].points, vec![[1.0, 0.02], [2.0, 0.03]]);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Opt-in (`ORION_REAL_CASE=<case with log.simpleFoam>`): the charts of a real pitzDaily run
    /// as a PDF at `/tmp/real-report-charts.pdf`, to be looked at.
    #[test]
    #[ignore = "needs a real run (ORION_REAL_CASE)"]
    fn real_run_charts_are_written_to_a_pdf() {
        use run_control::history::{RunRecord, RunSource, RunStatusRecord, RunSummary};
        let case = std::path::PathBuf::from(
            std::env::var("ORION_REAL_CASE").expect("set ORION_REAL_CASE"),
        );
        let record = RunRecord {
            id: "run-1".into(),
            started_at: "2026-12-17T08:00:00Z".into(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: Some(case.join("log.simpleFoam")),
            locked: false,
            case_dir: Some(case.clone()),
            final_iteration: None,
            solver_process: None,
            summary: RunSummary {
                solver: Some("simpleFoam".into()),
                ..RunSummary::default()
            },
            inputs: None,
        };
        let charts = report_charts(&case, Some(&record));
        assert!(charts.len() >= 2, "residual and probe charts");
        assert!(charts[0].series.len() >= 4, "Ux, Uy, p, k, epsilon");
        let pdf = post_processing::pdf::report_pdf("ORION report: real", "Real run\n", &charts);
        std::fs::write("/tmp/real-report-charts.pdf", pdf).unwrap();
    }
}
