//! PHY-40: compare any two history states or any two runs, side by side. A folded section of
//! History & Trust; the rows come from `state_compare`.

use crate::case_snapshots::snapshot_number;
use crate::state_compare::{compare_runs, compare_snapshots, FileRow, SideBySide};
use crate::widgets::group::GroupExt;
use change_history::ChangeLog;
use project_store::snapshots::SnapshotStore;
use run_control::history::{history_file_for_project, RunHistory};
use run_control::run_inputs::RunInputs;
use std::path::Path;

pub const COMPARE_HEADING: ui_text::Text = ui_text::text!("state_comparison.compare_heading");
pub const WHAT_LABEL: ui_text::Text = ui_text::text!("state_comparison.what_label");
pub const FIRST_LABEL: ui_text::Text = ui_text::text!("state_comparison.first_label");
pub const SECOND_LABEL: ui_text::Text = ui_text::text!("state_comparison.second_label");
pub const COMPARE_BUTTON: ui_text::Text = ui_text::text!("state_comparison.what_label");
pub const NO_DIFFERENCES: ui_text::Text = ui_text::text!("state_comparison.no_differences");
pub const NO_STATES: ui_text::Text = ui_text::text!("state_comparison.no_states");
pub const NO_RUNS: ui_text::Text = ui_text::text!("state_comparison.no_runs");
pub const NEED_TWO_STATES: ui_text::Text = ui_text::text!("state_comparison.need_two_states");
pub const NEED_TWO_RUNS: ui_text::Text = ui_text::text!("state_comparison.need_two_runs");
const MAX_SETTINGS_SHOWN: usize = 500;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum What {
    #[default]
    States,
    Runs,
}

struct StateChoice {
    label: String,
    snapshot: u64,
}

struct RunChoice {
    label: String,
    inputs: RunInputs,
}

enum Output {
    States(Vec<SideBySide>),
    Runs(Vec<FileRow>),
}

/// The section's state.
#[derive(Default)]
pub struct ComparePanel {
    what: What,
    states: Vec<StateChoice>,
    runs: Vec<RunChoice>,
    first: usize,
    second: usize,
    was_open: bool,
    loaded: bool,
    result: Option<Result<Output, String>>,
}

impl ComparePanel {
    fn reload(&mut self, dir: &Path, name: &str) {
        self.states.clear();
        self.runs.clear();
        if let Ok(log) = ChangeLog::load(dir, name) {
            for (i, e) in log.entries().iter().enumerate() {
                if let Some(n) = e.snapshot.as_deref().and_then(snapshot_number) {
                    // A bookmarked state carries its name (PHY-41).
                    let marks: Vec<String> = log
                        .bookmarks()
                        .into_iter()
                        .filter(|b| b.at == i as u64 + 1)
                        .map(|b| b.name)
                        .collect();
                    let mark = if marks.is_empty() {
                        String::new()
                    } else {
                        ui_text::tr!("state_comparison.bookmark", marks = marks.join(", "))
                    };
                    self.states.push(StateChoice {
                        label: ui_text::tr!(
                            "state_comparison.change",
                            i = i + 1,
                            description = short(&e.description),
                            mark = mark
                        ),
                        snapshot: n,
                    });
                }
            }
        }
        if let Ok(history) = RunHistory::load(&history_file_for_project(dir, name)) {
            for r in history.records {
                if let Some(inputs) = r.inputs {
                    self.runs.push(RunChoice {
                        label: ui_text::tr!(
                            "state_comparison.run_started",
                            id = r.id,
                            status = format!("{:?}", r.status),
                            started_at = r.started_at
                        ),
                        inputs,
                    });
                }
            }
        }
        // Start with the two latest, the likeliest question: what changed since last time.
        let count = self.count();
        self.first = count.saturating_sub(2);
        self.second = count.saturating_sub(1);
        self.result = None;
        self.loaded = true;
    }

