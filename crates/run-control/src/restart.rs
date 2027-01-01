//! RUN-09: where a run restarts from — the latest written time, a time the user picks, or the
//! start — and whether the results written after that time are kept or cleared.
//!
//! The choice is written into the case's own `system/controlDict` (`startFrom` and, for a
//! chosen time or the start, `startTime`), so OpenFOAM itself starts from that time directory.
//! The run's log then opens with `restart_log_line`, which names the time.

use std::path::Path;

use crate::session::time_dirs;

/// RUN-09: the three restart options.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum RestartPoint {
    /// Continue from the newest time directory (`startFrom latestTime;`).
    #[default]
    Latest,
    /// Start from this written time directory (`startFrom startTime; startTime <t>;`).
    Time(String),
    /// Start again from the first (initial-conditions) time directory.
    Start,
}

/// What `apply_restart` did: the time the run starts from and the result folders it removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestartPlan {
    pub point: RestartPoint,
    /// The time directory the solver starts from, as written on disk.
    pub start_time: String,
    /// Time directories removed (case root and `processor<N>`), by name, when results were
    /// cleared.
    pub cleared: Vec<String>,
}

/// Every time directory written at the case root, sorted by value (the first is the initial
/// conditions, normally `0`).
pub fn written_times(case_dir: &Path) -> Vec<String> {
    let mut times = time_dirs(case_dir);
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    times.into_iter().map(|(_, name)| name).collect()
}

/// The newest time a restart from `Latest` would use: the root's newest time, or a newer one a
/// stopped parallel run left only in `processor0` (the session rebuilds that one first).
fn latest_time(case_dir: &Path) -> Option<String> {
    let mut all = time_dirs(case_dir);
    all.extend(time_dirs(&case_dir.join("processor0")));
    all.into_iter()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, name)| name)
}

/// RUN-09: the first line of a restarted run's log — which option was chosen and the time it
/// starts from, and whether later results were cleared.
pub fn restart_log_line(plan: &RestartPlan) -> String {
    let option = match plan.point {
        RestartPoint::Latest => ui_text::tr!("run_control.restart.the_latest_time"),
        RestartPoint::Time(_) => ui_text::tr!("run_control.restart.the_selected_time"),
        RestartPoint::Start => ui_text::tr!("run_control.restart.the_start"),
    };
    let results = if plan.cleared.is_empty() {
        ui_text::tr!("run_control.restart.earlier_results_kept").to_string()
    } else {
        ui_text::tr!(
            "run_control.restart.later_result_folder_s_cleared",
            cleared = plan.cleared.len()
        )
    };
    ui_text::tr!(
        "run_control.restart.orion_restarting_from_time",
        option = option,
        start_time = plan.start_time,
        results = results
    )
}

/// RUN-09: makes the case restart from `point`, and with `clear_later` removes every time
/// directory after the start time (at the case root and in each `processor<N>` folder). The
/// start time itself and anything before it are never removed. Only `startFrom` / `startTime`
/// in `controlDict` change.
pub fn apply_restart(
    case_dir: &Path,
    point: &RestartPoint,
    clear_later: bool,
) -> Result<RestartPlan, String> {
    let root_times = written_times(case_dir);
    let start_time = match point {
        RestartPoint::Latest => latest_time(case_dir),
        RestartPoint::Start => root_times.first().cloned(),
        RestartPoint::Time(t) => root_times.iter().find(|name| *name == t).cloned(),
    }
    .ok_or_else(|| match point {
        RestartPoint::Time(t) => {
            ui_text::tr!("run_control.restart.the_case_has_no_time_folder", t = t)
        }
        _ => ui_text::tr!("run_control.restart.the_case_has_no_time_folders").to_string(),
    })?;
    let start_value: f64 = start_time.parse().unwrap_or(0.0);

    match point {
        RestartPoint::Latest => set_control_entries(case_dir, &[("startFrom", "latestTime")])?,
        _ => set_control_entries(
            case_dir,
            &[
                ("startFrom", "startTime"),
                ("startTime", start_time.as_str()),
            ],
        )?,
    }

    let mut cleared = Vec::new();
    if clear_later {
        let mut folders = vec![case_dir.to_path_buf()];
        if let Ok(entries) = std::fs::read_dir(case_dir) {
            folders.extend(
                entries
                    .flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with("processor"))
                    .map(|e| e.path())
                    .filter(|p| p.is_dir()),
            );
        }
        for folder in folders {
            for (value, name) in time_dirs(&folder) {
                if value > start_value {
                    std::fs::remove_dir_all(folder.join(&name)).map_err(|e| {
                        ui_text::tr!(
                            "run_control.restart.the_result_folder_could_not_be",
                            name = name,
                            e = e
                        )
                    })?;
                    if !cleared.contains(&name) {
                        cleared.push(name);
                    }
                }
            }
        }
    }
    Ok(RestartPlan {
        point: point.clone(),
        start_time,
        cleared,
    })
}

