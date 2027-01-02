//! RUN-13: the optional divergence guard. It stops a run when an initial residual goes above a
//! threshold or is not finite (OpenFOAM prints `nan`/`inf`), before the solver can write a time
//! full of NaN, and keeps the last good time as the one the case resumes from.
//!
//! The stop is immediate (no final write: the fields are already bad). Any written time whose
//! fields hold a non-finite value is renamed `<time>.diverged` — OpenFOAM ignores a folder whose
//! name is not a number — so `latestTime` is the last good one, and nothing is deleted.

use crate::residual::ResidualSample;
use std::path::{Path, PathBuf};

/// The guard's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DivergenceGuard {
    /// An initial residual above this stops the run.
    pub residual_limit: f64,
}

/// The threshold offered by default: initial residuals are normalised, so a converging or
/// slowly struggling case stays well under 1; ten times more is a case blowing up.
pub const DEFAULT_RESIDUAL_LIMIT: f64 = 10.0;

impl Default for DivergenceGuard {
    fn default() -> Self {
        Self {
            residual_limit: DEFAULT_RESIDUAL_LIMIT,
        }
    }
}

impl DivergenceGuard {
    /// Why `sample` trips the guard, or `None`.
    pub fn check(&self, sample: &ResidualSample) -> Option<String> {
        for (field, value) in &sample.fields {
            if !value.is_finite() {
                return Some(ui_text::tr!(
                    "run_control.divergence.the_residual_is_not_a_number",
                    field = field,
                    iteration = sample.iteration
                ));
            }
            if *value > self.residual_limit {
                return Some(ui_text::tr!(
                    "run_control.divergence.the_initial_residual_reached_at_iteration",
                    field = field,
                    value = format!("{:.3e}", value),
                    iteration = sample.iteration,
                    residual_limit = self.residual_limit
                ));
            }
        }
        None
    }
}

/// A `sum local` continuity error counts as divergence once it is above this AND
/// `CONTINUITY_GROWTH` times the smallest value earlier in the run. The initial residuals are
/// normalised, so they stay near 1 even while the fields run away (a quickstart case with every
/// relaxation factor at 1 reached a floating-point crash with no residual above 0.93); the
/// continuity error is not. Measured with OpenFOAM v2406: that diverging run went from 3.3e-6 to
/// 1.03 at step 134, nine steps before it crashed. Healthy runs never met both conditions:
/// pitzDaily starts at 1.2 and peaks at 4.0 in step 2 (3.4 times its low), a rhoPimpleFoam step
/// grows 37,000 times from its first steps but stays below 0.001, and the quickstart box,
/// finite wing, damBreak and icoFoam cases stay below 0.011 and within 7 times their low.
pub const CONTINUITY_LIMIT: f64 = 1.0;

/// See `CONTINUITY_LIMIT`.
pub const CONTINUITY_GROWTH: f64 = 1000.0;

/// RUN-13: follows the log's `time step continuity errors : sum local = ...` lines, the second
/// sign of divergence the guard watches (with the initial residuals).
#[derive(Clone, Debug, Default)]
pub struct ContinuityWatch {
    time: Option<String>,
    /// The smallest positive `sum local` of the time steps before the current one.
    lowest: Option<f64>,
    /// The largest `sum local` of the current time step (PIMPLE prints one per corrector).
    current: Option<f64>,
}

impl ContinuityWatch {
    /// The time step the last lines were in (what a trip names).
    pub fn time(&self) -> Option<f64> {
        self.time.as_deref().and_then(|t| t.trim().parse().ok())
    }

