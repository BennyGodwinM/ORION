//! VER-14: crash reports, with the user's consent. A panic writes one report to a pending
//! folder in ORION's app data, on this computer only. At the next start ORION asks
//! (`screens::crash_prompt`): the user saves a copy to a place they choose, deletes it, or
//! leaves it for later. ORION never sends it anywhere.

use std::path::{Path, PathBuf};

/// The folder (in the app-data folder) that holds a report the user has not answered.
pub const PENDING_DIR: &str = "crash-pending";
pub const REPORT_FILE: &str = "crash-report.txt";

pub fn pending_report(app_dir: &Path) -> PathBuf {
    app_dir.join(PENDING_DIR).join(REPORT_FILE)
}

/// The report's text: the version, the error, the recent log lines and the application state.
pub fn report_text(what: &str, log: &[String], state: Option<&str>) -> String {
    ui_text::tr!(
        "crash_report.orion_crash_report_version_build_time",
        env = env!("CARGO_PKG_VERSION"),
        value = crate::BUILD_ID,
        now = change_history::rfc3339_from_system_time(std::time::SystemTime::now()),
        what = what,
        log = log.join("\n"),
        tr = state.unwrap_or(ui_text::tr!("crash_report.no_saved_state"))
    )
}

/// Writes a report into the pending folder (a later crash replaces an unanswered one).
pub fn write_pending(app_dir: &Path, what: &str, state_file: &Path) -> std::io::Result<()> {
    let state = std::fs::read_to_string(state_file).ok();
    let text = report_text(what, &crate::logging::try_recent_lines(), state.as_deref());
    std::fs::create_dir_all(app_dir.join(PENDING_DIR))?;
    std::fs::write(pending_report(app_dir), text)
}

/// Writes a report on every panic, then runs the hook that was there before.
pub fn install_hook(app_dir: PathBuf, state_file: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let what = ui_text::tr!(
            "crash_report.thread",
            thread = thread.name().unwrap_or("unnamed"),
            info = info
        );
        if let Err(e) = write_pending(&app_dir, &what, &state_file) {
            eprintln!(
                "{}",
                ui_text::tr!("crash_report.the_crash_report_could_not_be", e = e)
            );
        }
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ver_14_the_report_holds_the_error_the_log_and_the_state() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("app-state.json");
        std::fs::write(&state, "{\"active_tab\":3}").unwrap();
        write_pending(dir.path(), "boom at here", &state).unwrap();
        let text = std::fs::read_to_string(pending_report(dir.path())).unwrap();
        // The log buffer is process-wide (the Log panel of other tests reads it), so the log
        // part is checked on the report's text instead of by adding a line to it.
        let log = ["INFO a log line before the crash".to_string()];
        assert!(report_text("x", &log, None).contains(&log[0]));
        for part in ["boom at here", "active_tab"] {
            assert!(text.contains(part), "{text}");
        }
    }
}
