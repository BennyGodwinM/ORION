//! NUM-06: the time-step convergence study, the time counterpart of the three-mesh study
//! (`study`). One transient case is copied three times with the same mesh and time steps
//! `dt`, `r·dt` and `r²·dt` (fine → coarse, `r` the ratio, 2 by default); each copy runs to the
//! same end time; one output quantity is read from each at that end time; and the Richardson
//! procedure of `gci` gives the observed order of convergence, the extrapolated value and the
//! time-step GCI, with the time step standing in for the cell size.
//!
//! The observed order is compared with the order of the case's time scheme (`ddtSchemes
//! default` in `system/fvSchemes`: Euler 1; backward and CrankNicolson 2). An observed order far
//! from the scheme order means the three runs are not in the asymptotic range (a time step too
//! large, or a time error smaller than the other errors).
//!
//! Every copy runs with `adjustTimeStep no`, so the time step is exactly the one set.

use crate::gci::{compute_gci_from_spacings, GciResult, SAFETY_FACTOR_THREE_GRID};
use crate::study::{copy_case, read_final_values, OutputQuantity};
use run_control::session::{RunSession, RunStatus};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use wsl2_bridge::Backend;

/// A time-step study's folder is `time-step-study-<n>` beside its base case.
pub const TIME_STEP_STUDY_PREFIX: &str = "time-step-study-";
/// The default ratio between consecutive time steps.
pub const DEFAULT_RATIO: f64 = 2.0;
/// The NUM-06 criterion: observed order within this percent of the scheme order.
pub const ORDER_TOLERANCE_PERCENT: f64 = 10.0;
/// The names of the three copies, fine → coarse.
pub const CASE_NAMES: [&str; 3] = ["dt-fine", "dt-medium", "dt-coarse"];

/// The output quantity of a time-step study.
#[derive(Clone, Debug, PartialEq)]
pub enum TimeStepQuantity {
    /// A force coefficient's last value (the `forceCoeffs` object).
    Coefficient(OutputQuantity),
    /// A probe's value at the end time: probe `index` of the `probes` output for `field`; a
    /// vector's `component` (0, 1, 2), or its magnitude (`None`).
    Probe {
        field: String,
        index: usize,
        component: Option<usize>,
    },
}

impl TimeStepQuantity {
    pub fn label(&self) -> String {
        match self {
            TimeStepQuantity::Coefficient(q) => q.label().to_string(),
            TimeStepQuantity::Probe {
                field,
                index,
                component,
            } => match component {
                Some(c) => ui_text::tr!(
                    "numerical_trust.time_step_study.at_probe",
                    field = field,
                    c = c,
                    index = index
                ),
                None => ui_text::tr!(
                    "numerical_trust.time_step_study.at_probe_2",
                    field = field,
                    index = index
                ),
            },
        }
    }

    /// The quantity's value at the end of the run in `case_dir`.
    pub fn read(&self, case_dir: &Path) -> Result<f64, String> {
        match self {
            TimeStepQuantity::Coefficient(q) => Ok(q.value(&read_final_values(case_dir)?)),
            TimeStepQuantity::Probe {
                field,
                index,
                component,
            } => {
                let set = post_processing::probes::probe_sets(case_dir, field)
                    .into_iter()
                    .next()
                    .ok_or_else(|| {
                        ui_text::tr!(
                            "numerical_trust.time_step_study.wrote_no_probes_output_for_add",
                            field = field
                        )
                    })?;
                let history = post_processing::probes::read_probe_set(&set, field)?;
                let signal = history.signal(*index, *component).ok_or_else(|| {
                    ui_text::tr!(
                        "numerical_trust.time_step_study.has_no_probe_for_pick_a",
                        index = index,
                        field = field
                    )
                })?;
                signal.last().copied().ok_or_else(|| {
                    ui_text::tr!(
                        "numerical_trust.time_step_study.wrote_no_probe_values_run_the",
                        field = field
                    )
                })
            }
        }
    }
}