    /// Reads newly arrived log lines; why the run is diverging, or `None`.
    pub fn feed(&mut self, lines: &[String]) -> Option<String> {
        for line in lines {
            let line = line.trim();
            if let Some(time) = line.strip_prefix("Time = ") {
                if let Some(value) = self.current.take().filter(|v| *v > 0.0) {
                    self.lowest = Some(self.lowest.map_or(value, |l| l.min(value)));
                }
                self.time = Some(time.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("time step continuity errors :") {
                // not-ui-text: matched against the solver log
                let Some(value) = rest
                    .split_once("sum local = ")
                    .and_then(|(_, r)| r.split([',', ' ']).next())
                    .and_then(|v| v.trim().parse::<f64>().ok())
                else {
                    continue;
                };
                let value = match self.current {
                    Some(v) if v >= value => v,
                    _ => value,
                };
                self.current = Some(value);
                let runaway = value > CONTINUITY_LIMIT
                    && self.lowest.is_some_and(|l| value > CONTINUITY_GROWTH * l);
                if !value.is_finite() || runaway {
                    return Some(ui_text::tr!(
                        "run_control.divergence.the_continuity_error_reached",
                        value = format!("{:.3e}", value),
                        time = self.time.clone().unwrap_or_default(),
                        lowest = format!("{:.1e}", self.lowest.unwrap_or(0.0))
                    ));
                }
            }
        }
        None
    }
}

/// Whether a field file holds a non-finite value (`nan`, `-nan`, `inf`, `-inf`, `infinity`,
/// any case) as a token.
pub fn has_non_finite(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || "(){};,".contains(c))
        .any(|token| {
            let t = token.trim_start_matches(['-', '+']).to_ascii_lowercase();
            t == "nan" || t == "inf" || t == "infinity"
        })
}

/// The time folders under `dir` (names that parse as numbers), with their values.
fn time_dirs(dir: &Path) -> Vec<(f64, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned(); // path-ok: a name
            name.parse::<f64>().ok().map(|t| (t, e.path()))
        })
        .collect()
}

fn folder_has_non_finite(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        if path.is_dir() {
            // e.g. `uniform/` or a region folder.
            folder_has_non_finite(&path)
        } else {
            std::fs::read(&path)
                .map(|bytes| has_non_finite(&String::from_utf8_lossy(&bytes)))
                .unwrap_or(false)
        }
    })
}

