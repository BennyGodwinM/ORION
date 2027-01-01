//! Settings > Shortcuts (UIX-27): every command with its shortcut, a search box, one text field
//! per command, and a warning next to any shortcut that two commands share. The same values are
//! kept in `shortcuts.txt` (see `keymap`); the screen and the file are two views of one keymap.
//!
//! A modal dialog like Settings > General: focus moves into it, Tab stays inside it, Escape
//! closes it. Save stores all the fields or, when one holds an unusable shortcut, none: the
//! problem and the fix show next to that field and focus moves to the first of them.

use crate::keymap::{entries, Keymap, LineProblem, Shortcut};
use crate::widgets::group::GroupExt;
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::tool_button::{self, Icon};
use std::collections::BTreeMap;

pub const SHORTCUTS_TITLE: ui_text::Text = ui_text::text!("shortcuts_settings.shortcuts_title");
pub const SEARCH_LABEL: ui_text::Text = ui_text::text!("shortcuts_settings.search_label");
pub const SAVE_LABEL: ui_text::Text = ui_text::text!("shortcuts_settings.save_label");
pub const CLOSE_LABEL: ui_text::Text = ui_text::text!("shortcuts_settings.close_label");
pub const RESET_ALL_LABEL: ui_text::Text = ui_text::text!("shortcuts_settings.reset_all_label");
pub const RESET_LABEL: ui_text::Text = ui_text::text!("shortcuts_settings.reset_label");
pub const RELOAD_LABEL: ui_text::Text = ui_text::text!("shortcuts_settings.reload_label");
/// Shown when no command matches the search.
pub const NO_MATCH: ui_text::Text = ui_text::text!("shortcuts_settings.no_match");

/// What the screen did this frame that the app shell acts on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutsAction {
    /// "Save" stored a new keymap.
    pub saved: Option<Keymap>,
    /// "Reload from file" was pressed: the shell reads `shortcuts.txt` again.
    pub reload: bool,
}

#[derive(Default)]
pub struct ShortcutsScreen {
    pub open: bool,
    search: String,
    /// The field text for each command (what is typed, valid or not).
    fields: BTreeMap<&'static str, String>,
    /// Commands whose field was refused by the last Save.
    refused: Vec<&'static str>,
    focus_first_refused: bool,
    /// Lines of the file that could not be used (shown at the top).
    pub file_problems: Vec<LineProblem>,
    /// What the last Save or reload did, shown under the title.
    pub notice: Option<String>,
    needs_initial_focus: bool,
    modal_focus: ModalFocus,
    return_focus: Option<egui::Id>,
}

fn field_text(keymap: &Keymap, name: &str) -> String {
    keymap
        .get(name)
        .map_or_else(|| "none".to_string(), |s| s.to_string())
}

/// What a field's text means: a shortcut, no shortcut, or a problem (named, with the fix).
fn read_field(text: &str) -> Result<Option<Shortcut>, String> {
    if text.trim().eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    Shortcut::parse(text).map(Some)
}

impl ShortcutsScreen {
    /// The id of one command's field (tests and the focus on a refused value).
    pub fn field_id(name: &str) -> egui::Id {
        egui::Id::new(("shortcut_field", name))
    }

    pub fn search_id() -> egui::Id {
        egui::Id::new("shortcuts_search")
    }

    /// Closes the page for a switch to another Settings page, and returns the control that
    /// opened Settings so the next page hands focus back to it when it closes.
    pub fn hand_over(&mut self) -> Option<egui::Id> {
        self.open = false;
        self.return_focus.take()
    }

    /// Opens the screen on the keymap in force; `invoker` gets focus back when it closes.
    pub fn open_screen(
        &mut self,
        keymap: &Keymap,
        problems: Vec<LineProblem>,
        invoker: Option<egui::Id>,
    ) {
        self.open = true;
        self.return_focus = invoker;
        self.search.clear();
        self.notice = None;
        self.refused.clear();
        self.focus_first_refused = false;
        self.needs_initial_focus = true;
        self.show_keymap(keymap, problems);
    }

    /// Fills the fields from `keymap` (after a reload, or on opening).
    pub fn show_keymap(&mut self, keymap: &Keymap, problems: Vec<LineProblem>) {
        self.fields = entries()
            .iter()
            .map(|e| (e.name, field_text(keymap, e.name)))
            .collect();
        self.file_problems = problems;
        self.refused.clear();
    }

    /// Types `text` into a command's field, as the user would (tests).
    pub fn type_into(&mut self, name: &str, text: &str) {
        if let Some(slot) = self.fields.iter_mut().find(|(n, _)| **n == name) {
            *slot.1 = text.to_string();
        }
    }

    pub fn set_search(&mut self, text: &str) {
        self.search = text.to_string();
    }

