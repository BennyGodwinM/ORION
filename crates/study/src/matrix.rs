//! PHY-28: the study matrix — full factorial, one factor at a time, or an explicit list of
//! cases — turned into the list of cases a study runs, each with every parameter's value.

use crate::parameters::{format_number, ParameterSet};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One varied parameter and the values it takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Factor {
    pub parameter: String,
    pub values: Vec<f64>,
}

impl Factor {
    pub fn new(parameter: &str, values: &[f64]) -> Factor {
        Factor {
            parameter: parameter.to_string(),
            values: values.to_vec(),
        }
    }

    /// `count` evenly spaced values from `first` to `last` inclusive (`count` >= 2), e.g. the
    /// alpha values of a polar. Ends are exact.
    pub fn evenly_spaced(parameter: &str, first: f64, last: f64, count: usize) -> Factor {
        let values = match count {
            0 => Vec::new(),
            1 => vec![first],
            n => (0..n)
                .map(|i| {
                    if i == n - 1 {
                        last
                    } else {
                        first + (last - first) * i as f64 / (n - 1) as f64
                    }
                })
                .collect(),
        };
        Factor {
            parameter: parameter.to_string(),
            values,
        }
    }
}

/// How the cases of a study are chosen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StudyMatrix {
    /// Every combination of every factor's values: 3 x 4 x 2 values give 24 cases.
    FullFactorial { factors: Vec<Factor> },
    /// The baseline (every parameter at its own value), then each factor's other values one at
    /// a time with the rest at baseline.
    OneAtATime { factors: Vec<Factor> },
    /// The cases exactly as listed: each sets some parameters, the rest stay at baseline.
    /// FAA-10: `labels` (empty, or one per case) names each case's envelope point.
    Explicit {
        cases: Vec<BTreeMap<String, f64>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<String>,
    },
}

/// One case of a study: the values it sets, and every parameter's value in it (expressions
/// worked out).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StudyCase {
    /// 1-based.
    pub number: usize,
    /// The parameters this case sets (the rest are at their own values).
    pub set: BTreeMap<String, f64>,
    /// Every parameter's value in this case.
    pub values: BTreeMap<String, f64>,
    /// FAA-10: the label of the envelope point the case is (`A at 0 m, n = 2.5`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<String>,
}

impl StudyCase {
    /// The case's folder name: `case-001`.
    pub fn folder_name(&self) -> String {
        format!("case-{:03}", self.number)
    }

