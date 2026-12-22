//! NUM-11: Latin hypercube sampling over parameters the user sets, and the mean and variance of
//! an output over those samples (a simple uncertainty propagation).
//!
//! Each varied parameter has a distribution (uniform between two limits, or normal). The range
//! of every parameter is cut into `n` equally likely strata and each stratum is used exactly
//! once, with the strata of different parameters paired at random. The samples become an
//! explicit-list study (`StudyMatrix::Explicit`), the study runs like any other, and the output
//! coefficient's mean and variance over its cases estimate the output's mean and variance.
//! The sampling is seeded, so the same seed gives the same design on every machine.

use crate::matrix::StudyMatrix;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most samples a design may have (the study's own case limit).
pub const MAX_SAMPLES: usize = crate::matrix::MAX_CASES;

/// SplitMix64: a small, fixed generator, so a seed gives the same numbers everywhere.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `[0, 1)` with 53 random bits.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Fisher-Yates shuffle.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next_u64() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}

/// How one parameter is spread.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Distribution {
    /// Every value between `min` and `max` equally likely.
    Uniform { min: f64, max: f64 },
    /// A normal distribution.
    Normal { mean: f64, std_dev: f64 },
}

impl Distribution {
    /// What is wrong with the distribution, naming the fix.
    pub fn problem(&self) -> Option<String> {
        match *self {
            Distribution::Uniform { min, max } => {
                if !min.is_finite() || !max.is_finite() {
                    Some(
                        "A uniform range needs two numbers. Enter the lowest and highest value."
                            .into(),
                    )
                } else if min >= max {
                    Some("A uniform range needs its lowest value below its highest. Swap or change the limits.".into())
                } else {
                    None
                }
            }
            Distribution::Normal { mean, std_dev } => {
                if !mean.is_finite() || !std_dev.is_finite() {
                    Some(
                        "A normal distribution needs a mean and a standard deviation as numbers."
                            .into(),
                    )
                } else if std_dev <= 0.0 {
                    Some("A normal distribution needs a standard deviation above 0. Enter a positive value.".into())
                } else {
                    None
                }
            }
        }
    }

    /// The value at cumulative probability `u` (0 < u < 1).
    pub fn quantile(&self, u: f64) -> f64 {
        match *self {
            Distribution::Uniform { min, max } => min + (max - min) * u,
            Distribution::Normal { mean, std_dev } => mean + std_dev * normal_quantile(u),
        }
    }

    /// The analytic mean.
    pub fn mean(&self) -> f64 {
        match *self {
            Distribution::Uniform { min, max } => 0.5 * (min + max),
            Distribution::Normal { mean, .. } => mean,
        }
    }

    /// The analytic variance.
    pub fn variance(&self) -> f64 {
        match *self {
            Distribution::Uniform { min, max } => (max - min) * (max - min) / 12.0,
            Distribution::Normal { std_dev, .. } => std_dev * std_dev,
        }
    }
}

