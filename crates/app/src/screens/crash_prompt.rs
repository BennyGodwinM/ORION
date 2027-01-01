//! VER-14: asks what to do with the report of the last crash (see `crash_report`). Nothing is
//! saved outside ORION's app data unless the user chooses **Save report…**, and ORION sends it
//! nowhere.

use crate::crash_report::pending_report;
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::tool_button::{self, Icon};
use std::path::{Path, PathBuf};

pub const TITLE: &str = "Crash report";
pub const QUESTION: &str = "ORION crashed earlier. It wrote a report on this computer with the error, the recent log lines and the application state, which names your projects and folders. Nothing has been sent, and ORION does not send it. Do you want to save a copy to a file you choose, for example to give to support?";
pub const SAVE_LABEL: &str = "Save report…";
pub const DELETE_LABEL: &str = "Delete report";
pub const LATER_LABEL: &str = "Ask me later";

#[derive(Default)]
pub struct CrashPrompt {
    pub open: bool,
    app_dir: PathBuf,
    problem: Option<String>,
    needs_initial_focus: bool,
    modal_focus: ModalFocus,
}

impl CrashPrompt {
    /// Opens when a report is waiting in `app_dir`.
    pub fn check(&mut self, app_dir: &Path) {
        if pending_report(app_dir).is_file() {
            self.app_dir = app_dir.to_path_buf();
            self.open = true;
            self.needs_initial_focus = true;
        }
    }

    /// Copies the report to `dest`, which the user chose, then removes the pending one.
    pub fn save_to(&mut self, dest: &Path) {
        let pending = pending_report(&self.app_dir);
        match std::fs::copy(&pending, dest) {
            Ok(_) => {
                let _ = std::fs::remove_file(pending);
                self.open = false;
            }
            Err(e) => {
                self.problem = Some(format!(
                    "The report could not be saved ({e}). Choose a folder you can write to."
                ));
            }
        }
    }

    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.open {
            self.modal_focus.filter_input(raw_input);
        }
    }

    /// Draws the prompt. Returns true when the user asked to save: the caller shows the file
    /// dialog and passes the choice to `save_to`.
    pub fn render(&mut self, ctx: &egui::Context) -> bool {
        if !self.open {
            return false;
        }
        let mut order: Vec<egui::Id> = Vec::new();
        let mut later = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let (mut save, mut delete) = (false, false);
        let focus = self.needs_initial_focus;
        modal::backdrop(ctx, "crash_backdrop");
        modal::dialog_window(TITLE).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading(TITLE);
            ui.add(egui::Label::new(QUESTION).wrap());
            if let Some(problem) = &self.problem {
                ui.add(egui::Label::new(problem).wrap());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let l = ui
                    .button(LATER_LABEL)
                    .on_hover_text("Keep the report and ask at the next start");
                let s = tool_button::action_button(ui, Icon::Save, SAVE_LABEL)
                    .on_hover_text("Save a copy of the report where you choose");
                let d = tool_button::action_button(ui, Icon::Delete, DELETE_LABEL)
                    .on_hover_text("Delete the report without saving a copy");
                order.extend([l.id, s.id, d.id]);
                if focus {
                    l.request_focus();
                }
                later |= l.clicked();
                save = s.clicked();
                delete = d.clicked();
            });
        });
        self.needs_initial_focus = false;
        self.modal_focus.cycle(ctx, &order);
        if delete {
            let _ = std::fs::remove_file(pending_report(&self.app_dir));
        }
        if delete || later {
            self.open = false;
        }
        save
    }
}
