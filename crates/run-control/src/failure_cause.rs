//! RUN-12: finds why a solver run failed from its log and exit code, and says it in plain words
//! with a suggested fix — instead of only "simpleFoam exited with code N". Like all user text
//! (UIX-14), each explanation is plain sentences of at most 25 words (`app/tests/sentence_length.rs`).
//!
//! The causes the specification names (floating-point exception, diverged residuals, negative
//! cell volume, out of memory) plus three more that read the same way in an OpenFOAM log: a full
//! disk, an error in a case file (`FOAM FATAL IO ERROR`) and any other `FOAM FATAL ERROR`.
//!
//! When several signatures are present the root cause wins: a divergence usually ends in a
//! floating-point exception, so NaN residuals outrank the exception that follows them; running
//! out of memory or disk outranks everything, because the log after it is not trustworthy.

/// A diagnosed failure cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailureCause {
    OutOfMemory,
    DiskFull,
    /// Cells with zero or negative volume.
    NegativeVolume,
    /// Residuals became NaN or infinite, or a linear solver hit its iteration limit; `at_time`
    /// is the last `Time = …` the log reached, if any.
    Diverged {
        at_time: Option<String>,
    },
    FloatingPointException,
    /// `FOAM FATAL IO ERROR`: a dictionary entry the solver could not read. `file` is the case
    /// relative file the log names (e.g. `system/fvSolution`), when it names one.
    CaseFileError {
        message: String,
        file: Option<String>,
    },
    /// Any other `FOAM FATAL ERROR`, with its first message line.
    FatalError {
        message: String,
    },
}

impl FailureCause {
    /// The cause, in plain words.
    pub fn cause(&self) -> String {
        match self {
            FailureCause::OutOfMemory => {
                ui_text::tr!("run_control.failure_cause.the_solver_ran_out_of_memory").to_string()
            }
            FailureCause::DiskFull => {
                ui_text::tr!("run_control.failure_cause.the_disk_the_case_is_on").to_string()
            }
            FailureCause::NegativeVolume => {
                ui_text::tr!("run_control.failure_cause.the_mesh_has_cells_with_zero").to_string()
            }
            FailureCause::Diverged { at_time: Some(t) } => {
                ui_text::tr!(
                    "run_control.failure_cause.the_solution_diverged_residuals_became",
                    t = t
                )
            }
            FailureCause::Diverged { at_time: None } => {
                ui_text::tr!("run_control.failure_cause.the_solution_diverged_residuals_became_2")
                    .to_string()
            }
            FailureCause::FloatingPointException => {
                ui_text::tr!("run_control.failure_cause.a_calculation_produced_an_invalid_number")
                    .to_string()
            }
            FailureCause::CaseFileError {
                message,
                file: Some(file),
            } => ui_text::tr!(
                "run_control.failure_cause.a_case_file_could_not_be",
                message = message,
                file = file
            ),
            FailureCause::CaseFileError {
                message,
                file: None,
            } => ui_text::tr!(
                "run_control.failure_cause.a_case_file_could_not_be_2",
                message = message
            ),
            FailureCause::FatalError { message } => ui_text::tr!(
                "run_control.failure_cause.openfoam_stopped_with",
                message = message
            ),
        }
    }

    /// The suggested fix.
    pub fn fix(&self) -> &'static str {
        match self {
            FailureCause::OutOfMemory => {
                ui_text::tr!("run_control.failure_cause.close_other_programs_give_wsl2_more")
            }
            FailureCause::DiskFull => {
                ui_text::tr!("run_control.failure_cause.free_at_least_5_gb_on")
            }
            FailureCause::NegativeVolume => {
                ui_text::tr!("run_control.failure_cause.re_mesh_on_the_mesh_screen")
            }
            FailureCause::Diverged { .. } => {
                ui_text::tr!("run_control.failure_cause.lower_the_relaxation_factors_on_the")
            }
            FailureCause::FloatingPointException => {
                ui_text::tr!("run_control.failure_cause.check_that_the_inlet_velocity_and")
            }
            FailureCause::CaseFileError { .. } => {
                ui_text::tr!("run_control.failure_cause.open_case_setup_and_check_the")
            }
            FailureCause::FatalError { .. } => {
                ui_text::tr!("run_control.failure_cause.read_the_message_above_in_this")
            }
        }
    }
}

