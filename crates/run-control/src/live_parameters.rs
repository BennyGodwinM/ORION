//! RUN-08: change the end time, write interval and time step of a run while it runs. OpenFOAM
//! re-reads `system/controlDict` at the next time step when `runTimeModifiable` is on, so the
//! change is written there (crash-safe, whole-file replace) and takes effect within one write
//! interval. Each change is returned so the caller records it in the change history.

use crate::sweep::set_top_level_entry;
use std::path::Path;

/// The three run parameters RUN-08 lets the user change mid-run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveParameter {
    EndTime,
    WriteInterval,
    DeltaT,
}

impl LiveParameter {
    pub const ALL: [LiveParameter; 3] = [
        LiveParameter::EndTime,
        LiveParameter::WriteInterval,
        LiveParameter::DeltaT,
    ];

    /// The `controlDict` keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            LiveParameter::EndTime => "endTime",
            LiveParameter::WriteInterval => "writeInterval",
            LiveParameter::DeltaT => "deltaT",
        }
    }

    /// The label on screen, and the change-history field name.
    pub fn label(self) -> &'static str {
        match self {
            LiveParameter::EndTime => ui_text::tr!("run_control.live_parameters.run_end_time"),
            LiveParameter::WriteInterval => {
                ui_text::tr!("run_control.live_parameters.run_write_interval")
            }
            LiveParameter::DeltaT => ui_text::tr!("run_control.live_parameters.run_time_step"),
        }
    }
}

/// One applied change: (parameter, old value as written, new value as written).
pub type LiveChange = (LiveParameter, String, String);

/// The current value of `parameter` in the case's `controlDict`, as written.
pub fn current_value(case_dir: &Path, parameter: LiveParameter) -> Option<String> {
    let text = std::fs::read_to_string(case_dir.join("system/controlDict")).ok()?;
    top_level_value(&text, parameter.keyword())
}

fn top_level_value(text: &str, keyword: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.strip_prefix(keyword)?;
        rest.starts_with([' ', '\t'])
            .then(|| rest.trim().trim_end_matches(';').trim().to_string())
    })
}

/// Checks `text` for `parameter`: a positive finite number; with `writeControl timeStep` the
/// write interval is a whole number of steps. The error names the problem and the fix.
pub fn validate(parameter: LiveParameter, text: &str, write_control: &str) -> Result<f64, String> {
    let label = parameter.label();
    let value: f64 = text.trim().parse().map_err(|_| {
        ui_text::tr!(
            "run_control.live_parameters.must_be_a_number_enter_a",
            label = label
        )
    })?;
    if !value.is_finite() || value <= 0.0 {
        return Err(ui_text::tr!(
            "run_control.live_parameters.must_be_greater_than_0_enter",
            label = label
        ));
    }
    if parameter == LiveParameter::WriteInterval
        && write_control == "timeStep"
        && value.fract() != 0.0
    {
        return Err(ui_text::tr!(
            "run_control.live_parameters.counts_time_steps_here_so_it",
            label = label
        ));
    }
    Ok(value)
}

