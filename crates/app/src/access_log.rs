//! INT-24: the access log. One line per event that touches the outside of ORION — a start,
//! a cluster copy or submit (allowed or refused by the network policy) — in
//! `access.log` beside the settings: `2026-12-22T05:00:00Z allowed cluster-push host=node1`.
//! The log is appended to, never rewritten, and holds no project data or path: a host name
//! and a command name only.

use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const LOG_FILE: &str = "access.log";

/// `2026-12-22T05:00:00Z` for `secs` since 1970 (Howard Hinnant's civil-from-days).
pub fn utc_text(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Appends one line. A failure to write is logged as a warning and never stops the command.
pub fn record(dir: &Path, outcome: &str, event: &str, detail: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!(
        "{} {} {} {}\n",
        utc_text(secs),
        clean(outcome),
        clean(event),
        clean(detail)
    );
    let result = std::fs::create_dir_all(dir).and_then(|()| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(LOG_FILE))
            .and_then(|mut f| f.write_all(line.as_bytes()))
    });
    if let Err(e) = result {
        tracing::warn!("the access log could not be written ({e})");
    }
}

/// The last `count` lines of the log, oldest first.
pub fn tail(dir: &Path, count: usize) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(LOG_FILE)).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..]
        .iter()
        .map(|l| l.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_int_24_utc_text_matches_known_instants() {
        assert_eq!(utc_text(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_text(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_text(1_798_003_661), "2026-12-23T05:27:41Z");
        assert_eq!(utc_text(1_782_086_400 + 86_399), "2026-06-22T23:59:59Z");
    }

    #[test]
    fn test_int_24_log_appends_lines_without_control_characters() {
        let d = std::env::temp_dir().join(format!("orion-int24-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        record(&d, "allowed", "cluster-push", "host=node1");
        record(&d, "refused", "cluster-submit", "host=evil\nforged line");
        let lines = tail(&d, 10);
        assert_eq!(lines.len(), 2);
        assert!(
            lines[0].ends_with("allowed cluster-push host=node1"),
            "{lines:?}"
        );
        assert!(lines[1].contains("host=evil forged line"));
        assert_eq!(tail(&d, 1).len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