    /// The keymap the fields describe, or the commands whose text cannot be used.
    pub fn read_all(&self) -> Result<Keymap, Vec<(&'static str, String)>> {
        let mut map = Keymap::default();
        let mut bad = Vec::new();
        for e in entries() {
            let text = self.fields.get(e.name).map_or("", |t| t.as_str());
            match read_field(text) {
                Ok(s) => map.set(e.name, s),
                Err(problem) => bad.push((e.name, problem)),
            }
        }
        if bad.is_empty() {
            Ok(map)
        } else {
            Err(bad)
        }
    }

    /// Stores the fields (all or none). Returns the new keymap when stored.
    pub fn save(&mut self) -> Option<Keymap> {
        match self.read_all() {
            Ok(map) => {
                self.refused.clear();
                let n = map.conflicts().len();
                self.notice = Some(if n == 0 {
                    ui_text::tr!("shortcuts_settings.shortcuts_saved").to_string()
                } else {
                    ui_text::tr!(
                        "shortcuts_settings.shortcuts_saved_shortcut_used_by_more",
                        n = n,
                        tr = if n == 1 {
                            ui_text::tr!("shortcuts_settings.is")
                        } else {
                            ui_text::tr!("shortcuts_settings.s_are")
                        }
                    )
                });
                Some(map)
            }
            Err(bad) => {
                self.refused = bad.iter().map(|(n, _)| *n).collect();
                self.focus_first_refused = true;
                self.notice = None;
                None
            }
        }
    }

    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.open {
            self.modal_focus.filter_input(raw_input);
        }
    }

    fn visible(&self) -> Vec<crate::keymap::Entry> {
        entries()
            .into_iter()
            .filter(|e| {
                crate::command_palette::match_rank(e.name, &self.search).is_some()
                    || crate::command_palette::match_rank(ui_text::name_shown(e.name), &self.search)
                        .is_some()
                    || e.group
                        .to_lowercase()
                        .contains(&self.search.trim().to_lowercase())
            })
            .collect()
    }

    pub fn render(&mut self, ctx: &egui::Context) -> ShortcutsAction {
        let mut action = ShortcutsAction::default();
        if !self.open {
            return action;
        }
        let mut order: Vec<egui::Id> = Vec::new();
        let (mut save, mut reload, mut reset_all) = (false, false, false);
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut reset_one: Option<&'static str> = None;
        let pending = self.read_all();
        let pending_map = pending.clone().unwrap_or_default();
        let visible = self.visible();
        modal::backdrop(ctx, "shortcuts_settings_backdrop");
        modal::dialog_window(SHORTCUTS_TITLE.get()).show(ctx, |ui| {
            ui.set_max_width(640.0);
            ui.heading(SHORTCUTS_TITLE);
            crate::widgets::settings_nav::show(
                ui,
                crate::widgets::settings_nav::SettingsPage::Shortcuts,
                &mut order,
            );
            if let Some(notice) = &self.notice {
                ui.label(notice);
            }
            for problem in &self.file_problems {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(ui_text::tr!("shortcuts_settings.shortcuts_txt_that_line_was_ignored", problem = problem))
                        .color(ui.visuals().warn_fg_color),
                    )
                    .wrap(),
                );
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                tool_button::icon_mark(ui, Icon::Search, SEARCH_LABEL.get());
                let label = ui.label(SEARCH_LABEL);
                let search = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.search)
                            .id(Self::search_id())
                            .desired_width(240.0),
                    )
                    .on_hover_text(ui_text::tr!("shortcuts_settings.type_to_show_only_the_matching"))
                    .labelled_by(label.id);
                order.push(search.id);
            });
            ui.add_space(4.0);
            if visible.is_empty() {
                ui.label(NO_MATCH);
            }
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    // UIX-37: more than 12 commands are grouped by menu, each group collapsible.
                    let mut groups: Vec<&str> = Vec::new();
                    for e in &visible {
                        if !groups.contains(&e.group) {
                            groups.push(e.group);
                        }
                    }
                    for group in groups {
                        let header_at = order.len();
                        let section = egui::CollapsingHeader::new(ui_text::name_shown(group))
                            .default_open(true)
                            .show_remembered(ui, &format!("shortcuts/{group}"), |ui| {
                                for e in visible.iter().filter(|e| e.group == group) {
                                    ui.horizontal(|ui| {
                                        let label = ui.label(format!(
                                            "{}  ·  {}",
                                            ui_text::name_shown(e.name),
                                            ui_text::name_shown(e.group)
                                        ));
                                        let text = self.fields.entry(e.name).or_default();
                                        let field = ui
                                            .add(
                                                egui::TextEdit::singleline(text)
                                                    .id(Self::field_id(e.name))
                                                    .desired_width(180.0),
                                            )
                                            .on_hover_text(
                                                ui_text::tr!("shortcuts_settings.type_the_key_combination_for_this"),
                                            )
                                            .labelled_by(label.id);
                                        order.push(field.id);
                                        if self.focus_first_refused
                                            && self.refused.first().copied() == Some(e.name)
                                        {
                                            field.request_focus();
                                            self.focus_first_refused = false;
                                            self.needs_initial_focus = false;
                                        }
                                        let reset = ui.button(RESET_LABEL).on_hover_text(
                                            ui_text::tr!("shortcuts_settings.return_this_command_to_its_usual"),
                                        );
                                        order.push(reset.id);
                                        if reset.clicked() {
                                            reset_one = Some(e.name);
                                        }
                                    });
                                    let text = self.fields.get(e.name).cloned().unwrap_or_default();
                                    match read_field(&text) {
                                        Err(problem) => {
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(problem)
                                                        .color(ui.visuals().error_fg_color),
                                                )
                                                .wrap(),
                                            );
                                        }
                                        Ok(Some(s)) => {
                                            let others = pending_map.others_using(e.name, s);
                                            if !others.is_empty() {
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(ui_text::tr!("shortcuts_settings.is_also_used_by_change_one", s = s, others = others
                                                            .iter()
                                                            .map(|n| ui_text::name_shown(n))
                                                            .collect::<Vec<_>>()
                                                            .join(", ")))
                                                        .color(ui.visuals().warn_fg_color),
                                                    )
                                                    .wrap(),
                                                );
                                            }
                                        }
                                        Ok(None) => {}
                                    }
                                }
                            });
                        // The group's own header is reached by Tab before its fields.
                        order.insert(header_at, section.header_response.id);
                    }
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let s = tool_button::action_button(ui, Icon::Save, SAVE_LABEL.get())
                    .on_hover_text(ui_text::tr!("shortcuts_settings.keep_these_shortcuts"));
                let c = ui
                    .button(CLOSE_LABEL)
                    .on_hover_text(ui_text::tr!("shortcuts_settings.close_this_page_escape"));
                let r = ui
                    .button(RESET_ALL_LABEL)
                    .on_hover_text(ui_text::tr!("shortcuts_settings.return_every_command_to_its_usual"));
                let f = ui
                    .button(RELOAD_LABEL)
                    .on_hover_text(ui_text::tr!("shortcuts_settings.read_the_shortcuts_from_the_file"));
                order.extend([s.id, c.id, r.id, f.id]);
                if self.needs_initial_focus {
                    // The safe control first: closing changes nothing.
                    if c.has_focus() {
                        self.needs_initial_focus = false;
                    } else {
                        c.request_focus();
                    }
                }
                save |= s.clicked();
                close |= c.clicked();
                reset_all |= r.clicked();
                reload |= f.clicked();
            });
        });
        self.modal_focus.cycle(ctx, &order);
        if let Some(name) = reset_one {
            let default = Keymap::default();
            self.fields.insert(name, field_text(&default, name));
        }
        if reset_all {
            self.show_keymap(&Keymap::default(), Vec::new());
        }
        if save {
            action.saved = self.save();
        }
        if reload {
            action.reload = true;
        }
        if close {
            self.open = false;
            if let Some(id) = self.return_focus.take() {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened() -> ShortcutsScreen {
        let mut s = ShortcutsScreen::default();
        s.open_screen(&Keymap::default(), Vec::new(), None);
        s
    }

    #[test]
    fn test_uix_27_the_screen_starts_on_the_keymap_in_force() {
        let s = opened();
        assert_eq!(s.read_all().unwrap(), Keymap::default());
        assert_eq!(s.fields["Save Project"], "Ctrl+S");
        assert_eq!(s.fields["Export Case…"], "none");
    }

    #[test]
    fn test_uix_27_save_stores_all_fields_or_none() {
        let mut s = opened();
        s.type_into("Save Project", "Ctrl+Alt+S");
        s.type_into("Run Solver", "Q");
        assert!(s.save().is_none());
        assert_eq!(s.refused, vec!["Run Solver"]);
        s.type_into("Run Solver", "F6");
        let map = s.save().expect("both valid");
        assert_eq!(map.get("Save Project"), Shortcut::parse("Ctrl+Alt+S").ok());
        assert_eq!(map.get("Run Solver"), Shortcut::parse("F6").ok());
    }

    #[test]
    fn test_uix_27_search_narrows_the_list() {
        let mut s = opened();
        s.set_search("mesh");
        let names: Vec<&str> = s.visible().iter().map(|e| e.name).collect();
        assert!(names.contains(&"Generate Mesh"));
        assert!(!names.contains(&"Save Project"));
        s.set_search("zzzz");
        assert!(s.visible().is_empty());
    }
}
