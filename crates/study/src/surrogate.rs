//! INT-14: a surrogate table built from study results, with its error.
//!
//! The surrogate interpolates an output (lift, drag, ...) over the study's parameters (angle of
//! attack, flap angle, ...) with a cubic radial basis function plus a linear trend: it passes
//! through every study case, works on any layout of cases (a full grid, one factor at a time,
//! scattered samples), and reproduces a linear dependence exactly. The model error is the
//! leave-one-out error: each case in turn is left out, predicted from the others, and compared
//! with its own result (the exact closed form, so no refitting). Parameters are scaled to their
//! range first, so degrees and metres per second weigh alike.

use serde::{Deserialize, Serialize};

/// The most cases a surrogate is built from (the fit is a dense solve).
pub const MAX_POINTS: usize = 600;

/// A fitted surrogate over named parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surrogate {
    pub parameters: Vec<String>,
    /// The lowest and highest value of each parameter among the cases.
    ranges: Vec<(f64, f64)>,
    /// The cases, scaled to 0..1 per parameter.
    points: Vec<Vec<f64>>,
    values: Vec<f64>,
    /// Weights of the radial functions, then the constant and linear coefficients.
    weights: Vec<f64>,
    /// The leave-one-out prediction error of each case (prediction minus result).
    loo_residuals: Vec<f64>,
}

/// How far the surrogate is from the cases it was not given.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelError {
    pub cases: usize,
    /// The largest leave-one-out error as a percent of the output's range over the cases.
    pub max_percent_of_range: f64,
    /// The root mean square leave-one-out error as a percent of that range.
    pub rms_percent_of_range: f64,
    /// The largest leave-one-out error as a percent of the left-out result itself (cases whose
    /// result is 0 are left out of this one).
    pub max_percent_of_value: Option<f64>,
}

fn kernel(r: f64) -> f64 {
    r * r * r
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y) * (x - y))
        .sum::<f64>()
        .sqrt()
}

/// The inverse of the square matrix `m` (Gauss-Jordan with partial pivoting).
fn invert(mut m: Vec<Vec<f64>>) -> Result<Vec<Vec<f64>>, String> {
    let n = m.len();
    let mut inv: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
        .collect();
    for col in 0..n {
        let pivot = (col..n)
            .max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))
            .unwrap_or(col);
        if m[pivot][col].abs() < 1e-12 {
            return Err(
                "The cases do not pin down a surrogate: some are at the same point, or the \
                 parameters move together. Remove a duplicate case or vary the parameters \
                 independently."
                    .into(),
            );
        }
        m.swap(col, pivot);
        inv.swap(col, pivot);
        let p = m[col][col];
        for j in 0..n {
            m[col][j] /= p;
            inv[col][j] /= p;
        }
        for row in 0..n {
            if row != col {
                let f = m[row][col];
                if f != 0.0 {
                    for j in 0..n {
                        let (a, b) = (m[col][j], inv[col][j]);
                        m[row][j] -= f * a;
                        inv[row][j] -= f * b;
                    }
                }
            }
        }
    }
    Ok(inv)
}

impl Surrogate {
    /// Fits the surrogate to `values[i]`, the output of the case at `points[i]` (one value per
    /// parameter, in the order of `parameters`).
    pub fn fit(
        parameters: &[String],
        points: &[Vec<f64>],
        values: &[f64],
    ) -> Result<Surrogate, String> {
        let d = parameters.len();
        let n = points.len();
        if d == 0 {
            return Err("The surrogate needs at least one parameter.".into());
        }
        if n != values.len() || points.iter().any(|p| p.len() != d) {
            return Err("Every case needs one value per parameter and one result.".into());
        }
        if n < d + 2 {
            return Err(format!(
                "A surrogate over {d} parameter{} needs at least {} cases and has {n}. Run more \
                 cases in the study.",
                if d == 1 { "" } else { "s" },
                d + 2
            ));
        }
        if n > MAX_POINTS {
            return Err(format!(
                "A surrogate is built from at most {MAX_POINTS} cases and this has {n}. Use a \
                 smaller study."
            ));
        }
        if points
            .iter()
            .flatten()
            .chain(values)
            .any(|x| !x.is_finite())
        {
            return Err(
                "A case has a value that is not a number. Remove the case or re-run it.".into(),
            );
        }
        let ranges: Vec<(f64, f64)> = (0..d)
            .map(|j| {
                let lo = points.iter().map(|p| p[j]).fold(f64::INFINITY, f64::min);
                let hi = points
                    .iter()
                    .map(|p| p[j])
                    .fold(f64::NEG_INFINITY, f64::max);
                (lo, hi)
            })
            .collect();
        if let Some(j) = ranges.iter().position(|(lo, hi)| hi <= lo) {
            return Err(format!(
                "{} has the same value in every case. Vary it in the study or leave it out of \
                 the surrogate.",
                parameters[j]
            ));
        }
        let scaled: Vec<Vec<f64>> = points
            .iter()
            .map(|p| {
                p.iter()
                    .zip(&ranges)
                    .map(|(x, (lo, hi))| (x - lo) / (hi - lo))
                    .collect()
            })
            .collect();
        let m = n + d + 1;
        let mut a = vec![vec![0.0; m]; m];
        for i in 0..n {
            for j in 0..n {
                a[i][j] = kernel(distance(&scaled[i], &scaled[j]));
            }
            a[i][n] = 1.0;
            a[n][i] = 1.0;
            for k in 0..d {
                a[i][n + 1 + k] = scaled[i][k];
                a[n + 1 + k][i] = scaled[i][k];
            }
        }
        let inv = invert(a)?;
        let weights: Vec<f64> = (0..m)
            .map(|i| (0..n).map(|j| inv[i][j] * values[j]).sum())
            .collect();
        // Rippa's closed form: the leave-one-out residual is weight_i / (A^-1)_ii.
        let loo_residuals: Vec<f64> = (0..n).map(|i| -weights[i] / inv[i][i]).collect();
        Ok(Surrogate {
            parameters: parameters.to_vec(),
            ranges,
            points: scaled,
            values: values.to_vec(),
            weights,
            loo_residuals,
        })
    }