/// A prepared study: three copies of the base case, fine → coarse.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeStepStudy {
    pub folder: PathBuf,
    pub cases: [PathBuf; 3],
    pub time_steps: [f64; 3],
    pub end_time: f64,
    /// The order of the case's time scheme (`None` for a scheme without a known order).
    pub scheme_order: Option<f64>,
    pub scheme: String,
}

/// The result: the three values and the Richardson analysis of them.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeStepResult {
    pub quantity: String,
    pub time_steps: [f64; 3],
    pub values: [f64; 3],
    pub gci: GciResult,
    pub scheme: String,
    pub scheme_order: Option<f64>,
}

impl TimeStepResult {
    /// The observed order's difference from the scheme order, percent of the scheme order.
    pub fn order_difference_percent(&self) -> Option<f64> {
        self.scheme_order
            .map(|order| 100.0 * (self.gci.p - order).abs() / order)
    }

    /// NUM-06.1: the observed order is within `ORDER_TOLERANCE_PERCENT` of the scheme order.
    pub fn order_matches(&self) -> Option<bool> {
        self.order_difference_percent()
            .map(|d| d <= ORDER_TOLERANCE_PERCENT)
    }

    /// The report text, first line the heading.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![ui_text::tr!(
            "numerical_trust.time_step_study.time_step_convergence_study",
            quantity = self.quantity
        )];
        for (name, (dt, v)) in CASE_NAMES
            .iter()
            .zip(self.time_steps.iter().zip(self.values.iter()))
        {
            lines.push(ui_text::tr!(
                "numerical_trust.time_step_study.time_step_s_value",
                name = name,
                dt = dt,
                v = v
            ));
        }
        lines.push(ui_text::tr!(
            "numerical_trust.time_step_study.observed_order_extrapolated_value_time",
            p = format!("{:.4}", self.gci.p),
            phi_ext = format!("{:.6e}", self.gci.phi_ext),
            gci_fine21 = format!("{:.4}", 100.0 * self.gci.gci_fine21)
        ));
        match (self.scheme_order, self.order_difference_percent()) {
            (Some(order), Some(diff)) => {
                lines.push(ui_text::tr!(
                    "numerical_trust.time_step_study.time_scheme_order_observed_order_differs",
                    scheme = self.scheme,
                    order = order,
                    diff = format!("{:.1}", diff)
                ));
                if diff > ORDER_TOLERANCE_PERCENT {
                    lines.push(ui_text::tr!(
                        "numerical_trust.time_step_study.warning_the_observed_order_is_more",
                        ORDER_TOLERANCE_PERCENT = ORDER_TOLERANCE_PERCENT
                    ));
                }
            }
            _ => lines.push(ui_text::tr!(
                "numerical_trust.time_step_study.time_scheme_its_order_is_not",
                scheme = self.scheme
            )),
        }
        lines
    }
}

/// The order of an OpenFOAM time scheme (`ddtSchemes default` value): `None` for one without
/// a fixed order (steadyState, localEuler, bounded forms with other words are read by their
/// main word).
pub fn scheme_order(scheme: &str) -> Option<f64> {
    let words: Vec<&str> = scheme.split_whitespace().collect();
    let main = match words.as_slice() {
        ["bounded", rest, ..] => *rest,
        [first, ..] => *first,
        [] => return None,
    };
    match main {
        "Euler" => Some(1.0),
        "backward" | "CrankNicolson" => Some(2.0),
        _ => None,
    }
}

/// The `ddtSchemes default` of a case's `system/fvSchemes`.
pub fn read_time_scheme(case_dir: &Path) -> Result<String, String> {
    let text =
        std::fs::read_to_string(case_dir.join("system").join("fvSchemes")).map_err(|_| {
            ui_text::tr!("numerical_trust.time_step_study.has_no_readable_system_fvschemes")
                .to_string()
        })?;
    let start = text.find("ddtSchemes").ok_or_else(|| {
        ui_text::tr!("numerical_trust.time_step_study.system_fvschemes_has_no_ddtschemes")
            .to_string()
    })?;
    let block = &text[start..];
    let open = block.find('{').ok_or(ui_text::tr!(
        "numerical_trust.time_step_study.ddtschemes_has_no_block"
    ))?;
    let close = block.find('}').ok_or(ui_text::tr!(
        "numerical_trust.time_step_study.ddtschemes_block_is_not_closed"
    ))?;
    block[open + 1..close]
        .lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("default"))
        .map(|v| v.trim().trim_end_matches(';').trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            ui_text::tr!("numerical_trust.time_step_study.ddtschemes_has_no_default_scheme")
                .to_string()
        })
}