/// The inverse of the standard normal cumulative distribution (Acklam's rational
/// approximation, relative error below 1.2e-9).
pub fn normal_quantile(p: f64) -> f64 {
    const A: [f64; 6] = [
        -3.969_683_028_665_376e1,
        2.209_460_984_245_205e2,
        -2.759_285_104_469_687e2,
        1.383_577_518_672_69e2,
        -3.066_479_806_614_716e1,
        2.506_628_277_459_239,
    ];
    const B: [f64; 5] = [
        -5.447_609_879_822_406e1,
        1.615_858_368_580_409e2,
        -1.556_989_798_598_866e2,
        6.680_131_188_771_972e1,
        -1.328_068_155_288_572e1,
    ];
    const C: [f64; 6] = [
        -7.784_894_002_430_293e-3,
        -3.223_964_580_411_365e-1,
        -2.400_758_277_161_838,
        -2.549_732_539_343_734,
        4.374_664_141_464_968,
        2.938_163_982_698_783,
    ];
    const D: [f64; 4] = [
        7.784_695_709_041_462e-3,
        3.224_671_290_700_398e-1,
        2.445_134_137_142_996,
        3.754_408_661_907_416,
    ];
    let p = p.clamp(1e-300, 1.0 - 1e-16);
    let low = 0.024_25;
    if p < low {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= 1.0 - low {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    }
}

/// How many random swaps of two samples in one dimension are tried to decorrelate the columns.
const SWAP_TRIES: usize = 20_000;

/// `n` points in the unit hypercube of `dims` dimensions: in every dimension each of the `n`
/// strata `[k/n, (k+1)/n)` holds exactly one point. Random pairing of the strata of different
/// dimensions leaves chance correlations between them, which would bias the variance of an
/// output, so after the random pairing two samples are swapped within one dimension whenever
/// that lowers the sum of the squared correlations between dimensions (a swap keeps every
/// dimension's strata, so the design stays a Latin hypercube).
pub fn unit_hypercube(n: usize, dims: usize, seed: u64) -> Vec<Vec<f64>> {
    let mut rng = Rng::new(seed);
    let mut points = vec![vec![0.0; dims]; n];
    for d in 0..dims {
        let mut strata: Vec<usize> = (0..n).collect();
        rng.shuffle(&mut strata);
        for (point, k) in points.iter_mut().zip(strata) {
            point[d] = (k as f64 + rng.next_f64()) / n as f64;
        }
    }
    if dims > 1 && n > 2 {
        decorrelate(&mut points, dims, &mut rng);
    }
    points
}

fn decorrelate(points: &mut [Vec<f64>], dims: usize, rng: &mut Rng) {
    let n = points.len();
    let mean: Vec<f64> = (0..dims)
        .map(|d| points.iter().map(|p| p[d]).sum::<f64>() / n as f64)
        .collect();
    let ss: Vec<f64> = (0..dims)
        .map(|d| points.iter().map(|p| (p[d] - mean[d]).powi(2)).sum::<f64>())
        .collect();
    // cross[a][b]: the sum over samples of (x_a - mean_a)(x_b - mean_b).
    let mut cross = vec![vec![0.0; dims]; dims];
    for a in 0..dims {
        for b in 0..dims {
            cross[a][b] = points
                .iter()
                .map(|p| (p[a] - mean[a]) * (p[b] - mean[b]))
                .sum();
        }
    }
    for _ in 0..SWAP_TRIES {
        let a = (rng.next_u64() % dims as u64) as usize;
        let i = (rng.next_u64() % n as u64) as usize;
        let j = (rng.next_u64() % n as u64) as usize;
        if i == j {
            continue;
        }
        let dx = points[j][a] - points[i][a];
        let mut gain = 0.0;
        let mut deltas = vec![0.0; dims];
        for b in 0..dims {
            if b == a {
                continue;
            }
            let delta = dx * (points[i][b] - points[j][b]);
            deltas[b] = delta;
            let old = cross[a][b];
            gain += (old * old - (old + delta) * (old + delta)) / (ss[a] * ss[b]);
        }
        if gain > 0.0 {
            let (lo, hi) = (points[i][a], points[j][a]);
            points[i][a] = hi;
            points[j][a] = lo;
            for b in 0..dims {
                if b != a {
                    cross[a][b] += deltas[b];
                    cross[b][a] += deltas[b];
                }
            }
        }
    }
}

/// One sampled parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    pub parameter: String,
    pub distribution: Distribution,
}

