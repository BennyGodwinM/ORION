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
        for line in String::from_utf8_lossy(&self.text).lines() {
            if !line.trim().is_empty() {
                remember(line);
            }
        }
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
