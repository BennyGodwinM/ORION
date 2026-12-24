//! RUN-10: the Run & Monitoring screen's "Run queue" panel: queue case folders, set each one's
//! priority, change the order, cancel, and run them one after another.

use crate::widgets::tool_button::{self, Icon};
use run_control::queue::{Priority, QueueState, RunQueue};

/// PHY-31: the most cases the queue may run at once.
pub const MAX_CASES_AT_ONCE: usize = 64;
pub const CASES_AT_ONCE_LABEL: &str = "Cases at once";
pub const CASES_AT_ONCE_PROBLEM: &str = "Cases at once must be a whole number from 1 to 64. \
     Enter 1 to run one case at a time.";

/// PHY-31: `text` as a number of cases at once, or `None` when it is not a whole number from 1
/// to [`MAX_CASES_AT_ONCE`].
pub fn parse_cases_at_once(text: &str) -> Option<usize> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=MAX_CASES_AT_ONCE).contains(n))
}

/// MSH-17: the label of the button that refines the mesh from the case's latest result.
pub const REFINE_LABEL: &str = "Refine from result";
pub const REFINE_PERCENT_LABEL: &str = "Cells to refine (percent)";
pub const REFINE_PERCENT_PROBLEM: &str = "Cells to refine must be a number above 0 and at most \
     100. Enter 20 to refine the 20 percent of cells where the velocity changes most.";

/// MSH-17: `text` as the fraction of cells to refine (a percent above 0, at most 100).
pub fn parse_refine_percent(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|p| p.is_finite() && *p > 0.0 && *p <= 100.0)
        .map(|p| p / 100.0)
}

/// The folder a refined copy of `source` goes to: `<name>-refined`, then `-refined-2`, ... the
/// first that does not exist, beside the source.
pub fn refined_folder(source: &std::path::Path) -> std::path::PathBuf {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "case".to_string());
    let parent = source.parent().unwrap_or(std::path::Path::new("."));
    let first = parent.join(format!("{name}-refined"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| parent.join(format!("{name}-refined-{n}")))
        .find(|p| !p.exists())
        .expect("a free folder name")
}

type RefineResult = Result<meshing::remesh::RefineOutcome, String>;

/// MSH-17: a refinement running on its own thread.
pub struct RefineJob {
    result: std::sync::Arc<std::sync::Mutex<Option<RefineResult>>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub target: std::path::PathBuf,
}

pub struct RunQueuePanel {
    pub queue: RunQueue,
    /// MSH-17: the "Cells to refine (percent)" field as typed, why it was refused, the refinement
    /// in flight and how the last one ended.
    pub refine_percent: String,
    pub refine_problem: Option<String>,
    pub refine_job: Option<RefineJob>,
    pub refine_note: Option<String>,
    /// PHY-31: the "Cases at once" field as typed, and why it was refused, if it was.
    pub cases_at_once: String,
    pub cases_problem: Option<String>,
    cases_focus: bool,
    /// Why the queue could not start (problem and next action), shown under the buttons.
    pub problem: Option<String>,
    /// The running case whose Cancel was pressed: "Stop it?" is asked first (stopping a running
    /// case is not undoable). "Keep running" is the default and Escape chooses it.
    pub confirm_stop: Option<u64>,
}

impl Default for RunQueuePanel {
    fn default() -> Self {
        Self {
            queue: RunQueue::default(),
            refine_percent: "20".into(),
            refine_problem: None,
            refine_job: None,
            refine_note: None,
            cases_at_once: "1".into(),
            cases_problem: None,
            cases_focus: false,
            problem: None,
            confirm_stop: None,
        }
    }
}

/// What the panel asked `gui.rs` to do this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QueueAction {
    /// MSH-17: "Refine from result": the fraction of cells to refine (0 to 1).
    pub refine: Option<f64>,
    /// "Add case folder…": open the folder picker and queue the folder chosen.
    pub add_case: bool,
    /// "Run queue": start running the queued cases.
    pub start: bool,
    /// PHY-31: how many cases the queue may run at once (the field's value when `start`).
    pub cases_at_once: usize,
}

pub const ADD_CASE_LABEL: &str = "Add case folder…";
pub const START_LABEL: &str = "Run queue";
pub const EMPTY_TEXT: &str =
    "No cases queued. Add a case folder to run it after the others, one at a time.";

