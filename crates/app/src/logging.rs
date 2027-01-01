use std::collections::VecDeque;
use std::io::Write;
use std::sync::Mutex;
use tracing_subscriber::fmt::format::{FormatEvent, FormatFields, Writer};
use tracing_subscriber::fmt::FmtContext;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::EnvFilter;

/// Writes the first startup line in the declared plain-text format, then installs the
/// `tracing` subscriber used for every later log record.
///
/// Satisfies TOR-01-L7NStxy (version-stamped startup line) and TOR-01-p7EFKC0 (DEBUG/INFO/WARN/ERROR
/// as human-readable plain text to stderr, each line beginning with its level name — no ANSI
/// color codes and no leading timestamp, so the line is parseable by a simple prefix match).
pub fn init() {
    // BAS-11: every line also goes, with its time, to the diagnostics log file.
    if let Some(dir) = log_dir() {
        set_log_file(Some(LogFile::new(dir, LOG_FILE_BYTES, LOG_FILE_COUNT)));
    }
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing::subscriber::set_global_default(subscriber(filter))
        .expect("logging is initialised once, at startup");

    tracing::info!("ORION v{} starting", env!("CARGO_PKG_VERSION"));
}

/// The subscriber `init` installs: every line goes to stderr and (issue #53) into the recent
/// lines buffer the GUI's Log panel shows. Tests install it for one thread with
/// `tracing::subscriber::with_default`.
pub fn subscriber(filter: EnvFilter) -> impl tracing::Subscriber + Send + Sync {
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(LineWriter::default)
        .with_ansi(false)
        .event_format(LevelFirstFormat)
        .finish()
}

/// Issue #53: how many log lines the Log panel keeps (oldest dropped first).
pub const RECENT_LINE_LIMIT: usize = 500;

/// Log lines, oldest first, keeping at most `limit`.
struct RecentLines {
    lines: VecDeque<String>,
    limit: usize,
}

impl RecentLines {
    const fn new(limit: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            limit,
        }
    }

    fn push(&mut self, line: &str) {
        if self.lines.len() == self.limit {
            self.lines.pop_front();
        }
        self.lines.push_back(line.to_string());
    }

    /// Only the lines at `rows` (oldest first), clamped to what is held — never panics on a
    /// range that has outgrown the buffer.
    fn rows(&self, rows: std::ops::Range<usize>) -> Vec<String> {
        let end = rows.end.min(self.lines.len());
        let start = rows.start.min(end);
        self.lines.range(start..end).cloned().collect()
    }
}

static RECENT_LINES: Mutex<RecentLines> = Mutex::new(RecentLines::new(RECENT_LINE_LIMIT));

/// Issue #53: the most recent log lines, oldest first — what the GUI's Log panel shows.
pub fn recent_lines() -> Vec<String> {
    RECENT_LINES
        .lock()
        .map(|recent| recent.lines.iter().cloned().collect())
        .unwrap_or_default()
}

/// VER-14: the recent lines without waiting for the buffer's lock (used by the panic hook).
pub fn try_recent_lines() -> Vec<String> {
    RECENT_LINES
        .try_lock()
        .map(|recent| recent.lines.iter().cloned().collect())
        .unwrap_or_default()
}

/// Issue #125: how many lines the buffer holds now — what the Log panel sizes its scroll area by.
pub fn recent_line_count() -> usize {
    RECENT_LINES
        .lock()
        .map(|recent| recent.lines.len())
        .unwrap_or_default()
}

/// Issue #125: only the lines at `rows` (oldest first; clamped to what the buffer holds now) —
/// the Log panel copies just the rows it draws, not all `RECENT_LINE_LIMIT` of them every frame,
/// and never holds the buffer's lock while it paints (an event logged then would wait on it).
pub fn recent_lines_in(rows: std::ops::Range<usize>) -> Vec<String> {
    RECENT_LINES
        .lock()
        .map(|recent| recent.rows(rows))
        .unwrap_or_default()
}

pub(crate) fn remember(line: &str) {
    if let Ok(mut recent) = RECENT_LINES.lock() {
        recent.push(line);
    }
}