/// Exit code of a process killed by SIGKILL (the Linux out-of-memory killer), as bash reports it.
const SIGKILL_EXIT: i32 = 128 + 9;
/// Exit code of a process killed by SIGFPE.
const SIGFPE_EXIT: i32 = 128 + 8;

/// RUN-12: the cause of a failed run from its solver log (as much as was read) and exit code;
/// `None` when nothing in either says why.
pub fn diagnose(log: &str, exit_code: Option<i32>) -> Option<FailureCause> {
    // Every OpenFOAM start prints "trapFpe: Floating point exception trapping enabled" (or
    // "sigFpe : Enabling floating point exception trapping"): that banner is not a crash.
    let lower: String = log
        .lines()
        .filter(|l| !l.to_ascii_lowercase().contains("exception trapping"))
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase();
    if lower.contains("std::bad_alloc")
        || lower.contains("out of memory")
        || lower.contains("cannot allocate memory")
        || exit_code == Some(SIGKILL_EXIT)
    {
        return Some(FailureCause::OutOfMemory);
    }
    if lower.contains("no space left on device") {
        return Some(FailureCause::DiskFull);
    }
    if lower.contains("negative cell volume")
        || lower.contains("negative volume")
        || lower.contains("zero or negative cell volume")
    {
        return Some(FailureCause::NegativeVolume);
    }
    if let Some(at_time) = divergence(log) {
        return Some(FailureCause::Diverged { at_time });
    }
    if lower.contains("floating point exception")
        || lower.contains("sigfpe")
        || exit_code == Some(SIGFPE_EXIT)
    {
        return Some(FailureCause::FloatingPointException);
    }
    // not-ui-text: matched against the solver log
    if let Some(message) = fatal_message(log, "FOAM FATAL IO ERROR") {
        return Some(FailureCause::CaseFileError {
            message,
            file: io_error_file(log),
        });
    }
    // not-ui-text: matched against the solver log
    if let Some(message) = fatal_message(log, "FOAM FATAL ERROR") {
        return Some(FailureCause::FatalError { message });
    }
    None
}

/// `Some(last time reached)` when a residual is NaN/infinite or a linear solver gave up.
fn divergence(log: &str) -> Option<Option<String>> {
    let mut time = None;
    for line in log.lines() {
        let trimmed = line.trim();
        if let Some(t) = trimmed.strip_prefix("Time = ") {
            time = Some(t.trim().trim_end_matches('s').to_string());
            continue;
        }
        let residual_blew_up = trimmed.contains("residual =")
            && trimmed
                .split(|c: char| c == ',' || c == '=' || c.is_whitespace())
                .any(|w| {
                    matches!(
                        w.to_ascii_lowercase().as_str(),
                        "nan" | "-nan" | "inf" | "-inf"
                    )
                });
        if residual_blew_up || trimmed.contains("Maximum number of iterations exceeded") {
            return Some(time);
        }
    }
    None
}

/// The first non-empty line after the last `marker` line, quotes trimmed — OpenFOAM writes the
/// message on the line(s) after `--> FOAM FATAL ERROR:`. Kept short and with no path.
fn fatal_message(log: &str, marker: &str) -> Option<String> {
    let start = log.rfind(marker)?;
    let after = &log[start + marker.len()..];
    let mut lines = after.lines();
    // The rest of the marker line itself (e.g. `: (openfoam-2406)`), then the message.
    lines.next();
    let message = lines
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("(openfoam"))?;
    let message: String = strip_paths(message).chars().take(200).collect();
    Some(message.trim_end_matches(['.', ' ']).to_string())
}