/// Sets top-level `keyword value;` entries in `system/controlDict`, replacing each existing
/// line or appending it. Nothing else in the file changes.
fn set_control_entries(case_dir: &Path, entries: &[(&str, &str)]) -> Result<(), String> {
    let path = case_dir.join("system/controlDict");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        ui_text::tr!(
            "run_control.restart.the_case_s_system_controldict_could",
            e = e
        )
    })?;
    let mut found = vec![false; entries.len()];
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let hit = entries.iter().position(|(key, _)| {
            line.strip_prefix(key)
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace()))
        });
        match hit {
            Some(i) => {
                found[i] = true;
                out.push_str(&format!("{:<16}{};\n", entries[i].0, entries[i].1));
            }
            None => out.push_str(line),
        }
    }
    for (i, (key, value)) in entries.iter().enumerate() {
        if !found[i] {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("{key:<16}{value};\n"));
        }
    }
    if out != text {
        std::fs::write(&path, out).map_err(|e| {
            ui_text::tr!(
                "run_control.restart.the_case_s_system_controldict_could_2",
                e = e
            )
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(tag: &str, times: &[&str]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-restart-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application     simpleFoam;\nstartFrom       latestTime;\nstartTime       0;\nendTime         1000;\n",
        )
        .unwrap();
        for t in times {
            std::fs::create_dir_all(dir.join(t)).unwrap();
            std::fs::write(dir.join(t).join("U"), "x").unwrap();
        }
        dir
    }

    fn control(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("system/controlDict")).unwrap()
    }

    /// RUN-09.1: each of the three options starts from the stated time directory, and the
    /// log's first line names it.
    #[test]
    fn test_run_09_each_option_starts_from_the_stated_time() {
        let dir = case("options", &["0", "100", "200", "300"]);

        let plan = apply_restart(&dir, &RestartPoint::Latest, false).unwrap();
        assert_eq!(plan.start_time, "300");
        assert!(control(&dir).contains("startFrom       latestTime;"));
        assert!(restart_log_line(&plan).contains("the latest time: time 300"));

        let plan = apply_restart(&dir, &RestartPoint::Time("200".into()), false).unwrap();
        assert_eq!(plan.start_time, "200");
        let text = control(&dir);
        assert!(text.contains("startFrom       startTime;"), "{text}");
        assert!(text.contains("startTime       200;"), "{text}");
        assert!(
            text.contains("endTime         1000;"),
            "other lines unchanged"
        );
        assert!(restart_log_line(&plan).contains("the selected time: time 200"));

        let plan = apply_restart(&dir, &RestartPoint::Start, false).unwrap();
        assert_eq!(plan.start_time, "0");
        assert!(control(&dir).contains("startTime       0;"));
        assert!(restart_log_line(&plan).contains("the start: time 0"));
        assert!(restart_log_line(&plan).contains("earlier results kept"));
        // Keeping results removes nothing.
        assert_eq!(written_times(&dir), ["0", "100", "200", "300"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-09: clearing removes only the times after the start, at the root and in every
    /// processor folder; the start time and earlier ones stay.
    #[test]
    fn test_run_09_clear_removes_only_later_results() {
        let dir = case("clear", &["0", "100", "200", "3e+02"]);
        std::fs::create_dir_all(dir.join("processor0/200")).unwrap();
        std::fs::create_dir_all(dir.join("processor0/400")).unwrap();
        std::fs::create_dir_all(dir.join("processor0/constant")).unwrap();
        let plan = apply_restart(&dir, &RestartPoint::Time("100".into()), true).unwrap();
        assert_eq!(written_times(&dir), ["0", "100"]);
        assert!(!dir.join("processor0/200").exists());
        assert!(!dir.join("processor0/400").exists());
        assert!(dir.join("processor0/constant").exists());
        let mut cleared = plan.cleared.clone();
        cleared.sort();
        assert_eq!(cleared, ["200", "3e+02", "400"]);
        assert!(restart_log_line(&plan).contains("3 later result folder(s) cleared"));

        let plan = apply_restart(&dir, &RestartPoint::Start, true).unwrap();
        assert_eq!(written_times(&dir), ["0"]);
        assert_eq!(plan.cleared, ["100"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-09: a time that is not on disk is refused with the next action, and nothing changes.
    #[test]
    fn test_run_09_unknown_time_is_refused() {
        let dir = case("unknown", &["0", "100"]);
        let before = control(&dir);
        let err = apply_restart(&dir, &RestartPoint::Time("50".into()), true).unwrap_err();
        assert!(
            err.contains("'50'") && err.contains("Choose one of the listed times"),
            "{err}"
        );
        assert_eq!(control(&dir), before);
        assert_eq!(written_times(&dir), ["0", "100"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-09: `Latest` also sees a newer time a stopped parallel run left only in processor0.
    #[test]
    fn test_run_09_latest_counts_processor_times() {
        let dir = case("latest-proc", &["0", "100"]);
        std::fs::create_dir_all(dir.join("processor0/150")).unwrap();
        let plan = apply_restart(&dir, &RestartPoint::Latest, false).unwrap();
        assert_eq!(plan.start_time, "150");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
