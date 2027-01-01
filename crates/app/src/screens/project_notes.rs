//! PRJ-10 / PRJ-11: notes and tags on the open project, its study cases and its runs, and a
//! search over the folder's projects, cases and runs by name, tag, solver and kind. A folded
//! section of History & Trust; the files are `<project>.notes.json` (see `project_store::
//! annotations`) and the search is `project_search`.

use crate::project_search::{Item, Kind, Query};
use crate::widgets::group::GroupExt;
use crate::widgets::tool_button::{self, Icon};
use project_store::annotations::{tag_problem, Annotations, Target};
use std::path::Path;

pub const NOTES_HEADING: ui_text::Text = ui_text::text!("project_notes.notes_heading");
pub const NOTE_ON_LABEL: ui_text::Text = ui_text::text!("project_notes.note_on_label");
pub const NOTE_LABEL: ui_text::Text = ui_text::text!("project_notes.note_label");
pub const NEW_TAG_LABEL: ui_text::Text = ui_text::text!("project_notes.new_tag_label");
pub const ADD_TAG_BUTTON: ui_text::Text = ui_text::text!("project_notes.add_tag_button");
pub const SAVE_NOTE_BUTTON: ui_text::Text = ui_text::text!("project_notes.save_note_button");
pub const SEARCH_TEXT_LABEL: ui_text::Text = ui_text::text!("project_notes.search_text_label");
pub const SEARCH_TAG_LABEL: ui_text::Text = ui_text::text!("project_notes.search_tag_label");
pub const SEARCH_SOLVER_LABEL: ui_text::Text = ui_text::text!("project_notes.search_solver_label");
pub const SEARCH_KIND_LABEL: ui_text::Text = ui_text::text!("project_notes.search_kind_label");
pub const SEARCH_BUTTON: ui_text::Text = ui_text::text!("project_notes.search_button");
pub const NO_MATCHES: ui_text::Text = ui_text::text!("project_notes.no_matches");
/// The most matches listed on screen.
const MAX_SHOWN: usize = 200;

/// The section's state.
#[derive(Default)]
pub struct NotesPanel {
    /// Every project, case and run in the project's folder (refreshed on Search and on Save).
    items: Vec<Item>,
    loaded_for: Option<(std::path::PathBuf, String)>,
    /// What the note being edited is on: an index into `items`.
    target: usize,
    text: String,
    tags: Vec<String>,
    new_tag: String,
    tag_error: Option<String>,
    status: Option<String>,
    query_text: String,
    query_tag: String,
    query_solver: String,
    query_kind: Option<Kind>,
    results: Option<Vec<usize>>,
}

fn target_of(item: &Item) -> Target {
    match item.kind {
        Kind::Project => Target::Project,
        Kind::Case => Target::Case(item.id.clone()),
        Kind::Run => Target::Run(item.id.clone()),
    }
}

fn describe(item: &Item) -> String {
    match item.kind {
        Kind::Project => ui_text::tr!("project_notes.this_project").to_string(),
        Kind::Case if item.label.is_empty() => ui_text::tr!("project_notes.case", id = item.id),
        Kind::Case => ui_text::tr!("project_notes.case_2", id = item.id, label = item.label),
        Kind::Run => ui_text::tr!("project_notes.run", id = item.id, label = item.label),
    }
}

impl NotesPanel {
    fn refresh(&mut self, dir: &Path) {
        self.items = crate::project_search::index(dir);
        self.results = None;
    }

    /// The items of the open project (the project, then its cases and runs), as indices.
    fn own(&self, name: &str) -> Vec<usize> {
        (0..self.items.len())
            .filter(|&i| self.items[i].project == name)
            .collect()
    }

    fn load_target(&mut self) {
        if let Some(item) = self.items.get(self.target) {
            self.text = item.notes.clone();
            self.tags = item.tags.clone();
        }
        self.new_tag.clear();
        self.tag_error = None;
    }

