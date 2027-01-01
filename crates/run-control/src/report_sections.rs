//! PST-14: the sections the PDF report adds to the post-processing summary: the case setup, the
//! mesh statistics, the convergence history and the history state of the run. Every value is
//! read from the case files (or the run's record), as written there.

use crate::history::RunRecord;
use std::path::Path;

/// The value of the top-level `key value;` entry of a dictionary text, as written.
fn entry(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(key)?;
        rest.starts_with([' ', '\t'])
            .then(|| rest.trim().trim_end_matches(';').trim().to_string())
    })
}

/// The case setup: the controlDict's solver and time controls and the turbulence model.
pub fn setup_lines(case_dir: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    match std::fs::read_to_string(case_dir.join("system/controlDict")) {
        Ok(text) => {
            for key in [
                "application",
                "startFrom",
                "startTime",
                "endTime",
                "deltaT",
                "writeControl",
                "writeInterval",
            ] {
                if let Some(value) = entry(&text, key) {
                    lines.push(format!("  {key}: {value}"));
                }
            }
        }
        Err(_) => lines.push(
            ui_text::tr!("run_control.report_sections.system_controldict_could_not_be_read")
                .to_string(),
        ),
    }
    let turbulence = [
        "constant/momentumTransport",
        "constant/turbulenceProperties",
    ]
    .iter()
    .find_map(|f| std::fs::read_to_string(case_dir.join(f)).ok());
    match turbulence {
        Some(text) => {
            for key in ["simulationType", "model", "RASModel", "LESModel"] {
                if let Some(value) = entry(&text, key) {
                    lines.push(ui_text::tr!(
                        "run_control.report_sections.turbulence",
                        key = key,
                        value = value
                    ));
                }
            }
        }
        None => lines.push(
            ui_text::tr!("run_control.report_sections.turbulence_model_no_momentumtransport")
                .into(),
        ),
    }
    lines
}

/// The mesh statistics from the `note` header of `constant/polyMesh/owner`.
pub fn mesh_lines(case_dir: &Path) -> Vec<String> {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(case_dir.join("constant/polyMesh/owner")) else {
        return vec![
            ui_text::tr!("run_control.report_sections.no_mesh_in_the_case_constant").to_string(),
        ];
    };
    let mut head = Vec::new();
    let _ = file.take(8192).read_to_end(&mut head);
    let text = String::from_utf8_lossy(&head);
    let mut lines = Vec::new();
    for (key, label) in [
        ("nCells:", "cells"),
        ("nPoints:", "points"),
        ("nFaces:", "faces"),
        (
            "nInternalFaces:",
            ui_text::tr!("run_control.report_sections.internal_faces"),
        ),
    ] {
        if let Some(rest) = text.split(key).nth(1) {
            let digits: String = rest
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty() {
                lines.push(format!("  {label}: {digits}"));
            }
        }
    }
    if lines.is_empty() {
        lines.push(
            ui_text::tr!("run_control.report_sections.the_mesh_files_carry_no_size").to_string(),
        );
    }
    lines
}

/// The solver log of the run: the file its record names, else `log.<solver>` in the case.
fn run_log_text(case_dir: &Path, record: &RunRecord) -> Option<String> {
    let program = record
        .summary
        .solver
        .as_deref()
        .and_then(|s| s.split_whitespace().next())
        .unwrap_or("");
    record
        .log_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .or_else(|| std::fs::read_to_string(case_dir.join(format!("log.{program}"))).ok())
}

fn log_samples(text: &str) -> Vec<crate::residual::ResidualSample> {
    let all: Vec<String> = text.lines().map(str::to_string).collect();
    let mut accumulator = crate::residual::ResidualAccumulator::default();
    let mut samples = accumulator.feed(&all);
    samples.extend(accumulator.finish());
    // F17 (full-app test): a `Time = 0` block before the first solve and the one after the
    // last write carry no residuals; listed, they were empty "0:" and "89:" rows.
    samples.retain(|s| !s.fields.is_empty());
    samples
}

/// PST-14: the run's initial residuals by iteration, one `(field, [iteration, residual])` series
/// per field, from the solver log; empty when the run or its log is not available.
pub fn residual_series(
    case_dir: &Path,
    record: Option<&RunRecord>,
) -> Vec<(String, Vec<[f64; 2]>)> {
    let Some(text) = record.and_then(|r| run_log_text(case_dir, r)) else {
        return Vec::new();
    };
    let mut series: Vec<(String, Vec<[f64; 2]>)> = Vec::new();
    for sample in log_samples(&text) {
        for (field, value) in &sample.fields {
            let point = [sample.iteration as f64, *value];
            match series.iter_mut().find(|(name, _)| name == field) {
                Some((_, points)) => points.push(point),
                None => series.push((field.clone(), vec![point])),
            }
        }
    }
    series
}