    fn count(&self) -> usize {
        match self.what {
            What::States => self.states.len(),
            What::Runs => self.runs.len(),
        }
    }

    fn label_of(&self, i: usize) -> String {
        match self.what {
            What::States => self.states.get(i).map(|s| s.label.clone()),
            What::Runs => self.runs.get(i).map(|r| r.label.clone()),
        }
        .unwrap_or_default()
    }

    fn compare(&mut self, dir: &Path, name: &str) {
        let result = match self.what {
            What::States => {
                let (Some(a), Some(b)) =
                    (self.states.get(self.first), self.states.get(self.second))
                else {
                    return;
                };
                crate::case_snapshots::Snapshotter::open(dir, name)
                    .and_then(|snap| compare_snapshots(&snap, a.snapshot, b.snapshot))
                    .map(Output::States)
                    .map_err(|e| {
                        ui_text::tr!(
                            "state_comparison.the_stored_states_could_not_be",
                            e = e,
                            COMPARE_BUTTON = COMPARE_BUTTON
                        )
                    })
            }
            What::Runs => {
                let (Some(a), Some(b)) = (self.runs.get(self.first), self.runs.get(self.second))
                else {
                    return;
                };
                SnapshotStore::open(dir, name)
                    .map_err(|e| e.to_string())
                    .and_then(|store| compare_runs(&store, &a.inputs, &b.inputs))
                    .map(Output::Runs)
                    .map_err(|e| {
                        ui_text::tr!(
                            "state_comparison.the_runs_could_not_be_compared",
                            e = e,
                            COMPARE_BUTTON = COMPARE_BUTTON
                        )
                    })
            }
        };
        self.result = Some(result);
    }

    /// Draws the folded section for the open project in `dir`.
    pub fn render(&mut self, ui: &mut egui::Ui, dir: &Path, name: &str) {
        let response = egui::CollapsingHeader::new(COMPARE_HEADING)
            .default_open(false)
            .show_remembered(ui, "history_trust/compare_two_states_or_runs", |ui| {
                // Read the project's lists each time the section is opened.
                if !self.was_open || !self.loaded {
                    self.reload(dir, name);
                }
                self.was_open = true;
                self.body(ui, dir, name);
            });
        if response.body_returned.is_none() {
            self.was_open = false;
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, dir: &Path, name: &str) {
        ui.horizontal(|ui| {
            let label = ui.label(WHAT_LABEL);
            let before = self.what;
            let shown = match self.what {
                What::States => ui_text::tr!("state_comparison.two_history_states"),
                What::Runs => ui_text::tr!("state_comparison.two_runs"),
            };
            egui::ComboBox::from_id_source("compare_what")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut self.what,
                        What::States,
                        ui_text::tr!("state_comparison.two_history_states"),
                    )
                    .on_hover_text(ui_text::tr!(
                        "state_comparison.compare_two_states_from_the_change"
                    ));
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut self.what,
                        What::Runs,
                        ui_text::tr!("state_comparison.two_runs"),
                    )
                    .on_hover_text(ui_text::tr!(
                        "state_comparison.compare_the_inputs_of_two_runs"
                    ));
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!(
                    "state_comparison.choose_what_to_compare_states_or"
                ));
            if before != self.what {
                self.reload(dir, name);
            }
        });
        let count = self.count();
        if count == 0 {
            ui.label(match self.what {
                What::States => NO_STATES,
                What::Runs => NO_RUNS,
            });
            return;
        }
        if count == 1 {
            ui.label(match self.what {
                What::States => NEED_TWO_STATES,
                What::Runs => NEED_TWO_RUNS,
            });
            return;
        }
        for (label, id, second) in [
            (FIRST_LABEL, "compare_first", false),
            (SECOND_LABEL, "compare_second", true),
        ] {
            ui.horizontal(|ui| {
                let l = ui.label(label);
                let mut chosen = if second { self.second } else { self.first };
                egui::ComboBox::from_id_source(id)
                    .width(420.0)
                    .selected_text(self.label_of(chosen))
                    .show_ui(ui, |ui| {
                        for i in 0..count {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut chosen,
                                i,
                                self.label_of(i),
                            )
                            .on_hover_text(ui_text::tr!(
                                "state_comparison.use_this_item_in_the_comparison"
                            ));
                        }
                    })
                    .response
                    .labelled_by(l.id)
                    .on_hover_text(ui_text::tr!("state_comparison.choose_one_of_the_two_items"));
                let slot = if second {
                    &mut self.second
                } else {
                    &mut self.first
                };
                if *slot != chosen {
                    *slot = chosen;
                    self.result = None;
                }
            });
        }
        if ui
            .button(COMPARE_BUTTON)
            .on_hover_text(ui_text::tr!(
                "state_comparison.show_how_the_two_chosen_items"
            ))
            .clicked()
        {
            self.compare(dir, name);
        }
        match &self.result {
            None => {}
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            Some(Ok(Output::States(rows))) => show_settings(ui, rows),
            Some(Ok(Output::Runs(rows))) => show_files(ui, rows),
        }
    }
}

