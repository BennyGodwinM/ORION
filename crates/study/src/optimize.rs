//! INT-12: the interface to optimization and design-of-experiments tools.
//!
//! Two ways to optimize a study parameter set against an objective that ORION evaluates (one
//! solver run per evaluation, for instance):
//!
//! - [`nelder_mead`], a derivative-free simplex search built into ORION, for a few parameters
//!   inside bounds with a fixed evaluation budget;
//! - [`run_external`], which hands the search to any program the user names (an open-source
//!   optimizer or design-of-experiments script) over a plain text protocol on its standard
//!   input and output, one JSON object per line.
//!
//! The external protocol. ORION starts the program (no shell: the program and each argument are
//! passed separately) and first writes
//! `{"variables":[{"name":"alpha","min":-2,"max":8}],"max_evaluations":20}`.
//! The program then answers with any number of
//! `{"evaluate":{"alpha":1.5}}` lines; for each, ORION runs the evaluation and writes back
//! `{"value":0.0123}` (or `{"error":"why it failed"}` when the evaluation did not give a
//! number). The program ends with `{"done":{"alpha":1.1}}` (its best point; optional) or by
//! closing its output. After `max_evaluations` evaluations ORION writes `{"stop":true}` instead
//! of a result, closes the program's input and waits for it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// One parameter to optimize and its bounds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bound {
    #[serde(rename = "name")]
    pub parameter: String,
    pub min: f64,
    pub max: f64,
}

/// The objective to minimize: parameter values in, the objective (or why there is none) out.
pub type Objective<'a> = dyn FnMut(&BTreeMap<String, f64>) -> Result<f64, String> + 'a;

/// One evaluation: the parameter values and the objective there.
#[derive(Clone, Debug, PartialEq)]
pub struct Evaluation {
    pub values: BTreeMap<String, f64>,
    pub objective: f64,
}

/// What an optimization found.
#[derive(Clone, Debug, PartialEq)]
pub struct Optimum {
    /// Every evaluation, in order.
    pub evaluations: Vec<Evaluation>,
    /// The index in `evaluations` of the lowest objective.
    pub best: usize,
}

impl Optimum {
    pub fn best(&self) -> &Evaluation {
        &self.evaluations[self.best]
    }

    fn from(evaluations: Vec<Evaluation>) -> Result<Optimum, String> {
        let best = evaluations
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.objective.total_cmp(&b.1.objective))
            .map(|(i, _)| i)
            .ok_or(ui_text::tr!(
                "study.optimize.the_optimizer_made_no_evaluation_raise"
            ))?;
        Ok(Optimum { evaluations, best })
    }

    /// The evaluations as CSV: one column per parameter, then `objective`; the best row is
    /// repeated at the end as `best`.
    pub fn csv(&self) -> String {
        let names: Vec<&String> = self.evaluations[0].values.keys().collect();
        let mut out = String::from("evaluation");
        for n in &names {
            out.push(',');
            out.push_str(n);
        }
        // not-ui-text: CSV header
        out.push_str(",objective\n");
        let row = |label: String, e: &Evaluation| {
            let mut line = label;
            for n in &names {
                line.push_str(&format!(",{}", e.values[*n]));
            }
            line.push_str(&format!(",{}\n", e.objective));
            line
        };
        for (i, e) in self.evaluations.iter().enumerate() {
            out.push_str(&row((i + 1).to_string(), e));
        }
        out.push_str(&row("best".to_string(), self.best()));
        out
    }
}

/// What is wrong with a set of bounds, naming the fix.
pub fn check_bounds(bounds: &[Bound]) -> Result<(), String> {
    if bounds.is_empty() {
        return Err(ui_text::tr!("study.optimize.nothing_to_optimize_add_at_least").into());
    }
    for (i, b) in bounds.iter().enumerate() {
        if !(b.min.is_finite() && b.max.is_finite()) || b.min >= b.max {
            return Err(ui_text::tr!(
                "study.optimize.the_lowest_value_must_be_a",
                parameter = b.parameter
            ));
        }
        if bounds[..i].iter().any(|o| o.parameter == b.parameter) {
            return Err(ui_text::tr!(
                "study.optimize.is_listed_twice_give_it_one",
                parameter = b.parameter
            ));
        }
    }
    Ok(())
}

fn values_of(bounds: &[Bound], x: &[f64]) -> BTreeMap<String, f64> {
    bounds
        .iter()
        .zip(x)
        .map(|(b, v)| (b.parameter.clone(), *v))
        .collect()
}

fn evaluate_checked(f: &mut Objective<'_>, values: &BTreeMap<String, f64>) -> Result<f64, String> {
    let v = f(values)?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(ui_text::tr!("study.optimize.the_evaluation_gave_no_finite_number").into())
    }
}

