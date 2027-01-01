//! PHY-41: comments on any change and named bookmarks on a state. A folded section of
//! History & Trust. Each is one more line of the project's history file (never an edit of an
//! earlier line), so it is there after a restart and also shows as a row of the history table.

use crate::widgets::group::GroupExt;
use change_history::{
    append_entry, Bookmark, ChangeEntry, ChangeLog, MAX_BOOKMARK_CHARS, MAX_COMMENT_CHARS,
};
use std::path::Path;

pub const COMMENTS_HEADING: ui_text::Text = ui_text::text!("history_comments.comments_heading");
pub const CHANGE_LABEL: ui_text::Text = ui_text::text!("history_comments.change_label");
pub const COMMENT_LABEL: ui_text::Text = ui_text::text!("history_comments.comment_label");
pub const ADD_COMMENT_BUTTON: ui_text::Text = ui_text::text!("history_comments.add_comment_button");
pub const BOOKMARK_LABEL: ui_text::Text = ui_text::text!("history_comments.bookmark_label");
pub const ADD_BOOKMARK_BUTTON: ui_text::Text =
    ui_text::text!("history_comments.add_bookmark_button");
pub const NO_CHANGES: ui_text::Text = ui_text::text!("history_comments.no_changes");
/// The most changes listed in the section's table (the latest ones).
const MAX_SHOWN: usize = 100;

/// The section's state.
#[derive(Default)]
pub struct CommentsPanel {
    log: Option<Result<ChangeLog, String>>,
    /// The change the next comment or bookmark goes on (its ordinal).
    target: u64,
    comment: String,
    bookmark: String,
    comment_error: Option<String>,
    bookmark_error: Option<String>,
    status: Option<String>,
    was_open: bool,
}

impl CommentsPanel {
    fn reload(&mut self, dir: &Path, name: &str) {
        match ChangeLog::load(dir, name) {
            Ok(log) => {
                let last = (1..=log.len() as u64)
                    .rev()
                    .find(|&id| log.is_commentable(id));
                if self.target == 0 || log.entry(self.target).is_none() {
                    self.target = last.unwrap_or(0);
                }
                self.log = Some(Ok(log));
            }
            Err(e) => {
                self.log = Some(Err(ui_text::tr!(
                    "history_comments.the_change_history_could_not_be",
                    e = e
                )))
            }
        }
    }

    /// Draws the folded section. Returns `true` when a comment or bookmark was just added, so the
    /// history table above can read the file again.
    pub fn render(&mut self, ui: &mut egui::Ui, dir: &Path, name: &str) -> bool {
        let mut added = false;
        let response = egui::CollapsingHeader::new(COMMENTS_HEADING)
            .default_open(false)
            .show_remembered(ui, "history_trust/comments_and_bookmarks", |ui| {
                if !self.was_open || self.log.is_none() {
                    self.reload(dir, name);
                }
                self.was_open = true;
                added = self.body(ui, dir, name);
            });
        if response.body_returned.is_none() {
            self.was_open = false;
        }
        added
    }

