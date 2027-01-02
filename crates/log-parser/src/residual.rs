//! Parses `simpleFoam`'s per-iteration residual lines into samples, and checks convergence
//! against the criteria `case_writer::dict_writer` writes into `fvSolution`'s `residualControl`
//! (`p` 1e-4, `U` 1e-5, `k`/`epsilon`/`omega` 1e-5), on the same residual OpenFOAM tests them
//! against: each field's *Initial* residual from its first solve in the iteration. (The Final
//! residual is only the linear solver's exit tolerance — about `relTol` x Initial — so judging it
//! would call a run converged ~10x too early.) The line format recognized here — `Time = N` and
//! `<solver>:  Solving for <field>, Initial residual = <value>, ...` — is OpenFOAM's
//! documented output shape, not validated against a real solver run in this session; that
//! confirmation is the project's own nightly/weekly validation gate (mirrors
//! `meshing::quality_parser`'s own disclaimer for `checkMesh` output).

use std::collections::BTreeMap;

/// `p`'s residualControl criterion — the value written into `fvSolution`.
pub const PRESSURE_CRITERION: f64 = case_writer::dict_writer::RESIDUAL_CONTROL_P;
/// Every `U{x,y,z}` field's residualControl criterion — the value written into `fvSolution`.
pub const VELOCITY_CRITERION: f64 = case_writer::dict_writer::RESIDUAL_CONTROL_U;
/// `k`, `epsilon` and `omega`'s residualControl criterion — the value written into `fvSolution`.
/// Checked only for the turbulence fields the solver actually solved (a laminar run has none).
pub const TURBULENCE_CRITERION: f64 = case_writer::dict_writer::RESIDUAL_CONTROL_TURBULENCE;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResidualSample {
    pub iteration: u32,
    /// Field name (`Ux`, `Uy`, `Uz`, `p`, `k`, `epsilon`, ...) to its Initial residual this
    /// iteration (from the field's first solve, when it is solved more than once).
    pub fields: BTreeMap<String, f64>,
    /// MON-04: the same fields' Final residual of that first solve, as the log prints it.
    pub final_fields: BTreeMap<String, f64>,
}

/// Accumulates output lines across calls (a real run streams them a few at a time), finalizing
/// one `ResidualSample` each time a new `Time = N` line starts the next iteration.
#[derive(Clone, Debug, Default)]
pub struct ResidualAccumulator {
    current_iteration: Option<u32>,
    current_fields: BTreeMap<String, f64>,
    current_finals: BTreeMap<String, f64>,
    /// Epic 5VCJdAl review: the first `Time = …` value that could not be read as an iteration
    /// (e.g. `Time = 12 CAD`, `Time = 0.5s`), kept so the run can say so instead of silently
    /// recording nothing.
    unreadable_time: Option<String>,
    /// Whether any `Time = …` line was read.
    read_any_time: bool,
    /// MON-02: a transient run's fractional times (`Time = 0.005`) are numbered as steps 1, 2,
    /// 3 … in the order they appear, once the first fractional time has been seen; before that
    /// (and for a steady run) the whole-number time is the iteration.
    step_numbering: bool,
    /// The last iteration number given (the step count once `step_numbering` is on).
    last_iteration: u32,
}

impl ResidualAccumulator {
    /// Feeds newly-arrived lines, returning every `ResidualSample` that became complete (i.e.
    /// every `Time = N` line after the first one encountered, finalizing the iteration before
    /// it). The still-open final iteration is not returned until finalized — see
    /// `finish`.
    pub fn feed(&mut self, lines: &[String]) -> Vec<ResidualSample> {
        let mut finished = Vec::new();
        for line in lines {
            if let Some(iteration) = self.iteration_of(line) {
                if let Some(sample) = self.finalize() {
                    finished.push(sample);
                }
                self.current_iteration = Some(iteration);
                self.read_any_time = true;
            } else if let Some(value) = time_line_value(line) {
                if self.unreadable_time.is_none() {
                    self.unreadable_time = Some(value.to_string());
                }
            } else if is_execution_time_line(line) {
                // TOR-04-alxx3vv: OpenFOAM ends every iteration with `ExecutionTime = ...`, so the
                // iteration is complete (and its plot point due) now — not one iteration later,
                // when the next `Time =` line arrives.
                if let Some(sample) = self.finalize() {
                    finished.push(sample);
                }
            } else if let Some((field, residual, last)) = parse_residual_line(line) {
                // A field solved more than once per iteration (pressure correctors) keeps its
                // first solve's Initial residual — the one `residualControl` checks — and that
                // solve's Final residual.
                if !self.current_fields.contains_key(&field) {
                    if let Some(last) = last {
                        self.current_finals.insert(field.clone(), last);
                    }
                    self.current_fields.insert(field, residual);
                }
            }
        }
        finished
    }

