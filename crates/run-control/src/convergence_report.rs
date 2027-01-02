//! NUM-01 / NUM-02: the convergence report shown at the end of a run — each field's final
//! residual against its target, each force coefficient's change over the last 10 percent of
//! iterations against the user's tolerance, an estimate of each coefficient's remaining
//! iterative error, and one pass/fail verdict.

use crate::force_coeffs::ForceCoeffSample;
use crate::residual::{ResidualSample, ResidualTargets};

/// The share of iterations the coefficient change is measured over.
pub const LAST_FRACTION: f64 = 0.10;
/// A coefficient's variation is judged relative to `max(|mean|, COEFFICIENT_SCALE_FLOOR)`, so a
/// coefficient near zero (Cm, or CL at zero lift) is judged on its absolute change rather than
/// a relative one that blows up.
pub const COEFFICIENT_SCALE_FLOOR: f64 = 0.01;
/// The fewest coefficient samples a change is measured on.
pub const MIN_WINDOW: usize = 2;

/// Reads one coefficient from a sample.
type CoefficientOf = fn(&ForceCoeffSample) -> f64;

/// One field's final residual against its target.
#[derive(Clone, Debug, PartialEq)]
pub struct ResidualCheck {
    pub field: String,
    pub final_value: f64,
    pub target: f64,
    pub passes: bool,
}

/// NUM-02: how a coefficient's remaining iterative error was estimated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IterativeError {
    /// The tail converges geometrically to `limit`; `error` is the distance of the last value
    /// from it, combined with the oscillation.
    Converging { limit: f64, error: f64 },
    /// No geometric convergence (steady drift or growing change): `error` is at least the last
    /// window's change plus the oscillation.
    NotConverging { error: f64 },
    /// Too few samples to estimate.
    TooShort,
}

impl IterativeError {
    pub fn error(&self) -> Option<f64> {
        match self {
            IterativeError::Converging { error, .. } | IterativeError::NotConverging { error } => {
                Some(*error)
            }
            IterativeError::TooShort => None,
        }
    }
}

/// One force coefficient over the last 10 percent of iterations.
#[derive(Clone, Debug, PartialEq)]
pub struct CoefficientCheck {
    pub name: &'static str,
    pub first_iteration: u32,
    pub last_iteration: u32,
    pub first_value: f64,
    pub last_value: f64,
    /// `max - min` over the window, percent of `max(|mean|, COEFFICIENT_SCALE_FLOOR)`.
    pub variation_percent: f64,
    pub iterative_error: IterativeError,
    pub passes: bool,
}

/// NUM-01: the end-of-run convergence report.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvergenceReport {
    pub residuals: Vec<ResidualCheck>,
    pub coefficients: Vec<CoefficientCheck>,
    pub tolerance_percent: f64,
    pub passes: bool,
    /// Why the verdict is fail, or what it could not check; empty for a clean pass.
    pub notes: Vec<String>,
    /// A transient run: its residuals are per time step and its coefficients may oscillate by
    /// nature, so the report shows them without a pass/fail verdict (`for_transient`).
    pub transient: bool,
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// NUM-02: estimates the iterative error of the last value of `values` from the last 30
/// percent of the history, split into three equal windows with means m1, m2, m3. When the
/// window-to-window changes shrink geometrically (same sign, |d2| < |d1|), Aitken's
/// extrapolation gives the limit `m3 - d2^2 / (d2 - d1)` and the error is the last value's
/// distance from it. Otherwise the series is not converging and the error is at least the last
/// change |d2|. Either way the oscillation (standard deviation of the last window's
/// sample-to-sample differences over sqrt 2) is added in quadrature.
pub fn estimate_iterative_error(values: &[f64]) -> IterativeError {
    let w = (values.len() * 3 / 10) / 3;
    if w < 3 {
        return IterativeError::TooShort;
    }
    let n = values.len();
    let (a, b, c) = (
        &values[n - 3 * w..n - 2 * w],
        &values[n - 2 * w..n - w],
        &values[n - w..],
    );
    let (m1, m2, m3) = (mean(a), mean(b), mean(c));
    let (d1, d2) = (m2 - m1, m3 - m2);
    let diffs: Vec<f64> = c.windows(2).map(|p| p[1] - p[0]).collect();
    let dm = mean(&diffs);
    let osc = (diffs.iter().map(|d| (d - dm).powi(2)).sum::<f64>() / diffs.len() as f64).sqrt()
        / std::f64::consts::SQRT_2;
    let last = values[n - 1];
    if d1 != 0.0 && d1.signum() == d2.signum() && d2.abs() < d1.abs() {
        let limit = m3 - d2 * d2 / (d2 - d1);
        let error = ((last - limit).powi(2) + osc * osc).sqrt();
        IterativeError::Converging { limit, error }
    } else {
        IterativeError::NotConverging {
            error: (d2 * d2 + osc * osc).sqrt(),
        }
    }
}

