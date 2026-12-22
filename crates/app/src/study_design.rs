//! NUM-11, INT-12, INT-14: the headless commands that sample a design (`lhs-design`), propagate
//! an uncertainty over a finished sampled study (`propagate-uncertainty`), hand an optimization
//! to an evaluator and optimizer (`optimize`) and build a surrogate table from a finished study
//! (`surrogate`). The numerical methods are in the `study` crate; this reads study results and
//! parses the command-line specifications.

use crate::study_results::StudyResults;
use std::collections::BTreeMap;
use study::optimize::Bound;
use study::sampling::{Distribution, Variable};

fn number(text: &str, spec: &str) -> Result<f64, String> {
    text.trim().parse::<f64>().map_err(|_| {
        format!(
            "'{text}' in '{spec}' is not a number. Write it as NAME=LOW:HIGH or \
             NAME=normal:MEAN:STDDEV."
        )
    })
}

fn split_spec(spec: &str) -> Result<(&str, &str), String> {
    spec.split_once('=')
        .filter(|(n, r)| !n.trim().is_empty() && !r.trim().is_empty())
        .ok_or_else(|| {
            format!(
                "'{spec}' is not a parameter range. Write it as NAME=LOW:HIGH, for example \
                 alpha=-2:8."
            )
        })
}

/// `alpha=-2:8` (uniform) or `speed=normal:40:2` (normal).
pub fn parse_variable(spec: &str) -> Result<Variable, String> {
    let (name, range) = split_spec(spec)?;
    let parts: Vec<&str> = range.split(':').collect();
    let distribution = match parts.as_slice() {
        [lo, hi] => Distribution::Uniform {
            min: number(lo, spec)?,
            max: number(hi, spec)?,
        },
        ["normal", mean, sd] => Distribution::Normal {
            mean: number(mean, spec)?,
            std_dev: number(sd, spec)?,
        },
        _ => {
            return Err(format!(
                "'{spec}' is not a parameter range. Write it as NAME=LOW:HIGH or \
                 NAME=normal:MEAN:STDDEV."
            ))
        }
    };
    Ok(Variable {
        parameter: name.trim().to_string(),
        distribution,
    })
}

/// `alpha=-2:8`.
pub fn parse_bound(spec: &str) -> Result<Bound, String> {
    match parse_variable(spec)? {
        Variable {
            parameter,
            distribution: Distribution::Uniform { min, max },
        } => Ok(Bound {
            parameter,
            min,
            max,
        }),
        _ => Err(format!(
            "'{spec}' is not a pair of bounds. Write it as NAME=LOW:HIGH, for example alpha=-2:8."
        )),
    }
}

/// `alpha=3,flap=7`.
pub fn parse_point(spec: &str) -> Result<BTreeMap<String, f64>, String> {
    let mut point = BTreeMap::new();
    for item in spec.split(',') {
        let (name, value) = item.split_once('=').ok_or_else(|| {
            format!("'{item}' is not a value. Write the point as NAME=VALUE,NAME=VALUE.")
        })?;
        point.insert(name.trim().to_string(), number(value, item)?);
    }
    Ok(point)
}

/// The design as CSV: a `sample` column, then one column per parameter.
pub fn design_csv(variables: &[Variable], samples: usize, seed: u64) -> Result<String, String> {
    let cases = study::sampling::design(variables, samples, seed)?;
    let mut out = String::from("sample");
    for v in variables {
        out.push(',');
        out.push_str(&v.parameter);
    }
    out.push('\n');
    for (i, case) in cases.iter().enumerate() {
        out.push_str(&(i + 1).to_string());
        for v in variables {
            out.push_str(&format!(",{}", case[&v.parameter]));
        }
        out.push('\n');
    }
    Ok(out)
}

/// One coefficient's finished values over a study: the values, and how many cases had none.
fn coefficient_values(
    results: &StudyResults,
    coefficient: &str,
) -> Result<(Vec<f64>, usize), String> {
    if !results.coefficient_names.iter().any(|c| c == coefficient) {
        return Err(format!(
            "No case has a coefficient called '{coefficient}' (the study has {}). Choose one of \
             them with --coefficient.",
            if results.coefficient_names.is_empty() {
                "none yet: run its cases".to_string()
            } else {
                results.coefficient_names.join(", ")
            }
        ));
    }
    let values: Vec<f64> = results
        .cases
        .iter()
        .filter_map(|c| c.outcome.as_ref().ok().and_then(|co| co.get(coefficient)))
        .collect();
    let missing = results.cases.len() - values.len();
    Ok((values, missing))
}

