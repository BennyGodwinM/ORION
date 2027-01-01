//! PST-12: an animation of the time-dependent results as an image sequence. Each stored time
//! step is shown in turn, the 3D view is captured once the step's data is drawn, and the capture
//! is written as `frame_0001.png`, `frame_0002.png`, … in the chosen folder, in time order, with
//! a `frames.csv` that says which time each frame shows. The run can be cancelled; the time
//! that was shown before is shown again afterwards.
//!
//! PST-12 also asks for an animation of a parameter study: `begin_study_animation` shows the
//! study's cases in turn (each case's final time, the colour field and view as they are set),
//! one frame per case in case order, with a `frames.csv` that says which case and settings each
//! frame shows. A case that cannot be shown is skipped and named in the note.

use super::*;

/// PST-12: the controls and messages.
pub const ANIMATION_EXPORT_LABEL: ui_text::Text =
    ui_text::text!("post_processing.animation.animation_export_label");
pub const ANIMATION_CANCEL_LABEL: ui_text::Text =
    ui_text::text!("post_processing.animation.animation_cancel_label");
pub const STUDY_ANIMATION_EXPORT_LABEL: ui_text::Text =
    ui_text::text!("post_processing.animation.study_animation_export_label");
pub const STUDY_ANIMATION_NEEDS_CASES: ui_text::Text =
    ui_text::text!("post_processing.animation.study_animation_needs_cases");
pub const ANIMATION_NEEDS_TIMES: ui_text::Text =
    ui_text::text!("post_processing.animation.animation_needs_times");

/// Frames that must be drawn after a time arrives before its picture is taken (the new field is
/// uploaded to the view on the frame after it loads).
const SETTLE_FRAMES: u32 = 2;

/// One case of a parameter study to show in a study animation.
#[derive(Clone, Debug, PartialEq)]
pub struct CaseStep {
    /// The case folder.
    pub dir: PathBuf,
    /// The folder's name (`case-001`).
    pub name: String,
    /// The settings label (`alpha = 4, flap = 20`).
    pub label: String,
}

/// An animation in progress.
#[derive(Debug)]
pub struct Animation {
    folder: PathBuf,
    /// What each step shows, in order (a time, or a study case's folder name), and the step
    /// being made.
    times: Vec<String>,
    frame: usize,
    /// The time shown before the animation, shown again at the end.
    original: String,
    phase: Phase,
    /// The rows of `frames.csv` so far.
    index: String,
    /// A study animation: the cases (one per step) and what came of them.
    study: Option<StudyRun>,
}

#[derive(Debug)]
struct StudyRun {
    steps: Vec<CaseStep>,
    /// Frames written so far (a skipped case makes none).
    written: usize,
    /// The cases that could not be shown.
    skipped: Vec<String>,
    /// The colour range was not fixed, so each case is coloured over its own range.
    own_ranges: bool,
}

#[derive(Debug)]
enum Phase {
    /// Waiting for `times[frame]` to be shown and drawn.
    Showing { settled: u32 },
    /// The screenshot was asked for at this time.
    Capturing(Instant),
}

impl Animation {
    /// "Animation: frame 3 of 100".
    pub fn progress_text(&self) -> String {
        ui_text::tr!(
            "post_processing.animation.animation_frame_of_time",
            times = (self.frame + 1).min(self.times.len()),
            times2 = self.times.len(),
            map_or = self.times.get(self.frame).map_or("", String::as_str)
        )
    }

    pub fn fraction(&self) -> f32 {
        self.frame as f32 / self.times.len().max(1) as f32
    }
}

/// A CSV field: quoted when it holds a comma, quote or line break.
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// The name of frame number `number` (counted from 1): sorts in frame order up to 99,999 frames.
pub fn frame_file_name(number: usize) -> String {
    format!("frame_{number:05}.png")
}

impl PostProcessing {
    /// PST-12: starts an animation of every stored time into `folder`. Refused (in the note)
    /// with fewer than two times, while a time is loading, or while another export runs.
    pub fn begin_animation(&mut self, ctx: &egui::Context, folder: PathBuf, now: Instant) {
        if self.animation.is_some() || self.pending_image.is_some() {
            return;
        }
        if self.times.len() < 2 || self.state != ScreenState::Populated {
            self.data_export_note = Some(Err(ANIMATION_NEEDS_TIMES.to_string()));
            return;
        }
        if let Err(e) = std::fs::create_dir_all(&folder) {
            self.data_export_note = Some(Err(ui_text::tr!(
                "post_processing.animation.could_not_create_the_animation_folder",
                kind = e.kind()
            )));
            return;
        }
        self.playing = false;
        let original = self.time_name.clone();
        let times = self.times.clone();
        self.animation = Some(Animation {
            folder,
            times,
            frame: 0,
            original,
            phase: Phase::Showing { settled: 0 },
            // not-ui-text: CSV header
            index: "frame,time,file\n".to_string(),
            study: None,
        });
        self.select_time(0, now);
        ctx.request_repaint();
    }

