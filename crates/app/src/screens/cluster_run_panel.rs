//! RUN-14: the "Cluster run" section of the Run settings. The case goes to a Slurm or PBS
//! cluster over SSH, the job and its solver log are followed, the residuals are drawn as they
//! arrive and the case is copied back when the job ends. The work is `app::cluster_cli::run`
//! on its own thread; this panel only gathers the values, shows the progress and offers Cancel.

use crate::cluster_cli;
use crate::screens::plot_series::ResidualSeries;
use crate::widgets::a11y::ShowNamed;
use crate::widgets::tool_button::{self, Icon};
use run_control::cluster::JobSpec;
use run_control::residual::ResidualSample;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

pub const START_LABEL: ui_text::Text = ui_text::text!("cluster_run_panel.start_label");
pub const CANCEL_LABEL: ui_text::Text = ui_text::text!("cluster_run_panel.cancel_label");
/// The hover text of a job setting while its run is going.
const LOCKED_WHILE_RUNNING: ui_text::Text =
    ui_text::text!("cluster_run_panel.locked_while_running");
const EMPTY_TEXT: ui_text::Text = ui_text::text!("cluster_run_panel.empty_text");

enum Message {
    Info(String),
    Residual(String),
    Done(Result<String, String>),
}

/// What the section shows.
#[derive(Clone, Debug, PartialEq)]
pub enum ClusterState {
    /// Nothing has been sent to a cluster in this session.
    Empty,
    /// A run is in progress; the last progress line is shown.
    Running,
    /// The last run ended: the result line, or the problem and what to do.
    Finished(Result<String, String>),
}

pub struct ClusterRunPanel {
    pub folder: String,
    pub scheduler: String,
    pub ranks: String,
    pub wall_time: String,
    pub bashrc: String,
    /// Seconds between looks at the cluster.
    pub poll_seconds: u64,
    /// Why the last start was refused, next to the fields.
    pub problem: Option<String>,
    pub state: ClusterState,
    /// Progress lines of the run, newest last.
    pub progress: Vec<String>,
    pub series: ResidualSeries,
    samples: Vec<ResidualSample>,
    rx: Option<Receiver<Message>>,
    cancel: Arc<AtomicBool>,
    cancelling: bool,
}

impl Default for ClusterRunPanel {
    fn default() -> Self {
        ClusterRunPanel {
            folder: String::new(),
            scheduler: "slurm".into(),
            ranks: "4".into(),
            wall_time: "01:00:00".into(),
            bashrc: String::new(),
            poll_seconds: 5,
            problem: None,
            state: ClusterState::Empty,
            progress: Vec::new(),
            series: ResidualSeries::default(),
            samples: Vec::new(),
            rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            cancelling: false,
        }
    }
}

/// `residual iteration=12 p=1e-3 Ux=2e-4` (what `cluster_cli::run` prints) as a sample.
pub fn parse_residual_line(line: &str) -> Option<ResidualSample> {
    let rest = line.strip_prefix("residual ")?;
    let mut sample = ResidualSample::default();
    for part in rest.split_whitespace() {
        let (name, value) = part.split_once('=')?;
        if name == "iteration" {
            sample.iteration = value.parse().ok()?;
        } else {
            sample.fields.insert(name.to_string(), value.parse().ok()?);
        }
    }
    Some(sample)
}

impl ClusterRunPanel {
    /// Shows the panel as running, with no job behind it (UIX-06 audit of locked controls).
    #[cfg(test)]
    pub fn pretend_running(&mut self) {
        let (tx, rx) = channel();
        std::mem::forget(tx);
        self.rx = Some(rx);
    }

    pub fn is_running(&self) -> bool {
        self.rx.is_some()
    }