/// Writes every changed value into `system/controlDict` in one crash-safe replace, turning
/// `runTimeModifiable` on if the file has it off, and returns what changed (a value equal to
/// the written one is not a change). Every value is validated first; on any error nothing is
/// written.
pub fn apply(
    case_dir: &Path,
    values: &[(LiveParameter, String)],
) -> Result<Vec<LiveChange>, String> {
    let path = case_dir.join("system/controlDict");
    let mut text = std::fs::read_to_string(&path).map_err(|e| {
        ui_text::tr!(
            "run_control.live_parameters.the_case_s_system_controldict_could",
            e = e
        )
    })?;
    let write_control = top_level_value(&text, "writeControl").unwrap_or_default();
    let mut parsed = Vec::with_capacity(values.len());
    for (parameter, raw) in values {
        let value = validate(*parameter, raw, &write_control)?;
        parsed.push((*parameter, value));
    }
    let mut changes = Vec::new();
    for (parameter, value) in parsed {
        let new = value.to_string();
        let old = top_level_value(&text, parameter.keyword()).unwrap_or_default();
        if old.parse::<f64>().ok() == Some(value) {
            continue;
        }
        text = match set_top_level_entry(&text, parameter.keyword(), &new) {
            Some(updated) => updated,
            None => append_entry(text, parameter.keyword(), &new),
        };
        changes.push((parameter, old, new));
    }
    if changes.is_empty() {
        return Ok(changes);
    }
    text = match set_top_level_entry(&text, "runTimeModifiable", "true") {
        Some(updated) => updated,
        None => append_entry(text, "runTimeModifiable", "true"),
    };
    project_store::atomic_write::atomic_write(&path, text.as_bytes()).map_err(|e| {
        ui_text::tr!(
            "run_control.live_parameters.the_new_run_parameters_could_not",
            e = e
        )
    })?;
    Ok(changes)
}

fn append_entry(mut text: String, keyword: &str, value: &str) -> String {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{keyword:<15} {value};\n"));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(label: &str, control: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-live-params-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), control).unwrap();
        dir
    }

    const CONTROL: &str = "startFrom       latestTime;\nstopAt          endTime;\nendTime         1000;\ndeltaT          1;\nwriteControl    timeStep;\nwriteInterval   100;\nfunctions\n{\n    endTime 3;\n}\n";

    /// RUN-08: a new end time is written into controlDict's top-level entry only (not a
    /// function object's), runTimeModifiable is turned on, and the change is returned with
    /// its old and new values for the change history.
    #[test]
    fn test_run_08_end_time_change_written_and_returned() {
        let dir = case("end", CONTROL);
        let changes = apply(
            &dir,
            &[
                (LiveParameter::EndTime, "2500".into()),
                (LiveParameter::WriteInterval, "100".into()),
            ],
        )
        .unwrap();
        assert_eq!(
            changes,
            vec![(LiveParameter::EndTime, "1000".into(), "2500".into())]
        );
        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(text.contains("endTime         2500;\n"), "{text}");
        assert!(
            text.contains("    endTime 3;"),
            "function object untouched: {text}"
        );
        assert!(text.contains("runTimeModifiable true;"), "{text}");
        assert_eq!(
            current_value(&dir, LiveParameter::EndTime).as_deref(),
            Some("2500")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An invalid value writes nothing and names the fix; a fractional write interval is
    /// refused when it counts time steps.
    #[test]
    fn test_run_08_invalid_values_write_nothing() {
        let dir = case("invalid", CONTROL);
        for (parameter, raw, expect) in [
            (LiveParameter::EndTime, "-5", "greater than 0"),
            (LiveParameter::DeltaT, "fast", "must be a number"),
            (LiveParameter::WriteInterval, "12.5", "whole number"),
        ] {
            let err = apply(
                &dir,
                &[
                    (LiveParameter::EndTime, "3000".into()),
                    (parameter, raw.into()),
                ],
            )
            .unwrap_err();
            assert!(err.contains(expect), "{err}");
            assert!(err.contains("Enter"), "{err}");
        }
        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert_eq!(text, CONTROL, "nothing written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A runTimeModifiable that was off is switched on with the change; a missing deltaT is
    /// added.
    #[test]
    fn test_run_08_turns_runtime_modifiable_on() {
        let dir = case(
            "modifiable",
            "endTime 10;\nwriteControl adjustableRunTime;\nrunTimeModifiable false;\n",
        );
        let changes = apply(&dir, &[(LiveParameter::DeltaT, "0.5".into())]).unwrap();
        assert_eq!(
            changes,
            vec![(LiveParameter::DeltaT, String::new(), "0.5".into())]
        );
        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(text.contains("runTimeModifiable true;"), "{text}");
        assert!(!text.contains("runTimeModifiable false"), "{text}");
        assert!(text.contains("deltaT          0.5;"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
