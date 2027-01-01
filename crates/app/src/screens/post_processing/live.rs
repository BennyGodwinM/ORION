//! MON-13: the live field view on Run & Monitoring. A second `PostProcessing` follows the
//! running case: it polls the time directories (at most once a second), loads a newer one in the
//! background once its files have stopped changing, and keeps the user's colour field, range and
//! cut plane across the change. A time the solver is still writing never replaces the view that
//! is up: the previous time stays and a quiet note says so.

use super::*;

/// How often the case folder is looked at for a newer time directory. Between polls a frame does
/// no file I/O.
pub const LIVE_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// The "Follow latest time" checkbox.
pub const FOLLOW_LABEL: ui_text::Text = ui_text::text!("post_processing.live.follow_label");

/// A time directory's files with their sizes and modification times; two polls that read the same
/// value mean the solver has stopped writing it.
type Fingerprint = Vec<(String, u64, Option<std::time::SystemTime>)>;

fn fingerprint(case_dir: &Path, time: &str) -> Option<Fingerprint> {
    let mut files: Fingerprint = std::fs::read_dir(case_dir.join(time))
        .ok()?
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            meta.is_file().then(|| {
                (
                    e.file_name().to_string_lossy().to_string(),
                    meta.len(),
                    meta.modified().ok(),
                )
            })
        })
        .collect();
    files.sort();
    Some(files)
}

pub struct LiveFieldView {
    /// The field view's state: loaded case, colour settings, cut plane.
    pub screen: PostProcessing,
    /// The viewport the live view draws into (its own, apart from Post-Processing's).
    pub viewport: MeshViewport,
    /// Show each newly written time as it appears (default on).
    pub follow: bool,
    /// The quiet note shown while the newest time cannot be read yet.
    pub note: Option<String>,
    /// The latest time directory seen on disk.
    pub latest: Option<String>,
    case_dir: PathBuf,
    last_poll: Option<Instant>,
    /// The case has been opened (the first time directory loaded or being loaded).
    opened: bool,
    /// A time and its fingerprint seen on one poll, waiting for a second identical one.
    candidate: Option<(String, Fingerprint)>,
    /// The time and fingerprint being loaded now.
    attempt: Option<(String, Fingerprint)>,
    /// A load of this time and fingerprint failed; it is tried again once the files change.
    failed: Option<(String, Fingerprint)>,
}

impl Default for LiveFieldView {
    fn default() -> Self {
        Self {
            screen: PostProcessing::default(),
            viewport: MeshViewport::new(),
            follow: true,
            note: None,
            latest: None,
            case_dir: PathBuf::new(),
            last_poll: None,
            opened: false,
            candidate: None,
            attempt: None,
            failed: None,
        }
    }
}

impl LiveFieldView {
    fn reset_for(&mut self, case_dir: &Path) {
        let loader = Arc::clone(&self.screen.loader);
        let low_quality = self.screen.low_quality;
        self.screen.cancel_job();
        self.screen = PostProcessing::default();
        self.screen.loader = loader;
        self.screen.low_quality = low_quality;
        self.screen.keep_view_on_error = true;
        self.case_dir = case_dir.to_path_buf();
        self.last_poll = None;
        self.opened = false;
        self.candidate = None;
        self.attempt = None;
        self.failed = None;
        self.latest = None;
        self.note = None;
    }

    /// The time the screen shows, once a load has succeeded.
    pub fn shown_time(&self) -> Option<&str> {
        (self.screen.state == ScreenState::Populated).then_some(self.screen.time_name.as_str())
    }

    /// "Showing time T (latest written: L)".
    pub fn time_line(&self) -> Option<String> {
        let shown = self.shown_time()?;
        let latest = self.latest.as_deref().unwrap_or(shown);
        Some(ui_text::tr!(
            "post_processing.live.showing_time_latest_written",
            shown = shown,
            latest = latest
        ))
    }