/// Nelder-Mead simplex search for the lowest objective inside `bounds`, starting at the middle
/// of the bounds (or `start`), with at most `max_evaluations` evaluations. It stops early once
/// every vertex of the simplex is within `tolerance` of the best one in every parameter (0
/// never stops early). Points outside the bounds are moved onto them before they are evaluated.
pub fn nelder_mead(
    bounds: &[Bound],
    start: Option<&BTreeMap<String, f64>>,
    max_evaluations: usize,
    tolerance: f64,
    f: &mut Objective<'_>,
) -> Result<Optimum, String> {
    check_bounds(bounds)?;
    let n = bounds.len();
    if max_evaluations < n + 1 {
        return Err(ui_text::tr!(
            "study.optimize.parameters_need_at_least_evaluations_to",
            n = n,
            n2 = n + 1
        ));
    }
    let clamp = |x: &mut Vec<f64>| {
        for (v, b) in x.iter_mut().zip(bounds) {
            *v = v.clamp(b.min, b.max);
        }
    };
    let mut log: Vec<Evaluation> = Vec::new();
    let mut eval = |x: &[f64], log: &mut Vec<Evaluation>| -> Result<f64, String> {
        let values = values_of(bounds, x);
        let objective = evaluate_checked(f, &values)?;
        log.push(Evaluation { values, objective });
        Ok(objective)
    };
    let origin: Vec<f64> = bounds
        .iter()
        .map(|b| {
            start
                .and_then(|s| s.get(&b.parameter))
                .copied()
                .unwrap_or(0.5 * (b.min + b.max))
                .clamp(b.min, b.max)
        })
        .collect();
    // The first simplex: the start, and a step of a fifth of each range along each parameter
    // (towards the middle when the start is near the upper bound).
    let mut simplex: Vec<(Vec<f64>, f64)> = Vec::new();
    let f0 = eval(&origin, &mut log)?;
    simplex.push((origin.clone(), f0));
    for (i, b) in bounds.iter().enumerate() {
        let mut x = origin.clone();
        let step = 0.2 * (b.max - b.min);
        x[i] = if x[i] + step <= b.max {
            x[i] + step
        } else {
            x[i] - step
        };
        clamp(&mut x);
        let fx = eval(&x, &mut log)?;
        simplex.push((x, fx));
    }
    while log.len() < max_evaluations {
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
        if tolerance > 0.0
            && simplex.iter().skip(1).all(|(x, _)| {
                x.iter()
                    .zip(&simplex[0].0)
                    .all(|(a, b)| (a - b).abs() <= tolerance)
            })
        {
            break;
        }
        let worst = simplex.len() - 1;
        let centroid: Vec<f64> = (0..n)
            .map(|d| simplex[..worst].iter().map(|(x, _)| x[d]).sum::<f64>() / n as f64)
            .collect();
        let towards = |coef: f64| -> Vec<f64> {
            let mut x: Vec<f64> = (0..n)
                .map(|d| centroid[d] + coef * (simplex[worst].0[d] - centroid[d]))
                .collect();
            clamp(&mut x);
            x
        };
        let reflected = towards(-1.0);
        let fr = eval(&reflected, &mut log)?;
        if fr < simplex[0].1 {
            if log.len() >= max_evaluations {
                simplex[worst] = (reflected, fr);
                break;
            }
            let expanded = towards(-2.0);
            let fe = eval(&expanded, &mut log)?;
            simplex[worst] = if fe < fr {
                (expanded, fe)
            } else {
                (reflected, fr)
            };
        } else if fr < simplex[worst - 1].1 {
            simplex[worst] = (reflected, fr);
        } else {
            let outside = fr < simplex[worst].1;
            if log.len() >= max_evaluations {
                break;
            }
            let contracted = towards(if outside { -0.5 } else { 0.5 });
            let fc = eval(&contracted, &mut log)?;
            if fc < fr.min(simplex[worst].1) {
                simplex[worst] = (contracted, fc);
            } else {
                // Shrink towards the best vertex.
                let best = simplex[0].0.clone();
                for v in simplex.iter_mut().skip(1) {
                    if log.len() >= max_evaluations {
                        break;
                    }
                    for (x, b) in v.0.iter_mut().zip(&best) {
                        *x = b + 0.5 * (*x - b);
                    }
                    clamp(&mut v.0);
                    v.1 = eval(&v.0, &mut log)?;
                }
            }
        }
    }
    Optimum::from(log)
}

/// The messages the external program writes.
#[derive(Deserialize)]
struct FromTool {
    evaluate: Option<BTreeMap<String, f64>>,
    done: Option<BTreeMap<String, f64>>,
}

