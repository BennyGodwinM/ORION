//! Settings > All settings (UIX-27): every setting with its group, a search box and one text
//! field each. The same values are kept in `settings.txt` (see `app_settings`); the screen and
//! the file are two views of one list of values.
//!
//! A modal dialog like Settings > Shortcuts: focus moves into it, Tab stays inside it, Escape
//! closes it. Save stores all the fields or, when one holds an unusable value, none: the
//! problem and the fix show next to that field and focus moves to the first of them.

use crate::app_settings::{check, def, LineProblem, Values, DEFS};
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::tool_button::{self, Icon};
use std::collections::BTreeMap;

pub const ALL_SETTINGS_TITLE: ui_text::Text = ui_text::text!("all_settings.all_settings_title");
pub const SEARCH_LABEL: ui_text::Text = ui_text::text!("all_settings.search_label");
pub const SAVE_LABEL: ui_text::Text = ui_text::text!("all_settings.save_label");
pub const CLOSE_LABEL: ui_text::Text = ui_text::text!("all_settings.close_label");
pub const RESET_ALL_LABEL: ui_text::Text = ui_text::text!("all_settings.reset_all_label");
pub const RESET_LABEL: ui_text::Text = ui_text::text!("all_settings.reset_label");
pub const RELOAD_LABEL: ui_text::Text = ui_text::text!("all_settings.reload_label");
pub const NO_MATCH: ui_text::Text = ui_text::text!("all_settings.no_match");

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AllSettingsAction {
    /// "Save" stored these values.
    pub saved: Option<Values>,
    /// "Reload from file" was pressed: the shell reads `settings.txt` again.
    pub reload: bool,
}

#[derive(Default)]
pub struct AllSettingsScreen {
    pub open: bool,
    search: String,
    /// The field text for each setting (what is typed, valid or not).
    fields: BTreeMap<&'static str, String>,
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

impl AllSettingsScreen {
    pub fn field_id(name: &str) -> egui::Id {
        egui::Id::new(("setting_field", name))
    }

    pub fn search_id() -> egui::Id {
        egui::Id::new("all_settings_search")
    }

    /// Closes the page for a switch to another Settings page, and returns the control that
    /// opened Settings so the next page hands focus back to it when it closes.
    pub fn hand_over(&mut self) -> Option<egui::Id> {
        self.open = false;
        self.return_focus.take()
    }

    /// Opens the screen on `values`; `invoker` gets focus back when it closes.
    pub fn open_screen(
        &mut self,
        values: &Values,
        problems: Vec<LineProblem>,
        invoker: Option<egui::Id>,
    ) {
        self.open = true;
        self.return_focus = invoker;
        self.search.clear();
        self.notice = None;
        self.needs_initial_focus = true;
        self.focus_first_refused = false;
        self.show_values(values, problems);
    }

    /// Fills the fields from `values` (after a reload, or on opening).
    pub fn show_values(&mut self, values: &Values, problems: Vec<LineProblem>) {
        self.fields = DEFS
            .iter()
            .map(|d| (d.name, values.get(d.name).to_string()))
            .collect();
        self.file_problems = problems;
        self.refused.clear();
    }

    /// Types `text` into a setting's field, as the user would (tests).
    pub fn type_into(&mut self, name: &str, text: &str) {
        if let Some(d) = def(name) {
            self.fields.insert(d.name, text.to_string());
        }
    }

    pub fn set_search(&mut self, text: &str) {
        self.search = text.to_string();
    }

    /// The values the fields describe, or the settings whose text cannot be used.
    pub fn read_all(&self) -> Result<Values, Vec<(&'static str, String)>> {
        let mut values = Values::default();
        let mut bad = Vec::new();
        for d in &DEFS {
            let text = self.fields.get(d.name).map_or("", |t| t.as_str());
            match check(d, text) {
                Ok(canonical) => {
                    let _ = values.set(d.name, &canonical);
                }
                Err(problem) => bad.push((d.name, problem)),
            }
        }
        if bad.is_empty() {
            Ok(values)
        } else {
            Err(bad)
        }
    }