    /// Writes the draft note and tags of the selected item.
    fn save(&mut self, dir: &Path, name: &str) {
        let Some(item) = self.items.get(self.target) else {
            return;
        };
        let target = target_of(item);
        let result = (|| -> Result<(), String> {
            let mut notes = Annotations::load(dir, name)
                .map_err(|e| ui_text::tr!("project_notes.the_notes_could_not_be_read", e = e))?;
            notes.set_text(&target, &self.text)?;
            for old in notes.note(&target).tags {
                if !self.tags.iter().any(|t| t.eq_ignore_ascii_case(&old)) {
                    notes.remove_tag(&target, &old);
                }
            }
            for tag in &self.tags {
                notes.add_tag(&target, tag)?;
            }
            notes
                .save(dir, name)
                .map_err(|e| ui_text::tr!("project_notes.the_notes_could_not_be_written", e = e))
        })();
        match result {
            Ok(()) => {
                self.status = Some(ui_text::tr!("project_notes.note_saved_it_is_kept_with").into());
                let keep = (
                    self.items[self.target].kind,
                    self.items[self.target].id.clone(),
                );
                self.refresh(dir);
                self.target = self
                    .items
                    .iter()
                    .position(|i| i.project == name && (i.kind, i.id.clone()) == keep)
                    .unwrap_or(0);
            }
            Err(e) => {
                self.status = Some(ui_text::tr!(
                    "project_notes.could_not_save_the_note_check",
                    e = e,
                    SAVE_NOTE_BUTTON = SAVE_NOTE_BUTTON
                ));
            }
        }
    }

    /// Draws the folded section for the open project in `dir`.
    pub fn render(&mut self, ui: &mut egui::Ui, dir: &Path, name: &str) {
        egui::CollapsingHeader::new(NOTES_HEADING)
            .default_open(false)
            .show_remembered(ui, "project_notes/notes_tags_and_search", |ui| {
                let key = (dir.to_path_buf(), name.to_string());
                if self.loaded_for.as_ref() != Some(&key) {
                    self.refresh(dir);
                    self.loaded_for = Some(key);
                    self.target = self.own(name).first().copied().unwrap_or(0);
                    self.load_target();
                }
                self.render_notes(ui, dir, name);
                ui.separator();
                self.render_search(ui, dir);
            });
    }

    fn render_notes(&mut self, ui: &mut egui::Ui, dir: &Path, name: &str) {
        let own = self.own(name);
        if own.is_empty() {
            ui.label(ui_text::tr!("project_notes.this_project_has_no_saved_file"));
            return;
        }
        ui.horizontal(|ui| {
            let label = ui.label(NOTE_ON_LABEL);
            let shown = self
                .items
                .get(self.target)
                .map(describe)
                .unwrap_or_default();
            let mut chosen = self.target;
            egui::ComboBox::from_id_source("notes_target")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for &i in &own {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut chosen,
                            i,
                            describe(&self.items[i]),
                        )
                        .on_hover_text(ui_text::tr!("project_notes.attach_the_note_to_this_item"));
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!("project_notes.choose_what_the_note_is_about"));
            if chosen != self.target {
                self.target = chosen;
                self.load_target();
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label(NOTE_LABEL);
            ui.add(
                egui::TextEdit::multiline(&mut self.text)
                    .desired_rows(3)
                    .desired_width(420.0),
            )
            .labelled_by(label.id)
            .on_hover_text(ui_text::tr!("project_notes.type_the_note_to_keep_with"));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(ui_text::tr!("project_notes.tags"));
            if self.tags.is_empty() {
                ui.label(ui_text::tr!("project_notes.none"));
            }
            let mut remove = None;
            for (i, tag) in self.tags.iter().enumerate() {
                if tool_button::action_button(ui, Icon::Delete, tag)
                    .on_hover_text(ui_text::tr!("project_notes.remove_the_tag", tag = tag))
                    .clicked()
                {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                self.tags.remove(i);
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label(NEW_TAG_LABEL);
            let edit = ui
                .add(egui::TextEdit::singleline(&mut self.new_tag).desired_width(160.0))
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!("project_notes.type_a_tag_then_press_enter"));
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui
                .button(ADD_TAG_BUTTON)
                .on_hover_text(ui_text::tr!("project_notes.add_the_typed_tag_to_this"))
                .clicked()
                || enter
            {
                match tag_problem(&self.new_tag) {
                    Some(p) => self.tag_error = Some(p),
                    None => {
                        let tag = self.new_tag.trim().to_string();
                        if !self.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                            self.tags.push(tag);
                        }
                        self.new_tag.clear();
                        self.tag_error = None;
                    }
                }
            }
        });
        if let Some(e) = &self.tag_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if tool_button::action_button(ui, Icon::Save, SAVE_NOTE_BUTTON.get())
            .on_hover_text(ui_text::tr!("project_notes.save_the_note_and_its_tags"))
            .clicked()
        {
            self.save(dir, name);
        }
        if let Some(s) = &self.status {
            ui.label(s);
        }
    }

