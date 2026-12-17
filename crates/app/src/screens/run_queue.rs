//! RUN-10: the Run & Monitoring screen's "Run queue" panel: queue case folders, set each one's
//! priority, change the order, cancel, and run them one after another.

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

pub struct RunQueuePanel {
    pub queue: RunQueue,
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
            cases_at_once: "1".into(),
            cases_problem: None,
            cases_focus: false,
            problem: None,
            confirm_stop: None,
        }
    }
}

/// What the panel asked `gui.rs` to do this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueAction {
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
                                .clicked()
                                {
                                    self.queue.move_entry(entry.id, true);
                                }
                                if crate::widgets::skippable::add_enabled_skippable(
                                    ui,
                                    !last,
                                    egui::Button::new("Move down"),
                                )
                                .clicked()
                                {
                                    self.queue.move_entry(entry.id, false);
                                }
                                if ui.button("Cancel").clicked() {
                                    self.queue.cancel(entry.id);
                                }
                            }
                            QueueState::Running if self.confirm_stop == Some(entry.id) => {
                                ui.label("Stop this running case?");
                                let keep = ui.button("Keep running");
                                keep.request_focus();
                                if keep.clicked() {
                                    self.confirm_stop = None;
                                }
                                if ui.button("Stop it").clicked() {
                                    self.queue.cancel(entry.id);
                                    self.confirm_stop = None;
                                }
                            }
                            QueueState::Running if ui.button("Cancel").clicked() => {
                                self.confirm_stop = Some(entry.id);
                            }
                            _ => {}
                        });
                    });
                    ui.end_row();
                }
            });
        ui.horizontal(|ui| {
            if ui.button(ADD_CASE_LABEL).clicked() {
                action.add_case = true;
            }
            let has_queued = entries.iter().any(|e| e.state == QueueState::Queued);

            let start = crate::widgets::skippable::add_enabled_skippable(
                ui,
                has_queued && !running,
                egui::Button::new(START_LABEL),
            );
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
            .clicked()
            {
                self.queue.clear_finished();
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label(CASES_AT_ONCE_LABEL);
            let field = ui
                .add(egui::TextEdit::singleline(&mut self.cases_at_once).desired_width(40.0))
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
        if let Some(problem) = &self.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        action
    }
}