    /// The surrogate's value at `x` (one value per parameter). Outside the cases' range the
    /// surrogate extrapolates; `inside` says whether `x` is within it.
    pub fn predict(&self, x: &[f64]) -> Result<f64, String> {
        if x.len() != self.parameters.len() {
            return Err(format!(
                "Give one value for each of {}.",
                self.parameters.join(", ")
            ));
        }
        let s: Vec<f64> = x
            .iter()
            .zip(&self.ranges)
            .map(|(v, (lo, hi))| (v - lo) / (hi - lo))
            .collect();
        let n = self.points.len();
        let mut y = self.weights[n];
        for (k, v) in s.iter().enumerate() {
            y += self.weights[n + 1 + k] * v;
        }
        for (p, w) in self.points.iter().zip(&self.weights) {
            y += w * kernel(distance(&s, p));
        }
        Ok(y)
    }

    /// Whether `x` is inside the range of the cases in every parameter.
    pub fn inside(&self, x: &[f64]) -> bool {
        x.iter()
            .zip(&self.ranges)
            .all(|(v, (lo, hi))| (*lo..=*hi).contains(v))
    }

    /// The range of each parameter among the cases.
    pub fn ranges(&self) -> &[(f64, f64)] {
        &self.ranges
    }

    /// The leave-one-out error: how well each case is predicted from the others.
    pub fn model_error(&self) -> ModelError {
        let lo = self.values.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = self
            .values
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let range = (hi - lo).max(f64::MIN_POSITIVE);
        let n = self.values.len() as f64;
        let max_abs = self
            .loo_residuals
            .iter()
            .fold(0.0f64, |m, r| m.max(r.abs()));
        let rms = (self.loo_residuals.iter().map(|r| r * r).sum::<f64>() / n).sqrt();
        let max_percent_of_value = self
            .loo_residuals
            .iter()
            .zip(&self.values)
            .filter(|(_, v)| **v != 0.0)
            .map(|(r, v)| (r / v).abs() * 100.0)
            .fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x))));
        ModelError {
            cases: self.values.len(),
            max_percent_of_range: max_abs / range * 100.0,
            rms_percent_of_range: rms / range * 100.0,
            max_percent_of_value,
        }
    }

    /// The surrogate table: its cases' parameters and results with the leave-one-out error of
    /// each, as CSV.
    pub fn table_csv(&self) -> String {
        let mut out = self.parameters.join(",");
        out.push_str(",result,leave_one_out_error\n");
        for ((p, v), r) in self
            .points
            .iter()
            .zip(&self.values)
            .zip(&self.loo_residuals)
        {
            for (x, (lo, hi)) in p.iter().zip(&self.ranges) {
                out.push_str(&format!("{},", lo + x * (hi - lo)));
            }
            out.push_str(&format!("{v},{r}\n"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        vec!["alpha".into(), "flap".into()]
    }

    /// A smooth lift curve that flattens towards stall and gains with flap deflection (a flap
    /// acts like extra angle of attack), positive over the table.
    fn lift(alpha: f64, flap: f64) -> f64 {
        1.6 * (0.085 * (alpha + 0.55 * flap) + 0.1).tanh() + 0.2
    }

    fn grid(alphas: &[f64], flaps: &[f64]) -> (Vec<Vec<f64>>, Vec<f64>) {
        let mut pts = Vec::new();
        let mut vals = Vec::new();
        for &a in alphas {
            for &f in flaps {
                pts.push(vec![a, f]);
                vals.push(lift(a, f));
            }
        }
        (pts, vals)
    }

    #[test]
    fn test_int_14_table_of_lift_against_alpha_and_flap_interpolates_held_out_cases_within_2_percent(
    ) {
        let (pts, vals) = grid(&[0.0, 3.0, 6.0, 9.0, 12.0], &[0.0, 7.0, 14.0, 20.0]);
        let s = Surrogate::fit(&names(), &pts, &vals).unwrap();
        // Held-out cases, none of them in the table.
        let mut worst: f64 = 0.0;
        for (a, f) in [
            (2.0, 5.0),
            (6.0, 15.0),
            (10.0, -5.0),
            (-2.0, 12.0),
            (7.0, 2.0),
        ] {
            let y = s.predict(&[a, f]).unwrap();
            let e = (y - lift(a, f)).abs() / lift(a, f).abs() * 100.0;
            worst = worst.max(e);
        }
        assert!(worst < 2.0, "worst held-out error {worst} %");
    }

    #[test]
    fn test_int_14_passes_through_every_case_and_is_exact_for_a_linear_function() {
        let lin = |a: f64, f: f64| 1.0 + 0.1 * a - 0.03 * f;
        let mut pts = Vec::new();
        let mut vals = Vec::new();
        for (a, f) in [
            (0.0, 0.0),
            (5.0, 1.0),
            (2.0, 9.0),
            (8.0, 7.0),
            (4.0, 4.0),
            (9.0, 0.5),
        ] {
            pts.push(vec![a, f]);
            vals.push(lin(a, f));
        }
        let s = Surrogate::fit(&names(), &pts, &vals).unwrap();
        for (p, v) in pts.iter().zip(&vals) {
            assert!((s.predict(p).unwrap() - v).abs() < 1e-9);
        }
        assert!((s.predict(&[3.3, 6.1]).unwrap() - lin(3.3, 6.1)).abs() < 1e-9);
        assert!(s.model_error().max_percent_of_range < 1e-6);
    }

    #[test]
    fn test_int_14_leave_one_out_error_matches_refitting_without_each_case() {
        let (pts, vals) = grid(&[-4.0, 0.0, 4.0, 8.0], &[-10.0, 0.0, 10.0]);
        let s = Surrogate::fit(&names(), &pts, &vals).unwrap();
        for i in [0usize, 3, 5, 11] {
            let mut p = pts.clone();
            let mut v = vals.clone();
            let (left, left_v) = (p.remove(i), v.remove(i));
            // Keep the same parameter ranges: only interior cases are refitted here.
            let r = Surrogate::fit(&names(), &p, &v);
            let Ok(r) = r else { continue };
            if r.ranges() != s.ranges() {
                continue;
            }
            let refit = r.predict(&left).unwrap() - left_v;
            assert!(
                (refit - s.loo_residuals[i]).abs() < 1e-8,
                "case {i}: refit {refit}, closed form {}",
                s.loo_residuals[i]
            );
        }
    }

    #[test]
    fn test_int_14_model_error_is_reported_and_grows_with_a_coarser_table() {
        let fine = grid(
            &[-4.0, -2.0, 0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0],
            &[-10.0, 0.0, 10.0, 20.0],
        );
        let coarse = grid(&[-4.0, 4.0, 12.0], &[-10.0, 0.0, 10.0, 20.0]);
        let ef = Surrogate::fit(&names(), &fine.0, &fine.1)
            .unwrap()
            .model_error();
        let ec = Surrogate::fit(&names(), &coarse.0, &coarse.1)
            .unwrap()
            .model_error();
        assert_eq!(ef.cases, 36);
        assert!(
            ef.max_percent_of_range < ec.max_percent_of_range,
            "{ef:?} {ec:?}"
        );
        assert!(ef.max_percent_of_value.is_some());
    }

    #[test]
    fn test_int_14_one_parameter_table_and_bad_inputs() {
        let a = vec!["alpha".to_string()];
        let pts: Vec<Vec<f64>> = [0.0, 2.0, 4.0, 6.0, 8.0].iter().map(|x| vec![*x]).collect();
        let vals: Vec<f64> = pts.iter().map(|p| (p[0] / 5.0f64).sin()).collect();
        let s = Surrogate::fit(&a, &pts, &vals).unwrap();
        assert!((s.predict(&[3.0]).unwrap() - (0.6f64).sin()).abs() < 0.01);
        assert!(s.inside(&[3.0]) && !s.inside(&[9.0]));
        assert!(Surrogate::fit(&a, &pts[..2], &vals[..2])
            .unwrap_err()
            .contains("needs at least 3"));
        let same = vec![vec![1.0], vec![1.0], vec![1.0], vec![1.0]];
        assert!(Surrogate::fit(&a, &same, &[1.0; 4])
            .unwrap_err()
            .contains("same value in every case"));
        let dup = vec![vec![0.0], vec![1.0], vec![1.0], vec![2.0]];
        assert!(Surrogate::fit(&a, &dup, &[0.0, 1.0, 1.0, 2.0])
            .unwrap_err()
            .contains("same point"));
        assert!(s
            .predict(&[1.0, 2.0])
            .unwrap_err()
            .contains("one value for each"));
        assert!(Surrogate::fit(&a, &pts, &[f64::NAN, 1.0, 2.0, 3.0, 4.0]).is_err());
    }

    #[test]
    fn test_int_14_table_csv_lists_every_case_with_its_error() {
        let (pts, vals) = grid(&[0.0, 4.0, 8.0], &[0.0, 10.0]);
        let csv = Surrogate::fit(&names(), &pts, &vals).unwrap().table_csv();
        assert!(csv.starts_with("alpha,flap,result,leave_one_out_error\n"));
        assert_eq!(csv.lines().count(), 7);
    }
}