/// NUM-11: the mean and variance of `coefficient` over the finished cases of a sampled study.
pub fn propagation_text(results: &StudyResults, coefficient: &str) -> Result<String, String> {
    let (values, missing) = coefficient_values(results, coefficient)?;
    let m = study::sampling::moments(&values).ok_or_else(|| {
        format!("Fewer than 2 cases have a {coefficient} result. Run the study's cases first.")
    })?;
    let mut out = format!(
        "{coefficient}: mean {}, variance {}, standard deviation {} over {} samples",
        study::parameters::format_number(m.mean),
        study::parameters::format_number(m.variance),
        study::parameters::format_number(m.std_dev),
        m.samples
    );
    if missing > 0 {
        out.push_str(&format!(
            "; {missing} case{} without a result left out",
            if missing == 1 { "" } else { "s" }
        ));
    }
    Ok(out)
}

/// INT-14: a surrogate of `coefficient` over `parameters` (the study's varied parameters when
/// empty) from the finished cases.
pub fn fit_surrogate(
    results: &StudyResults,
    coefficient: &str,
    parameters: &[String],
) -> Result<study::surrogate::Surrogate, String> {
    coefficient_values(results, coefficient)?;
    let names: Vec<String> = if parameters.is_empty() {
        results.varied_parameters()
    } else {
        parameters.to_vec()
    };
    if names.is_empty() {
        return Err(
            "The study varies no parameter, so there is nothing to build a surrogate over. \
                    Vary a parameter in the study and run it."
                .into(),
        );
    }
    let mut points = Vec::new();
    let mut values = Vec::new();
    for case in &results.cases {
        let Some(v) = case.outcome.as_ref().ok().and_then(|c| c.get(coefficient)) else {
            continue;
        };
        let Some(p) = names
            .iter()
            .map(|n| case.parameters.get(n).copied())
            .collect::<Option<Vec<f64>>>()
        else {
            continue;
        };
        points.push(p);
        values.push(v);
    }
    study::surrogate::Surrogate::fit(&names, &points, &values)
}

/// The report `orion surrogate` prints: the model error, and the prediction at `at`.
pub fn surrogate_text(
    s: &study::surrogate::Surrogate,
    coefficient: &str,
    at: Option<&BTreeMap<String, f64>>,
) -> Result<String, String> {
    let e = s.model_error();
    let fmt = study::parameters::format_number;
    let mut out = format!(
        "Surrogate of {coefficient} over {} from {} cases. Model error (leave one out): largest \
         {}% of the {coefficient} range, root mean square {}%",
        s.parameters.join(", "),
        e.cases,
        fmt(e.max_percent_of_range),
        fmt(e.rms_percent_of_range)
    );
    if let Some(v) = e.max_percent_of_value {
        out.push_str(&format!(", largest {}% of the case's own value", fmt(v)));
    }
    out.push('.');
    if let Some(at) = at {
        let x = s
            .parameters
            .iter()
            .map(|n| {
                at.get(n)
                    .copied()
                    .ok_or_else(|| format!("Give a value for {n} in --at, for example {n}=3."))
            })
            .collect::<Result<Vec<f64>, String>>()?;
        let y = s.predict(&x)?;
        out.push_str(&format!(
            "\n{coefficient} at {} = {}",
            point_text(s, &x),
            fmt(y)
        ));
        if !s.inside(&x) {
            out.push_str(
                " (outside the range of the study's cases: an extrapolation, the model error \
                 above does not apply)",
            );
        }
    }
    Ok(out)
}