    fn body(&mut self, ui: &mut egui::Ui, dir: &Path, name: &str) -> bool {
        let mut added = false;
        let log = match &self.log {
            Some(Ok(log)) => log,
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
                return false;
            }
            None => {
                ui.label(ui_text::tr!("history_comments.loading_the_change_history"));
                return false;
            }
        };
        let changes: Vec<u64> = (1..=log.len() as u64)
            .filter(|&id| log.is_commentable(id))
            .collect();
        if changes.is_empty() {
            ui.label(NO_CHANGES);
            return false;
        }
        let bookmarks = log.bookmarks();
        show_table(ui, log, &changes, &bookmarks);
        ui.separator();
        let describe = |id: u64| -> String {
            let e = log.entry(id);
            let text = e.map(|e| e.description.as_str()).unwrap_or("");
            format!("#{id}: {}", short(text))
        };
        let mut target = self.target;
        ui.horizontal(|ui| {
            let label = ui.label(CHANGE_LABEL);
            egui::ComboBox::from_id_source("comments_target")
                .width(420.0)
                .selected_text(describe(target))
                .show_ui(ui, |ui| {
                    for &id in changes.iter().rev().take(MAX_SHOWN) {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut target,
                            id,
                            describe(id),
                        )
                        .on_hover_text(ui_text::tr!(
                            "history_comments.comment_on_or_bookmark_this_change"
                        ));
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!(
                    "history_comments.choose_the_change_to_comment_on"
                ));
        });
        let mut comment_text = std::mem::take(&mut self.comment);
        ui.horizontal(|ui| {
            let label = ui.label(COMMENT_LABEL);
            ui.add(
                egui::TextEdit::multiline(&mut comment_text)
                    .desired_rows(2)
                    .desired_width(420.0)
                    .char_limit(MAX_COMMENT_CHARS),
            )
            .labelled_by(label.id)
            .on_hover_text(ui_text::tr!(
                "history_comments.type_a_comment_on_the_chosen"
            ));
        });
        if let Some(e) = &self.comment_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        let add_comment = ui
            .button(ADD_COMMENT_BUTTON)
            .on_hover_text(ui_text::tr!(
                "history_comments.save_the_comment_on_the_chosen"
            ))
            .clicked();
        let mut bookmark_text = std::mem::take(&mut self.bookmark);
        ui.horizontal(|ui| {
            let label = ui.label(BOOKMARK_LABEL);
            ui.add(
                egui::TextEdit::singleline(&mut bookmark_text)
                    .desired_width(240.0)
                    .char_limit(MAX_BOOKMARK_CHARS),
            )
            .labelled_by(label.id)
            .on_hover_text(ui_text::tr!("history_comments.type_a_name_for_a_bookmark"));
        });
        if let Some(e) = &self.bookmark_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        let add_bookmark = ui
            .button(ADD_BOOKMARK_BUTTON)
            .on_hover_text(ui_text::tr!("history_comments.name_this_point_so_it_is"))
            .clicked();
        if let Some(s) = &self.status {
            ui.label(s);
        }

        // Act after drawing, so the log borrow has ended.
        self.target = target;
        self.comment = comment_text;
        self.bookmark = bookmark_text;
        if add_comment {
            added |= self.add(dir, name, true);
        }
        if add_bookmark {
            added |= self.add(dir, name, false);
        }
        added
    }

    fn add(&mut self, dir: &Path, name: &str, comment: bool) -> bool {
        let Some(Ok(log)) = &self.log else {
            return false;
        };
        let problem = if comment {
            log.comment_problem(self.target, &self.comment)
        } else {
            log.bookmark_problem(self.target, &self.bookmark)
        };
        if comment {
            self.comment_error = problem.clone();
        } else {
            self.bookmark_error = problem.clone();
        }
        if problem.is_some() {
            self.status = None;
            return false;
        }
        let entry = if comment {
            ChangeEntry::comment(self.target, &self.comment)
        } else {
            ChangeEntry::bookmark(self.target, &self.bookmark)
        };
        match append_entry(dir, name, &entry) {
            Ok(()) => {
                self.status = Some(if comment {
                    ui_text::tr!(
                        "history_comments.comment_added_to_change_it_is",
                        target = self.target
                    )
                } else {
                    ui_text::tr!(
                        "history_comments.bookmark_added_at_change_it_is",
                        bookmark = self.bookmark.trim(),
                        target = self.target
                    )
                });
                if comment {
                    self.comment.clear();
                } else {
                    self.bookmark.clear();
                }
                self.reload(dir, name);
                true
            }
            Err(e) => {
                let message = ui_text::tr!("history_comments.could_not_save_it_the_history", e = e);
                if comment {
                    self.comment_error = Some(message);
                } else {
                    self.bookmark_error = Some(message);
                }
                false
            }
        }
    }
}

/// A change's description cut to one line of the pickers and the table, with an ellipsis.
fn short(text: &str) -> String {
    const MAX: usize = 60;
    if text.chars().count() > MAX {
        let cut: String = text.chars().take(MAX).collect();
        format!("{}…", cut.trim_end())
    } else {
        text.to_string()
    }
}