/// The `n` cases of a Latin hypercube design over `variables`, each case a value per parameter.
pub fn design(
    variables: &[Variable],
    n: usize,
    seed: u64,
) -> Result<Vec<BTreeMap<String, f64>>, String> {
    if variables.is_empty() {
        return Err(
            "The design samples no parameter. Add at least one parameter with a range.".into(),
        );
    }
    if n < 2 {
        return Err(
            "A Latin hypercube design needs at least 2 samples. Raise the number of samples."
                .into(),
        );
    }
    if n > MAX_SAMPLES {
        return Err(format!(
            "A design may have at most {MAX_SAMPLES} samples. Lower the number of samples."
        ));
    }
    for (i, v) in variables.iter().enumerate() {
        if let Some(p) = v.distribution.problem() {
            return Err(format!("{}: {p}", v.parameter));
        }
        if variables[..i].iter().any(|w| w.parameter == v.parameter) {
            return Err(format!(
                "{} is sampled twice. Give it one range.",
                v.parameter
            ));
        }
    }
    // Each parameter: the value at the middle of every probability stratum, in random order,
    // scaled about the mean so the sample has exactly the distribution's mean and variance.
    // (A random value inside each stratum would let the one point in an end stratum swing the
    // variance of the output by several percent.) Then the pairing of the columns is
    // decorrelated.
    let mut rng = Rng::new(seed);
    let mut rows = vec![vec![0.0; variables.len()]; n];
    for (d, v) in variables.iter().enumerate() {
        let mut values: Vec<f64> = (0..n)
            .map(|k| v.distribution.quantile((k as f64 + 0.5) / n as f64))
            .collect();
        let mean = values.iter().sum::<f64>() / n as f64;
        let var = values.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n as f64 - 1.0);
        let scale = (v.distribution.variance() / var).sqrt();
        for x in &mut values {
            *x = v.distribution.mean() + (*x - mean) * scale;
        }
        rng.shuffle(&mut values);
        for (row, x) in rows.iter_mut().zip(values) {
            row[d] = x;
        }
    }
    if variables.len() > 1 && n > 2 {
        decorrelate(&mut rows, variables.len(), &mut rng);
    }
    Ok(rows
        .iter()
        .map(|row| {
            variables
                .iter()
                .zip(row)
                .map(|(v, x)| (v.parameter.clone(), *x))
                .collect()
        })
        .collect())
}

/// The design as an explicit-list study matrix, ready to run.
pub fn matrix(variables: &[Variable], n: usize, seed: u64) -> Result<StudyMatrix, String> {
    let cases = design(variables, n, seed)?;
    let labels = (1..=cases.len())
        .map(|i| format!("sample {i} of {}", cases.len()))
        .collect();
    Ok(StudyMatrix::Explicit { cases, labels })
}

/// The mean and variance of an output over a set of samples.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moments {
    pub samples: usize,
    pub mean: f64,
    /// The sample variance (divisor n - 1).
    pub variance: f64,
    pub std_dev: f64,
}