/// The convergence history: the run's recorded end, its final residuals, and up to
/// `SAMPLES` iterations of the solver log's initial residuals with the last one.
pub fn convergence_lines(case_dir: &Path, record: Option<&RunRecord>) -> Vec<String> {
    const SAMPLES: usize = 8;
    let Some(record) = record else {
        return vec![
            ui_text::tr!("run_control.report_sections.no_run_of_this_case_is").to_string(),
        ];
    };
    let mut lines = vec![ui_text::tr!(
        "run_control.report_sections.status",
        label = record.status.label()
    )];
    if let Some(iteration) = record.final_iteration {
        lines.push(ui_text::tr!(
            "run_control.report_sections.final_iteration",
            iteration = iteration
        ));
    }
    let summary = &record.summary;
    if !summary.final_residuals.is_empty() {
        lines.push(ui_text::tr!(
            "run_control.report_sections.final_residuals",
            residuals_text = summary.residuals_text()
        ));
    }
    let log = run_log_text(case_dir, record);
    match log {
        Some(text) => {
            let samples = log_samples(&text);
            if samples.is_empty() {
                lines.push(
                    ui_text::tr!("run_control.report_sections.the_solver_log_has_no_iterations")
                        .to_string(),
                );
            } else {
                lines.push(
                    ui_text::tr!("run_control.report_sections.initial_residuals_by_iteration")
                        .to_string(),
                );
                let step = samples.len().div_ceil(SAMPLES).max(1);
                let mut picked: Vec<usize> = (0..samples.len()).step_by(step).collect();
                if picked.last() != Some(&(samples.len() - 1)) {
                    picked.push(samples.len() - 1);
                }
                for i in picked {
                    let s = &samples[i];
                    let fields: Vec<String> = s
                        .fields
                        .iter()
                        .map(|(f, v)| format!("{f} {v:.2e}"))
                        .collect();
                    lines.push(format!("    {}: {}", s.iteration, fields.join(", ")));
                }
            }
            // NUM-05: a transient run's Courant numbers and time step.
            if let Some(report) = crate::time_step_report::TimeStepReport::from_log(
                &text,
                crate::run_warnings::DEFAULT_COURANT_LIMIT,
                crate::time_step_report::PhysicalTimeScale::for_case(case_dir),
            ) {
                for line in report.lines() {
                    lines.push(format!("  {line}"));
                }
            }
        }
        None => lines.push(
            ui_text::tr!("run_control.report_sections.the_solver_log_of_this_run").to_string(),
        ),
    }
    lines
}

/// The history state of the run: the exact inputs it started from (PHY-39) and how many changes
/// the project's history had recorded.
pub fn history_state_lines(record: Option<&RunRecord>, change_entries: usize) -> Vec<String> {
    let mut lines = Vec::new();
    match record.and_then(|r| r.inputs.as_ref()) {
        Some(inputs) => {
            match inputs.history_entry {
                Some(entry) => lines.push(ui_text::tr!(
                    "run_control.report_sections.the_run_started_at_change_history",
                    entry = entry,
                    change_entries = change_entries
                )),
                None => lines.push(
                    ui_text::tr!("run_control.report_sections.the_run_started_before_any_change")
                        .to_string(),
                ),
            }
            lines.push(ui_text::tr!(
                "run_control.report_sections.inputs_files_sha_256",
                files = inputs.files,
                inputs_sha256 = inputs.inputs_sha256
            ));
            lines.push(
                ui_text::tr!("run_control.report_sections.the_input_case_can_be_made").to_string(),
            );
        }
        None => lines.push(
            ui_text::tr!("run_control.report_sections.history_state_not_recorded_for_this")
                .to_string(),
        ),
    }
    lines
}