    fn render_search(&mut self, ui: &mut egui::Ui, dir: &Path) {
        ui.label(
            egui::RichText::new(ui_text::tr!(
                "project_notes.search_this_folder_s_projects_cases"
            ))
            .strong(),
        );
        let row = |ui: &mut egui::Ui, label: &str, value: &mut String| {
            ui.horizontal(|ui| {
                let l = ui.label(label);
                ui.add(egui::TextEdit::singleline(value).desired_width(200.0))
                    .labelled_by(l.id)
                    .on_hover_text(crate::widgets::enter_hover(label));
            });
        };
        row(ui, SEARCH_TEXT_LABEL.get(), &mut self.query_text);
        row(ui, SEARCH_TAG_LABEL.get(), &mut self.query_tag);
        row(ui, SEARCH_SOLVER_LABEL.get(), &mut self.query_solver);
        ui.horizontal(|ui| {
            let label = ui.label(SEARCH_KIND_LABEL);
            let shown = self
                .query_kind
                .map_or(ui_text::tr!("project_notes.any"), Kind::label);
            egui::ComboBox::from_id_source("notes_search_kind")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut self.query_kind,
                        None,
                        ui_text::tr!("project_notes.any"),
                    )
                    .on_hover_text(ui_text::tr!("project_notes.search_notes_on_every_kind_of"));
                    for k in [Kind::Project, Kind::Case, Kind::Run] {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.query_kind,
                            Some(k),
                            k.label(),
                        )
                        .on_hover_text(crate::option_hints::search_kind(k));
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(ui_text::tr!("project_notes.choose_which_kind_of_item_to"));
        });
        if tool_button::action_button(ui, Icon::Search, SEARCH_BUTTON.get())
            .on_hover_text(ui_text::tr!("project_notes.find_notes_that_match_all_the"))
            .clicked()
        {
            self.refresh(dir);
            let query = Query {
                text: self.query_text.clone(),
                tags: (!self.query_tag.trim().is_empty())
                    .then(|| self.query_tag.clone())
                    .into_iter()
                    .collect(),
                solver: (!self.query_solver.trim().is_empty()).then(|| self.query_solver.clone()),
                kind: self.query_kind,
                ..Default::default()
            };
            let found = crate::project_search::search(&self.items, &query);
            self.results = Some(
                found
                    .iter()
                    .filter_map(|f| self.items.iter().position(|i| std::ptr::eq(i, *f)))
                    .collect(),
            );
        }
        match &self.results {
            None => {}
            Some(r) if r.is_empty() => {
                ui.label(NO_MATCHES);
            }
            Some(r) => {
                ui.label(ui_text::tr!(
                    "project_notes.match",
                    r = r.len(),
                    else_value = if r.len() == 1 { "" } else { "es" }
                ));
                for &i in r.iter().take(MAX_SHOWN) {
                    let it = &self.items[i];
                    ui.label(format!(
                        "{} · {} · {}{}{}",
                        it.project,
                        describe(it),
                        it.solver
                            .as_deref()
                            .unwrap_or(ui_text::tr!("project_notes.no_solver")),
                        if it.tags.is_empty() {
                            String::new()
                        } else {
                            ui_text::tr!("project_notes.tags_2", tags = it.tags.join(", "))
                        },
                        it.notes
                            .lines()
                            .next()
                            .map_or(String::new(), |l| format!(" · {l}")),
                    ));
                }
                if r.len() > MAX_SHOWN {
                    ui.label(ui_text::tr!(
                        "project_notes.showing_the_first_narrow_the_search",
                        MAX_SHOWN = MAX_SHOWN
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(label: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orion-notes-ui-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Wing Study.orion.json"), "{}").unwrap();
        let system = d.join("Wing Study.case/system");
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(system.join("controlDict"), "application simpleFoam;\n").unwrap();
        let case = d.join("Wing Study.study/case-001");
        std::fs::create_dir_all(&case).unwrap();
        std::fs::write(
            case.join(crate::study_run::CASE_RECORD),
            "{\"label\": \"alpha = 4\", \"parameters\": {\"alpha\": 4}}",
        )
        .unwrap();
        d
    }

    /// Every text the frame painted, joined.
    fn painted_text(f: impl FnOnce(&mut egui::Ui)) -> String {
        let ctx = egui::Context::default();
        let mut f = Some(f);
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| (f.take().unwrap())(ui));
        });
        let mut out = String::new();
        for clipped in &output.shapes {
            if let egui::epaint::Shape::Text(t) = &clipped.shape {
                out.push_str(t.galley.text());
                out.push('\n');
            }
        }
        out
    }

    /// PRJ-10: a note and tags saved on a case are there after a restart (a new panel) and are
    /// shown for that case.
    #[test]
    fn test_prj_10_a_saved_note_and_tags_are_shown_again_after_a_restart() {
        let d = folder("save");
        let mut panel = NotesPanel::default();
        panel.refresh(&d);
        let case = panel
            .items
            .iter()
            .position(|i| i.kind == Kind::Case)
            .unwrap();
        panel.target = case;
        panel.load_target();
        panel.text = "Separates near the flap".into();
        panel.tags = vec!["stall".into(), "q3".into()];
        panel.save(&d, "Wing Study");
        assert!(panel.status.as_deref().unwrap().starts_with("Note saved"));

        let mut again = NotesPanel::default();
        again.refresh(&d);
        again.target = again
            .items
            .iter()
            .position(|i| i.kind == Kind::Case)
            .unwrap();
        again.load_target();
        assert_eq!(again.text, "Separates near the flap");
        assert_eq!(again.tags, vec!["stall".to_string(), "q3".to_string()]);
        let shown = painted_text(|ui| again.render_notes(ui, &d, "Wing Study"));
        assert!(shown.contains("Case case-001 (alpha = 4)"), "{shown}");
        assert!(
            shown.lines().any(|l| l == "stall") && shown.contains(NEW_TAG_LABEL.get()),
            "{shown}"
        );
        // Removing a tag and saving drops it from the file.
        again.tags.retain(|t| t != "stall");
        again.save(&d, "Wing Study");
        let notes = Annotations::load(&d, "Wing Study").unwrap();
        assert_eq!(
            notes.note(&Target::Case("case-001".into())).tags,
            vec!["q3"]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// PRJ-11: the form's options find the note by a word and the tag, list the match, and an
    /// unmatched search says so and what to do.
    #[test]
    fn test_prj_11_the_search_form_lists_matches_and_says_when_there_are_none() {
        let d = folder("search");
        let mut notes = Annotations::default();
        notes
            .set_text(&Target::Project, "Flap hinge study")
            .unwrap();
        notes.add_tag(&Target::Project, "review").unwrap();
        notes.save(&d, "Wing Study").unwrap();
        let mut panel = NotesPanel::default();
        panel.refresh(&d);
        // The Search button's work, without a click.
        panel.query_text = "hinge".into();
        panel.query_solver = "simpleFoam".into();
        let found = crate::project_search::search(
            &panel.items,
            &Query {
                text: panel.query_text.clone(),
                solver: Some(panel.query_solver.clone()),
                ..Default::default()
            },
        );
        panel.results = Some(
            found
                .iter()
                .filter_map(|f| panel.items.iter().position(|i| std::ptr::eq(i, *f)))
                .collect(),
        );
        let shown = painted_text(|ui| panel.render_search(ui, &d));
        assert!(shown.contains("1 match"), "{shown}");
        assert!(
            shown.contains("This project · simpleFoam · tags: review · Flap hinge study"),
            "{shown}"
        );
        for label in [
            SEARCH_TEXT_LABEL,
            SEARCH_TAG_LABEL,
            SEARCH_SOLVER_LABEL,
            SEARCH_KIND_LABEL,
        ] {
            assert!(shown.contains(label.get()), "{label}");
        }
        panel.results = Some(Vec::new());
        let none = painted_text(|ui| panel.render_search(ui, &d));
        assert!(none.contains(NO_MATCHES.get()), "{none}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