fn show_table(ui: &mut egui::Ui, log: &ChangeLog, changes: &[u64], bookmarks: &[Bookmark]) {
    let hidden = changes.len().saturating_sub(MAX_SHOWN);
    if hidden > 0 {
        ui.label(ui_text::tr!(
            "history_comments.the_latest_changes_are_listed_older",
            MAX_SHOWN = MAX_SHOWN,
            hidden = hidden
        ));
    }
    egui::Grid::new("comments_table")
        .striped(true)
        .max_col_width(300.0)
        .num_columns(3)
        .show(ui, |ui| {
            ui.strong(ui_text::tr!("history_comments.change_label"));
            ui.strong(ui_text::tr!("history_comments.comments"));
            ui.strong(ui_text::tr!("history_comments.bookmarks"));
            ui.end_row();
            for &id in changes.iter().skip(hidden) {
                let e = log.entry(id);
                ui.label(format!(
                    "#{id}: {}",
                    short(e.map(|e| e.description.as_str()).unwrap_or(""))
                ));
                let comments: Vec<String> = log
                    .comments_on(id)
                    .iter()
                    .filter_map(|c| c.justification.clone())
                    .collect();
                ui.label(if comments.is_empty() {
                    "none".to_string()
                } else {
                    comments.join(" | ")
                });
                let marks: Vec<&str> = bookmarks
                    .iter()
                    .filter(|b| b.at == id)
                    .map(|b| b.name.as_str())
                    .collect();
                ui.label(if marks.is_empty() {
                    "none".to_string()
                } else {
                    marks.join(", ")
                });
                ui.end_row();
            }
        });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn texts(shapes: &[egui::epaint::ClippedShape]) -> String {
        fn walk(shape: &egui::Shape, out: &mut String) {
            match shape {
                egui::Shape::Text(t) => {
                    out.push_str(&t.galley.job.text);
                    out.push('\n');
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = String::new();
        shapes.iter().for_each(|s| walk(&s.shape, &mut out));
        out
    }

    /// Draws `body` for two frames (a grid is only drawn on its second) and returns every text
    /// on screen in the last.
    pub(crate) fn frame(mut body: impl FnMut(&mut egui::Ui)) -> String {
        let ctx = egui::Context::default();
        let mut last = String::new();
        for _ in 0..2 {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 900.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| body(ui));
                },
            );
            last = texts(&out.shapes);
        }
        last
    }

    fn project(label: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orion-phy41-ui-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// PHY-41: a comment and a bookmark added in the section show on screen, are refused with
    /// the fix when wrong, and are still there for a freshly started panel (a restart).
    #[test]
    fn test_phy_41_comment_and_bookmark_show_in_the_history_view_and_after_a_restart() {
        let dir = project("restart");
        for n in 1..=3 {
            append_entry(
                &dir,
                "wing",
                &ChangeEntry::field_edit("Speed", "1", n.to_string()),
            )
            .unwrap();
        }
        let mut panel = CommentsPanel::default();
        panel.reload(&dir, "wing");
        assert_eq!(panel.target, 3, "the latest change is chosen first");
        panel.target = 2;
        panel.comment = "Raised after the tunnel run".into();
        panel.bookmark = "Baseline".into();
        assert!(panel.add(&dir, "wing", true));
        assert!(panel.add(&dir, "wing", false));
        // A second bookmark of the same name is refused, in words next to the field.
        panel.bookmark = "baseline".into();
        assert!(!panel.add(&dir, "wing", false));
        let on_screen = frame(|ui| {
            panel.body(ui, &dir, "wing");
        });
        assert!(
            on_screen.contains("Raised after the tunnel run"),
            "{on_screen}"
        );
        assert!(on_screen.contains("Baseline"), "{on_screen}");
        assert!(on_screen.contains("already marks change #2"), "{on_screen}");
        assert!(on_screen.contains("Add comment") && on_screen.contains("Add bookmark"));

        // A new panel on the same files, as after closing and opening the app.
        let mut fresh = CommentsPanel::default();
        fresh.reload(&dir, "wing");
        let after = frame(|ui| {
            fresh.body(ui, &dir, "wing");
        });
        assert!(after.contains("Raised after the tunnel run"), "{after}");
        assert!(after.contains("Baseline"), "{after}");
        // And both are rows of the history the table shows.
        let log = ChangeLog::load(&dir, "wing").unwrap();
        assert_eq!(log.len(), 5);
        assert!(log
            .entry(4)
            .unwrap()
            .description
            .contains("Raised after the tunnel run"));
        assert!(log.entry(5).unwrap().description.contains("Baseline"));

        // An empty comment is refused with the fix.
        fresh.comment = "  ".into();
        assert!(!fresh.add(&dir, "wing", true));
        let refused = frame(|ui| {
            fresh.body(ui, &dir, "wing");
        });
        assert!(refused.contains("The comment is empty"), "{refused}");
    }

    #[test]
    fn test_phy_41_a_project_with_no_change_says_so() {
        let dir = project("empty");
        let mut panel = CommentsPanel::default();
        panel.reload(&dir, "wing");
        let shown = frame(|ui| {
            panel.body(ui, &dir, "wing");
        });
        assert!(shown.contains(NO_CHANGES.get()), "{shown}");
    }
}