/// The four sections as report text, each under its heading.
pub fn sections_text(case_dir: &Path, record: Option<&RunRecord>, change_entries: usize) -> String {
    let mut text = String::new();
    for (heading, lines) in [
        (
            ui_text::tr!("run_control.report_sections.setup"),
            setup_lines(case_dir),
        ),
        (
            ui_text::tr!("run_control.report_sections.mesh_statistics"),
            mesh_lines(case_dir),
        ),
        (
            ui_text::tr!("run_control.report_sections.convergence_history"),
            convergence_lines(case_dir, record),
        ),
        (
            ui_text::tr!("run_control.report_sections.history_state_of_the_run"),
            history_state_lines(record, change_entries),
        ),
    ] {
        text.push_str(heading);
        text.push('\n');
        for line in lines {
            text.push_str(&line);
            text.push('\n');
        }
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{RunRecord, RunSource, RunStatusRecord, RunSummary};

    fn case(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion_rs_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application simpleFoam;\nstartTime 0;\nendTime 500;\ndeltaT 1;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/momentumTransport"),
            "simulationType RAS;\nRAS\n{\n    model kEpsilon;\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/polyMesh/owner"),
            "FoamFile{ note \"nPoints:900  nCells:400  nFaces:1800  nInternalFaces:760\"; }\n",
        )
        .unwrap();
        dir
    }

    fn record(dir: &Path, inputs: bool) -> RunRecord {
        let log = dir.join("log.simpleFoam");
        let mut text = String::new();
        for i in 1..=20 {
            text.push_str(&format!(
                "Time = {i}\n\nsmoothSolver:  Solving for Ux, Initial residual = {}e-3, Final residual = 1e-5, No Iterations 1\nGAMG:  Solving for p, Initial residual = 0.5, Final residual = 1e-3, No Iterations 4\n\n",
                21 - i
            ));
        }
        std::fs::write(&log, text).unwrap();
        RunRecord {
            id: "run-1".into(),
            started_at: "2026-12-17T08:00:00Z".into(),
            status: RunStatusRecord::Converged,
            source: RunSource::Interactive,
            log_path: Some(log),
            locked: false,
            case_dir: Some(dir.to_path_buf()),
            final_iteration: Some(20),
            solver_process: None,
            summary: RunSummary {
                solver: Some("simpleFoam".into()),
                final_residuals: [("p".to_string(), 0.5)].into(),
                ..RunSummary::default()
            },
            inputs: inputs.then(|| crate::run_inputs::RunInputs {
                manifest: "m".into(),
                inputs_sha256: "abc123".into(),
                files: 12,
                history_entry: Some(7),
            }),
        }
    }

    /// PST-14: the chart data is one series per field with every logged iteration.
    #[test]
    fn residual_series_hold_every_logged_iteration_per_field() {
        let dir = case("series");
        let series = residual_series(&dir, Some(&record(&dir, false)));
        let names: Vec<&str> = series.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Ux", "p"]);
        assert_eq!(series[0].1.len(), 20);
        assert_eq!(series[0].1[0], [1.0, 0.02]);
        assert_eq!(series[1].1[19], [20.0, 0.5]);
        assert!(residual_series(&dir, None).is_empty());
    }

    /// F17: a time block with no residuals (before the first solve, after the last write) is
    /// not listed as an empty row.
    #[test]
    fn time_blocks_without_residuals_are_not_listed() {
        let dir = case("empty-rows");
        let r = record(&dir, false);
        let log = r.log_path.clone().unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        std::fs::write(
            &log,
            format!("Time = 0\n\n{text}Time = 21\n\nExecutionTime = 1 s\nEnd\n"),
        )
        .unwrap();
        let lines = convergence_lines(&dir, Some(&r));
        assert!(
            lines
                .iter()
                .filter(|l| l.starts_with("    "))
                .all(|l| !l.trim_end().ends_with(':')),
            "{lines:#?}"
        );
        assert!(
            lines.iter().any(|l| l.starts_with("    1: Ux")),
            "{lines:#?}"
        );
    }

    /// PST-14: setup, mesh and convergence values equal what is in the files; the history
    /// state is always stated.
    #[test]
    fn sections_carry_the_case_values_and_the_history_state() {
        let dir = case("full");
        let text = sections_text(&dir, Some(&record(&dir, true)), 31);
        for want in [
            "  application: simpleFoam",
            "  endTime: 500",
            "  turbulence simulationType: RAS",
            "  turbulence model: kEpsilon",
            "  cells: 400",
            "  points: 900",
            "  faces: 1800",
            "  internal faces: 760",
            "  status:",
            "  final iteration: 20",
            "  final residuals: p 5.00e-1",
            "    1: Ux 2.00e-2, p 5.00e-1",
            "    20: Ux 1.00e-3, p 5.00e-1",
            "  The run started at change-history entry 7 of 31.",
            "  Inputs: 12 files, SHA-256 abc123",
        ] {
            assert!(text.contains(want), "{want} missing:\n{text}");
        }
        for heading in [
            "Setup",
            "Mesh statistics",
            "Convergence history",
            "History state of the run",
        ] {
            assert!(text.contains(&format!("\n{heading}\n")) || text.starts_with(heading));
        }
        let none = sections_text(&dir, None, 3);
        assert!(none.contains("History state: not recorded"), "{none}");
        assert!(
            none.contains("No run of this case is in the Run History."),
            "{none}"
        );
        let no_inputs = sections_text(&dir, Some(&record(&dir, false)), 3);
        assert!(
            no_inputs.contains("History state: not recorded"),
            "{no_inputs}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