    /// Called every frame the live view is on screen: applies a finished load, then — at most
    /// once per `LIVE_POLL_INTERVAL` — looks for a newer time directory.
    pub fn tick(&mut self, case_dir: &Path, case_name: &str, now: Instant) {
        if self.case_dir != case_dir {
            self.reset_for(case_dir);
        }
        self.screen.keep_view_on_error = true;
        self.screen.poll();
        self.settle_attempt();
        if self
            .last_poll
            .is_some_and(|at| now.saturating_duration_since(at) < LIVE_POLL_INTERVAL)
        {
            return;
        }
        self.last_poll = Some(now);

        let times = case_loader::result_times(case_dir);
        self.latest = times.last().cloned();
        if self.opened && !times.contains(&self.screen.time_name) {
            // The shown time is gone (a new run cleared the results): start again.
            self.opened = false;
            self.screen.state = ScreenState::Empty;
        }
        if self.screen.state == ScreenState::Populated {
            self.screen.times = times.clone();
        }
        let Some(latest) = times.last().cloned() else {
            return;
        };
        if self.screen.job.is_some() {
            return;
        }
        let target = if self.follow || !self.opened {
            latest
        } else {
            return;
        };
        if self.opened && target == self.screen.time_name {
            self.candidate = None;
            return;
        }
        let Some(fp) = fingerprint(case_dir, &target) else {
            return;
        };
        let key = (target.clone(), fp);
        if self.candidate.as_ref() != Some(&key) {
            self.candidate = Some(key);
            return;
        }
        if self.failed.as_ref() == Some(&key) {
            return;
        }
        // Two polls saw the same files: the write has finished.
        self.attempt = Some(key);
        if self.opened {
            if let Some(index) = times.iter().position(|t| *t == target) {
                self.screen.times = times;
                self.screen.select_time(index, now);
            }
        } else {
            self.screen
                .open(case_dir, case_name, RunSignal::NoRecord, now);
            self.opened = true;
        }
    }

    /// Notes how the load started by `tick` ended.
    fn settle_attempt(&mut self) {
        let Some((time, _)) = &self.attempt else {
            return;
        };
        if self.screen.job.is_some() {
            return;
        }
        let shown =
            (self.screen.state == ScreenState::Populated).then(|| self.screen.time_name.clone());
        if shown.as_deref() == Some(time.as_str()) {
            self.attempt = None;
            self.failed = None;
            self.note = None;
            return;
        }
        let step_failed = std::mem::take(&mut self.screen.step_failed);
        let open_failed = self.screen.state == ScreenState::Error;
        if !(step_failed || open_failed) {
            return;
        }
        let (time, fp) = self.attempt.take().expect("checked above");
        self.note = Some(match &shown {
            Some(shown) => ui_text::tr!(
                "post_processing.live.time_is_still_being_written_showing",
                time = time,
                shown = shown
            ),
            None => ui_text::tr!(
                "post_processing.live.time_is_still_being_written_no",
                time = time
            ),
        });
        self.failed = Some((time, fp));
        if open_failed {
            // Nothing was ever shown: go back to waiting and open again on the next change.
            self.screen.error = None;
            self.screen.state = ScreenState::Empty;
            self.opened = false;
        }
    }

    /// Draws the live view's contents (inside its folded section).
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        render_state: Option<&egui_wgpu::RenderState>,
        now: Instant,
    ) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.follow, FOLLOW_LABEL)
                .on_hover_text(ui_text::tr!(
                    "post_processing.live.show_each_new_time_as_the"
                ));
        });
        match (self.screen.state, self.time_line()) {
            (ScreenState::Populated, Some(line)) => {
                ui.label(line);
            }
            (ScreenState::Loading, _) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(ui_text::tr!(
                        "post_processing.live.loading_the_first_result_time"
                    ));
                });
            }
            _ => {
                ui.label(ui_text::tr!(
                    "post_processing.live.waiting_for_the_solver_to_write"
                ));
            }
        }
        if let Some(note) = &self.note {
            ui.label(note);
        }
        if self.screen.state != ScreenState::Populated {
            return;
        }
        if let Some(time) = self.screen.loading_time() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(ui_text::tr!(
                    "post_processing.live.loading_time",
                    time = time
                ));
            });
        }
        if !self.follow {
            self.screen.tick_playback(now);
            self.screen.render_time_controls(ui, now);
        }
        // MON-20: low quality keeps the view light for a big case while the solver runs.
        let mut low = self.screen.low_quality;
        if ui
            .checkbox(&mut low, LOW_QUALITY_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.live.draw_less_detail_so_the_live"
            ))
            .changed()
        {
            self.screen.set_low_quality(low);
        }
        if let Some(line) = self.screen.low_quality_line() {
            ui.label(line);
        }
        if let Some((mesh, colors)) = self.screen.take_mesh_update() {
            self.viewport.set_colored_mesh(&mesh, &colors);
            self.viewport.set_outlines(self.screen.view_outlines());
        }
        self.screen
            .render_field_view(ui, &mut self.viewport, render_state);
    }
}