fn point_text(s: &study::surrogate::Surrogate, x: &[f64]) -> String {
    s.parameters
        .iter()
        .zip(x)
        .map(|(n, v)| format!("{n} {}", study::parameters::format_number(*v)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Runs the evaluator program once at `values`: it gets each parameter as a `NAME=VALUE`
/// argument and writes the objective as the last line of its standard output.
pub fn run_evaluator(
    program: &str,
    args: &[String],
    values: &BTreeMap<String, f64>,
) -> Result<f64, String> {
    let output = std::process::Command::new(program)
        .args(args)
        .args(values.iter().map(|(n, v)| format!("{n}={v}")))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|_| {
            format!(
                "Could not start the evaluator '{program}'. Check the program name and that it \
                 is installed."
            )
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Err(format!(
            "The evaluator '{program}' failed ({}){}. Run it by hand with the same arguments to \
             see why.",
            output.status,
            if last.is_empty() {
                String::new()
            } else {
                format!(": {last}")
            }
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    line.trim().parse::<f64>().map_err(|_| {
        format!(
            "The evaluator '{program}' did not write the objective as the last line of its output \
             (it wrote '{}'). Make it print one number.",
            line.chars().take(60).collect::<String>()
        )
    })
}

/// What `orion optimize` and the Study panel's Optimization section ask for.
pub struct SearchRequest<'a> {
    pub vars: &'a [String],
    pub evaluator: &'a str,
    pub evaluator_args: &'a [String],
    pub evals: usize,
    pub tolerance: f64,
    pub tool: Option<&'a str>,
    pub tool_args: &'a [String],
}

/// The message of a search stopped by its caller.
pub const SEARCH_STOPPED: &str = "The search was stopped before it finished.";

/// INT-12: runs the search `request` describes. `progress` is told each evaluation (its number
/// and the objective or the problem); once `cancel` is set the next evaluation fails with
/// [`SEARCH_STOPPED`] and the search ends. The error names the problem and the next action.
pub fn search(
    request: &SearchRequest<'_>,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(usize, &Result<f64, String>),
) -> Result<study::optimize::Optimum, String> {
    use std::sync::atomic::Ordering;
    let bounds = request
        .vars
        .iter()
        .map(|v| parse_bound(v))
        .collect::<Result<Vec<_>, String>>()?;
    let mut count = 0usize;
    let mut evaluate = |values: &BTreeMap<String, f64>| {
        if cancel.load(Ordering::Relaxed) {
            return Err(SEARCH_STOPPED.to_string());
        }
        count += 1;
        let result = run_evaluator(request.evaluator, request.evaluator_args, values);
        progress(count, &result);
        result
    };
    match request.tool {
        Some(program) => study::optimize::run_external(
            program,
            request.tool_args,
            &bounds,
            request.evals,
            std::time::Duration::from_secs(3600),
            &mut evaluate,
        ),
        None => study::optimize::nelder_mead(
            &bounds,
            None,
            request.evals,
            request.tolerance,
            &mut evaluate,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study_results::{CaseResult, Coefficients};

    fn study_with(cases: &[(f64, f64, Option<f64>)]) -> StudyResults {
        let mut r = StudyResults::default();
        for (i, (alpha, flap, cl)) in cases.iter().enumerate() {
            r.cases.push(CaseResult {
                folder: format!("case-{:03}", i + 1),
                label: String::new(),
                parameters: [("alpha".to_string(), *alpha), ("flap".to_string(), *flap)]
                    .into_iter()
                    .collect(),
                outcome: match cl {
                    Some(v) => Ok(Coefficients {
                        file_name: "forceCoeffs.dat".into(),
                        time: "100".into(),
                        values: vec![("Cl".into(), v.to_string(), *v)],
                    }),
                    None => Err("not run".into()),
                },
                case_setup: None,
            });
        }
        r.parameter_names = vec!["alpha".into(), "flap".into()];
        r.coefficient_names = vec!["Cl".into()];
        r
    }

    #[test]
    fn test_num_11_specs_parse_and_bad_ones_name_the_fix() {
        let v = parse_variable("alpha=-2:8").unwrap();
        assert_eq!(v.parameter, "alpha");
        assert_eq!(
            v.distribution,
            Distribution::Uniform {
                min: -2.0,
                max: 8.0
            }
        );
        let v = parse_variable("speed=normal:40:2").unwrap();
        assert_eq!(
            v.distribution,
            Distribution::Normal {
                mean: 40.0,
                std_dev: 2.0
            }
        );
        assert!(parse_variable("alpha")
            .unwrap_err()
            .contains("NAME=LOW:HIGH"));
        assert!(parse_variable("alpha=1:x")
            .unwrap_err()
            .contains("not a number"));
        assert!(parse_bound("a=normal:1:2")
            .unwrap_err()
            .contains("pair of bounds"));
        assert_eq!(parse_point("alpha=3,flap=7").unwrap()["flap"], 7.0);
        assert!(parse_point("alpha").unwrap_err().contains("NAME=VALUE"));
    }

    #[test]
    fn test_num_11_design_csv_has_one_row_per_sample() {
        let vars = vec![
            parse_variable("alpha=0:10").unwrap(),
            parse_variable("flap=-5:5").unwrap(),
        ];
        let csv = design_csv(&vars, 12, 4).unwrap();
        assert!(csv.starts_with("sample,alpha,flap\n"));
        assert_eq!(csv.lines().count(), 13);
        assert_eq!(csv, design_csv(&vars, 12, 4).unwrap());
    }

    #[test]
    fn test_num_11_propagation_text_gives_mean_and_variance_and_counts_gaps() {
        let r = study_with(&[
            (0.0, 0.0, Some(1.0)),
            (1.0, 0.0, Some(3.0)),
            (2.0, 0.0, None),
        ]);
        let t = propagation_text(&r, "Cl").unwrap();
        assert!(
            t.contains("mean 2") && t.contains("variance 2") && t.contains("over 2 samples"),
            "{t}"
        );
        assert!(t.contains("1 case without a result left out"), "{t}");
        assert!(propagation_text(&r, "Cd").unwrap_err().contains("Cl"));
        let one = study_with(&[(0.0, 0.0, Some(1.0))]);
        assert!(propagation_text(&one, "Cl")
            .unwrap_err()
            .contains("Fewer than 2"));
    }

    #[test]
    fn test_int_14_surrogate_from_study_results_reports_error_and_prediction() {
        let mut cases = Vec::new();
        for a in [0.0, 3.0, 6.0, 9.0] {
            for f in [0.0, 10.0, 20.0] {
                cases.push((a, f, Some(0.2 + 0.1 * a + 0.01 * f)));
            }
        }
        cases.push((12.0, 0.0, None));
        let r = study_with(&cases);
        let s = fit_surrogate(&r, "Cl", &[]).unwrap();
        assert_eq!(s.parameters, vec!["alpha".to_string(), "flap".to_string()]);
        let at = parse_point("alpha=4,flap=5").unwrap();
        let t = surrogate_text(&s, "Cl", Some(&at)).unwrap();
        assert!(t.contains("from 12 cases"), "{t}");
        assert!(t.contains("Cl at alpha 4, flap 5 = 0.65"), "{t}");
        let far = parse_point("alpha=20,flap=5").unwrap();
        assert!(surrogate_text(&s, "Cl", Some(&far))
            .unwrap()
            .contains("extrapolation"));
        let missing = parse_point("alpha=4").unwrap();
        assert!(surrogate_text(&s, "Cl", Some(&missing))
            .unwrap_err()
            .contains("flap"));
    }

    #[cfg(unix)]
    #[test]
    fn test_int_12_evaluator_program_gets_parameters_and_gives_the_objective() {
        let values: BTreeMap<String, f64> =
            [("alpha".to_string(), 3.0), ("flap".to_string(), 1.0)].into();
        let script = r#"for a in "$@"; do case $a in alpha=*) x=${a#alpha=};; esac; done; echo noise; echo "$x * 2" | awk '{print $1 * 2}'"#;
        let v = run_evaluator(
            "sh",
            &["-c".into(), script.into(), "evaluator".into()],
            &values,
        )
        .unwrap();
        assert_eq!(v, 6.0);
        let fail = run_evaluator("sh", &["-c".into(), "echo bad >&2; exit 3".into()], &values)
            .unwrap_err();
        assert!(fail.contains("failed") && fail.contains("bad"), "{fail}");
        let text = run_evaluator("sh", &["-c".into(), "echo hello".into()], &values).unwrap_err();
        assert!(text.contains("Make it print one number"), "{text}");
        assert!(run_evaluator("orion-no-such", &[], &values)
            .unwrap_err()
            .contains("Check the program name"));
    }
}
