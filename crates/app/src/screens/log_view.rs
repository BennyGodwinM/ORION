//! RUN-17: the solver log, shown in the app exactly as the file in the case folder
//! (`log.<solver>`), with search and a "matching lines only" filter.
//!
//! The file is tailed: each refresh reads only the bytes appended since the last one (a file
//! that shrank was rewritten, and is read again from the start). Search runs over the whole
//! text at once (`str::match_indices` on an ASCII-lowercased copy, which keeps byte offsets)
//! and maps each hit to its line with a binary search over the line starts, so a search of a
//! million-line log stays well under the 500 ms the requirement allows.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// RUN-17: the line between a resumed run's earlier log and the file the resumed solver writes.
pub const RESUMED_MARKER: &str = "----- Resumed: the stopped run's log ends here;";

/// How often a running solve's log file is re-read.
pub const LOG_REFRESH_INTERVAL: Duration = Duration::from_secs(1);

/// The search field's stable id (its label is associated with it).
pub fn log_search_field_id() -> egui::Id {
    egui::Id::new("solver_log_search")
}

#[derive(Debug, Default)]
pub struct LogView {
    path: Option<PathBuf>,
    /// RUN-17: text shown before the file — a resumed run's log up to where the stopped run
    /// ended, since the resumed solver rewrites the file. Empty for most runs.
    prefix: Option<std::sync::Arc<str>>,
    /// The file's text read so far (whole lines and a possibly partial last line).
    text: String,
    /// `text`, ASCII-lowercased (same byte offsets), for case-insensitive search.
    lower: String,
    /// The byte offset where each line of `text` starts.
    line_starts: Vec<usize>,
    /// Bytes of the file read so far.
    loaded: u64,
    /// Undecodable bytes held back until the rest of their character arrives.
    pending: Vec<u8>,
    pub error: Option<String>,
    pub query: String,
    /// Show only the lines that match `query`.
    pub only_matching: bool,
    /// Line indices that match `matched_query`, ascending.
    matches: Vec<usize>,
    matched_query: String,
    /// Lines already searched for `matched_query`.
    searched_lines: usize,
    last_refresh: Option<Instant>,
}

impl LogView {
    /// Points the view at `path` (the run's `log.<solver>`); a different file is read afresh.
    pub fn set_path(&mut self, path: Option<PathBuf>) {
        self.set_source(path, None);
    }

    /// RUN-17: points the view at `path`, shown after `earlier` (a resumed run's log up to
    /// where the stopped run ended, then a line saying the file follows). A different file or
    /// earlier text is read afresh.
    pub fn set_source(&mut self, path: Option<PathBuf>, earlier: Option<std::sync::Arc<str>>) {
        let earlier = earlier.filter(|e| !e.is_empty());
        let same_prefix = match (&self.prefix, &earlier) {
            (None, None) => true,
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            _ => false,
        };
        if self.path != path || !same_prefix {
            let (query, only_matching) = (std::mem::take(&mut self.query), self.only_matching);
            *self = Self {
                path,
                prefix: earlier,
                query,
                only_matching,
                ..Self::default()
            };
            self.append_prefix();
        }
    }

    fn append_prefix(&mut self) {
        let Some(prefix) = self.prefix.clone() else {
            return;
        };
        self.append(&prefix);
        if !prefix.ends_with('\n') {
            self.append("\n");
        }
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ui_text::tr!("log_view.the_solver_log").to_string());
        self.append(&ui_text::tr!(
            "log_view.continues_below",
            RESUMED_MARKER = RESUMED_MARKER,
            name = name
        ));
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Re-reads the file if `LOG_REFRESH_INTERVAL` has passed (or `force`).
    pub fn refresh_if_due(&mut self, force: bool) {
        if force
            || self
                .last_refresh
                .is_none_or(|t| t.elapsed() >= LOG_REFRESH_INTERVAL)
        {
            self.refresh();
        }
    }