    /// PST-12: starts an animation of a parameter study into `folder`: one frame per case in
    /// `steps`. Refused (in the note) with fewer than two cases or while another export runs.
    pub fn begin_study_animation(
        &mut self,
        ctx: &egui::Context,
        folder: PathBuf,
        steps: Vec<CaseStep>,
        now: Instant,
    ) {
        if self.animation.is_some() || self.pending_image.is_some() {
            return;
        }
        if steps.len() < 2 {
            self.data_export_note = Some(Err(STUDY_ANIMATION_NEEDS_CASES.to_string()));
            return;
        }
        if let Err(e) = std::fs::create_dir_all(&folder) {
            self.data_export_note = Some(Err(ui_text::tr!(
                "post_processing.animation.could_not_create_the_animation_folder",
                kind = e.kind()
            )));
            return;
        }
        self.playing = false;
        let own_ranges = self.range_mode != ColourRangeMode::Fixed;
        let first = steps[0].clone();
        self.animation = Some(Animation {
            folder,
            times: steps.iter().map(|s| s.name.clone()).collect(),
            frame: 0,
            original: String::new(),
            phase: Phase::Showing { settled: 0 },
            // not-ui-text: CSV header
            index: "frame,case,settings,file\n".to_string(),
            study: Some(StudyRun {
                steps,
                written: 0,
                skipped: Vec::new(),
                own_ranges,
            }),
        });
        self.open(&first.dir, &first.name, RunSignal::NoRecord, now);
        ctx.request_repaint();
    }

    /// True while a study animation owns the case shown (the screen must not switch back to the
    /// project's case under it).
    pub fn study_animation_running(&self) -> bool {
        self.animation.as_ref().is_some_and(|a| a.study.is_some())
    }

    /// Shows the animation's step `animation.frame`.
    fn show_step(&mut self, animation: &Animation, now: Instant) {
        match &animation.study {
            Some(study) => {
                let step = &study.steps[animation.frame];
                self.open(&step.dir, &step.name, RunSignal::NoRecord, now);
            }
            None => self.select_time(animation.frame, now),
        }
    }

    /// PST-12: stops the animation; the frames already written stay.
    pub fn cancel_animation(&mut self, now: Instant) {
        if let Some(animation) = self.animation.take() {
            let done = animation.frame;
            self.finish_animation(animation, now);
            self.data_export_note = Some(Err(ui_text::tr!(
                "post_processing.animation.animation_cancelled_after_frames_the",
                done = done
            )));
        }
    }

    fn finish_animation(&mut self, animation: Animation, now: Instant) {
        let index = animation.folder.join("frames.csv");
        let _ = project_store::atomic_write::atomic_write(&index, animation.index.as_bytes());
        if animation.study.is_some() {
            // Let the screen decide again which case it shows (the project's).
            self.cancel_job();
            self.decided_for = None;
        } else if let Some(at) = self.times.iter().position(|t| *t == animation.original) {
            self.select_time(at, now);
        }
    }

    /// The note after a study animation: frames written, cases skipped, colour range caveat.
    fn study_note(animation: &Animation, folder: &str) -> String {
        let Some(study) = &animation.study else {
            return String::new();
        };
        let mut note = ui_text::tr!(
            "post_processing.animation.exported_frames_to",
            written = study.written,
            folder = folder
        );
        if !study.skipped.is_empty() {
            note.push_str(&ui_text::tr!(
                "post_processing.animation.skipped_no_readable_results_check_those",
                skipped = study.skipped.join(", ")
            ));
        }
        if study.own_ranges {
            note.push_str(ui_text::tr!(
                "post_processing.animation.each_frame_is_coloured_over_its"
            ));
        }
        note
    }

    fn fail_animation(&mut self, animation: Animation, now: Instant, why: String) {
        let done = animation.frame;
        self.finish_animation(animation, now);
        let note = Err(ui_text::tr!(
            "post_processing.animation.the_animation_stopped_after_frames_the",
            done = done,
            why = why
        ));
        self.data_export_note = Some(note);
        self.log_export("animation", &self.data_export_note);
    }

