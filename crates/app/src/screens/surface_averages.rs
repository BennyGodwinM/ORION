//! MON-06: the Surface averages section on Run & Monitoring: the `surfaceFieldValue` output of
//! the case (the area averages of p and U on the Inlet and Outlet patches that Case Setup asks
//! for, or any such function object the user wrote) plotted against time or iteration. The
//! output is re-read at most once a second while the run is going.

use crate::widgets::a11y::ShowNamed;
use post_processing::surface_values::{read_surface_values, surface_value_sets, SurfaceHistory};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SURFACE_AVERAGES_HEADING: ui_text::Text =
    ui_text::text!("surface_averages.surface_averages_heading");
pub const SURFACE_AVERAGES_NONE_TEXT: ui_text::Text =
    ui_text::text!("surface_averages.surface_averages_none_text");
/// How often the output is read again during a run.
pub const SURFACE_REFRESH: Duration = Duration::from_secs(1);

/// Which field the plot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceField {
    Pressure,
    Velocity,
}

impl SurfaceField {
    fn name(self) -> &'static str {
        match self {
            Self::Pressure => "p",
            Self::Velocity => "U",
        }
    }
}

/// One drawn line: its legend name and its `[time, value]` points.
type Line = (String, Vec<[f64; 2]>);

struct Read {
    case_dir: PathBuf,
    at: Instant,
    /// One result per output folder, in name order.
    sets: Vec<Result<SurfaceHistory, String>>,
    /// MON-09: the lines as drawn (finite points, thinned to `MAX_PLOTTED_POINTS`) for each
    /// field, built the first time the field is shown from this read and kept until the next
    /// read, so a frame does not copy and thin the whole history again.
    plotted: [Option<Vec<Line>>; 2],
}

impl Read {
    fn series(&self, field: SurfaceField) -> Vec<(String, Vec<[f64; 2]>)> {
        let name = field.name();
        let mut out = Vec::new();
        for history in self.sets.iter().flatten() {
            for column in history.columns.iter().filter(|c| c.field == name) {
                let points = history
                    .times
                    .iter()
                    .zip(column.signal())
                    .map(|(t, v)| [*t, v])
                    .collect();
                out.push((
                    format!("{} {} {}", history.name, column.operation, column.label()),
                    points,
                ));
            }
        }
        out
    }

    fn plotted(&mut self, field: SurfaceField) -> &[Line] {
        let slot = field as usize;
        if self.plotted[slot].is_none() {
            let lines = self
                .series(field)
                .into_iter()
                .map(|(name, points)| {
                    let finite: Vec<[f64; 2]> =
                        points.into_iter().filter(|p| p[1].is_finite()).collect();
                    (
                        name,
                        crate::screens::plot_series::decimate(
                            &finite,
                            crate::screens::plot_series::MAX_PLOTTED_POINTS,
                        ),
                    )
                })
                .collect();
            self.plotted[slot] = Some(lines);
        }
        self.plotted[slot].as_deref().unwrap_or(&[])
    }
}

pub struct SurfaceAverages {
    field: SurfaceField,
    cache: Option<Read>,
    /// How many times the output has been read from disk (shown by the tests).
    reads: usize,
}

impl Default for SurfaceAverages {
    fn default() -> Self {
        Self {
            field: SurfaceField::Pressure,
            cache: None,
            reads: 0,
        }
    }
}

impl SurfaceAverages {
    /// Reads the output again when the cached read is too old (or is for another case).
    fn refresh(&mut self, case_dir: &Path, running: bool) {
        let max_age = if running {
            SURFACE_REFRESH
        } else {
            Duration::from_secs(30)
        };
        let fresh = self
            .cache
            .as_ref()
            .is_some_and(|c| c.case_dir == case_dir && c.at.elapsed() < max_age);
        if !fresh {
            self.reads += 1;
            self.cache = Some(Read {
                case_dir: case_dir.to_path_buf(),
                at: Instant::now(),
                sets: surface_value_sets(case_dir)
                    .iter()
                    .map(|set| read_surface_values(set))
                    .collect(),
                plotted: [None, None],
            });
        }
    }

