//! PST-12: an animation of the time-dependent results as an image sequence. Each stored time
//! step is shown in turn, the 3D view is captured once the step's data is drawn, and the capture
//! is written as `frame_0001.png`, `frame_0002.png`, … in the chosen folder, in time order, with
//! a `frames.csv` that says which time each frame shows. The run can be cancelled; the time
//! that was shown before is shown again afterwards.

use super::*;

/// PST-12: the controls and messages.
pub const ANIMATION_EXPORT_LABEL: &str = "Export animation (PNG sequence)…";
pub const ANIMATION_CANCEL_LABEL: &str = "Cancel animation";
pub const ANIMATION_NEEDS_TIMES: &str = "An animation needs at least two stored times. Run the case until it has written more than one time, then export again.";

/// Frames that must be drawn after a time arrives before its picture is taken (the new field is
/// uploaded to the view on the frame after it loads).
const SETTLE_FRAMES: u32 = 2;

/// An animation in progress.
#[derive(Debug)]
pub struct Animation {
    folder: PathBuf,
    /// The times to show, in order, and the frame being made.
    times: Vec<String>,
    frame: usize,
    /// The time shown before the animation, shown again at the end.
    original: String,
    phase: Phase,
    /// The rows of `frames.csv` so far.
    index: String,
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
        format!(
            "Animation: frame {} of {} (time {})",
            (self.frame + 1).min(self.times.len()),
            self.times.len(),
            self.times.get(self.frame).map_or("", String::as_str)
        )
    }

    pub fn fraction(&self) -> f32 {
        self.frame as f32 / self.times.len().max(1) as f32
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
            self.data_export_note = Some(Err(format!(
                "Could not create the animation folder ({}). Choose a folder you can write to, \
                 then export again.",
                e.kind()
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
            index: "frame,time,file\n".to_string(),
        });
        self.select_time(0, now);
        ctx.request_repaint();
    }

    /// PST-12: stops the animation; the frames already written stay.
    pub fn cancel_animation(&mut self, now: Instant) {
        if let Some(animation) = self.animation.take() {
            let done = animation.frame;
            self.finish_animation(animation, now);
            self.data_export_note = Some(Err(format!(
                "Animation cancelled after {done} frames. The frames already written are in the \
                 folder; export again to make the whole animation."
            )));
        }
    }

    fn finish_animation(&mut self, animation: Animation, now: Instant) {
        let index = animation.folder.join("frames.csv");
        let _ = project_store::atomic_write::atomic_write(&index, animation.index.as_bytes());
        if let Some(at) = self.times.iter().position(|t| *t == animation.original) {
            self.select_time(at, now);
        }
    }

    fn fail_animation(&mut self, animation: Animation, now: Instant, why: String) {
        let done = animation.frame;
        self.finish_animation(animation, now);
        let note = Err(format!(
            "The animation stopped after {done} frames: {why} The frames already written are \
             in the folder."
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
        if self.state != ScreenState::Populated {
            return self.fail_animation(
                animation,
                now,
                "the case could not be shown any more.".to_string(),
            );
        }
        let wanted = animation.times[animation.frame].clone();
        match animation.phase {
            Phase::Showing { settled } => {
                if self.job.is_none() && self.time_name != wanted {
                    // The step did not load (an unreadable time keeps the old one shown).
                    let why = format!("time {wanted} could not be loaded.");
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
                        let number = animation.frame + 1;
                        let name = frame_file_name(number);
                        let written = self.viewport_png(&image, scale).and_then(|bytes| {
                            project_store::atomic_write::atomic_write(
                                &animation.folder.join(&name),
                                &bytes,
                            )
                            .map_err(|e| {
                                format!(
                                    "{name} could not be written ({}). Choose a folder you \
                                         can write to, then export again.",
                                    e.kind()
                                )
                            })
                        });
                        if let Err(why) = written {
                            return self.fail_animation(animation, now, why);
                        }
                        animation
                            .index
                            .push_str(&format!("{number},{wanted},{name}\n"));
                        animation.frame += 1;
                        if animation.frame >= animation.times.len() {
                            let count = animation.frame;
                            let folder = animation.folder.clone();
                            self.finish_animation(animation, now);
                            let folder_name = Self::export_name(&folder);
                            self.data_export_note =
                                Some(Ok(format!("Exported {count} frames to {folder_name}.")));
                            self.log_export("animation", &self.data_export_note);
                            return;
                        }
                        let next = animation.frame;
                        animation.phase = Phase::Showing { settled: 0 };
                        self.animation = Some(animation);
                        self.select_time(next, now);
                        ctx.request_repaint();
                        return;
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
            cancel = ui.button(ANIMATION_CANCEL_LABEL).clicked();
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