    /// PST-12: called every frame while Post-Processing shows. Advances the animation: shows
    /// the next time, waits for it to be drawn, asks for the screenshot, and writes the frame
    /// when it arrives.
    pub fn tick_animation(&mut self, ctx: &egui::Context, now: Instant) {
        let Some(mut animation) = self.animation.take() else {
            return;
        };
        let loading_case = animation.study.is_some() && self.job.is_some();
        if self.state != ScreenState::Populated && !loading_case && animation.study.is_none() {
            return self.fail_animation(
                animation,
                now,
                ui_text::tr!("post_processing.animation.the_case_could_not_be_shown").to_string(),
            );
        }
        let wanted = animation.times[animation.frame].clone();
        match animation.phase {
            Phase::Showing { settled } => {
                if let Some(study) = &mut animation.study {
                    if self.job.is_some() {
                        ctx.request_repaint();
                        self.animation = Some(animation);
                        return;
                    }
                    if self.state != ScreenState::Populated
                        || self.case_dir != study.steps[animation.frame].dir
                    {
                        // This case could not be shown: leave it out and go on.
                        study.skipped.push(wanted);
                        return self.next_step(ctx, animation, now);
                    }
                } else if self.job.is_none() && self.time_name != wanted {
                    // The step did not load (an unreadable time keeps the old one shown).
                    let why = ui_text::tr!(
                        "post_processing.animation.time_could_not_be_loaded",
                        wanted = wanted
                    );
                    return self.fail_animation(animation, now, why);
                }
                if self.job.is_none() {
                    if settled >= SETTLE_FRAMES {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                        animation.phase = Phase::Capturing(now);
                    } else {
                        animation.phase = Phase::Showing {
                            settled: settled + 1,
                        };
                    }
                }
                ctx.request_repaint();
            }
            Phase::Capturing(asked) => {
                let shot = ctx.input(|i| {
                    i.raw.events.iter().find_map(|e| match e {
                        egui::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                });
                match shot {
                    Some(image) => {
                        let scale = ctx.pixels_per_point();
                        let number = animation
                            .study
                            .as_ref()
                            .map_or(animation.frame, |s| s.written)
                            + 1;
                        let name = frame_file_name(number);
                        let written = self.viewport_png(&image, scale).and_then(|bytes| {
                            project_store::atomic_write::atomic_write(
                                &animation.folder.join(&name),
                                &bytes,
                            )
                            .map_err(|e| {
                                ui_text::tr!(
                                    "post_processing.animation.could_not_be_written_choose_a",
                                    name = name,
                                    kind = e.kind()
                                )
                            })
                        });
                        if let Err(why) = written {
                            return self.fail_animation(animation, now, why);
                        }
                        match &mut animation.study {
                            Some(study) => {
                                study.written += 1;
                                let label = &study.steps[animation.frame].label;
                                animation.index.push_str(&format!(
                                    "{number},{wanted},{},{name}\n",
                                    csv_field(label)
                                ));
                            }
                            None => animation
                                .index
                                .push_str(&format!("{number},{wanted},{name}\n")),
                        }
                        return self.next_step(ctx, animation, now);
                    }
                    None if now.duration_since(asked) >= IMAGE_CAPTURE_TIMEOUT => {
                        return self.fail_animation(
                            animation,
                            now,
                            IMAGE_CAPTURE_FAILED.to_string(),
                        );
                    }
                    None => ctx.request_repaint_after(Duration::from_millis(100)),
                }
            }
        }
        self.animation = Some(animation);
    }

    /// Moves to the next step of `animation`, or finishes it with its note.
    fn next_step(&mut self, ctx: &egui::Context, mut animation: Animation, now: Instant) {
        animation.frame += 1;
        if animation.frame >= animation.times.len() {
            let count = animation
                .study
                .as_ref()
                .map_or(animation.frame, |s| s.written);
            let folder_name = Self::export_name(&animation.folder);
            let note = if animation.study.is_some() {
                if count == 0 {
                    Err(ui_text::tr!(
                        "post_processing.animation.the_study_animation_made_no_frames"
                    )
                    .to_string())
                } else {
                    Ok(Self::study_note(&animation, &folder_name))
                }
            } else {
                Ok(ui_text::tr!(
                    "post_processing.animation.exported_frames_to_2",
                    count = count,
                    folder_name = folder_name
                ))
            };
            self.finish_animation(animation, now);
            self.data_export_note = Some(note);
            self.log_export("animation", &self.data_export_note);
            return;
        }
        animation.phase = Phase::Showing { settled: 0 };
        self.show_step(&animation, now);
        self.animation = Some(animation);
        ctx.request_repaint();
    }

    /// PST-12: the progress bar and Cancel while an animation runs.
    pub fn render_animation_progress(&mut self, ui: &mut egui::Ui, now: Instant) {
        let Some(animation) = &self.animation else {
            return;
        };
        let (text, fraction) = (animation.progress_text(), animation.fraction());
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(320.0)
                    .text(text),
            );
            cancel = ui
                .button(ANIMATION_CANCEL_LABEL)
                .on_hover_text(ui_text::tr!(
                    "post_processing.animation.stop_the_animation_export"
                ))
                .clicked();
        });
        if cancel {
            self.cancel_animation(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PST-12: a 100-frame animation's file names sort in frame order (a file browser, or an
    /// encoder reading `frame_%05d.png`, sees them in the right order).
    #[test]
    fn frame_names_for_a_hundred_frames_sort_in_order() {
        let names: Vec<String> = (1..=100).map(frame_file_name).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        assert_eq!(names[0], "frame_00001.png");
        assert_eq!(names[99], "frame_00100.png");
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(unique.len(), 100);
    }
}