/// Hands the search to the program `program` (with `args`): see the module documentation for
/// the protocol. `wait` is the longest ORION waits for the program's next line.
pub fn run_external(
    program: &str,
    args: &[String],
    bounds: &[Bound],
    max_evaluations: usize,
    wait: Duration,
    f: &mut Objective<'_>,
) -> Result<Optimum, String> {
    check_bounds(bounds)?;
    if max_evaluations == 0 {
        return Err(ui_text::tr!("study.optimize.raise_the_number_of_evaluations_above").into());
    }
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|_| {
            ui_text::tr!(
                "study.optimize.could_not_start_the_optimizer_check",
                program = program
            )
        })?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or(ui_text::tr!("study.optimize.the_optimizer_has_no_input"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or(ui_text::tr!("study.optimize.the_optimizer_has_no_output"))?;
    let (tx, rx) = mpsc::channel::<std::io::Result<String>>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let send = |stdin: &mut std::process::ChildStdin, line: String| -> Result<(), String> {
        writeln!(stdin, "{line}")
            .and_then(|_| stdin.flush())
            .map_err(|_| {
                ui_text::tr!(
                    "study.optimize.the_optimizer_stopped_reading_check_its",
                    program = program
                )
            })
    };
    let hello = serde_json::json!({ "variables": bounds, "max_evaluations": max_evaluations });
    let mut log: Vec<Evaluation> = Vec::new();
    let outcome = (|| -> Result<(), String> {
        send(&mut stdin, hello.to_string())?;
        loop {
            let line = match rx.recv_timeout(wait) {
                Ok(Ok(l)) => l,
                Ok(Err(e)) => {
                    return Err(ui_text::tr!(
                        "study.optimize.could_not_read_the_optimizer_s",
                        e = e
                    ))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(ui_text::tr!(
                        "study.optimize.the_optimizer_did_not_answer_within",
                        program = program,
                        as_secs = wait.as_secs()
                    ))
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            let msg: FromTool = serde_json::from_str(&line).map_err(|_| {
                format!(
                    "The optimizer '{program}' wrote a line ORION cannot read. Each line must be \
                     JSON such as {{\"evaluate\":{{\"alpha\":1.5}}}}."
                )
            })?;
            if msg.done.is_some() {
                return Ok(());
            }
            let Some(point) = msg.evaluate else {
                return Err(ui_text::tr!(
                    "study.optimize.the_optimizer_wrote_a_line_with",
                    program = program
                ));
            };
            if log.len() >= max_evaluations {
                send(&mut stdin, r#"{"stop":true}"#.into())?;
                return Ok(());
            }
            let mut values = BTreeMap::new();
            for b in bounds {
                let v = *point.get(&b.parameter).ok_or_else(|| {
                    ui_text::tr!(
                        "study.optimize.the_optimizer_asked_for_an_evaluation",
                        parameter = b.parameter
                    )
                })?;
                if !(b.min..=b.max).contains(&v) {
                    return Err(ui_text::tr!(
                        "study.optimize.the_optimizer_asked_for_outside_its",
                        parameter = b.parameter,
                        v = v,
                        b = b.min,
                        b2 = b.max
                    ));
                }
                values.insert(b.parameter.clone(), v);
            }
            let reply = match evaluate_checked(f, &values) {
                Ok(v) => {
                    log.push(Evaluation {
                        values,
                        objective: v,
                    });
                    serde_json::json!({ "value": v })
                }
                Err(e) => serde_json::json!({ "error": e }),
            };
            send(&mut stdin, reply.to_string())?;
            if log.len() >= max_evaluations {
                // Tell the program it has used its budget; it should answer with "done".
                send(&mut stdin, r#"{"stop":true}"#.into())?;
                return Ok(());
            }
        }
    })();
    drop(stdin);
    // Give a program that finished normally a moment to exit on its own, then end it.
    let grace = if outcome.is_ok() { 5 } else { 0 };
    let deadline = std::time::Instant::now() + Duration::from_secs(grace);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    outcome?;
    Optimum::from(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Vec<Bound> {
        vec![
            Bound {
                parameter: "alpha".into(),
                min: -5.0,
                max: 5.0,
            },
            Bound {
                parameter: "flap".into(),
                min: -10.0,
                max: 10.0,
            },
        ]
    }

    /// A reference objective with its known minimum at alpha = 1.5, flap = -3.
    fn reference(v: &BTreeMap<String, f64>) -> Result<f64, String> {
        let (a, f) = (v["alpha"] - 1.5, v["flap"] + 3.0);
        Ok(2.0 + a * a + 0.5 * f * f + 0.3 * a * f)
    }

    #[test]
    fn test_int_12_built_in_optimizer_finds_the_known_minimum_in_20_evaluations() {
        let mut calls = 0;
        let found = nelder_mead(&bounds(), None, 20, 0.0, &mut |v| {
            calls += 1;
            reference(v)
        })
        .unwrap();
        assert_eq!(calls, 20);
        assert_eq!(found.evaluations.len(), 20);
        let best = found.best();
        assert!((best.values["alpha"] - 1.5).abs() < 0.15, "{best:?}");
        assert!((best.values["flap"] + 3.0).abs() < 0.15, "{best:?}");
        assert!(best.objective - 2.0 < 0.02, "{best:?}");
    }

    #[test]
    fn test_int_12_stays_inside_the_bounds_when_the_minimum_is_outside() {
        let found = nelder_mead(&bounds(), None, 30, 0.0, &mut |v| {
            Ok(-v["alpha"] - v["flap"])
        })
        .unwrap();
        for e in &found.evaluations {
            assert!((-5.0..=5.0).contains(&e.values["alpha"]));
            assert!((-10.0..=10.0).contains(&e.values["flap"]));
        }
        let best = found.best();
        assert!(
            best.values["alpha"] > 4.9 && best.values["flap"] > 9.8,
            "{best:?}"
        );
    }

    #[test]
    fn test_int_12_stops_early_within_the_tolerance_and_names_bad_input() {
        let found = nelder_mead(&bounds(), None, 200, 0.01, &mut |v| reference(v)).unwrap();
        assert!(found.evaluations.len() < 200);
        assert!(nelder_mead(&bounds(), None, 2, 0.0, &mut |v| reference(v))
            .unwrap_err()
            .contains("at least 3"));
        assert!(nelder_mead(&[], None, 10, 0.0, &mut |v| reference(v))
            .unwrap_err()
            .contains("Add at least one"));
        let err = nelder_mead(&bounds(), None, 10, 0.0, &mut |_| Ok(f64::NAN)).unwrap_err();
        assert!(err.contains("no finite number"), "{err}");
    }

    #[test]
    fn test_int_12_csv_lists_every_evaluation_and_the_best() {
        let found = nelder_mead(&bounds(), None, 8, 0.0, &mut |v| reference(v)).unwrap();
        let csv = found.csv();
        assert!(csv.starts_with("evaluation,alpha,flap,objective\n"));
        assert_eq!(csv.lines().count(), 1 + 8 + 1);
        assert!(csv.lines().last().unwrap().starts_with("best,"));
    }

    #[cfg(unix)]
    #[test]
    fn test_int_12_external_program_drives_20_evaluations_over_the_protocol() {
        // An external program (a POSIX shell script) proposes a coarse grid search on `alpha`
        // alone and ends with `done`; ORION answers each request with its objective.
        let dir = std::env::temp_dir().join(format!("orion-int12-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("tool.sh");
        std::fs::write(
            &script,
            r#"read hello
i=0
while [ $i -lt 40 ]; do
  a=$(awk -v i=$i 'BEGIN { printf "%.4f", -5 + 10 * i / 39 }')
  printf '{"evaluate":{"alpha":%s,"flap":-3}}\n' "$a"
  read reply
  case "$reply" in *stop*) break;; esac
  i=$((i + 1))
done
printf '{"done":{"alpha":0,"flap":0}}\n'
"#,
        )
        .unwrap();
        let mut calls = 0;
        let found = run_external(
            "sh",
            &[script.to_string_lossy().into_owned()],
            &bounds(),
            20,
            Duration::from_secs(20),
            &mut |v| {
                calls += 1;
                reference(v)
            },
        )
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(calls, 20, "the budget is 20 evaluations");
        // 20 of the 40 grid points were tried (alpha from -5 in steps of 10/39).
        assert!(found.best().values["alpha"] < 0.0);
        assert_eq!(found.evaluations.len(), 20);
    }

    #[test]
    fn test_int_12_external_program_errors_name_the_next_action() {
        let err = run_external(
            "orion-no-such-optimizer",
            &[],
            &bounds(),
            5,
            Duration::from_secs(1),
            &mut |v| reference(v),
        )
        .unwrap_err();
        assert!(err.contains("Check the program name"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn test_int_12_external_program_outside_the_bounds_or_silent_is_refused() {
        let out_of_bounds = run_external(
            "sh",
            &[
                "-c".into(),
                r#"read h; echo '{"evaluate":{"alpha":99,"flap":0}}'; read r"#.into(),
            ],
            &bounds(),
            5,
            Duration::from_secs(5),
            &mut |v| reference(v),
        )
        .unwrap_err();
        assert!(
            out_of_bounds.contains("outside its bounds"),
            "{out_of_bounds}"
        );
        let silent = run_external(
            "sh",
            &["-c".into(), "read h; sleep 30".into()],
            &bounds(),
            5,
            Duration::from_millis(300),
            &mut |v| reference(v),
        )
        .unwrap_err();
        assert!(silent.contains("did not answer"), "{silent}");
    }
}