    /// The iteration a `Time = …` line stands for: a whole number is itself (a steady run);
    /// a fractional time (a transient run) starts, and from then on keeps, a count of the time
    /// steps, so no step's residuals are dropped (MON-02) and the numbers only ever rise.
    fn iteration_of(&mut self, line: &str) -> Option<u32> {
        let iteration = match parse_time_line(line) {
            Some(whole) if !self.step_numbering => whole,
            Some(_) => self.last_iteration.saturating_add(1),
            None if is_fractional_time(line) => {
                self.step_numbering = true;
                self.last_iteration.saturating_add(1)
            }
            None => return None,
        };
        self.last_iteration = iteration;
        Some(iteration)
    }

    /// MON-02: whether the run's `Time = …` lines are fractional — a transient run, whose
    /// samples are numbered by time step rather than by iteration (the plot's x axis is then a
    /// "Time step").
    pub fn counts_time_steps(&self) -> bool {
        self.step_numbering
    }

    /// Epic 5VCJdAl review (no silent fallback): when the solver prints `Time = …` lines but
    /// none of them is an iteration number this parser can read, the text of the first one —
    /// the run then records no residual samples and convergence cannot be detected.
    pub fn unreadable_time_format(&self) -> Option<&str> {
        if self.read_any_time {
            return None;
        }
        self.unreadable_time.as_deref()
    }

    /// Finalizes the in-progress iteration (if any) into a `ResidualSample`, e.g. once the
    /// process has exited and no further `Time =` line will ever arrive to close it.
    pub fn finish(&mut self) -> Option<ResidualSample> {
        self.finalize()
    }

    fn finalize(&mut self) -> Option<ResidualSample> {
        let iteration = self.current_iteration.take()?;
        let fields = std::mem::take(&mut self.current_fields);
        let final_fields = std::mem::take(&mut self.current_finals);
        Some(ResidualSample {
            iteration,
            fields,
            final_fields,
        })
    }
}

/// `ExecutionTime = 1.23 s  ClockTime = 2 s` — the last line OpenFOAM prints for an iteration.
fn is_execution_time_line(line: &str) -> bool {
    line.trim_start().starts_with("ExecutionTime = ")
}

/// The value after `Time = ` on a time line, whatever its format.
fn time_line_value(line: &str) -> Option<&str> {
    line.trim().strip_prefix("Time = ").map(str::trim)
}

/// `Time = 12` (ESI OpenFOAM v2406) or `Time = 12s` (OpenFOAM 11's `foamRun` prints the time
/// with its unit, `userTimeName()`) — the iteration of a steady run.
fn parse_time_line(line: &str) -> Option<u32> {
    let rest = line.trim().strip_prefix("Time = ")?.trim();
    let number = rest.strip_suffix('s').unwrap_or(rest);
    number.trim().parse().ok()
}

/// `Time = 0.005` or `Time = 1.5e-05s`: a non-negative finite time that is not a whole number.
fn is_fractional_time(line: &str) -> bool {
    let Some(rest) = line.trim().strip_prefix("Time = ") else {
        return false;
    };
    let number = rest.trim();
    let number = number.strip_suffix('s').unwrap_or(number).trim();
    number
        .parse::<f64>()
        .is_ok_and(|t| t.is_finite() && t >= 0.0)
}

