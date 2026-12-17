//! MON-06: the Surface averages section on Run & Monitoring: the `surfaceFieldValue` output of
//! the case (the area averages of p and U on the Inlet and Outlet patches that Case Setup asks
//! for, or any such function object the user wrote) plotted against time or iteration. The
//! output is re-read at most once a second while the run is going.

use post_processing::surface_values::{read_surface_values, surface_value_sets, SurfaceHistory};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const SURFACE_AVERAGES_HEADING: &str = "Surface averages";
pub const SURFACE_AVERAGES_NONE_TEXT: &str =
    "No surface averages yet. Pick Surface averages in Case Setup, then run the case.";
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

struct Read {
    case_dir: PathBuf,
    at: Instant,
    /// One result per output folder, in name order.
    sets: Vec<Result<SurfaceHistory, String>>,
}

pub struct SurfaceAverages {
    field: SurfaceField,
    cache: Option<Read>,
}

impl Default for SurfaceAverages {
    fn default() -> Self {
        Self {
            field: SurfaceField::Pressure,
            cache: None,
        }
    }
}

impl SurfaceAverages {
    fn sets(&mut self, case_dir: &Path, running: bool) -> &[Result<SurfaceHistory, String>] {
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
            self.cache = Some(Read {
                case_dir: case_dir.to_path_buf(),
                at: Instant::now(),
                sets: surface_value_sets(case_dir)
                    .iter()
                    .map(|set| read_surface_values(set))
                    .collect(),
            });
        }
        self.cache.as_ref().map_or(&[], |c| c.sets.as_slice())
    }

    /// Every series of the shown field: `(legend name, [time, value] points)`.
    pub fn series(&mut self, case_dir: &Path) -> Vec<(String, Vec<[f64; 2]>)> {
        let field = self.field.name();
        let mut out = Vec::new();
        for history in self.sets(case_dir, false).iter().flatten() {
            for column in history.columns.iter().filter(|c| c.field == field) {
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

    /// The section: the heading, the field choice, the plot (or why there is none).
    pub fn render(&mut self, ui: &mut egui::Ui, case_dir: &Path, running: bool) {
        ui.separator();
        ui.label(SURFACE_AVERAGES_HEADING);
        let shown: Vec<Result<SurfaceHistory, String>> = self.sets(case_dir, running).to_vec();
        if shown.is_empty() {
            ui.label(SURFACE_AVERAGES_NONE_TEXT);
            return;
        }
        for problem in shown.iter().filter_map(|s| s.as_ref().err()) {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.field, SurfaceField::Pressure, "p");
            ui.radio_value(&mut self.field, SurfaceField::Velocity, "U (magnitude)");
        });
        let series = self.series(case_dir);
        if series.is_empty() {
            ui.label(format!(
                "No {} values in the surface output yet.",
                self.field.name()
            ));
        } else {
            egui_plot::Plot::new("surface_average_plot")
                .height(160.0)
                .x_axis_label("Iteration")
                .y_axis_label(match self.field {
                    SurfaceField::Pressure => "p",
                    SurfaceField::Velocity => "|U|",
                })
                .show(ui, |plot_ui| {
                    for (name, points) in series {
                        let points = crate::screens::plot_series::decimate(
                            &points
                                .into_iter()
                                .filter(|p| p[1].is_finite())
                                .collect::<Vec<_>>(),
                            crate::screens::plot_series::MAX_PLOTTED_POINTS,
                        );
                        plot_ui.line(
                            egui_plot::Line::new(egui_plot::PlotPoints::from(points)).name(name),
                        );
                    }
                });
        }
        if running {
            ui.ctx().request_repaint_after(SURFACE_REFRESH);
        }
    }
}