/// A description cut to one line of a picker, with an ellipsis.
fn short(text: &str) -> String {
    const MAX: usize = 60;
    if text.chars().count() > MAX {
        let cut: String = text.chars().take(MAX).collect();
        format!("{}…", cut.trim_end())
    } else {
        text.to_string()
    }
}

fn show_settings(ui: &mut egui::Ui, rows: &[SideBySide]) {
    if rows.is_empty() {
        ui.label(NO_DIFFERENCES);
        return;
    }
    ui.label(if rows.len() == 1 {
        ui_text::tr!("state_comparison.n_1_setting_differs").to_string()
    } else {
        ui_text::tr!("state_comparison.settings_differ", rows = rows.len())
    });
    egui::Grid::new("compare_settings")
        .striped(true)
        .max_col_width(300.0)
        .num_columns(3)
        .show(ui, |ui| {
            ui.strong(ui_text::tr!("state_comparison.setting"));
            ui.strong(ui_text::tr!("state_comparison.first_label"));
            ui.strong(ui_text::tr!("state_comparison.second_label"));
            ui.end_row();
            for row in rows.iter().take(MAX_SETTINGS_SHOWN) {
                ui.label(row.path.replace('_', " "));
                ui.label(&row.left);
                ui.label(&row.right);
                ui.end_row();
            }
        });
    if rows.len() > MAX_SETTINGS_SHOWN {
        ui.label(ui_text::tr!(
            "state_comparison.only_the_first_settings_are_shown",
            MAX_SETTINGS_SHOWN = MAX_SETTINGS_SHOWN
        ));
    }
}