/// BAS-11: the diagnostics log is kept in files of at most this many bytes…
pub const LOG_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// …and at most this many of them (`orion.log`, `orion.1.log` … `orion.4.log`), so the log never
/// takes more than 100 MB.
pub const LOG_FILE_COUNT: usize = 5;
/// The current log file's name; older ones are `orion.<n>.log`, `1` the most recent.
pub const LOG_FILE_NAME: &str = "orion.log";

/// The folder the diagnostics log goes in: `ORION_LOG_DIR` when set, else
/// `%APPDATA%\ORION\logs`. `None` when Windows reports no app-data folder.
pub fn log_dir() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("ORION_LOG_DIR") {
        return Some(dir.into());
    }
    dirs::config_dir().map(|d| d.join("ORION").join("logs"))
}

/// BAS-11: the rotating diagnostics log file. Each line gets the UTC time it was logged.
pub struct LogFile {
    dir: std::path::PathBuf,
    max_bytes: u64,
    max_files: usize,
    /// Set after a write fails, so a read-only folder is reported once, not every line.
    failed: bool,
}

impl LogFile {
    pub fn new(dir: std::path::PathBuf, max_bytes: u64, max_files: usize) -> Self {
        Self {
            dir,
            max_bytes: max_bytes.max(1),
            max_files: max_files.max(1),
            failed: false,
        }
    }

    fn path(&self, n: usize) -> std::path::PathBuf {
        if n == 0 {
            self.dir.join(LOG_FILE_NAME)
        } else {
            self.dir.join(format!("orion.{n}.log"))
        }
    }

    /// Appends `lines` (each with `time` in front), first starting a new file when the current
    /// one would pass the size limit; the oldest file beyond the count is removed.
    pub fn append(&mut self, time: &str, lines: &[&str]) {
        let mut text = String::new();
        for line in lines {
            text.push_str(time);
            text.push(' ');
            text.push_str(line);
            text.push('\n');
        }
        if let Err(e) = self.write(text.as_bytes()) {
            if !self.failed {
                self.failed = true;
                let _ = writeln!(
                    std::io::stderr(),
                    // not-ui-text: log line
                    "WARN the diagnostics log file could not be written ({e}); logging to the \
                     console only"
                );
            }
        }
    }

    fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let current = self.path(0);
        let size = std::fs::metadata(&current).map(|m| m.len()).unwrap_or(0);
        if size > 0 && size + bytes.len() as u64 > self.max_bytes {
            self.rotate()?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&current)?;
        file.write_all(bytes)
    }

    fn rotate(&self) -> std::io::Result<()> {
        let oldest = self.path(self.max_files - 1);
        if oldest.exists() && self.max_files > 1 {
            std::fs::remove_file(&oldest)?;
        }
        for n in (0..self.max_files - 1).rev() {
            let from = self.path(n);
            if from.exists() {
                std::fs::rename(&from, self.path(n + 1))?;
            }
        }
        if self.max_files == 1 {
            std::fs::remove_file(self.path(0))?;
        }
        Ok(())
    }
}

static LOG_FILE: Mutex<Option<LogFile>> = Mutex::new(None);

/// Sets (or, with `None`, stops) the file every later log line is also written to.
pub fn set_log_file(file: Option<LogFile>) {
    if let Ok(mut current) = LOG_FILE.lock() {
        *current = file;
    }
}

fn write_to_log_file(lines: &[&str]) {
    if let Ok(mut current) = LOG_FILE.lock() {
        if let Some(file) = current.as_mut() {
            let time = change_history::rfc3339_from_system_time(std::time::SystemTime::now());
            file.append(&time, lines);
        }
    }
}

/// One formatted event: written straight to stderr, and its lines kept for the Log panel once
/// the event is complete (when the writer is dropped).
#[derive(Default)]
struct LineWriter {
    text: Vec<u8>,
}

impl Write for LineWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // A failed stderr write (no console) must not lose the line for the Log panel.
        let _ = std::io::stderr().write_all(bytes);
        self.text.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::stderr().flush()
    }
}