    /// The job settings from the fields, or the problem and the fix.
    pub fn settings(&self, case: &Path) -> Result<cluster_cli::RunSettings, String> {
        if self.folder.trim().is_empty() {
            return Err(ui_text::tr!("cluster_run_panel.the_cluster_folder_is_empty_type").into());
        }
        let ranks: u32 =
            self.ranks.trim().parse().map_err(|_| {
                ui_text::tr!("cluster_run_panel.the_ranks_value_is_not_a").to_string()
            })?;
        if self.bashrc.trim().is_empty() {
            return Err(ui_text::tr!("cluster_run_panel.the_openfoam_bashrc_path_is_empty").into());
        }
        let name = case
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "case".into());
        let spec = JobSpec {
            name,
            ranks,
            nodes: 1,
            wall_time: self.wall_time.trim().to_string(),
            queue: None,
            account: None,
            solver: String::new(),
            bashrc: self.bashrc.trim().to_string(),
        };
        let mut settings =
            cluster_cli::run_settings(case, &self.scheduler, spec, None, self.poll_seconds);
        if settings.spec.solver.is_empty() {
            return Err(ui_text::tr!("cluster_run_panel.the_case_has_no_solver_no").into());
        }
        run_control::cluster::check(&settings.spec)?;
        settings.cancel = Some(self.cancel.clone());
        Ok(settings)
    }

    /// Starts the run on its own thread. A refusal is kept in `problem`.
    pub fn start(&mut self, case: PathBuf, app_dir: Option<PathBuf>) {
        if self.is_running() {
            return;
        }
        let settings = match self.settings(&case) {
            Ok(s) => s,
            Err(why) => {
                self.problem = Some(why);
                return;
            }
        };
        self.problem = None;
        self.cancel.store(false, Ordering::Relaxed);
        self.cancelling = false;
        self.progress.clear();
        self.samples.clear();
        self.series = ResidualSeries::default();
        self.state = ClusterState::Running;
        self.progress
            .push(ui_text::tr!("cluster_run_panel.sending_the_case_to_the_cluster").to_string());
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let to = self.folder.trim().to_string();
        std::thread::spawn(move || {
            let tx_out = tx.clone();
            let tx_info = tx.clone();
            let result = cluster_cli::run(
                &case,
                &to,
                &settings,
                &run_control::cluster_run::SshTransport,
                app_dir.as_deref(),
                &mut |line| {
                    let _ = tx_out.send(Message::Residual(line.to_string()));
                },
                &mut |line| {
                    let _ = tx_info.send(Message::Info(line.to_string()));
                },
            );
            let _ = tx.send(Message::Done(result.map_err(|(_, text)| text)));
        });
    }

    /// Asks the scheduler to cancel the job; the case still comes back.
    pub fn cancel(&mut self) {
        if self.is_running() {
            self.cancel.store(true, Ordering::Relaxed);
            self.cancelling = true;
            self.progress.push(
                ui_text::tr!("cluster_run_panel.cancelling_asking_the_scheduler_to_stop")
                    .to_string(),
            );
        }
    }

    /// Takes what the run thread has sent. Returns true when the run ended in this call.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else {
            return false;
        };
        let mut ended = false;
        loop {
            match rx.try_recv() {
                Ok(Message::Info(line)) => self.progress.push(line),
                Ok(Message::Residual(line)) => {
                    if let Some(sample) = parse_residual_line(&line) {
                        self.samples.push(sample);
                    }
                }
                Ok(Message::Done(result)) => {
                    let result = result.map(|text| {
                        text.strip_prefix("cluster-run: ")
                            .map_or(text.clone(), str::to_string)
                    });
                    self.state = ClusterState::Finished(result);
                    ended = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.state = ClusterState::Finished(Err(ui_text::tr!(
                        "cluster_run_panel.the_cluster_run_stopped_without_a"
                    )
                    .to_string()));
                    ended = true;
                    break;
                }
            }
        }
        self.series.sync(&self.samples);
        if ended {
            self.rx = None;
        }
        ended
    }

    /// The section's controls and what the run shows. Returns true when Run on cluster was
    /// clicked (the app then calls `start` with the case folder).
    pub fn render(&mut self, ui: &mut egui::Ui, case_ready: bool) -> bool {
        self.poll();
        let running = self.is_running();
        let mut start_clicked = false;
        text_row(
            ui,
            ui_text::tr!("cluster_run_panel.cluster_folder_user_host_folder"),
            "run.cluster_folder",
            &mut self.folder,
            260.0,
            ui_text::tr!("cluster_run_panel.where_the_case_goes_on_the"),
            !running,
        );
        ui.horizontal(|ui| {
            let label = ui.label(ui_text::tr!("cluster_run_panel.scheduler"));
            if running {
                crate::widgets::skippable::add_disabled_label(
                    ui,
                    self.scheduler.clone(),
                    LOCKED_WHILE_RUNNING.get(),
                );
            } else {
                egui::ComboBox::from_id_source("cluster_scheduler")
                    .selected_text(self.scheduler.clone())
                    .show_ui(ui, |ui| {
                        for name in ["slurm", "pbs"] {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut self.scheduler,
                                name.to_string(),
                                name,
                            )
                            .on_hover_text(ui_text::tr!(
                                "cluster_run_panel.submit_the_run_to_the_scheduler",
                                name = name
                            ));
                        }
                    })
                    .response
                    .labelled_by(label.id)
                    .on_hover_text(ui_text::tr!(
                        "cluster_run_panel.the_job_queue_on_the_cluster"
                    ));
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.cluster_scheduler");
        });
        text_row(
            ui,
            ui_text::tr!("cluster_run_panel.ranks"),
            "run.cluster_ranks",
            &mut self.ranks,
            60.0,
            ui_text::tr!("cluster_run_panel.the_number_of_mpi_ranks_cores"),
            !running,
        );
        text_row(
            ui,
            ui_text::tr!("cluster_run_panel.cluster_wall_time_hh_mm_ss"),
            "run.cluster_wall_time",
            &mut self.wall_time,
            80.0,
            ui_text::tr!("cluster_run_panel.the_scheduler_stops_the_job_after"),
            !running,
        );
        text_row(
            ui,
            ui_text::tr!("cluster_run_panel.openfoam_bashrc_on_the_cluster"),
            "run.cluster_bashrc",
            &mut self.bashrc,
            260.0,
            ui_text::tr!("cluster_run_panel.the_path_of_openfoam_s_etc"),
            !running,
        );
        if let Some(problem) = &self.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.horizontal(|ui| {
            let ready = case_ready && !running;
            let start =
                tool_button::with_icon(ui, Icon::Run, START_LABEL.get(), None, |ui, text| {
                    crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        ready,
                        egui::Button::new(text),
                    )
                })
                .on_hover_text(ui_text::tr!(
                    "cluster_run_panel.copies_the_case_to_the_cluster"
                ))
                .on_disabled_hover_text(ui_text::tr!(
                    "cluster_run_panel.write_the_case_first_or_wait"
                ));
            if start.clicked() && ready {
                start_clicked = true;
            }
            if running {
                let cancel = crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    !self.cancelling,
                    egui::Button::new(CANCEL_LABEL),
                )
                .on_hover_text(ui_text::tr!(
                    "cluster_run_panel.asks_the_scheduler_to_stop_the"
                ))
                .on_disabled_hover_text(ui_text::tr!(
                    "cluster_run_panel.the_job_is_already_being_stopped"
                ));
                if cancel.clicked() && !self.cancelling {
                    self.cancel();
                }
            }
            // not-ui-text: option help id (option_help.txt, options.csv)
            crate::option_help::button(ui, "run.cluster_start");
        });
        if !case_ready {
            ui.label(ui_text::tr!("cluster_run_panel.no_case_to_send_open_or"));
        }
        match self.state.clone() {
            ClusterState::Empty => {
                ui.label(EMPTY_TEXT);
            }
            ClusterState::Running => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(ui_text::tr!(
                        "cluster_run_panel.cluster_run_in_progress",
                        map_or = self.progress.last().map_or("starting", String::as_str)
                    ));
                });
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(250));
            }
            ClusterState::Finished(Ok(text)) => {
                ui.label(ui_text::tr!(
                    "cluster_run_panel.cluster_run_finished",
                    text = text
                ));
            }
            ClusterState::Finished(Err(text)) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    ui_text::tr!("cluster_run_panel.the_cluster_run_failed", text = text),
                );
            }
        }
        if !self.samples.is_empty() {
            self.plot(ui);
        }
        start_clicked
    }

    /// Tests: residuals as a cluster run would have reported them, so the plot shows.
    #[cfg(test)]
    pub(crate) fn residuals_for_test(&mut self, samples: Vec<ResidualSample>) {
        self.series.sync(&samples);
        self.samples = samples;
    }

    fn plot(&self, ui: &mut egui::Ui) {
        ui.label(ui_text::tr!("cluster_run_panel.cluster_residuals"));
        let axis = crate::screens::plot_series::XAxis::residuals(false);
        let fields: Vec<String> = self.series.fields().into_iter().collect();
        let hidden =
            crate::screens::plot_series::toggle_legend(ui, "cluster_residual_plot", &fields);
        egui_plot::Plot::new("cluster_residual_plot")
            .height(180.0)
            .y_axis_label(ui_text::tr!("cluster_run_panel.residual_log_scale"))
            .y_axis_min_width(crate::screens::plot_series::y_axis_width(ui))
            .x_grid_spacer(axis.grid_spacer())
            .custom_x_axes(vec![crate::screens::plot_series::x_axis_hints(
                ui,
                axis.label(),
            )])
            .y_grid_spacer(|input| {
                crate::screens::plot_series::log_decade_marks(input.bounds.0, input.bounds.1)
            })
            .y_axis_formatter(|mark, _range| {
                crate::screens::plot_series::log_tick_label(mark.value)
            })
            .show_named(
                ui,
                ui_text::tr!("cluster_run_panel.cluster_residual_plot"),
                |plot_ui| {
                    let dark = plot_ui.ctx().style().visuals.dark_mode;
                    for (i, field) in fields.iter().enumerate() {
                        if hidden.contains(field) {
                            continue;
                        }
                        let log = crate::screens::plot_series::to_log10(self.series.plotted(field));
                        let (colour, style) = crate::screens::plot_series::residual_line(i, dark);
                        plot_ui.points(
                            crate::screens::plot_series::residual_markers(&log, i, dark)
                                .name(field),
                        );
                        plot_ui.line(
                            egui_plot::Line::new(egui_plot::PlotPoints::from(log))
                                .name(field)
                                .color(colour)
                                .style(style),
                        );
                    }
                },
            );
    }
}