    /// Every series of the shown field: `(legend name, [time, value] points)`.
    pub fn series(&mut self, case_dir: &Path) -> Vec<(String, Vec<[f64; 2]>)> {
        self.refresh(case_dir, false);
        self.cache
            .as_ref()
            .map_or_else(Vec::new, |c| c.series(self.field))
    }

    /// The section: the heading, the field choice, the plot (or why there is none).
    pub fn render(&mut self, ui: &mut egui::Ui, case_dir: &Path, running: bool) {
        ui.label(SURFACE_AVERAGES_HEADING);
        self.refresh(case_dir, running);
        let Some(read) = self.cache.as_ref() else {
            return;
        };
        if read.sets.is_empty() {
            ui.label(SURFACE_AVERAGES_NONE_TEXT);
            return;
        }
        for problem in read.sets.iter().filter_map(|s| s.as_ref().err()) {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.field, SurfaceField::Pressure, "p")
                .on_hover_text(ui_text::tr!("surface_averages.average_the_pressure"));
            ui.radio_value(
                &mut self.field,
                SurfaceField::Velocity,
                ui_text::tr!("surface_averages.u_magnitude"),
            )
            .on_hover_text(ui_text::tr!("surface_averages.average_the_speed"));
        });
        let shown = self.field;
        let lines = self
            .cache
            .as_mut()
            .map_or(&[][..], |read| read.plotted(shown));
        if lines.is_empty() {
            ui.label(ui_text::tr!(
                "surface_averages.no_values_in_the_surface_output",
                shown = shown.name()
            ));
        } else {
            egui_plot::Plot::new("surface_average_plot")
                .height(160.0)
                .x_grid_spacer(crate::screens::plot_series::whole_number_marks)
                .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                    ui,
                    ui_text::tr!("surface_averages.iteration"),
                )])
                .y_axis_label(match shown {
                    SurfaceField::Pressure => "p",
                    SurfaceField::Velocity => "|U|",
                })
                .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
                .show_named(
                    ui,
                    ui_text::tr!("surface_averages.surface_average_plot"),
                    |plot_ui| {
                        for (name, points) in lines {
                            plot_ui.line(
                                egui_plot::Line::new(egui_plot::PlotPoints::from(points.clone()))
                                    .name(name),
                            );
                        }
                    },
                );
        }
        if running {
            ui.ctx().request_repaint_after(SURFACE_REFRESH);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MON-09: a long surface-average history is read once and thinned once, not on every
    /// frame: 120 frames over 50,000 rows read the output one time and draw at most
    /// `MAX_PLOTTED_POINTS` per line.
    #[test]
    fn test_mon09_surface_averages_are_read_and_thinned_once_for_many_frames() {
        let dir = std::env::temp_dir().join(format!("orion-surface-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let set = dir.join("postProcessing/surfaceAverage_outlet/0");
        std::fs::create_dir_all(&set).unwrap();
        let mut text = String::from(
            "# Region type : patch outlet\n# Faces       : 57\n# Time        \tareaAverage(p)\t\
             areaAverage(U)\n",
        );
        for i in 1..=50_000 {
            text.push_str(&format!("{i} \t{}\t({} 0 0)\n", (i as f64).sin(), i % 7));
        }
        std::fs::write(set.join("surfaceFieldValue.dat"), text).unwrap();

        let mut averages = SurfaceAverages::default();
        let ctx = egui::Context::default();
        let started = Instant::now();
        for _ in 0..120 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| averages.render(ui, &dir, false));
            });
        }
        let per_frame = started.elapsed() / 120;
        eprintln!("surface averages: {per_frame:?} per frame over 50,000 rows");
        assert_eq!(averages.reads, 1, "the output is read once for 120 frames");
        let read = averages.cache.as_mut().unwrap();
        let lines = read.plotted(SurfaceField::Pressure);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].1.len() <= crate::screens::plot_series::MAX_PLOTTED_POINTS);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
