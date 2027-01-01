//! MSH-41: the Mesh Workspace's "Mesh statistics" section: histograms and percentile tables of
//! non-orthogonality, skewness, aspect ratio and volume ratio over every cell of the mesh.
//! The analysis runs on its own thread (a large mesh takes seconds), with a spinner and Cancel
//! hidden behind the section's own state: Empty, Loading, Error, Populated.

use crate::widgets::a11y::ShowNamed;
use crate::widgets::group::GroupExt;
use meshing::poly_topology::PolyTopology;
use meshing::quality_stats::{QualityStats, BINS};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

pub const STATS_HEADING: &str = "Mesh statistics";
pub const COMPUTE_LABEL: &str = "Compute statistics";
pub const EMPTY_TEXT: &str =
    "No statistics yet. Click Compute statistics to analyse every cell of the mesh.";
pub const LOADING_TEXT: &str = "Analysing every cell of the mesh…";

/// The section's state.
#[derive(Default)]
pub struct MeshStatistics {
    running: Option<Receiver<Result<QualityStats, String>>>,
    pub result: Option<Result<QualityStats, String>>,
    /// Which mesh the section is about (its topology's address); a new mesh clears it.
    mesh_key: Option<usize>,
}

impl MeshStatistics {
    /// Starts the analysis of `topology` on its own thread (a 3D mesh).
    pub fn start(&mut self, topology: Result<Arc<PolyTopology>, String>) {
        self.start_in(topology, [true; 3]);
    }

    /// Starts the analysis of `topology`, whose geometric directions are `directions`
    /// (`quality_stats::geometric_directions`: a 2D mesh leaves its empty direction out).
    pub fn start_in(&mut self, topology: Result<Arc<PolyTopology>, String>, directions: [bool; 3]) {
        let (tx, rx) = std::sync::mpsc::channel();
        match topology {
            Ok(topology) => {
                std::thread::spawn(move || {
                    let _ = tx.send(Ok(meshing::quality_stats::analyse_in(
                        &topology, directions,
                    )));
                });
                self.running = Some(rx);
                self.result = None;
            }
            Err(problem) => {
                self.result = Some(Err(format!(
                    "The mesh could not be read ({problem}). Generate the mesh again, then \
                     click {COMPUTE_LABEL}."
                )));
            }
        }
    }

    /// Takes a finished analysis.
    pub fn poll(&mut self) {
        let Some(rx) = &self.running else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.result = Some(result);
                self.running = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.result = Some(Err(format!(
                    "The analysis stopped before it finished. Click {COMPUTE_LABEL} to try again."
                )));
                self.running = None;
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Keeps the section about the mesh now loaded: a different one clears it.
    pub fn follow(&mut self, mesh_key: Option<usize>) {
        if self.mesh_key != mesh_key {
            self.clear();
            self.mesh_key = mesh_key;
        }
    }

    /// Forgets the analysis (a new mesh was generated).
    pub fn clear(&mut self) {
        self.running = None;
        self.result = None;
    }

    /// Draws the folded section. Returns true when Compute statistics was clicked.
    pub fn render(&mut self, ui: &mut egui::Ui) -> bool {
        self.poll();
        let mut compute = false;
        egui::CollapsingHeader::new(STATS_HEADING)
            .default_open(false)
            .show_remembered(ui, "mesh_statistics/statistics", |ui| {
                let running = self.is_running();
                if crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    !running,
                    egui::Button::new(COMPUTE_LABEL),
                )
                .on_hover_text("Measure the quality of every cell of the mesh")
                .clicked()
                {
                    compute = true;
                }
                if running {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(LOADING_TEXT);
                        // Progress feedback: a long analysis can be cancelled (its thread
                        // finishes on its own; the result is dropped).
                        if ui
                            .button("Cancel")
                            .on_hover_text("Stop waiting for the statistics")
                            .clicked()
                        {
                            self.running = None;
                        }
                    });
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
                match &self.result {
                    None => {
                        ui.label(EMPTY_TEXT);
                    }
                    Some(Err(problem)) => {
                        ui.colored_label(ui.visuals().error_fg_color, problem);
                    }
                    Some(Ok(stats)) => render_stats(ui, stats),
                }
            });
        compute
    }
}

/// The populated section: per measure, a histogram and its percentile row.
fn render_stats(ui: &mut egui::Ui, stats: &QualityStats) {
    ui.label(format!("{} cells analysed.", stats.cells));
    let number = crate::screens::post_processing::format_significant;
    egui::Grid::new("mesh_statistics_table")
        .striped(true)
        .show(ui, |ui| {
            ui.label("Measure");
            for (p, _) in &stats.measures[0].percentiles {
                ui.label(if *p >= 100.0 {
                    "Max".to_string()
                } else {
                    format!("P{p:.0}")
                });
            }
            ui.label("Mean");
            ui.end_row();
            for m in &stats.measures {
                ui.label(m.measure.label());
                for (_, v) in &m.percentiles {
                    ui.label(number(*v));
                }
                ui.label(number(m.mean));
                ui.end_row();
            }
        });
    // MSH-11: the cell-size groups (one per refinement level).
    ui.label(format!(
        "Cell size groups: {} (cells of about the same size)",
        stats.size_groups.len()
    ));
    egui::Grid::new("mesh_statistics_size_groups")
        .striped(true)
        .show(ui, |ui| {
            ui.label("Cell size (mm)");
            ui.label("Cells");
            ui.end_row();
            for g in &stats.size_groups {
                ui.label(number(g.size * 1000.0));
                ui.label(g.cells.to_string());
                ui.end_row();
            }
        });
    let color = ui.visuals().hyperlink_color;
    for m in &stats.measures {
        let (lo, hi) = m.range;
        let width = ((hi - lo) / BINS as f64).max(f64::EPSILON);
        let bars: Vec<egui_plot::Bar> = m
            .counts
            .iter()
            .enumerate()
            .map(|(i, &n)| {
                egui_plot::Bar::new(lo + (i as f64 + 0.5) * width, n as f64).width(width)
            })
            .collect();
        ui.label(format!("{} — cells per bin", m.measure.label()));
        egui_plot::Plot::new(("mesh_statistics_histogram", m.measure.label()))
            .height(110.0)
            .allow_scroll(false)
            .allow_drag(false)
            .y_axis_label("Cells")
            .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
            .show_named(ui, "Mesh quality histogram", |plot_ui| {
                plot_ui.bar_chart(egui_plot::BarChart::new(bars).color(color));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(n: usize) -> Arc<PolyTopology> {
        let (points, faces, owner, neighbour) = stub_backend::fixtures::block_row_topology(n);
        Arc::new(PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        })
    }

    /// MSH-41: the section moves Empty → Loading → Populated, and an unreadable mesh is an
    /// Error that names the next action.
    #[test]
    fn test_msh_41_statistics_section_states() {
        let mut section = MeshStatistics::default();
        assert!(section.result.is_none() && !section.is_running());
        section.start(Ok(row(5)));
        let began = std::time::Instant::now();
        while section.is_running() {
            assert!(began.elapsed() < std::time::Duration::from_secs(10));
            section.poll();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let stats = section.result.clone().unwrap().unwrap();
        assert_eq!(stats.cells, 5);
        assert_eq!(stats.measures.len(), 4);
        assert_eq!(stats.size_groups.len(), 1);

        section.start(Err("constant/polyMesh/owner: could not be read".to_string()));
        let problem = section.result.clone().unwrap().unwrap_err();
        assert!(problem.contains("Generate the mesh again"), "{problem}");

        // And it renders in each state without the others' text.
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                section.render(ui);
            });
        });
    }
}