impl Drop for LineWriter {
    fn drop(&mut self) {
        let text = String::from_utf8_lossy(&self.text);
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        for line in &lines {
            remember(line);
        }
        write_to_log_file(&lines);
    }
}

/// TOR-01-p7EFKC0: each stderr line begins with its level name (`DEBUG`/`INFO `/`WARN `/`ERROR`)
/// followed by the plain-text message — no timestamp prefix, no ANSI escape codes.
struct LevelFirstFormat;

impl<S, N> FormatEvent<S, N> for LevelFirstFormat
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &tracing::Event<'_>,
    ) -> std::fmt::Result {
        write!(writer, "{} ", event.metadata().level())?;
        ctx.field_format().format_fields(writer.by_ref(), event)?;
        writeln!(writer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BAS-11: each line goes to the file with its time; when a file is full a new one starts,
    /// and the oldest beyond the count is removed, so the total stays within count × size.
    #[test]
    fn test_bas_11_log_file_has_times_and_rotation_bounds_its_size() {
        let dir = std::env::temp_dir().join(format!("orion-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut file = LogFile::new(dir.clone(), 1_000, 3);
        file.append(
            "2026-12-13T10:00:00Z",
            &["INFO project opened", "WARN disk low"],
        );
        let text = std::fs::read_to_string(dir.join(LOG_FILE_NAME)).unwrap();
        assert_eq!(
            text,
            "2026-12-13T10:00:00Z INFO project opened\n2026-12-13T10:00:00Z WARN disk low\n"
        );
        let line = "x".repeat(70);
        for i in 0..400 {
            file.append(&format!("t{i:04}"), &[&line]);
        }
        let mut total = 0;
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let len = entry.metadata().unwrap().len();
            assert!(len <= 1_000, "{len}");
            total += len;
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        assert_eq!(names, ["orion.1.log", "orion.2.log", "orion.log"]);
        assert!(total <= 3_000);
        // The newest lines are in the current file, the oldest kept ones in the last file.
        let current = std::fs::read_to_string(dir.join(LOG_FILE_NAME)).unwrap();
        assert!(current.ends_with(&format!("t0399 {line}\n")), "{current}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// BAS-11: the 100 MB bound is what the shipped limits give.
    #[test]
    fn test_bas_11_shipped_limits_cap_the_log_at_100_mb() {
        assert_eq!(LOG_FILE_BYTES * LOG_FILE_COUNT as u64, 100 * 1024 * 1024);
    }

    /// Issue #53: what the subscriber writes is kept, level first and in order, for the Log
    /// panel; the oldest lines go once the limit is reached.
    #[test]
    fn test_logged_lines_are_kept_for_the_log_panel() {
        let tag = format!("logging-test-{}", std::process::id());
        tracing::subscriber::with_default(subscriber(EnvFilter::new("info")), || {
            tracing::info!("{tag} first");
            tracing::warn!("{tag} second");
            tracing::debug!("{tag} filtered out");
        });
        let mine: Vec<String> = recent_lines()
            .into_iter()
            .filter(|l| l.contains(&tag))
            .collect();
        assert_eq!(
            mine,
            vec![format!("INFO {tag} first"), format!("WARN {tag} second")]
        );
        // The limit, on a buffer of its own (the shared one serves parallel tests).
        let mut recent = RecentLines::new(3);
        for i in 0..5 {
            recent.push(&format!("line {i}"));
        }
        assert_eq!(recent.lines, ["line 2", "line 3", "line 4"]);

        // Issue #125: the Log panel copies only the rows it draws, clamped to the buffer.
        assert_eq!(recent.rows(0..2), ["line 2", "line 3"]);
        assert_eq!(recent.rows(1..99), ["line 3", "line 4"]);
        assert_eq!(recent.rows(2..3), ["line 4"]);
        assert!(recent.rows(5..9).is_empty());
        // A reversed range (a stale row count) is empty, not a panic.
        assert!(recent.rows(std::ops::Range { start: 2, end: 1 }).is_empty());
        assert!(recent.rows(0..0).is_empty());
    }
}