/// Matches `"<solver>:  Solving for <field>, Initial residual = X, Final residual = Y, ..."` and
/// returns `X`.
fn parse_residual_line(line: &str) -> Option<(String, f64, Option<f64>)> {
    let after_for = line.split_once("Solving for ")?.1;
    let (field, rest) = after_for.split_once(',')?;
    let field = field.trim().to_string();
    let after_initial = rest.split_once("Initial residual = ")?.1;
    let value_text = after_initial.split(',').next()?;
    let value: f64 = value_text.trim().parse().ok()?;
    let last = after_initial
        .split_once("Final residual = ")
        .and_then(|(_, rest)| rest.split(',').next())
        .and_then(|v| v.trim().parse().ok());
    Some((field, value, last))
}

/// The residual targets a run is judged "Converged" against: the user's values from the Case
/// Setup wizard, as written into the case's `system/fvSolution` `residualControl`. Defaults to
/// the wizard's own defaults when the case has no readable `residualControl` (a case not written
/// by ORION, or a missing file).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidualTargets {
    pub p: f64,
    pub u: f64,
    pub turbulence: f64,
}

/// A residual target the case's `residualControl` does not set: no residual is judged against
/// it (every finite residual is under it). Shown nowhere as a target (see `is_judged`).
pub const NOT_JUDGED: f64 = f64::INFINITY;

impl ResidualTargets {
    /// Whether `target` is one the case set (not `NOT_JUDGED`).
    pub fn is_judged(target: f64) -> bool {
        target.is_finite()
    }
}

impl Default for ResidualTargets {
    fn default() -> Self {
        Self {
            p: PRESSURE_CRITERION,
            u: VELOCITY_CRITERION,
            turbulence: TURBULENCE_CRITERION,
        }
    }
}

impl ResidualTargets {
    /// Reads `<case>/system/fvSolution`'s `residualControl` (see `from_fv_solution`); falls back
    /// to the defaults when the file is missing or unreadable.
    pub fn for_case(case_dir: &std::path::Path) -> Self {
        std::fs::read_to_string(case_dir.join("system").join("fvSolution"))
            .map(|text| Self::from_fv_solution(&text))
            .unwrap_or_default()
    }

    /// Parses the first `residualControl { ... }` block: `p`, `U`, and the first of
    /// `k`/`epsilon`/`omega`/`nuTilda` found (the wizard writes one shared turbulence target).
    /// A field the block omits keeps its default.
    pub fn from_fv_solution(text: &str) -> Self {
        let mut targets = Self::default();
        let Some(start) = text.find("residualControl") else {
            return targets;
        };
        let rest = &text[start..];
        let Some(open) = rest.find('{') else {
            return targets;
        };
        let Some(close) = rest[open..].find('}') else {
            return targets;
        };
        let mut turbulence_set = false;
        let (mut p_set, mut u_set) = (false, false);
        let mut unread_key = false;
        for entry in rest[open + 1..open + close].split(';') {
            let mut parts = entry.split_whitespace();
            let (Some(name), Some(value), None) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let Ok(value) = value.parse::<f64>() else {
                continue;
            };
            if !(value.is_finite() && value > 0.0) {
                continue;
            }
            let names = residual_control_names(name);
            if names.is_empty() {
                // A key whose fields are not guessed (`"U.*"`): it may set any field.
                unread_key = true;
            }
            for name in names {
                match name {
                    "p" | "p_rgh" => {
                        targets.p = value;
                        p_set = true;
                    }
                    "U" => {
                        targets.u = value;
                        u_set = true;
                    }
                    "k" | "epsilon" | "omega" | "nuTilda" if !turbulence_set => {
                        targets.turbulence = value;
                        turbulence_set = true;
                    }
                    _ => {}
                }
            }
        }
        // Full-app test item 3: OpenFOAM judges a steady run converged on the fields its
        // `residualControl` names and no others (a wedge pipe's `Uz`, the flow's near-zero
        // swirl, stays near 0.5 for ever). When the block names at least one of these fields,
        // a field it leaves out has no target here either (`NOT_JUDGED`); a block naming none
        // of them keeps every default, so a run is never judged on nothing. A block with a key
        // this parser cannot read (`"U.*"`) may name any field, so it keeps the defaults too.
        if (p_set || u_set || turbulence_set) && !unread_key {
            if !p_set {
                targets.p = NOT_JUDGED;
            }
            if !u_set {
                targets.u = NOT_JUDGED;
            }
            if !turbulence_set {
                targets.turbulence = NOT_JUDGED;
            }
        }
        targets
    }
}