fn text_row(
    ui: &mut egui::Ui,
    label: &str,
    help: &str,
    value: &mut String,
    width: f32,
    hover: &str,
    enabled: bool,
) {
    ui.horizontal(|ui| {
        let label = ui.label(label);
        if enabled {
            ui.add(egui::TextEdit::singleline(value).desired_width(width))
                .labelled_by(label.id)
                .on_hover_text(hover);
        } else {
            crate::widgets::skippable::add_disabled_label(
                ui,
                value.clone(),
                LOCKED_WHILE_RUNNING.get(),
            );
        }
        crate::option_help::button(ui, help);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn residual_lines_become_samples() {
        let s = parse_residual_line("residual iteration=12 Ux=2e-4 p=1.5e-3").unwrap();
        assert_eq!(s.iteration, 12);
        assert_eq!(s.fields["p"], 1.5e-3);
        assert!(parse_residual_line("job 7 is Running").is_none());
    }

    #[test]
    fn missing_values_are_refused_with_the_fix() {
        let mut p = ClusterRunPanel::default();
        let case = Path::new("/tmp/cavity");
        assert!(p.settings(case).unwrap_err().contains("USER@HOST:FOLDER"));
        p.folder = "me@host:/scratch".into();
        assert!(p.settings(case).unwrap_err().contains("bashrc"));
        p.bashrc = "/opt/of/etc/bashrc".into();
        p.ranks = "four".into();
        assert!(p.settings(case).unwrap_err().contains("whole number"));
        p.ranks = "4".into();
        assert!(p.settings(case).unwrap_err().contains("no solver"));
        let dir = std::env::temp_dir().join(format!("orion-cl-panel-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "application icoFoam;\n").unwrap();
        let settings = p.settings(&dir).unwrap();
        assert_eq!(settings.spec.solver, "icoFoam");
        assert!(settings.cancel.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