/// A top-level `key value;` entry of a dictionary text.
fn entry(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let rest = l.strip_prefix(key)?;
        rest.starts_with(char::is_whitespace)
            .then(|| rest.trim().trim_end_matches(';').trim().to_string())
    })
}

/// Sets top-level `key value;` entries of a dictionary text, adding any that is missing.
fn set_entries(text: &str, entries: &[(&str, String)]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut done = vec![false; entries.len()];
    for line in text.lines() {
        let hit = entries.iter().position(|(k, _)| {
            line.strip_prefix(k)
                .is_some_and(|r| r.starts_with(char::is_whitespace))
        });
        match hit {
            Some(i) => {
                out.push(format!("{:<16}{};", entries[i].0, entries[i].1));
                done[i] = true;
            }
            None => out.push(line.to_string()),
        }
    }
    for (i, (k, v)) in entries.iter().enumerate() {
        if !done[i] {
            out.push(format!("{k:<16}{v};"));
        }
    }
    out.join("\n") + "\n"
}

/// The next free `time-step-study-<n>` folder beside `base_case`.
pub fn next_study_folder(base_case: &Path) -> PathBuf {
    let parent = base_case.parent().unwrap_or(Path::new("."));
    (1..)
        .map(|n| parent.join(format!("{TIME_STEP_STUDY_PREFIX}{n}")))
        .find(|p| !p.exists())
        .expect("an unused folder name")
}

/// NUM-06: copies `base_case` (with its mesh) into three cases in `folder`, with time steps
/// `fine_dt`, `ratio·fine_dt`, `ratio²·fine_dt`, `adjustTimeStep no` and the base case's
/// `endTime`. Refuses a ratio not above 1, a step that is not positive, and an end time that is
/// not a whole number of the coarsest step (the runs would end at different times).
pub fn prepare_time_step_study(
    base_case: &Path,
    folder: &Path,
    fine_dt: f64,
    ratio: f64,
) -> Result<TimeStepStudy, String> {
    if !(fine_dt.is_finite() && fine_dt > 0.0) {
        return Err(ui_text::tr!(
            "numerical_trust.time_step_study.the_finest_time_step_is_not",
            fine_dt = fine_dt
        ));
    }
    if !(ratio.is_finite() && ratio > 1.0) {
        return Err(ui_text::tr!(
            "numerical_trust.time_step_study.the_time_step_ratio_is_not",
            ratio = ratio
        ));
    }
    let control =
        std::fs::read_to_string(base_case.join("system").join("controlDict")).map_err(|_| {
            ui_text::tr!("numerical_trust.time_step_study.the_case_has_no_readable_system")
                .to_string()
        })?;
    let end_time: f64 = entry(&control, "endTime")
        .and_then(|v| v.parse().ok())
        .ok_or(ui_text::tr!(
            "numerical_trust.time_step_study.system_controldict_has_no_numeric_endtime"
        ))?;
    let start_time: f64 = entry(&control, "startTime")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    let time_steps = [fine_dt, fine_dt * ratio, fine_dt * ratio * ratio];
    let span = end_time - start_time;
    let steps = span / time_steps[2];
    if !(steps >= 1.0 && (steps - steps.round()).abs() < 1e-6) {
        return Err(ui_text::tr!(
            "numerical_trust.time_step_study.the_run_length_s_is_not",
            span = span,
            time_steps = time_steps[2]
        ));
    }
    let scheme = read_time_scheme(base_case)?;
    let cancelled = AtomicBool::new(false);
    let mut cases: Vec<PathBuf> = Vec::new();
    for (name, dt) in CASE_NAMES.iter().zip(time_steps) {
        let dir = folder.join(name);
        copy_case(base_case, &dir, true, &cancelled).map_err(|e| {
            ui_text::tr!(
                "numerical_trust.time_step_study.could_not_copy_the_case_for",
                name = name,
                e = e
            )
        })?;
        let path = dir.join("system").join("controlDict");
        let text = std::fs::read_to_string(&path).map_err(|_| {
            ui_text::tr!(
                "numerical_trust.time_step_study.could_not_read_the_copied_controldict",
                name = name
            )
        })?;
        let text = set_entries(
            &text,
            &[("deltaT", format!("{dt}")), ("adjustTimeStep", "no".into())],
        );
        std::fs::write(&path, text).map_err(|e| {
            ui_text::tr!(
                "numerical_trust.time_step_study.could_not_write_the_controldict_of",
                name = name,
                e = e
            )
        })?;
        cases.push(dir);
    }
    Ok(TimeStepStudy {
        folder: folder.to_path_buf(),
        cases: cases.try_into().expect("three cases"),
        time_steps,
        end_time,
        scheme_order: scheme_order(&scheme),
        scheme,
    })
}