/// Renames every written time (after the initial one) holding a non-finite value to
/// `<time>.diverged`, in the case folder and in each `processor<N>` folder. Returns the names
/// of the times set aside, and the latest time left (the one the case resumes from).
pub fn set_aside_bad_times(
    case_dir: &Path,
    diverged_from: Option<f64>,
) -> std::io::Result<(Vec<String>, Option<String>)> {
    let mut roots = vec![case_dir.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(case_dir) {
        let mut processors: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("processor"))
            })
            .collect();
        processors.sort();
        roots.extend(processors);
    }
    let mut set_aside = Vec::new();
    let mut latest_good: Option<(f64, String)> = None;
    for root in &roots {
        let mut times = time_dirs(root);
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let first = times.first().map(|(t, _)| *t);
        for (t, path) in times {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: a name
                .unwrap_or_default();
            // Full-app test: a run stopped for its continuity error still holds finite values
            // at that time and the ones written after it; they are set aside too, so Resume
            // starts from a time before the run went bad.
            let after_trip = diverged_from.is_some_and(|from| t >= from - 1e-12);
            if Some(t) != first && (after_trip || folder_has_non_finite(&path)) {
                let mut target = path.with_file_name(format!("{name}.diverged"));
                let mut n = 2;
                while target.exists() {
                    target = path.with_file_name(format!("{name}.diverged-{n}"));
                    n += 1;
                }
                std::fs::rename(&path, &target)?;
                if !set_aside.contains(&name) {
                    set_aside.push(name);
                }
            } else if latest_good.as_ref().is_none_or(|(best, _)| t > *best) {
                latest_good = Some((t, name));
            }
        }
    }
    Ok((set_aside, latest_good.map(|(_, name)| name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sample(iteration: u32, field: &str, value: f64) -> ResidualSample {
        ResidualSample {
            iteration,
            fields: BTreeMap::from([(field.to_string(), value)]),
            ..Default::default()
        }
    }

    #[test]
    fn test_run_13_guard_trips_on_a_large_or_non_finite_residual() {
        let guard = DivergenceGuard::default();
        assert_eq!(guard.check(&sample(5, "Ux", 0.9)), None);
        let reason = guard.check(&sample(41, "p", 1.5e4)).unwrap();
        assert!(reason.contains("p initial residual reached 1.500e4 at iteration 41"));
        let reason = guard.check(&sample(42, "k", f64::NAN)).unwrap();
        assert!(reason.contains("k residual is not a number"), "{reason}");
    }

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn continuity_log(steps: &[(u32, f64)]) -> Vec<String> {
        let mut log = String::new();
        for (t, v) in steps {
            log.push_str(&format!(
                "Time = {t}\n\ntime step continuity errors : sum local = {v}, global = 1e-5, cumulative = 1e-5\n"
            ));
        }
        lines(&log)
    }

    /// RUN-13: the continuity error of a real diverging run (quickstart box, relaxation 1,
    /// OpenFOAM v2406) trips the guard at step 134, nine steps before the solver's
    /// floating-point crash; its initial residuals never passed 0.93.
    #[test]
    fn test_run_13_a_runaway_continuity_error_trips_the_guard() {
        let mut watch = ContinuityWatch::default();
        let steps = [
            (125, 4.1e-6),
            (126, 3.34e-6),
            (127, 5.08e-6),
            (128, 7.28e-5),
            (130, 0.00584),
            (132, 0.169),
            (133, 0.463),
        ];
        assert_eq!(watch.feed(&continuity_log(&steps)), None);
        let reason = watch
            .feed(&continuity_log(&[(134, 1.03413914981)]))
            .unwrap();
        assert!(
            reason.contains("1.034e0") && reason.contains("134"),
            "{reason}"
        );
        assert!(reason.contains("3.3e-6"), "{reason}");
    }

    /// pitzDaily's real start-up (1.2, then 4.0 in step 2) is not divergence, nor is a
    /// transient whose tiny first values grow many times but stay small.
    #[test]
    fn test_run_13_start_up_continuity_errors_do_not_trip_the_guard() {
        let mut watch = ContinuityWatch::default();
        let pitz = [
            (1, 1.19733),
            (2, 4.02676),
            (3, 3.12434),
            (4, 1.89243),
            (6, 0.779),
            (9, 0.567),
        ];
        assert_eq!(watch.feed(&continuity_log(&pitz)), None);
        let mut watch = ContinuityWatch::default();
        let transient = [(1, 1.47e-8), (2, 9.8e-10), (3, 5.5e-4), (4, 3.0e-4)];
        assert_eq!(watch.feed(&continuity_log(&transient)), None);
        assert!(watch.feed(&lines("Time = 5\ntime step continuity errors : sum local = nan, global = 0, cumulative = 0\n")).is_some());
    }

    #[test]
    fn test_run_13_non_finite_tokens_are_found() {
        assert!(has_non_finite(
            "internalField nonuniform List<scalar> 3(1 -nan 2);"
        ));
        assert!(has_non_finite("value uniform (inf 0 0);"));
        assert!(has_non_finite("1 NaN"));
        assert!(!has_non_finite(
            "internalField uniform 0;\n// infinite domain, nanometre\n"
        ));
    }

    /// RUN-13: the bad times are set aside (renamed, not deleted) and the last good time is the
    /// latest one left.
    #[test]
    fn test_run_13_bad_times_are_set_aside_and_the_last_good_time_kept() {
        let case = std::env::temp_dir().join(format!("orion-diverge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        let write = |rel: &str, text: &str| {
            let p = case.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write("0/U", "internalField uniform (0 0 0);\n");
        write("100/U", "internalField uniform (1 0 0);\n");
        write("200/U", "internalField uniform (1 0 0);\n");
        write(
            "300/U",
            "internalField nonuniform List<vector> 1((nan 0 0));\n",
        );
        write("400/uniform/time", "value -inf;\n");
        let (aside, latest) = set_aside_bad_times(&case, None).unwrap();
        assert_eq!(aside, ["300", "400"]);
        assert_eq!(latest.as_deref(), Some("200"));
        assert!(case.join("300.diverged/U").is_file());
        assert!(case.join("400.diverged").is_dir());
        assert!(case.join("200/U").is_file());
        let _ = std::fs::remove_dir_all(&case);
    }

    /// Full-app test: a run the continuity error stopped at time 5 and that wrote 5 to 8 with
    /// finite values resumes from 4, not from 8.
    #[test]
    fn test_times_from_a_continuity_trip_are_set_aside() {
        let case = std::env::temp_dir().join(format!("orion-diverge-cont-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        for t in ["0", "4", "5", "8"] {
            let p = case.join(t).join("U");
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "internalField uniform (1 0 0);\n").unwrap();
        }
        let (aside, latest) = set_aside_bad_times(&case, Some(5.0)).unwrap();
        assert_eq!(aside, ["5", "8"]);
        assert_eq!(latest.as_deref(), Some("4"));
        let mut watch = ContinuityWatch::default();
        watch.feed(&["Time = 5".to_string()]);
        assert_eq!(watch.time(), Some(5.0));
        let _ = std::fs::remove_dir_all(&case);
    }
}