/// The residual target of `field` (`Ux`/`Uy`/`Uz` → U, `p`/`p_rgh` → p, turbulence fields →
/// the turbulence target); `None` for a field with no target.
fn target_for(field: &str, targets: &ResidualTargets) -> Option<f64> {
    match field {
        "Ux" | "Uy" | "Uz" | "U" => Some(targets.u),
        "p" | "p_rgh" => Some(targets.p),
        "k" | "epsilon" | "omega" | "nuTilda" => Some(targets.turbulence),
        _ => None,
    }
    .filter(|t| ResidualTargets::is_judged(*t))
}

/// NUM-01: builds the report from the run's last residual sample, its residual targets, its
/// force-coefficient history and the user's tolerance (percent).
pub fn convergence_report(
    last_residuals: Option<&ResidualSample>,
    targets: &ResidualTargets,
    coefficients: &[ForceCoeffSample],
    tolerance_percent: f64,
) -> ConvergenceReport {
    let mut notes = Vec::new();
    let residuals: Vec<ResidualCheck> = last_residuals
        .map(|s| {
            s.fields
                .iter()
                .filter_map(|(field, &value)| {
                    target_for(field, targets).map(|target| ResidualCheck {
                        field: field.clone(),
                        final_value: value,
                        target,
                        passes: value <= target,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    if residuals.is_empty() {
        notes.push(
            ui_text::tr!("run_control.convergence_report.no_residuals_were_read_from_the")
                .to_string(),
        );
    }
    for r in residuals.iter().filter(|r| !r.passes) {
        notes.push(ui_text::tr!(
            "run_control.convergence_report.residual_is_above_its_target",
            field = r.field,
            final_value = format!("{:.3e}", r.final_value),
            target = format!("{:.1e}", r.target)
        ));
    }
    let mut checks = Vec::new();
    let window = ((coefficients.len() as f64 * LAST_FRACTION).ceil() as usize).max(MIN_WINDOW);
    if coefficients.len() < window {
        notes.push(
            ui_text::tr!("run_control.convergence_report.no_force_coefficient_history_the_verdict")
                .to_string(),
        );
    } else {
        let tail = &coefficients[coefficients.len() - window..];
        let series: [(&'static str, CoefficientOf); 3] =
            // not-ui-text: coefficient symbol
            [("CL", |s| s.cl), ("CD", |s| s.cd), ("Cm", |s| s.cm)];
        for (name, get) in series {
            let values: Vec<f64> = tail.iter().map(get).collect();
            let all: Vec<f64> = coefficients.iter().map(get).collect();
            let max = values.iter().cloned().fold(f64::MIN, f64::max);
            let min = values.iter().cloned().fold(f64::MAX, f64::min);
            let scale = mean(&values).abs().max(COEFFICIENT_SCALE_FLOOR);
            let variation_percent = (max - min) / scale * 100.0;
            let passes = variation_percent <= tolerance_percent;
            if !passes {
                notes.push(ui_text::tr!(
                    "run_control.convergence_report.still_varies_by_over_the_last",
                    name = name,
                    variation_percent = format!("{:.3}", variation_percent),
                    window = window,
                    tolerance_percent = tolerance_percent
                ));
            }
            checks.push(CoefficientCheck {
                name,
                first_iteration: tail[0].iteration,
                last_iteration: tail[window - 1].iteration,
                first_value: values[0],
                last_value: values[window - 1],
                variation_percent,
                iterative_error: estimate_iterative_error(&all),
                passes,
            });
        }
    }
    let passes = !residuals.is_empty()
        && residuals.iter().all(|r| r.passes)
        && checks.iter().all(|c| c.passes);
    ConvergenceReport {
        residuals,
        coefficients: checks,
        tolerance_percent,
        passes,
        notes,
        transient: false,
    }
}

impl ConvergenceReport {
    /// The report of a transient run: a time step's residuals say how far that step's inner
    /// loop converged, not whether the run did, and an unsteady flow's coefficients vary by
    /// nature. So there is no PASS/FAIL, the values are shown as information, and a note says
    /// how to judge the run instead.
    pub fn for_transient(mut self) -> Self {
        self.transient = true;
        self.passes = false;
        self.notes =
            vec![ui_text::tr!("run_control.convergence_report.transient_note").to_string()];
        self
    }

    /// The verdict word: PASS, FAIL, or (transient) not judged.
    pub fn verdict(&self) -> &'static str {
        if self.transient {
            ui_text::tr!("run_control.convergence_report.not_judged_transient")
        } else if self.passes {
            "PASS"
        } else {
            "FAIL"
        }
    }

    /// The report as text lines, verdict first.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![ui_text::tr!(
            "run_control.convergence_report.convergence_verdict",
            else_value = self.verdict()
        )];
        for r in &self.residuals {
            out.push(ui_text::tr!(
                "run_control.convergence_report.final_residual_target",
                field = r.field,
                final_value = format!("{:.3e}", r.final_value),
                target = format!("{:.1e}", r.target),
                tr = if self.transient {
                    ui_text::tr!("run_control.convergence_report.last_time_step")
                } else if r.passes {
                    "ok"
                } else {
                    ui_text::tr!("run_control.convergence_report.above_target")
                }
            ));
        }
        for c in &self.coefficients {
            let error = match c.iterative_error {
                IterativeError::Converging { error, .. } => {
                    ui_text::tr!(
                        "run_control.convergence_report.est_iterative_error",
                        error = format!("{:.2e}", error)
                    )
                }
                IterativeError::NotConverging { error } => {
                    ui_text::tr!(
                        "run_control.convergence_report.not_converging_error_at_least",
                        error = format!("{:.2e}", error)
                    )
                }
                IterativeError::TooShort => {
                    ui_text::tr!("run_control.convergence_report.too_short_to_estimate_the_error")
                        .to_string()
                }
            };
            out.push(ui_text::tr!(
                "run_control.convergence_report.over_iterations_varies",
                c = c.name,
                first_value = format!("{:.6}", c.first_value),
                last_value = format!("{:.6}", c.last_value),
                first_iteration = c.first_iteration,
                last_iteration = c.last_iteration,
                variation_percent = format!("{:.3}", c.variation_percent),
                tr = if self.transient {
                    ui_text::tr!("run_control.convergence_report.not_judged")
                } else if c.passes {
                    "ok"
                } else {
                    ui_text::tr!("run_control.convergence_report.above_tolerance")
                },
                error = error
            ));
        }
        for n in &self.notes {
            out.push(format!("  {n}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(n: u32, f: impl Fn(f64) -> (f64, f64, f64)) -> Vec<ForceCoeffSample> {
        (1..=n)
            .map(|i| {
                let (cl, cd, cm) = f(i as f64);
                ForceCoeffSample {
                    iteration: i,
                    time: f64::from(i),
                    cl,
                    cd,
                    cm,
                }
            })
            .collect()
    }

    fn converged_residuals() -> ResidualSample {
        ResidualSample {
            iteration: 1000,
            fields: [
                ("Ux", 1e-6),
                ("Uz", 2e-6),
                ("p", 5e-5),
                ("k", 1e-6),
                ("epsilon", 1e-6),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
            ..Default::default()
        }
    }

    /// NUM-01.1: a converged run reports pass.
    #[test]
    fn num_01_converged_run_passes() {
        let coeffs = samples(1000, |n| {
            let e = (-n / 50.0).exp();
            (0.5 + 0.2 * e, 0.02 + 0.01 * e, -0.05 + 0.01 * e)
        });
        let r = convergence_report(
            Some(&converged_residuals()),
            &ResidualTargets::default(),
            &coeffs,
            0.1,
        );
        assert!(r.passes, "{:?}", r.lines());
        assert_eq!(r.coefficients.len(), 3);
        assert_eq!(r.coefficients[0].first_iteration, 901);
        assert!(r.lines()[0].ends_with("PASS"));
    }

    /// NUM-01.2: a run whose CL still drifts by more than the tolerance reports fail, and says
    /// which coefficient and what to do.
    #[test]
    fn num_01_drifting_run_fails() {
        let coeffs = samples(1000, |n| (0.5 + 0.0002 * n, 0.02, -0.05));
        let r = convergence_report(
            Some(&converged_residuals()),
            &ResidualTargets::default(),
            &coeffs,
            0.1,
        );
        assert!(!r.passes);
        assert!(!r.coefficients[0].passes && r.coefficients[1].passes);
        assert!(
            r.notes.iter().any(|n| n.starts_with("CL still varies")),
            "{:?}",
            r.notes
        );
        assert!(matches!(
            r.coefficients[0].iterative_error,
            IterativeError::NotConverging { .. }
        ));
    }

    #[test]
    fn a_residual_above_target_fails_and_no_coefficients_checks_residuals_only() {
        let mut res = converged_residuals();
        res.fields.insert("p".into(), 3e-3);
        let r = convergence_report(Some(&res), &ResidualTargets::default(), &[], 0.1);
        assert!(!r.passes);
        assert!(r.notes.iter().any(|n| n.contains("p residual")));
        assert!(r.notes.iter().any(|n| n.contains("residuals only")));
        let r = convergence_report(
            Some(&converged_residuals()),
            &ResidualTargets::default(),
            &[],
            0.1,
        );
        assert!(r.passes, "{:?}", r.notes);
        assert!(!convergence_report(None, &ResidualTargets::default(), &[], 0.1).passes);
    }

    /// NUM-02.1: for a signal with a known geometric drift (and a small oscillation), the
    /// estimated error of the last value is within 20 percent of the true error.
    #[test]
    fn num_02_estimate_is_within_20_percent_of_the_true_error() {
        for (amp, rate, n, osc) in [
            (0.2, 0.995f64, 600usize, 0.0),
            (0.05, 0.998, 1500, 1e-6),
            (-0.1, 0.99, 400, 0.0),
        ] {
            let limit = 0.8;
            let values: Vec<f64> = (0..n)
                .map(|i| limit + amp * rate.powi(i as i32) + osc * (i as f64 * 2.1).sin())
                .collect();
            let true_error = (values[n - 1] - limit).abs();
            let est = estimate_iterative_error(&values);
            let IterativeError::Converging { error, limit: l } = est else {
                panic!("{est:?}");
            };
            assert!(
                (error - true_error).abs() / true_error < 0.2,
                "amp {amp} rate {rate}: est {error} true {true_error} limit {l}"
            );
        }
        assert_eq!(
            estimate_iterative_error(&[1.0; 10]),
            IterativeError::TooShort
        );
    }

    /// Q3 (full-app test): a transient run's report has no FAIL for start-up residuals.
    #[test]
    fn a_transient_report_is_not_judged() {
        let last = ResidualSample {
            iteration: 300,
            fields: [("p".to_string(), 0.18), ("Ux".to_string(), 0.013)].into(),
            ..Default::default()
        };
        let report = convergence_report(Some(&last), &ResidualTargets::default(), &[], 0.1);
        assert!(!report.passes);
        assert!(report.lines()[0].ends_with("FAIL"));
        let report = report.for_transient();
        let lines = report.lines();
        assert!(
            lines[0].ends_with("not judged (transient run)"),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .all(|l| !l.contains("FAIL") && !l.contains("above target")),
            "{lines:?}"
        );
        assert!(
            lines.iter().any(|l| l.contains("time history")),
            "{lines:?}"
        );
    }
}