/// Reads `quantity` from the three finished runs and computes the result.
pub fn time_step_result(
    study: &TimeStepStudy,
    quantity: &TimeStepQuantity,
) -> Result<TimeStepResult, String> {
    let mut values = [0.0; 3];
    for (i, case) in study.cases.iter().enumerate() {
        values[i] = quantity
            .read(case)
            .map_err(|why| format!("{} {why}", CASE_NAMES[i]))?;
    }
    let gci = compute_gci_from_spacings(study.time_steps, values, SAFETY_FACTOR_THREE_GRID)
        .map_err(|e| {
            ui_text::tr!(
                "numerical_trust.time_step_study.the_time_step_study_has_no",
                e = e
            )
        })?;
    Ok(TimeStepResult {
        quantity: quantity.label(),
        time_steps: study.time_steps,
        values,
        gci,
        scheme: study.scheme.clone(),
        scheme_order: study.scheme_order,
    })
}

/// Runs the three cases in order through `RunSession` (the case must already have its mesh;
/// the copies share it). Each run's log is kept as `run.log` in its case. Stops with a named
/// reason at the first run that fails or when `cancelled` is set.
pub fn run_time_step_study(
    study: &TimeStepStudy,
    installation: &wsl2_bridge::OpenFoamInstallation,
    num_cores: u32,
    make_backend: &dyn Fn() -> Box<dyn Backend + Send>,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    for (name, dir) in CASE_NAMES.iter().zip(&study.cases) {
        tracing::info!("Time-step study: {name}: solving");
        let mut session = RunSession::start(installation, dir, make_backend(), num_cores).map_err(
            |e| match e {
                wsl2_bridge::BackendError::Unreachable { distribution } => ui_text::tr!(
                    "numerical_trust.time_step_study.the_solver_could_not_start_wsl2",
                    name = name,
                    distribution = distribution
                ),
                wsl2_bridge::BackendError::ProcessError(msg) => {
                    ui_text::tr!(
                        "numerical_trust.time_step_study.the_solver_could_not_start",
                        name = name,
                        msg = msg
                    )
                }
            },
        )?;
        while session.status == RunStatus::Running {
            if cancelled.load(Ordering::Relaxed) {
                let _ = session.cancel();
                while session.status == RunStatus::Running {
                    session.poll();
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                return Err(ui_text::tr!(
                    "numerical_trust.time_step_study.the_time_step_study_was_cancelled"
                )
                .into());
            }
            session.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = std::fs::write(dir.join("run.log"), session.log_text());
        if !matches!(session.status, RunStatus::Converged | RunStatus::Finished) {
            return Err(ui_text::tr!(
                "numerical_trust.time_step_study.the_solver_run_failed_open_its",
                name = name
            ));
        }
        tracing::info!("Time-step study: {name}: done");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-num06-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn write_case(dir: &Path, end_time: &str, scheme: &str) {
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::write(dir.join("constant/polyMesh/owner"), "mesh").unwrap();
        std::fs::write(dir.join("0/T"), "field").unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            format!(
                "application     laplacianFoam;\nstartTime       0;\nendTime         {end_time};\n\
                 deltaT          0.5;\nwriteControl    runTime;\n"
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("system/fvSchemes"),
            format!("ddtSchemes\n{{\n    default         {scheme};\n}}\n"),
        )
        .unwrap();
    }

    #[test]
    fn test_num_06_prepares_three_cases_with_ratio_2() {
        let root = scratch("prepare");
        let base = root.join("base");
        write_case(&base, "1", "Euler");
        // A solver output time folder is not copied.
        std::fs::create_dir_all(base.join("0.5")).unwrap();
        let study =
            prepare_time_step_study(&base, &root.join("time-step-study-1"), 0.05, 2.0).unwrap();
        assert_eq!(study.time_steps, [0.05, 0.1, 0.2]);
        assert_eq!(study.scheme_order, Some(1.0));
        for (case, dt) in study.cases.iter().zip(study.time_steps) {
            let c = std::fs::read_to_string(case.join("system/controlDict")).unwrap();
            assert_eq!(entry(&c, "deltaT"), Some(format!("{dt}")), "{c}");
            assert_eq!(entry(&c, "adjustTimeStep").as_deref(), Some("no"), "{c}");
            assert_eq!(entry(&c, "endTime").as_deref(), Some("1"));
            assert!(case.join("constant/polyMesh/owner").is_file());
            assert!(!case.join("0.5").exists());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_num_06_refuses_end_time_off_the_coarse_step() {
        let root = scratch("refuse");
        let base = root.join("base");
        write_case(&base, "1", "Euler");
        let err = prepare_time_step_study(&base, &root.join("s"), 0.03, 2.0).unwrap_err();
        assert!(
            err.contains("not a whole number of the coarsest time step"),
            "{err}"
        );
        let err = prepare_time_step_study(&base, &root.join("s"), 0.05, 1.0).unwrap_err();
        assert!(err.contains("not above 1"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_num_06_scheme_orders() {
        assert_eq!(scheme_order("Euler"), Some(1.0));
        assert_eq!(scheme_order("backward"), Some(2.0));
        assert_eq!(scheme_order("CrankNicolson 0.9"), Some(2.0));
        assert_eq!(scheme_order("bounded Euler"), Some(1.0));
        assert_eq!(scheme_order("steadyState"), None);
    }

    /// An exact first-order sequence: phi(dt) = 1 + 0.3 dt gives p = 1 and phi_ext = 1.
    #[test]
    fn test_num_06_observed_order_of_a_known_sequence() {
        let dts = [0.01, 0.02, 0.04];
        let values = dts.map(|dt| 1.0 + 0.3 * dt);
        let gci = compute_gci_from_spacings(dts, values, SAFETY_FACTOR_THREE_GRID).unwrap();
        assert!((gci.p - 1.0).abs() < 1e-9, "{}", gci.p);
        assert!((gci.phi_ext - 1.0).abs() < 1e-9);
        let r = TimeStepResult {
            quantity: "T at probe 0".into(),
            time_steps: dts,
            values,
            gci,
            scheme: "Euler".into(),
            scheme_order: Some(1.0),
        };
        assert_eq!(r.order_matches(), Some(true));
        let text = r.lines().join("\n");
        assert!(text.contains("observed order 1.0000"), "{text}");
        assert!(!text.contains("Warning"), "{text}");
        // Second-order data against a first-order scheme is flagged.
        let values = dts.map(|dt| 1.0 + 0.3 * dt * dt);
        let gci = compute_gci_from_spacings(dts, values, SAFETY_FACTOR_THREE_GRID).unwrap();
        let r = TimeStepResult { gci, values, ..r };
        assert_eq!(r.order_matches(), Some(false));
        assert!(r.lines().join("\n").contains("Warning"));
    }

    #[test]
    fn test_num_06_reads_the_time_scheme() {
        let root = scratch("scheme");
        write_case(&root, "1", "CrankNicolson 0.9");
        assert_eq!(read_time_scheme(&root).unwrap(), "CrankNicolson 0.9");
        let _ = std::fs::remove_dir_all(&root);
    }
}