/// The mean and variance of `values`; `None` for fewer than 2 finite values.
pub fn moments(values: &[f64]) -> Option<Moments> {
    let v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.len() < 2 {
        return None;
    }
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let variance = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0);
    Some(Moments {
        samples: v.len(),
        mean,
        variance,
        std_dev: variance.sqrt(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vec<Variable> {
        vec![
            Variable {
                parameter: "x1".into(),
                distribution: Distribution::Uniform {
                    min: 0.0,
                    max: 10.0,
                },
            },
            Variable {
                parameter: "x2".into(),
                distribution: Distribution::Normal {
                    mean: 5.0,
                    std_dev: 2.0,
                },
            },
            Variable {
                parameter: "x3".into(),
                distribution: Distribution::Uniform {
                    min: -1.0,
                    max: 1.0,
                },
            },
        ]
    }

    /// y = 3 + 2 x1 - 4 x2 + x3 with the analytic mean and variance of its inputs.
    fn linear(c: &BTreeMap<String, f64>) -> f64 {
        3.0 + 2.0 * c["x1"] - 4.0 * c["x2"] + c["x3"]
    }

    fn analytic() -> (f64, f64) {
        let v = vars();
        let mean = 3.0 + 2.0 * v[0].distribution.mean() - 4.0 * v[1].distribution.mean()
            + v[2].distribution.mean();
        let var = 4.0 * v[0].distribution.variance()
            + 16.0 * v[1].distribution.variance()
            + v[2].distribution.variance();
        (mean, var)
    }

    #[test]
    fn test_num_11_linear_function_mean_and_variance_within_2_percent_for_every_seed() {
        let (mean, var) = analytic();
        assert!((mean - -7.0).abs() < 1e-12);
        for seed in 1..=50u64 {
            let cases = design(&vars(), 100, seed).unwrap();
            let m = moments(&cases.iter().map(linear).collect::<Vec<_>>()).unwrap();
            let e_mean = (m.mean - mean).abs() / mean.abs() * 100.0;
            let e_var = (m.variance - var).abs() / var * 100.0;
            assert!(e_mean < 2.0, "seed {seed}: mean error {e_mean} %");
            assert!(e_var < 2.0, "seed {seed}: variance error {e_var} %");
        }
    }

    #[test]
    fn test_num_11_every_stratum_is_used_once_in_every_dimension() {
        let n = 40;
        let pts = unit_hypercube(n, 4, 7);
        for d in 0..4 {
            let mut hit = vec![0; n];
            for p in &pts {
                hit[(p[d] * n as f64) as usize] += 1;
            }
            assert!(hit.iter().all(|&h| h == 1), "dimension {d}: {hit:?}");
        }
    }

    #[test]
    fn test_num_11_same_seed_same_design_other_seed_other_design() {
        let a = design(&vars(), 10, 5).unwrap();
        assert_eq!(a, design(&vars(), 10, 5).unwrap());
        assert_ne!(a, design(&vars(), 10, 6).unwrap());
    }

    #[test]
    fn test_num_11_normal_quantile_matches_known_values() {
        for (p, z) in [
            (0.5, 0.0),
            (0.975, 1.959_963_985),
            (0.841_344_746, 1.0),
            (0.001, -3.090_232_306),
        ] {
            assert!((normal_quantile(p) - z).abs() < 1e-6, "p {p}");
        }
    }

    #[test]
    fn test_num_11_bad_designs_name_the_fix() {
        assert!(design(&[], 10, 1).unwrap_err().contains("Add at least one"));
        assert!(design(&vars(), 1, 1).unwrap_err().contains("at least 2"));
        let mut v = vars();
        v[0].distribution = Distribution::Uniform { min: 3.0, max: 3.0 };
        assert!(design(&v, 10, 1).unwrap_err().starts_with("x1:"));
        let mut v = vars();
        v[1].distribution = Distribution::Normal {
            mean: 0.0,
            std_dev: -1.0,
        };
        assert!(design(&v, 10, 1).unwrap_err().contains("above 0"));
        let mut v = vars();
        v.push(v[0].clone());
        assert!(design(&v, 10, 1).unwrap_err().contains("twice"));
    }

    #[test]
    fn test_num_11_design_has_the_exact_mean_variance_and_one_value_per_stratum() {
        let n = 50;
        let cases = design(&vars(), n, 3).unwrap();
        let x1: Vec<f64> = cases.iter().map(|c| c["x1"]).collect();
        let m = moments(&x1).unwrap();
        assert!((m.mean - 5.0).abs() < 1e-9 && (m.variance - 100.0 / 12.0).abs() < 1e-9);
        let mut hit = vec![0; n];
        for x in &x1 {
            assert!((0.0..=10.0).contains(x), "{x} is outside the range");
            hit[((x / 10.0 * n as f64) as usize).min(n - 1)] += 1;
        }
        assert!(hit.iter().all(|&h| h == 1), "{hit:?}");
        let x2: Vec<f64> = cases.iter().map(|c| c["x2"]).collect();
        let m = moments(&x2).unwrap();
        assert!((m.mean - 5.0).abs() < 1e-9 && (m.variance - 4.0).abs() < 1e-9);
    }

    #[test]
    fn test_num_11_matrix_is_an_explicit_study_with_labels() {
        match matrix(&vars(), 5, 1).unwrap() {
            StudyMatrix::Explicit { cases, labels } => {
                assert_eq!(cases.len(), 5);
                assert_eq!(labels[0], "sample 1 of 5");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn test_num_11_moments_need_two_finite_values() {
        assert!(moments(&[1.0]).is_none());
        assert!(moments(&[1.0, f64::NAN]).is_none());
        let m = moments(&[1.0, 3.0]).unwrap();
        assert_eq!((m.mean, m.variance), (2.0, 2.0));
    }
}