/// The case-relative file a `FOAM FATAL IO ERROR` names in its `file: …` line.
fn io_error_file(log: &str) -> Option<String> {
    let start = log.rfind("FOAM FATAL IO ERROR")?;
    let line = log[start..]
        .lines()
        .find_map(|l| l.trim().strip_prefix("file:"))?;
    let path = line.split_whitespace().next()?;
    case_relative(path)
}

/// `…/case/system/fvSolution` → `system/fvSolution` (from the last `system`/`constant`
/// component; otherwise only the last two components), so no machine path leaks into the
/// message (CLAUDE.md "Do not log secrets or PII").
fn case_relative(path: &str) -> Option<String> {
    let parts: Vec<&str> = path
        .trim_end_matches(['.', ','])
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    if let Some(i) = parts
        .iter()
        .rposition(|p| matches!(*p, "system" | "constant"))
    {
        return Some(parts[i..].join("/"));
    }
    match parts.as_slice() {
        [] => None,
        [one] => Some(one.to_string()),
        [.., dir, file] => Some(format!("{dir}/{file}")),
    }
}

/// Replaces every absolute path in `text` with its last two components.
fn strip_paths(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let quoted = word.trim_matches(|c| c == '"' || c == '\'');
            if quoted.starts_with('/') && quoted.len() > 1 {
                case_relative(quoted).unwrap_or_default()
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "/*---------------------------------------------------------------------------*\\\n\
        Build  : _abc-OPENCFD\nExec   : simpleFoam\nCase   : /home/user/case\n\n\
        Time = 1\n\nsmoothSolver:  Solving for Ux, Initial residual = 1, Final residual = 0.05, No Iterations 3\n\
        GAMG:  Solving for p, Initial residual = 1, Final residual = 0.08, No Iterations 12\n\n\
        Time = 2\n\nsmoothSolver:  Solving for Ux, Initial residual = 0.5, Final residual = 0.03, No Iterations 3\n";

    /// RUN-12.1: six injected failure types (plus a full disk), each given the correct cause.
    #[test]
    fn test_run_12_six_injected_failures_get_the_right_cause() {
        let fpe = format!(
            "{HEADER}#0  Foam::error::printStack(Foam::Ostream&) at ??:?\n\
             #1  Foam::sigFpe::sigHandler(int) at ??:?\nFloating point exception (core dumped)\n"
        );
        let diverged = format!(
            "{HEADER}\nTime = 57\n\nsmoothSolver:  Solving for Ux, Initial residual = nan, Final residual = nan, No Iterations 1000\n\
             #1  Foam::sigFpe::sigHandler(int) at ??:?\nFloating point exception (core dumped)\n"
        );
        let negative = format!(
            "{HEADER}\n--> FOAM FATAL ERROR: (openfoam-2406)\n***Zero or negative cell volume detected for cell 1234\n"
        );
        let oom = format!(
            "{HEADER}terminate called after throwing an instance of 'std::bad_alloc'\n  what():  std::bad_alloc\n"
        );
        let io = format!(
            "{HEADER}\n--> FOAM FATAL IO ERROR: (openfoam-2406)\nEntry 'relTol' not found in dictionary \"/home/someone/cases/wing/system/fvSolution/solvers/p\"\n\n\
             file: /home/someone/cases/wing/system/fvSolution/solvers/p at line 22.\n"
        );
        let fatal = format!(
            "{HEADER}\n--> FOAM FATAL ERROR: (openfoam-2406)\nUnknown patchField type fancyInlet for patch inlet of field U\n"
        );
        let disk = format!("{HEADER}\nwrite failed: No space left on device\n");

        let cases: Vec<(&str, Option<i32>, FailureCause)> = vec![
            (&fpe, Some(136), FailureCause::FloatingPointException),
            (
                &diverged,
                Some(136),
                FailureCause::Diverged {
                    at_time: Some("57".into()),
                },
            ),
            (&negative, Some(1), FailureCause::NegativeVolume),
            (&oom, Some(134), FailureCause::OutOfMemory),
            (
                &io,
                Some(1),
                FailureCause::CaseFileError {
                    message: String::new(),
                    file: None,
                },
            ),
            (
                &fatal,
                Some(1),
                FailureCause::FatalError {
                    message: "Unknown patchField type fancyInlet for patch inlet of field U".into(),
                },
            ),
            (&disk, Some(1), FailureCause::DiskFull),
        ];
        // Compared by kind; the diverged iteration is checked exactly.
        let mut wrong = 0;
        for (log, code, expected) in cases {
            let got = diagnose(log, code);
            let same_kind = got
                .as_ref()
                .is_some_and(|g| std::mem::discriminant(g) == std::mem::discriminant(&expected));
            let exact = !matches!(expected, FailureCause::Diverged { .. })
                || got.as_ref() == Some(&expected);
            if !(same_kind && exact) {
                wrong += 1;
                eprintln!("expected {expected:?}, got {got:?}");
            }
        }
        assert_eq!(wrong, 0, "failure types given the wrong cause");
    }

    /// An OOM kill shows only as exit 137 ("Killed") with no message in the log.
    #[test]
    fn test_run_12_sigkill_exit_alone_reads_as_out_of_memory() {
        assert_eq!(diagnose(HEADER, Some(137)), Some(FailureCause::OutOfMemory));
        assert_eq!(
            diagnose(HEADER, Some(1)),
            None,
            "nothing to go on: no guess"
        );
    }

    /// The case-file error names the file case-relative and leaks no machine path.
    #[test]
    fn test_run_12_case_file_error_names_the_file_without_the_machine_path() {
        let log = "--> FOAM FATAL IO ERROR: (openfoam-2406)\nKeyword 'div(phi,U)' is undefined in \"/home/someone/cases/wing/system/fvSchemes/divSchemes\"\n\nfile: /home/someone/cases/wing/system/fvSchemes/divSchemes at line 30.\n";
        let cause = diagnose(log, Some(1)).expect("diagnosed");
        let FailureCause::CaseFileError { message, file } = &cause else {
            panic!("{cause:?}");
        };
        assert_eq!(file.as_deref(), Some("system/fvSchemes/divSchemes"));
        assert!(!message.contains("/home/someone"), "{message}");
        assert!(cause.cause().contains("div(phi,U)"));
        assert!(!cause.fix().is_empty());
    }

    /// Every cause has plain words and a fix that names an action.
    #[test]
    fn test_run_12_every_cause_has_words_and_a_fix() {
        for cause in [
            FailureCause::OutOfMemory,
            FailureCause::DiskFull,
            FailureCause::NegativeVolume,
            FailureCause::Diverged { at_time: None },
            FailureCause::FloatingPointException,
            FailureCause::CaseFileError {
                message: "x".into(),
                file: None,
            },
            FailureCause::FatalError {
                message: "x".into(),
            },
        ] {
            assert!(!cause.cause().is_empty());
            assert!(cause.fix().contains("Retry"), "{cause:?}");
        }
    }

    /// A real v2406 parallel start that failed on its case folder: the start-up banner about
    /// floating-point trapping is not the cause (the app said "floating-point exception").
    #[test]
    fn the_fpe_trapping_banner_is_not_a_floating_point_exception() {
        let log = "trapFpe: Floating point exception trapping enabled (FOAM_SIGFPE).\n\
                   sigFpe : Enabling floating point exception trapping (FOAM_SIGFPE).\n\
                   [0] --> FOAM FATAL ERROR: (openfoam-2406 patch=260127)\n\
                   [0] simpleFoam: cannot open case directory \"/tmp/Q4check.case/processor0\"\n\
                   [0] \n\
                   FOAM parallel run exiting\n";
        let cause = diagnose(log, Some(1)).unwrap();
        assert!(
            matches!(cause, FailureCause::FatalError { .. }),
            "{cause:?}"
        );
    }
}