    /// Stores the fields (all or none). Returns the values when stored.
    pub fn save(&mut self) -> Option<Values> {
        match self.read_all() {
            Ok(values) => {
                self.refused.clear();
                self.notice =
                    Some(ui_text::tr!("all_settings.settings_saved_to_settings_txt").to_string());
                // Show the canonical spelling of what was typed.
                self.show_values(&values, Vec::new());
                Some(values)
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

    fn visible(&self) -> Vec<&'static crate::app_settings::Def> {
        let needle = self.search.trim().to_lowercase();
        DEFS.iter()
            .filter(|d| {
                needle.is_empty()
                    || d.name.to_lowercase().contains(&needle)
                    || ui_text::name_shown(d.name).to_lowercase().contains(&needle)
                    || d.group.to_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn render(&mut self, ctx: &egui::Context) -> AllSettingsAction {
        let mut action = AllSettingsAction::default();
        if !self.open {
            return action;
        }
        let mut order: Vec<egui::Id> = Vec::new();
        let (mut save, mut reload, mut reset_all) = (false, false, false);
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut reset_one: Option<&'static str> = None;
        let visible = self.visible();
        modal::backdrop(ctx, "all_settings_backdrop");
        modal::dialog_window(ALL_SETTINGS_TITLE.get()).show(ctx, |ui| {
            ui.set_max_width(640.0);
            ui.heading(ALL_SETTINGS_TITLE);
            crate::widgets::settings_nav::show(
                ui,
                crate::widgets::settings_nav::SettingsPage::AllSettings,
                &mut order,
            );
            if let Some(notice) = &self.notice {
                ui.label(notice);
            }
            for problem in &self.file_problems {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(ui_text::tr!(
                            "all_settings.settings_txt_that_line_was_ignored",
                            problem = problem
                        ))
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
                    .on_hover_text(ui_text::tr!("all_settings.type_to_show_only_the_matching"))
                    .labelled_by(label.id);
                order.push(search.id);
            });
            ui.add_space(4.0);
            if visible.is_empty() {
                ui.label(NO_MATCH);
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for d in &visible {
                        ui.horizontal(|ui| {
                            let label = ui.label(format!(
                                "{}  ·  {}",
                                ui_text::name_shown(d.name),
                                ui_text::name_shown(d.group)
                            ));
                            let text = self.fields.entry(d.name).or_default();
                            let field = ui
                                .add(
                                    egui::TextEdit::singleline(text)
                                        .id(Self::field_id(d.name))
                                        // UIX-16: wide enough for "Follow system" at any text size.
                                        .desired_width(
                                            (ui.text_style_height(&egui::TextStyle::Body) * 9.5)
                                                .max(130.0),
                                        ),
                                )
                                .on_hover_text(ui_text::tr!(
                                    "all_settings.type_the_value_of_this_setting"
                                ))
                                .labelled_by(label.id);
                            order.push(field.id);
                            if self.focus_first_refused
                                && self.refused.first().copied() == Some(d.name)
                            {
                                field.request_focus();
                                self.focus_first_refused = false;
                                self.needs_initial_focus = false;
                            }
                            let reset = ui.button(RESET_LABEL).on_hover_text(ui_text::tr!(
                                "all_settings.the_default_is",
                                d = ui_text::name_shown(d.name),
                                hint = d.kind.hint(),
                                default = d.default
                            ));
                            order.push(reset.id);
                            if reset.clicked() {
                                reset_one = Some(d.name);
                            }
                        });
                        ui.weak(ui_text::tr!("all_settings.accepts", hint = d.kind.hint()));
                        let text = self.fields.get(d.name).cloned().unwrap_or_default();
                        if let Err(problem) = check(d, &text) {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(problem).color(ui.visuals().error_fg_color),
                                )
                                .wrap(),
                            );
                        }
                    }
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let s = tool_button::action_button(ui, Icon::Save, SAVE_LABEL.get())
                    .on_hover_text(ui_text::tr!("all_settings.keep_these_settings"));
                let c = ui.button(CLOSE_LABEL).on_hover_text(ui_text::tr!(
                    "all_settings.close_without_saving_these_settings"
                ));
                let r = ui.button(RESET_ALL_LABEL).on_hover_text(ui_text::tr!(
                    "all_settings.return_every_setting_to_its_default"
                ));
                let f = ui
                    .button(RELOAD_LABEL)
                    .on_hover_text(ui_text::tr!("all_settings.read_the_settings_from_the_file"));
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
            if let Some(d) = def(name) {
                self.fields.insert(d.name, d.default.to_string());
            }
        }
        if reset_all {
            self.show_values(&Values::default(), Vec::new());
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
    use crate::app_settings as s;

    fn opened() -> AllSettingsScreen {
        let mut screen = AllSettingsScreen::default();
        screen.open_screen(&Values::default(), Vec::new(), None);
        screen
    }

    #[test]
    fn test_uix_27_save_stores_every_field_in_its_canonical_spelling() {
        let mut screen = opened();
        screen.type_into(s::THEME, "dark");
        screen.type_into(s::AUTOSAVE, "30");
        screen.type_into(s::SOUND, "yes");
        let saved = screen.save().expect("valid");
        assert_eq!(saved.get(s::THEME), "Dark");
        assert_eq!(saved.get(s::AUTOSAVE), "30");
        assert!(saved.on(s::SOUND));
        assert_eq!(
            screen.fields[s::SOUND],
            "on",
            "the field shows what was stored"
        );
    }

    #[test]
    fn test_uix_27_one_bad_field_stores_nothing_and_names_the_fix() {
        let mut screen = opened();
        screen.type_into(s::THEME, "Dark");
        screen.type_into(s::AUTOSAVE, "0");
        screen.type_into(s::COURANT, "x");
        assert!(screen.save().is_none());
        assert_eq!(screen.refused, vec![s::AUTOSAVE, s::COURANT]);
        let bad = screen.read_all().unwrap_err();
        assert!(bad[0].1.contains("whole number from 1 to 60"));
    }

    #[test]
    fn test_uix_27_search_matches_the_name_or_the_group() {
        let mut screen = opened();
        screen.set_search("courant");
        assert_eq!(screen.visible().len(), 1);
        screen.set_search("post-processing");
        assert_eq!(screen.visible().len(), 3);
        screen.set_search("nothing like this");
        assert!(screen.visible().is_empty());
    }
}