    /// The values it sets, as `alpha = 4, flap = 20` (baseline for none).
    pub fn label(&self) -> String {
        let settings = if self.set.is_empty() {
            "baseline".to_string()
        } else {
            self.set
                .iter()
                .map(|(k, v)| format!("{k} = {}", format_number(*v)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match &self.point {
            Some(point) => format!("{point} ({settings})"),
            None => settings,
        }
    }
}

/// The most cases a study may have.
pub const MAX_CASES: usize = 10_000;

fn check_factors(factors: &[Factor], set: &ParameterSet) -> Result<(), String> {
    if factors.is_empty() {
        return Err(ui_text::tr!("study.matrix.the_study_varies_no_parameter_add").to_string());
    }
    for (i, f) in factors.iter().enumerate() {
        if set.get(&f.parameter).is_none() {
            return Err(ui_text::tr!(
                "study.matrix.the_study_varies_but_there_is",
                parameter = f.parameter
            ));
        }
        if factors[..i].iter().any(|g| g.parameter == f.parameter) {
            return Err(ui_text::tr!(
                "study.matrix.is_varied_twice_put_all_its",
                parameter = f.parameter
            ));
        }
        if f.values.is_empty() {
            return Err(ui_text::tr!(
                "study.matrix.has_no_values_enter_at_least",
                parameter = f.parameter
            ));
        }
        for (j, v) in f.values.iter().enumerate() {
            if f.values[..j].contains(v) {
                return Err(ui_text::tr!(
                    "study.matrix.lists_the_value_twice_each_value",
                    parameter = f.parameter,
                    v = format_number(*v)
                ));
            }
        }
    }
    Ok(())
}

impl StudyMatrix {
    /// The cases, in order, each checked against the parameters (range, expressions). The error
    /// names the case and the problem.
    pub fn cases(&self, set: &ParameterSet) -> Result<Vec<StudyCase>, String> {
        let settings: Vec<BTreeMap<String, f64>> = match self {
            StudyMatrix::FullFactorial { factors } => {
                check_factors(factors, set)?;
                let total = factors
                    .iter()
                    .try_fold(1usize, |acc, f| acc.checked_mul(f.values.len()))
                    .filter(|n| *n <= MAX_CASES)
                    .ok_or_else(|| {
                        ui_text::tr!(
                            "study.matrix.the_full_factorial_would_make_more",
                            MAX_CASES = MAX_CASES
                        )
                    })?;
                // The last factor changes fastest (an odometer).
                (0..total)
                    .map(|mut index| {
                        let mut case = BTreeMap::new();
                        for f in factors.iter().rev() {
                            let n = f.values.len();
                            case.insert(f.parameter.clone(), f.values[index % n]);
                            index /= n;
                        }
                        case
                    })
                    .collect()
            }
            StudyMatrix::OneAtATime { factors } => {
                check_factors(factors, set)?;
                let mut out = vec![BTreeMap::new()];
                for f in factors {
                    let baseline = set.get(&f.parameter).map(|p| p.value);
                    for v in &f.values {
                        if Some(*v) != baseline {
                            out.push(BTreeMap::from([(f.parameter.clone(), *v)]));
                        }
                    }
                }
                if out.len() > MAX_CASES {
                    return Err(ui_text::tr!(
                        "study.matrix.the_study_would_make_more_than",
                        MAX_CASES = MAX_CASES
                    ));
                }
                out
            }
            StudyMatrix::Explicit { cases, labels } => {
                if !labels.is_empty() && labels.len() != cases.len() {
                    return Err(ui_text::tr!(
                        "study.matrix.the_list_has_labels_for_cases",
                        labels = labels.len(),
                        cases = cases.len()
                    ));
                }
                if cases.is_empty() {
                    return Err(ui_text::tr!("study.matrix.the_list_of_cases_is_empty").to_string());
                }
                if cases.len() > MAX_CASES {
                    return Err(ui_text::tr!(
                        "study.matrix.the_list_has_more_than_cases",
                        MAX_CASES = MAX_CASES
                    ));
                }
                // Two cases with the same settings are the same case, unless they are different
                // envelope points (the same flow at two load factors).
                let label = |i: usize| labels.get(i);
                for (i, c) in cases.iter().enumerate() {
                    if let Some(j) = (0..i).find(|&j| cases[j] == *c && label(j) == label(i)) {
                        return Err(ui_text::tr!(
                            "study.matrix.cases_and_are_the_same_remove",
                            j = j + 1,
                            i = i + 1
                        ));
                    }
                }
                cases.clone()
            }
        };
        let labels = match self {
            StudyMatrix::Explicit { labels, .. } => labels.clone(),
            _ => Vec::new(),
        };
        settings
            .into_iter()
            .enumerate()
            .map(|(i, set_values)| {
                let values = set
                    .evaluate_with(&set_values)
                    .map_err(|e| ui_text::tr!("study.matrix.case", i = i + 1, e = e))?;
                Ok(StudyCase {
                    number: i + 1,
                    set: set_values,
                    values,
                    point: labels.get(i).filter(|l| !l.is_empty()).cloned(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parameters::{Parameter, ParameterKind};

    fn params() -> ParameterSet {
        let mut set = ParameterSet::default();
        set.add(Parameter::new("alpha", ParameterKind::Alpha, 0.0))
            .unwrap();
        set.add(Parameter::new("M", ParameterKind::Mach, 0.3))
            .unwrap();
        set.add(Parameter::new("flap", ParameterKind::Flap, 0.0))
            .unwrap();
        set
    }

    /// PHY-28: a full factorial of 3 by 4 by 2 gives exactly 24 cases, and each combination
    /// occurs one time.
    #[test]
    fn test_phy_28_full_factorial_3_by_4_by_2_gives_24_cases_each_once() {
        let matrix = StudyMatrix::FullFactorial {
            factors: vec![
                Factor::new("M", &[0.2, 0.3, 0.4]),
                Factor::new("alpha", &[-2.0, 0.0, 4.0, 8.0]),
                Factor::new("flap", &[0.0, 20.0]),
            ],
        };
        let cases = matrix.cases(&params()).unwrap();
        assert_eq!(cases.len(), 24);
        let mut seen = std::collections::BTreeSet::new();
        for case in &cases {
            let key = (
                case.values["M"].to_bits(),
                case.values["alpha"].to_bits(),
                case.values["flap"].to_bits(),
            );
            assert!(seen.insert(key), "{} occurs twice", case.label());
        }
        for m in [0.2f64, 0.3, 0.4] {
            for a in [-2.0f64, 0.0, 4.0, 8.0] {
                for f in [0.0f64, 20.0] {
                    assert!(seen.contains(&(m.to_bits(), a.to_bits(), f.to_bits())));
                }
            }
        }
        assert_eq!(
            cases.iter().map(|c| c.number).collect::<Vec<_>>(),
            (1..=24).collect::<Vec<_>>()
        );
        assert_eq!(cases[0].folder_name(), "case-001");
        assert_eq!(cases[1].label(), "M = 0.2, alpha = -2, flap = 20");
    }

    /// PHY-28: one factor at a time gives the baseline plus each other value once, the rest
    /// at baseline; an explicit list gives its cases as listed.
    #[test]
    fn test_phy_28_one_at_a_time_and_explicit_list() {
        let set = params();
        let oat = StudyMatrix::OneAtATime {
            factors: vec![
                Factor::new("alpha", &[-2.0, 0.0, 4.0]),
                Factor::new("flap", &[10.0, 20.0]),
            ],
        };
        let cases = oat.cases(&set).unwrap();
        let labels: Vec<String> = cases.iter().map(StudyCase::label).collect();
        assert_eq!(
            labels,
            [
                "baseline",
                "alpha = -2",
                "alpha = 4",
                "flap = 10",
                "flap = 20"
            ]
        );
        assert_eq!(cases[3].values["alpha"], 0.0);
        assert_eq!(cases[3].values["M"], 0.3);

        let explicit = StudyMatrix::Explicit {
            cases: vec![
                BTreeMap::from([("alpha".to_string(), 2.0), ("M".to_string(), 0.5)]),
                BTreeMap::from([("flap".to_string(), 15.0)]),
            ],
            labels: Vec::new(),
        };
        let cases = explicit.cases(&set).unwrap();
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].values["M"], 0.5);
        assert_eq!(cases[1].values["flap"], 15.0);
        assert_eq!(cases[1].values["alpha"], 0.0);
    }

    /// Bad matrices are refused naming the problem and the fix.
    #[test]
    fn test_phy_28_bad_matrices_name_the_problem() {
        let set = params();
        let check = |m: StudyMatrix, problem: &str| {
            let e = m.cases(&set).unwrap_err();
            assert!(e.contains(problem), "{e}");
        };
        check(
            StudyMatrix::FullFactorial { factors: vec![] },
            "varies no parameter",
        );
        check(
            StudyMatrix::FullFactorial {
                factors: vec![Factor::new("beta", &[1.0])],
            },
            "no parameter of that name",
        );
        check(
            StudyMatrix::FullFactorial {
                factors: vec![Factor::new("alpha", &[1.0, 1.0])],
            },
            "lists the value 1 twice",
        );
        check(
            StudyMatrix::FullFactorial {
                factors: vec![Factor::new("alpha", &[1.0]), Factor::new("alpha", &[2.0])],
            },
            "varied twice",
        );
        check(
            StudyMatrix::FullFactorial {
                factors: vec![Factor::new("alpha", &[4.0, 40.0])],
            },
            "Case 2: alpha = 40 deg is outside its range",
        );
        check(
            StudyMatrix::Explicit {
                cases: vec![
                    BTreeMap::from([("alpha".to_string(), 2.0)]),
                    BTreeMap::from([("alpha".to_string(), 2.0)]),
                ],
                labels: Vec::new(),
            },
            "Cases 1 and 2 are the same",
        );
        // FAA-10: the same settings under two envelope point labels are two cases.
        let same = |labels: &[&str]| StudyMatrix::Explicit {
            cases: vec![BTreeMap::from([("alpha".to_string(), 2.0)]); 2],
            labels: labels.iter().map(|l| l.to_string()).collect(),
        };
        let cases = same(&["D at 0 m, n = 2.5", "E at 0 m, n = 0"])
            .cases(&params())
            .unwrap();
        assert_eq!(cases[1].point.as_deref(), Some("E at 0 m, n = 0"));
        assert_eq!(cases[1].label(), "E at 0 m, n = 0 (alpha = 2)");
        assert!(same(&["D", "D"]).cases(&params()).is_err());
        assert!(same(&["D"])
            .cases(&params())
            .unwrap_err()
            .contains("1 labels for 2 cases"));
        let big: Vec<f64> = (0..101).map(|i| i as f64 * 0.1 - 5.0).collect();
        check(
            StudyMatrix::FullFactorial {
                factors: vec![
                    Factor::new("alpha", &big),
                    Factor::new("flap", &big),
                    Factor::new("M", &[0.1, 0.2]),
                ],
            },
            "more than 10000 cases",
        );
    }

    #[test]
    fn evenly_spaced_has_exact_ends() {
        let f = Factor::evenly_spaced("alpha", -4.0, 12.0, 9);
        assert_eq!(f.values.len(), 9);
        assert_eq!(f.values[0], -4.0);
        assert_eq!(f.values[8], 12.0);
        assert_eq!(f.values[1], -2.0);
    }
}