/// The field names one `residualControl` key names: a plain name (`p`, `"U"`), or a quoted
/// alternation such as `"(k|epsilon|omega|f|v2)"` — the form OpenFOAM's own tutorials use (e.g.
/// pitzDaily). Any other regex (`"U.*"`, `"(U|k).*"`) names nothing: its fields are not guessed.
fn residual_control_names(key: &str) -> Vec<&str> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    };
    let key = key.trim_matches('"');
    if plain(key) {
        return vec![key];
    }
    match key.strip_prefix('(').and_then(|k| k.strip_suffix(')')) {
        Some(inner) if inner.split('|').all(|n| plain(n) && !n.contains('.')) => {
            inner.split('|').collect()
        }
        _ => Vec::new(),
    }
}

/// TOR-04-TOXhzlQ: converged once velocity (`Ux`/`Uy`/`Uz`) and pressure are all present in the
/// sample and all under the default targets. See `is_converged_with` for the user's targets.
pub fn is_converged(sample: &ResidualSample) -> bool {
    is_converged_with(sample, &ResidualTargets::default())
}

/// TOR-04-TOXhzlQ: converged once velocity (`Ux`/`Uy`/`Uz`) and pressure are all present in the
/// sample and all under their own target — a sample before velocity has even been solved
/// (e.g. only `p` seen so far) can never register as converged.
pub fn is_converged_with(sample: &ResidualSample, targets: &ResidualTargets) -> bool {
    // Every velocity component the solver actually solved for must meet the criterion — a 2D
    // case has no `Uz` line at all (OpenFOAM skips the empty direction), which must not keep
    // it from ever converging. At least one component must be present.
    // not-ui-text: OpenFOAM field names
    let velocity: Vec<f64> = ["Ux", "Uy", "Uz"]
        .iter()
        .filter_map(|f| sample.fields.get(*f).copied())
        .collect();
    let velocity_ok = !velocity.is_empty() && velocity.iter().all(|r| *r < targets.u);
    let pressure_ok = sample.fields.get("p").is_some_and(|r| *r < targets.p);
    let turbulence_ok = ["k", "epsilon", "omega", "nuTilda"]
        .iter()
        .filter_map(|f| sample.fields.get(*f))
        .all(|r| *r < targets.turbulence);
    velocity_ok && pressure_ok && turbulence_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Epic 5VCJdAl review (no silent fallback): an engine solver's `Time = 12 CAD`, or a
    /// non-integer `Time = 0.5s`, is not an iteration — no sample is invented, and the format is
    /// reported. A run whose time lines do parse reports nothing.
    #[test]
    fn test_unreadable_time_lines_are_reported_not_ignored() {
        for (time, value) in [("Time = 12 CAD", "12 CAD"), ("Time = abc", "abc")] {
            let mut acc = ResidualAccumulator::default();
            let lines: Vec<String> = [
                time,
                "smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.1, No Iterations 3",
                "ExecutionTime = 0.1 s  ClockTime = 0 s",
            ]
            .iter()
            .map(|l| l.to_string())
            .collect();
            assert!(acc.feed(&lines).is_empty());
            assert_eq!(acc.unreadable_time_format(), Some(value));
        }
        let mut acc = ResidualAccumulator::default();
        acc.feed(&["Time = 1s".to_string()]);
        assert_eq!(acc.unreadable_time_format(), None);
    }

    /// Epic 5VCJdAl review (OpenFOAM 11): `foamRun` prints `Time = 1s` — with its unit — before
    /// each iteration. Lines captured from a real OpenFOAM 11 `foamRun -solver incompressibleFluid`
    /// run (`fixtures_openfoam11_foamrun.log`) give one sample per iteration, with every field,
    /// exactly as v2406's `Time = 1` does (TOR-04-alxx3vv / TOR-04-TOXhzlQ on OpenFOAM 11).
    #[test]
    fn test_openfoam11_time_lines_with_units_give_samples() {
        let log = include_str!("fixtures_openfoam11_foamrun.log");
        let lines: Vec<String> = log.lines().map(str::to_string).collect();
        let mut acc = ResidualAccumulator::default();
        let mut samples = acc.feed(&lines);
        samples.extend(acc.finish());
        assert!(samples.len() >= 2, "{samples:?}");
        assert_eq!(samples[0].iteration, 1);
        assert_eq!(samples[1].iteration, 2);
        for field in ["Ux", "Uy", "Uz", "p", "k", "epsilon"] {
            assert!(
                samples[0].fields.contains_key(field),
                "{field}: {samples:?}"
            );
        }
        assert_eq!(samples[0].fields["p"], 1.0);
        assert_eq!(parse_time_line("Time = 12s"), Some(12));
        assert_eq!(parse_time_line("Time = 12"), Some(12));
        assert_eq!(
            parse_time_line("Time = 0.5s"),
            None,
            "not an iteration number"
        );
    }

    /// MON-02: a transient run's fractional times give one sample per time step, numbered
    /// 1, 2, 3 …, with whole-number times in between (deltaT 0.5: 0.5, 1, 1.5) counted too; a
    /// steady run's whole numbers stay the iteration.
    #[test]
    fn test_mon_02_fractional_times_are_numbered_as_steps() {
        let step = |time: &str| {
            format!(
                "Time = {time}\nsmoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.1, No Iterations 3\nExecutionTime = 0.1 s  ClockTime = 0 s"
            )
        };
        let run = |times: &[&str]| {
            let mut acc = ResidualAccumulator::default();
            let text: Vec<String> = times
                .iter()
                .flat_map(|t| step(t).lines().map(str::to_string).collect::<Vec<_>>())
                .collect();
            let mut samples = acc.feed(&text);
            samples.extend(acc.finish());
            assert_eq!(acc.unreadable_time_format(), None);
            let transient = times.iter().any(|t| t.contains('.'));
            assert_eq!(acc.counts_time_steps(), transient, "{times:?}");
            samples.iter().map(|s| s.iteration).collect::<Vec<_>>()
        };
        assert_eq!(run(&["0.005", "0.01", "0.015", "0.02"]), vec![1, 2, 3, 4]);
        assert_eq!(run(&["0.5s", "1s", "1.5s", "2s"]), vec![1, 2, 3, 4]);
        assert_eq!(run(&["1", "2", "3"]), vec![1, 2, 3]);
        assert_eq!(run(&["2", "4", "6"]), vec![2, 4, 6]);
        // The step later shortens: the numbers keep rising.
        assert_eq!(run(&["1", "2", "2.5", "3"]), vec![1, 2, 3, 4]);
    }

    /// MON-04: each sample carries the Final residual of the same (first) solve as the Initial
    /// residual, exactly as the log prints it; a second solve of the field is ignored.
    #[test]
    fn test_mon_04_samples_carry_initial_and_final_residuals_of_the_first_solve() {
        let mut acc = ResidualAccumulator::default();
        let mut samples = acc.feed(&lines(
            "Time = 7\n\
             smoothSolver:  Solving for Ux, Initial residual = 0.0123, Final residual = 4.5e-05, No Iterations 2\n\
             GAMG:  Solving for p, Initial residual = 0.5, Final residual = 0.0042, No Iterations 9\n\
             GAMG:  Solving for p, Initial residual = 0.02, Final residual = 1e-07, No Iterations 4\n\
             ExecutionTime = 1 s  ClockTime = 1 s",
        ));
        samples.extend(acc.finish());
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].fields["Ux"], 0.0123);
        assert_eq!(samples[0].final_fields["Ux"], 4.5e-5);
        assert_eq!(samples[0].fields["p"], 0.5);
        assert_eq!(samples[0].final_fields["p"], 0.0042);
    }

    /// MON-04: against a real OpenFOAM 11 log, every iteration's initial and final residual for
    /// every field equal the numbers in the log (found here by plain text search, not by the
    /// parser).
    #[test]
    fn test_mon_04_initial_and_final_residuals_equal_the_real_log() {
        let log = include_str!("fixtures_openfoam11_foamrun.log");
        let all: Vec<String> = log.lines().map(str::to_string).collect();
        let mut acc = ResidualAccumulator::default();
        let mut samples = acc.feed(&all);
        samples.extend(acc.finish());
        let mut checked = 0;
        for sample in &samples {
            // The log's text of that iteration: from its `Time = N` line to the next one.
            let start = all
                .iter()
                .position(|l| parse_time_line(l) == Some(sample.iteration))
                .unwrap();
            let block: Vec<&String> = all[start + 1..]
                .iter()
                .take_while(|l| parse_time_line(l).is_none())
                .collect();
            for (field, initial) in &sample.fields {
                let marker = format!("Solving for {field}, Initial residual = ");
                let line = block.iter().find(|l| l.contains(&marker)).unwrap();
                let after = line.split(&marker).nth(1).unwrap();
                let (init_text, rest) = after.split_once(", Final residual = ").unwrap();
                let final_text = rest.split(',').next().unwrap();
                assert_eq!(*initial, init_text.parse::<f64>().unwrap());
                assert_eq!(
                    sample.final_fields[field],
                    final_text.parse::<f64>().unwrap(),
                    "{field} at iteration {}",
                    sample.iteration
                );
                checked += 1;
            }
        }
        assert!(checked >= 12, "{checked}");
    }

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(|l| l.to_string()).collect()
    }

    /// TOR-04-TOXhzlQ: a 2D case (no `Uz` solve line) converges once every velocity component
    /// it solved for and `p` meet their criteria; a sample with no velocity at all never does.
    #[test]
    fn test_two_dimensional_case_converges_without_uz() {
        let sample = |fields: &[(&str, f64)]| ResidualSample {
            iteration: 1,
            fields: fields.iter().map(|(f, r)| (f.to_string(), *r)).collect(),
            ..Default::default()
        };
        assert!(is_converged(&sample(&[
            ("Ux", 5e-6),
            ("Uy", 5e-6),
            ("p", 5e-5)
        ])));
        assert!(!is_converged(&sample(&[
            ("Ux", 5e-6),
            ("Uy", 2e-5),
            ("p", 5e-5)
        ])));
        assert!(!is_converged(&sample(&[("p", 5e-5)])));
    }

    /// TOR-04-alxx3vv: an iteration's sample is complete at its own `ExecutionTime =` line —
    /// the point is not held back until the next iteration starts — and is never reported twice.
    #[test]
    fn test_execution_time_line_completes_the_iteration() {
        let mut acc = ResidualAccumulator::default();
        let finished = acc.feed(&lines(
            "Time = 1
smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.01, No Iterations 3
ExecutionTime = 0.12 s  ClockTime = 0 s",
        ));
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].iteration, 1);
        assert_eq!(finished[0].fields.get("Ux"), Some(&0.5));
        assert!(
            acc.feed(&lines("Time = 2")).is_empty(),
            "iteration 1 already reported"
        );
        assert_eq!(acc.finish().map(|s| s.iteration), Some(2));
        assert_eq!(acc.finish(), None);
    }

    /// Groups residual lines by iteration (a `Time = N` line starts the next one) and extracts
    /// each field's Initial residual.
    #[test]
    fn test_parse_output_lines_groups_by_iteration_and_extracts_initial_residuals() {
        let mut acc = ResidualAccumulator::default();
        let finished = acc.feed(&lines(
            "Time = 1
smoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.01, No Iterations 3
smoothSolver:  Solving for Uy, Initial residual = 0.5, Final residual = 0.02, No Iterations 3
Time = 2
smoothSolver:  Solving for Ux, Initial residual = 0.01, Final residual = 0.0001, No Iterations 2",
        ));

        assert_eq!(finished.len(), 1, "the Time=2 line finalizes iteration 1");
        assert_eq!(finished[0].iteration, 1);
        assert_eq!(finished[0].fields.get("Ux"), Some(&0.5));
        assert_eq!(finished[0].fields.get("Uy"), Some(&0.5));

        let last = acc.finish().expect("iteration 2 is still open");
        assert_eq!(last.iteration, 2);
        assert_eq!(last.fields.get("Ux"), Some(&0.01));
    }

    /// TOR-04-TOXhzlQ: convergence requires every velocity component and pressure to be present
    /// and under criterion — a partial sample (pressure only) is never converged.
    #[test]
    fn test_is_converged_requires_velocity_and_pressure_under_criteria() {
        let mut sample = ResidualSample {
            iteration: 10,
            fields: BTreeMap::new(),
            ..Default::default()
        };
        sample.fields.insert("p".to_string(), 0.00005);
        assert!(
            !is_converged(&sample),
            "pressure alone, with no velocity yet, must not register as converged"
        );

        sample.fields.insert("Ux".to_string(), 0.000005);
        sample.fields.insert("Uy".to_string(), 0.000005);
        sample.fields.insert("Uz".to_string(), 0.000005);
        assert!(is_converged(&sample));

        sample.fields.insert("k".to_string(), 0.00002); // above 1e-5
        assert!(
            !is_converged(&sample),
            "a solved turbulence field must meet its criterion"
        );
        sample.fields.insert("k".to_string(), 0.000005);
        assert!(is_converged(&sample));

        sample.fields.insert("Ux".to_string(), 0.00002); // above 1e-5
        assert!(!is_converged(&sample));
    }

    /// The criteria are the ones `fvSolution` is written with, and they apply to the Initial
    /// residual: an iteration whose Final residuals are tiny (the linear solver met its relTol)
    /// but whose Initial residuals are not is not converged.
    #[test]
    fn test_convergence_uses_initial_residual_and_the_written_criteria() {
        assert_eq!(PRESSURE_CRITERION, 1e-4);
        assert_eq!(VELOCITY_CRITERION, 1e-5);
        let mut acc = ResidualAccumulator::default();
        acc.feed(&lines(
            "Time = 1000
smoothSolver:  Solving for Ux, Initial residual = 0.0009, Final residual = 0.00009, No Iterations 3
smoothSolver:  Solving for Uy, Initial residual = 0.0009, Final residual = 0.00009, No Iterations 3
GAMG:  Solving for p, Initial residual = 0.008, Final residual = 0.0008, No Iterations 5
GAMG:  Solving for p, Initial residual = 0.00001, Final residual = 0.000001, No Iterations 5",
        ));
        let sample = acc.finish().expect("iteration 1000 is open");
        assert_eq!(
            sample.fields.get("p"),
            Some(&0.008),
            "a field solved twice keeps its first solve's Initial residual"
        );
        assert!(!is_converged(&sample));
    }

    /// The "Converged" label follows the wizard's residual targets, read back from the
    /// `fvSolution` the case writer produced, not the built-in defaults.
    #[test]
    fn test_converged_uses_the_wizard_targets_from_fv_solution() {
        // The shape `dict_writer::fv_solution_text` writes (`{:e}` numbers) for targets
        // p 1e-2, U 1e-3, turbulence 1e-3 on a k-omega SST case.
        let fv_solution = "SIMPLE\n{\n    nNonOrthogonalCorrectors 0;\n    pRefCell 0;\n    pRefValue 0;\n    residualControl\n    {\n        p 1e-2;\n        U 1e-3;\n        k 1e-3;\n        omega 1e-3;\n    }\n}\n";
        let targets = ResidualTargets::from_fv_solution(fv_solution);
        assert_eq!(
            targets,
            ResidualTargets {
                p: 1e-2,
                u: 1e-3,
                turbulence: 1e-3
            }
        );
        let mut sample = ResidualSample {
            iteration: 5,
            ..Default::default()
        };
        sample.fields.insert("Ux".into(), 5e-4);
        sample.fields.insert("Uy".into(), 5e-4);
        sample.fields.insert("p".into(), 5e-3);
        sample.fields.insert("k".into(), 5e-4);
        assert!(is_converged_with(&sample, &targets));
        assert!(
            !is_converged(&sample),
            "the defaults would not call this converged"
        );
    }

    /// Full-app test item 3: the water-pipe example's residualControl names p and
    /// `(k|epsilon)` but not U. OpenFOAM v2406 stopped it "SIMPLE solution converged in 109
    /// iterations" with the wedge's out-of-plane Uz still at 0.54 (the flow has no swirl); these
    /// are that last sample's residuals. It is Converged, as OpenFOAM judged it; the same sample
    /// with p above its target is not.
    #[test]
    fn test_a_field_residual_control_leaves_out_is_not_judged() {
        let fv = "residualControl { p 1e-6; \"(k|epsilon)\" 1e-6; }";
        let t = ResidualTargets::from_fv_solution(fv);
        assert_eq!((t.p, t.u, t.turbulence), (1e-6, NOT_JUDGED, 1e-6));
        let mut sample = ResidualSample {
            iteration: 109,
            ..Default::default()
        };
        for (f, r) in [
            ("Ux", 1.930212859e-07),
            ("Uy", 2.724142257e-05),
            ("Uz", 0.5435544835),
            ("p", 9.894618782e-07),
            ("epsilon", 2.774684317e-10),
            ("k", 1.882582115e-09),
        ] {
            sample.fields.insert(f.into(), r);
        }
        assert!(is_converged_with(&sample, &t));
        assert!(!is_converged(&sample), "the defaults judge U too");
        sample.fields.insert("p".into(), 2e-6);
        assert!(!is_converged_with(&sample, &t), "p above its own target");
        // A sample before velocity was solved still never counts.
        sample.fields.clear();
        sample.fields.insert("p".into(), 1e-9);
        assert!(!is_converged_with(&sample, &t));
    }

    #[test]
    fn test_targets_default_when_fv_solution_has_no_residual_control() {
        assert_eq!(
            ResidualTargets::from_fv_solution("solvers {}"),
            ResidualTargets::default()
        );
        let tighter = "residualControl\n{\n    p 1e-6;\n    \"U.*\" 1e-7;\n}\n";
        let t = ResidualTargets::from_fv_solution(tighter);
        assert_eq!(t.p, 1e-6);
        assert_eq!(
            t.u, VELOCITY_CRITERION,
            "a wildcard regex key is not guessed at"
        );
    }

    /// OpenFOAM's own pitzDaily (v2406 and 11) names its turbulence fields with a quoted
    /// alternation; its target is read, so the run its solver stops as converged is Converged.
    #[test]
    fn test_targets_read_a_quoted_alternation_key() {
        let tutorial = "residualControl\n{\n    p               1e-2;\n    U               1e-3;\n    \"(k|epsilon|omega|f|v2)\" 1e-3;\n}\n";
        assert_eq!(
            ResidualTargets::from_fv_solution(tutorial),
            ResidualTargets {
                p: 1e-2,
                u: 1e-3,
                turbulence: 1e-3
            }
        );
        let both = "residualControl\n{\n    \"(U|k)\" 1e-7;\n}\n";
        let t = ResidualTargets::from_fv_solution(both);
        assert_eq!((t.u, t.turbulence), (1e-7, 1e-7));
        // Full-app test item 3: OpenFOAM does not check p here, so neither does ORION.
        assert_eq!(t.p, NOT_JUDGED);
        // The last sample v2406's pitzDaily stopped on (residualControl met, iteration 281).
        let mut sample = ResidualSample {
            iteration: 281,
            ..Default::default()
        };
        for (f, r) in [
            ("Ux", 0.000121693),
            ("Uy", 0.000983823),
            ("epsilon", 0.000120858),
            ("k", 0.000226125),
            ("p", 0.000785893),
        ] {
            sample.fields.insert(f.into(), r);
        }
        assert!(is_converged_with(
            &sample,
            &ResidualTargets::from_fv_solution(tutorial)
        ));
    }
}