    /// Reads whatever the file gained since the last read.
    pub fn refresh(&mut self) {
        self.last_refresh = Some(Instant::now());
        let Some(path) = self.path.clone() else {
            return;
        };
        let mut file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.error = None;
                return;
            }
            Err(e) => {
                self.error = Some(ui_text::tr!("log_view.the_solver_log_could_not_be", e = e));
                return;
            }
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.loaded {
            // Rewritten from scratch (a new run): read it again.
            let keep = (std::mem::take(&mut self.query), self.only_matching);
            *self = Self {
                path: Some(path),
                prefix: self.prefix.take(),
                query: keep.0,
                only_matching: keep.1,
                ..Self::default()
            };
            self.append_prefix();
            return self.refresh();
        }
        if len == self.loaded {
            return;
        }
        let mut bytes = std::mem::take(&mut self.pending);
        let held = bytes.len();
        if file.seek(SeekFrom::Start(self.loaded)).is_err() || file.read_to_end(&mut bytes).is_err()
        {
            return;
        }
        self.error = None;
        let read = bytes.len() - held;
        self.loaded += read as u64;
        // Keep an incomplete UTF-8 character at the end for the next read.
        let valid = match std::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => bytes.len(),
        };
        self.pending = bytes.split_off(valid);
        self.append(&String::from_utf8_lossy(&bytes));
    }

    /// Adds text (whole file content in arrival order) to the view.
    pub fn append(&mut self, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        let base = self.text.len();
        if self.line_starts.is_empty() {
            self.line_starts.push(0);
        }
        // A partial last line is continued; its search result is redone below.
        if base > 0 && !self.text.ends_with('\n') && self.searched_lines == self.line_count() {
            self.searched_lines = self.searched_lines.saturating_sub(1);
            if self.matches.last() == Some(&self.searched_lines) {
                self.matches.pop();
            }
        }
        self.text.push_str(chunk);
        self.lower.push_str(&chunk.to_ascii_lowercase());
        for (i, b) in chunk.bytes().enumerate() {
            if b == b'\n' && base + i + 1 < self.text.len() {
                self.line_starts.push(base + i + 1);
            }
        }
        // A chunk ending in '\n' starts a new (still empty) line next time.
        if chunk.ends_with('\n') {
            self.line_starts.push(self.text.len());
        }
        self.line_starts.dedup();
    }

    /// Lines in the view, as the file splits them (a trailing newline ends the last line).
    pub fn line_count(&self) -> usize {
        match self.line_starts.last() {
            None => 0,
            Some(&last) if last == self.text.len() => self.line_starts.len() - 1,
            Some(_) => self.line_starts.len(),
        }
    }

    /// Line `index` without its newline.
    pub fn line(&self, index: usize) -> &str {
        let start = self.line_starts[index];
        let end = self
            .line_starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.text.len());
        self.text[start..end]
            .trim_end_matches('\n')
            .trim_end_matches('\r')
    }

    /// Every line, in order.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        (0..self.line_count()).map(|i| self.line(i))
    }

    /// The lines matching the current query (case-insensitive), searching only lines not yet
    /// searched for it. An empty query matches nothing.
    pub fn matches(&mut self) -> &[usize] {
        let query = self.query.to_ascii_lowercase();
        if query != self.matched_query {
            self.matched_query = query;
            self.matches.clear();
            self.searched_lines = 0;
        }
        let total = self.line_count();
        if self.matched_query.is_empty() || self.searched_lines >= total {
            self.searched_lines = total;
            return &self.matches;
        }
        let from = self.line_starts[self.searched_lines];
        let to = self
            .line_starts
            .get(total)
            .copied()
            .unwrap_or(self.lower.len());
        let haystack = &self.lower[from..to];
        let mut last_line = None;
        for (offset, _) in haystack.match_indices(self.matched_query.as_str()) {
            let at = from + offset;
            let line = self.line_starts.partition_point(|&s| s <= at) - 1;
            if last_line != Some(line) {
                self.matches.push(line);
                last_line = Some(line);
            }
        }
        self.searched_lines = total;
        &self.matches
    }

    /// RUN-17: the log panel — its file name and line count, the search field with its
    /// label, "Show only matching lines", the match count, and the lines (only the visible
    /// rows are laid out). Loading, empty, error and populated states each say so in text.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let Some(name) = name else {
            ui.label(ui_text::tr!("log_view.no_solver_log_yet_it_appears"));
            return;
        };
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
            return;
        }
        if self.last_refresh.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(ui_text::tr!("log_view.loading_the_solver_log"));
            });
            return;
        }
        if self.line_count() == 0 {
            ui.label(ui_text::tr!(
                "log_view.is_empty_so_far_the_solver",
                name = name
            ));
            return;
        }
        ui.label(ui_text::tr!(
            "log_view.lines",
            name = name,
            line_count = self.line_count()
        ));
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("log_view.search_the_log"));
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(log_search_field_id())
                    .desired_width(240.0),
            )
            .labelled_by(label.id);
            ui.checkbox(
                &mut self.only_matching,
                ui_text::tr!("log_view.show_only_matching_lines"),
            );
        });
        let query_empty = self.query.trim().is_empty();
        let matches = self.matches().to_vec();
        if !query_empty {
            ui.label(ui_text::tr!(
                "log_view.matching_lines",
                matches = matches.len()
            ));
        }
        let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
        let filtered = self.only_matching && !query_empty;
        let rows = if filtered {
            matches.len()
        } else {
            self.line_count()
        };
        let highlight = ui.visuals().selection.bg_fill;
        egui::ScrollArea::both()
            .id_source("solver_log_rows")
            .max_height(260.0)
            .auto_shrink([false, true])
            .show_rows(ui, row_height, rows, |ui, range| {
                for row in range {
                    let index = if filtered { matches[row] } else { row };
                    let text = egui::RichText::new(self.line(index)).monospace();
                    let hit = !query_empty && matches.binary_search(&index).is_ok();
                    if hit && !filtered {
                        ui.label(text.background_color(highlight));
                    } else {
                        ui.label(text);
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-logview-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("log.simpleFoam")
    }

    /// RUN-17.1: the in-app log equals the file on disk, line for line, also when the file
    /// grows between reads mid-line and when it is rewritten by a new run.
    #[test]
    fn test_run_17_in_app_log_equals_the_file_line_for_line() {
        let path = temp_file("equal");
        let mut view = LogView::default();
        view.set_path(Some(path.clone()));
        view.refresh();
        assert_eq!(view.line_count(), 0, "no file yet");

        let mut content = String::from("/*---*/\nTime = 1\n\nsmoothSolver:  Solving for Ux, Fi");
        std::fs::write(&path, &content).unwrap();
        view.refresh();
        content.push_str("nal residual = 1e-05\r\nTime = 2 µs\nExecutionTime = 1 s\n");
        std::fs::write(&path, &content).unwrap();
        view.refresh();
        let on_disk: Vec<&str> = content.lines().collect();
        let in_app: Vec<&str> = view.lines().collect();
        assert_eq!(in_app, on_disk);

        // A new run rewrites the file: the view starts over.
        std::fs::write(&path, "Time = 1\n").unwrap();
        view.refresh();
        assert_eq!(view.lines().collect::<Vec<_>>(), ["Time = 1"]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// RUN-17 (resumed run): the resumed solver rewrites `log.<solver>`, so the view shows the
    /// stopped run's log first, then a line saying the file follows, then the file, line for
    /// line — also after the file is rewritten again; search covers both parts.
    #[test]
    fn test_run_17_resumed_run_keeps_the_stopped_runs_lines() {
        let path = temp_file("resumed");
        let earlier: std::sync::Arc<str> = std::sync::Arc::from("Time = 1\nTime = 2\n");
        let mut view = LogView::default();
        view.set_source(Some(path.clone()), Some(std::sync::Arc::clone(&earlier)));
        std::fs::write(&path, "Time = 3\nTime = 4\n").unwrap();
        view.refresh();
        let lines: Vec<String> = view.lines().map(str::to_string).collect();
        assert_eq!(lines.len(), 5, "{lines:?}");
        assert_eq!(&lines[..2], ["Time = 1", "Time = 2"]);
        assert!(lines[2].starts_with(RESUMED_MARKER), "{lines:?}");
        assert!(lines[2].contains("log.simpleFoam"), "{lines:?}");
        assert_eq!(&lines[3..], ["Time = 3", "Time = 4"]);
        view.query = "time = ".into();
        assert_eq!(view.matches(), [0, 1, 3, 4]);

        // The same source again changes nothing; a rewritten file keeps the earlier part.
        view.set_source(Some(path.clone()), Some(earlier));
        assert_eq!(view.line_count(), 5);
        std::fs::write(&path, "Time = 3\n").unwrap();
        view.refresh();
        assert_eq!(view.line_count(), 4);
        assert_eq!(view.line(3), "Time = 3");

        // A run that was not resumed shows the file alone.
        view.set_source(Some(path.clone()), None);
        view.refresh();
        assert_eq!(view.lines().collect::<Vec<_>>(), ["Time = 3"]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// RUN-17: search is case-insensitive and finds each matching line once; the search
    /// carries on over lines appended later, including a line completed by the next read.
    #[test]
    fn test_run_17_search_and_filter() {
        let mut view = LogView::default();
        view.append("Time = 1\nGAMG: Solving for p\nsmoothSolver: Solving for Ux, Ux again\nTime = 2\nGAMG: Sol");
        view.query = "solving for".into();
        assert_eq!(view.matches(), [1, 2]);
        view.append("ving for p\n");
        assert_eq!(view.matches(), [1, 2, 4]);
        view.query = "TIME".into();
        assert_eq!(view.matches(), [0, 3]);
        view.query = String::new();
        assert!(view.matches().is_empty());
    }

    /// RUN-17.2: a search of a one-million-line log gives its results in under 500 ms.
    #[test]
    fn test_run_17_search_of_a_million_lines_is_under_500_ms() {
        let mut view = LogView::default();
        let mut text = String::with_capacity(70_000_000);
        for i in 0..1_000_000u32 {
            text.push_str(&format!(
                "smoothSolver:  Solving for Ux, Initial residual = 0.{i}, No Iterations 3\n"
            ));
        }
        text.push_str("FOAM FATAL ERROR: here\n");
        view.append(&text);
        assert_eq!(view.line_count(), 1_000_001);
        view.query = "fatal error".into();
        let started = Instant::now();
        let found = view.matches().to_vec();
        let elapsed = started.elapsed();
        assert_eq!(found, [1_000_000]);
        // An unoptimised (debug) build is several times slower than the shipped one; the
        // 500 ms budget is checked on the release build (`cargo test --release`).
        let budget = if cfg!(debug_assertions) { 5_000 } else { 500 };
        assert!(elapsed.as_millis() < budget, "search took {elapsed:?}");
    }

    /// RUN-17 / UX Baseline "Screen states" and "Forms": each state says so in text; the
    /// search field has its label.
    #[test]
    fn test_run_17_states_are_shown_in_text() {
        let ctx = egui::Context::default();
        let texts = |view: &mut LogView| {
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| view.ui(ui));
            });
            format!("{:?}", output.shapes)
        };
        let mut view = LogView::default();
        assert!(texts(&mut view).contains("No solver log yet"));
        let path = temp_file("states");
        view.set_path(Some(path.clone()));
        assert!(texts(&mut view).contains("Loading the solver log"));
        view.refresh();
        assert!(texts(&mut view).contains("is empty so far"));
        std::fs::write(&path, "Time = 1\nTime = 2\n").unwrap();
        view.refresh();
        view.query = "time = 2".into();
        let shown = texts(&mut view);
        assert!(
            shown.contains("2 lines") && shown.contains("1 matching lines"),
            "{shown}"
        );
        assert!(shown.contains("Search the log:"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