/// PHY-39: an entry's state, plus the short hash of the inputs its solver started from.
pub fn state_text(entry: &run_control::queue::QueueEntry) -> String {
    match &entry.inputs {
        Some(inputs) => format!(
            "{} (inputs {})",
            entry.state.label(),
            &inputs.inputs_sha256[..12.min(inputs.inputs_sha256.len())]
        ),
        None => entry.state.label(),
    }
}

impl RunQueuePanel {
    pub fn ui(&mut self, ui: &mut egui::Ui) -> QueueAction {
        let mut action = QueueAction::default();
        ui.label("Queued runs");
        let entries = self.queue.entries();
        let running = self.queue.is_running();
        if entries.is_empty() {
            ui.label(EMPTY_TEXT);
        }
        if self.confirm_stop.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.confirm_stop = None;
        }
        egui::Grid::new("run_queue_grid")
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                let queued: Vec<u64> = entries
                    .iter()
                    .filter(|e| e.state == QueueState::Queued)
                    .map(|e| e.id)
                    .collect();
                for (row, entry) in entries.iter().enumerate() {
                    ui.label(format!("{}. {}", row + 1, entry.name));
                    ui.label(state_text(entry));
                    ui.push_id(("queue_priority", entry.id), |ui| {
                        ui.horizontal(|ui| {
                            if entry.state == QueueState::Queued {
                                for priority in Priority::ALL {
                                    if crate::widgets::selectable::selectable_label(
                                        ui,
                                        entry.priority == priority,
                                        priority.label(),
                                    )
                                    .on_hover_text(crate::option_hints::priority(priority))
                                    .clicked()
                                    {
                                        self.queue.set_priority(entry.id, priority);
                                    }
                                }
                            } else {
                                ui.label(entry.priority.label());
                            }
                        });
                    });
                    ui.push_id(("queue_controls", entry.id), |ui| {
                        ui.horizontal(|ui| match entry.state {
                            QueueState::Queued => {
                                let first = queued.first() == Some(&entry.id);
                                let last = queued.last() == Some(&entry.id);
                                if crate::widgets::skippable::add_enabled_skippable(
                                    ui,
                                    !first,
                                    egui::Button::new("Move up"),
                                )
                                .on_hover_text("Run this case sooner")
                                .on_disabled_hover_text("This case is already first in the queue")
                                .clicked()
                                {
                                    self.queue.move_entry(entry.id, true);
                                }
                                if crate::widgets::skippable::add_enabled_skippable(
                                    ui,
                                    !last,
                                    egui::Button::new("Move down"),
                                )
                                .on_hover_text("Run this case later")
                                .on_disabled_hover_text("This case is already last in the queue")
                                .clicked()
                                {
                                    self.queue.move_entry(entry.id, false);
                                }
                                if ui
                                    .button("Cancel")
                                    .on_hover_text("Take this case out of the queue")
                                    .clicked()
                                {
                                    self.queue.cancel(entry.id);
                                }
                            }
                            QueueState::Running if self.confirm_stop == Some(entry.id) => {
                                ui.label("Stop this running case?");
                                let keep = ui
                                    .button("Keep running")
                                    .on_hover_text("Leave this case running");
                                keep.request_focus();
                                if keep.clicked() {
                                    self.confirm_stop = None;
                                }
                                if tool_button::action_button(ui, Icon::Stop, "Stop it")
                                    .on_hover_text(
                                        "Stop this case now; its results so far are kept",
                                    )
                                    .clicked()
                                {
                                    self.queue.cancel(entry.id);
                                    self.confirm_stop = None;
                                }
                            }
                            QueueState::Running
                                if ui
                                    .button("Cancel")
                                    .on_hover_text("Stop this running case (asks first)")
                                    .clicked() =>
                            {
                                self.confirm_stop = Some(entry.id);
                            }
                            _ => {}
                        });
                    });
                    ui.end_row();
                }
            });
        ui.horizontal(|ui| {
            if ui
                .button(ADD_CASE_LABEL)
                .on_hover_text("Choose a case folder and add it to the run queue")
                .clicked()
            {
                action.add_case = true;
            }
            let has_queued = entries.iter().any(|e| e.state == QueueState::Queued);

            let start = tool_button::with_icon(ui, Icon::Run, START_LABEL, None, |ui, text| {
                crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    has_queued && !running,
                    egui::Button::new(text),
                )
            })
            .on_hover_text("Run the queued cases, as many at once as set below")
            .on_disabled_hover_text("Add a case first, or wait for the queue to finish");
            if start.clicked() {
                match parse_cases_at_once(&self.cases_at_once) {
                    Some(n) => {
                        self.cases_problem = None;
                        action.start = true;
                        action.cases_at_once = n;
                    }
                    None => {
                        self.cases_problem = Some(CASES_AT_ONCE_PROBLEM.to_string());
                        self.cases_focus = true;
                    }
                }
            }
            let has_done = entries
                .iter()
                .any(|e| !matches!(e.state, QueueState::Queued | QueueState::Running));
            if crate::widgets::skippable::add_enabled_skippable(
                ui,
                has_done,
                egui::Button::new("Clear finished"),
            )
            .on_hover_text("Remove the finished and cancelled cases from the list")
            .on_disabled_hover_text("No case in the queue has finished yet")
            .clicked()
            {
                self.queue.clear_finished();
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label(CASES_AT_ONCE_LABEL);
            let field = ui
                .add(egui::TextEdit::singleline(&mut self.cases_at_once).desired_width(40.0))
                .on_hover_text(
                    "How many queued cases run at the same time: a whole number, 1 to 64",
                )
                .labelled_by(label.id);
            if std::mem::take(&mut self.cases_focus) {
                field.request_focus();
            }
            if let Some(problem) = &self.cases_problem {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        });
        ui.weak(
            "Each case runs on one core, so this is also the number of cores the queue uses. \
             Cases wait for a free slot; a case that fails does not stop the others.",
        );
        if running {
            ui.horizontal(|ui| {
                ui.spinner();
                let at_once = parse_cases_at_once(&self.cases_at_once).unwrap_or(1);
                if at_once == 1 {
                    ui.label("The queue is running its cases one at a time.");
                } else {
                    ui.label(format!(
                        "The queue is running up to {at_once} cases at a time."
                    ));
                }
            });
        }
        ui.separator();
        ui.label("Refine the mesh from a result");
        ui.horizontal(|ui| {
            let label = ui.label(REFINE_PERCENT_LABEL);
            ui.add(egui::TextEdit::singleline(&mut self.refine_percent).desired_width(40.0))
                .on_hover_text("The share of cells to split, as a percent above 0 and at most 100")
                .labelled_by(label.id);
            let idle = self.refine_job.is_none();
            let button = crate::widgets::skippable::add_enabled_skippable(
                ui,
                idle,
                egui::Button::new(REFINE_LABEL),
            )
            .on_hover_text("Split the cells where the velocity changes most and map the result onto the finer mesh").on_disabled_hover_text("A refinement is already running");
            if button.clicked() {
                match parse_refine_percent(&self.refine_percent) {
                    Some(fraction) => {
                        self.refine_problem = None;
                        action.refine = Some(fraction);
                    }
                    None => self.refine_problem = Some(REFINE_PERCENT_PROBLEM.to_string()),
                }
            }
            if self.refine_job.is_some() {
                ui.spinner();
                ui.label("Refining the mesh from the latest result…");
                if ui
                    .button("Cancel refinement")
                    .on_hover_text("Stop refining; the current mesh stays as it is")
                    .clicked()
                {
                    self.cancel_refine();
                }
            }
        });
        ui.weak(
            "Splits the cells where the velocity changes most in the case on this screen. Maps its \
             latest result onto the finer mesh and queues the new case (beside the original) to \
             run from that start. The original case is not changed.",
        );
        if let Some(problem) = &self.refine_problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if let Some(note) = &self.refine_note {
            ui.label(note);
        }
        if let Some(problem) = &self.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        action
    }

    /// MSH-17: refines `source` on its own thread with `backend`; the new case goes to
    /// [`refined_folder`]. Does nothing while one is running.
    pub fn start_refine(
        &mut self,
        source: std::path::PathBuf,
        installation: wsl2_bridge::OpenFoamInstallation,
        mut backend: Box<dyn wsl2_bridge::Backend + Send>,
        fraction: f64,
        repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
    ) {
        if self.refine_job.is_some() {
            return;
        }
        let target = refined_folder(&source);
        let result = std::sync::Arc::new(std::sync::Mutex::new(None));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (out, flag, to) = (result.clone(), cancel.clone(), target.clone());
        std::thread::spawn(move || {
            let settings = meshing::remesh::RefineBetweenRuns {
                field: "U".into(),
                top_fraction: fraction,
            };
            let done = meshing::remesh::run_refine_between_runs(
                backend.as_mut(),
                &installation,
                &source,
                &to,
                &settings,
                &flag,
            );
            if done.is_err() {
                // A failed or stopped refinement leaves no half-made case behind.
                let _ = std::fs::remove_dir_all(&to);
            }
            *out.lock().unwrap() = Some(done);
            repaint();
        });
        self.refine_note = None;
        self.refine_job = Some(RefineJob {
            result,
            cancel,
            target,
        });
    }

    pub fn cancel_refine(&self) {
        if let Some(job) = &self.refine_job {
            job.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// MSH-17: once the refinement has ended, says how in `refine_note` and queues the refined
    /// case; returns it. A failed one sets `refine_problem` instead.
    pub fn poll_refine(&mut self) -> Option<std::path::PathBuf> {
        let ended = self
            .refine_job
            .as_ref()
            .and_then(|j| j.result.lock().unwrap().take())?;
        let job = self.refine_job.take()?;
        match ended {
            Ok(o) => {
                let name = job
                    .target
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.queue.add(job.target.clone());
                self.refine_note = Some(format!(
                    "Refined the mesh from {} to {} cells ({} cells split). {name} is queued to \
                     run from the mapped solution.",
                    o.cells_before, o.cells_after, o.selected
                ));
                self.refine_problem = None;
                Some(job.target)
            }
            Err(why) => {
                self.refine_problem = Some(why);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MSH-17: the percent field takes a number above 0 up to 100 and nothing else.
    #[test]
    fn test_msh_17_refine_percent_is_a_fraction_or_refused() {
        assert_eq!(parse_refine_percent("20"), Some(0.2));
        assert_eq!(parse_refine_percent(" 100 "), Some(1.0));
        for bad in ["0", "-5", "101", "", "abc", "NaN"] {
            assert_eq!(parse_refine_percent(bad), None, "{bad}");
        }
    }

    /// MSH-17: the refined copy goes beside the case, never over an earlier refined copy.
    #[test]
    fn test_msh_17_refined_folder_is_beside_the_case_and_never_taken() {
        let root =
            std::env::temp_dir().join(format!("orion-refined-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("wing")).unwrap();
        assert_eq!(
            refined_folder(&root.join("wing")),
            root.join("wing-refined")
        );
        std::fs::create_dir_all(root.join("wing-refined")).unwrap();
        assert_eq!(
            refined_folder(&root.join("wing")),
            root.join("wing-refined-2")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// MSH-17: a case with no mesh is refused with the next action, nothing is queued and no
    /// refined folder is left behind.
    #[test]
    fn test_msh_17_refine_of_a_case_without_a_mesh_says_what_to_do() {
        let root = std::env::temp_dir().join(format!("orion-refine-nomesh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let case = root.join("case");
        std::fs::create_dir_all(&case).unwrap();
        let mut panel = RunQueuePanel::default();
        let installation = wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406",
            wsl2_bridge::OpenFoamVersion::V2406,
        );
        panel.start_refine(
            case.clone(),
            installation,
            Box::new(stub_backend::StubBackend::new()),
            0.2,
            std::sync::Arc::new(|| {}),
        );
        assert!(panel.refine_job.is_some());
        let started = std::time::Instant::now();
        while panel.refine_job.is_some() && started.elapsed().as_secs() < 10 {
            assert_eq!(panel.poll_refine(), None);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let problem = panel.refine_problem.clone().expect("a problem");
        assert!(
            problem.contains("no mesh") && problem.contains("Mesh and run"),
            "{problem}"
        );
        assert!(panel.queue.entries().is_empty());
        assert!(!root.join("case-refined").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