fn show_files(ui: &mut egui::Ui, rows: &[FileRow]) {
    if rows.is_empty() {
        ui.label(NO_DIFFERENCES);
        return;
    }
    ui.label(if rows.len() == 1 {
        ui_text::tr!("state_comparison.n_1_input_file_differs").to_string()
    } else {
        ui_text::tr!("state_comparison.input_files_differ", rows = rows.len())
    });
    for (i, row) in rows.iter().enumerate() {
        egui::CollapsingHeader::new(format!("{} ({})", row.path, row.change.label())) // group-ok: a result row
            .id_source(("compare_file", i))
            .default_open(rows.len() <= 3)
            .show(ui, |ui| {
                if let Some(note) = &row.note {
                    ui.label(note);
                }
                if row.lines.is_empty() {
                    return;
                }
                egui::Grid::new(("compare_lines", i))
                    .striped(true)
                    .max_col_width(450.0)
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.strong(ui_text::tr!("state_comparison.first_label"));
                        ui.strong(ui_text::tr!("state_comparison.second_label"));
                        ui.end_row();
                        for line in &row.lines {
                            ui.label(
                                line.left
                                    .as_deref()
                                    .unwrap_or(ui_text::tr!("state_comparison.no_line")),
                            );
                            ui.label(
                                line.right
                                    .as_deref()
                                    .unwrap_or(ui_text::tr!("state_comparison.no_line")),
                            );
                            ui.end_row();
                        }
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_snapshots::Snapshotter;
    use crate::project_state::ProjectState;
    use crate::screens::history_comments::tests::frame;
    use change_history::ChangeEntry;

    fn record(
        snap: &mut Snapshotter,
        log: &mut ChangeLog,
        dir: &Path,
        state: &mut ProjectState,
        edit: impl FnOnce(&mut ProjectState),
    ) {
        let before = state.clone();
        edit(state);
        let mut entries = crate::state_history::changes(&before, state, "2026-01-01T00:00:00Z");
        let first = log.len() as u64 + 1;
        snap.assign_project_edits(first, &before, state, &mut entries)
            .unwrap();
        change_history::append_entries(dir, "wing", &entries).unwrap();
        log.record(entries.remove(0));
    }

    /// PHY-40: picking two states and pressing Compare shows each changed setting with its two
    /// values; the same state twice says there is no difference.
    #[test]
    fn test_phy_40_the_panel_lists_each_changed_setting_with_both_values() {
        let dir = std::env::temp_dir().join(format!("orion-phy40-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut snap = Snapshotter::open(&dir, "wing").unwrap();
        let mut log = ChangeLog::new();
        let mut state = ProjectState::default();
        record(&mut snap, &mut log, &dir, &mut state, |s| {
            s.geometry.domain.upstream_chords = 6.0
        });
        record(&mut snap, &mut log, &dir, &mut state, |s| {
            s.geometry.domain.downstream_chords = 33.0
        });
        record(&mut snap, &mut log, &dir, &mut state, |s| {
            s.geometry.domain.upstream_chords = 9.0
        });

        let mut panel = ComparePanel::default();
        panel.reload(&dir, "wing");
        // Before Compare: the pickers name the two latest states.
        change_history::append_entry(&dir, "wing", &ChangeEntry::bookmark(2, "Baseline")).unwrap();
        panel.reload(&dir, "wing");
        panel.first = 1;
        let marked = frame(|ui| panel.body(ui, &dir, "wing"));
        assert!(marked.contains("[bookmark: Baseline]"), "{marked}");
        panel.reload(&dir, "wing");
        let before = frame(|ui| panel.body(ui, &dir, "wing"));
        assert!(
            before.contains("Change #3") && before.contains("Change #2"),
            "{before}"
        );
        assert!(!before.contains("setting differ"));

        panel.first = 0;
        panel.second = 2;
        panel.compare(&dir, "wing");
        let shown = frame(|ui| panel.body(ui, &dir, "wing"));
        assert!(shown.contains("2 settings differ"), "{shown}");
        assert!(
            shown.contains("geometry.domain.upstream chords")
                || shown.contains("geometry.domain.upstream_chords")
                || shown.contains("upstream"),
            "{shown}"
        );
        assert!(
            shown.contains("6.0") && shown.contains("9.0") && shown.contains("33.0"),
            "{shown}"
        );

        panel.second = 0;
        panel.compare(&dir, "wing");
        let same = frame(|ui| panel.body(ui, &dir, "wing"));
        assert!(same.contains(NO_DIFFERENCES.get()), "{same}");
    }

    #[test]
    fn test_phy_40_with_nothing_to_compare_the_panel_says_what_to_do() {
        let dir = std::env::temp_dir().join(format!("orion-phy40-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut panel = ComparePanel::default();
        panel.reload(&dir, "wing");
        let shown = frame(|ui| panel.body(ui, &dir, "wing"));
        assert!(shown.contains(NO_STATES.get()), "{shown}");
        panel.what = What::Runs;
        panel.reload(&dir, "wing");
        let shown = frame(|ui| panel.body(ui, &dir, "wing"));
        assert!(shown.contains(NO_RUNS.get()), "{shown}");
    }
}
