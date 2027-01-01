//! Settings > Theme (UIX-25): the theme as a text file. The screen shows the theme text (every
//! token as `name = #RRGGBB`), applies it without a restart, imports a theme file, exports the
//! theme in force and puts the built-in colours back. A file with a problem is not applied: each
//! problem is listed with its line number and the fix, and focus moves to the text.
//!
//! A modal dialog like Settings > All settings: focus moves into it, Tab stays inside it, Escape
//! closes it.

use crate::theme_file::Problem;
use crate::widgets::group::GroupExt;
use crate::widgets::modal::{self, ModalFocus};

pub const THEME_TITLE: ui_text::Text = ui_text::text!("theme_settings.theme_title");
pub const TEXT_LABEL: ui_text::Text = ui_text::text!("theme_settings.text_label");
pub const APPLY_LABEL: ui_text::Text = ui_text::text!("theme_settings.apply_label");
pub const IMPORT_LABEL: ui_text::Text = ui_text::text!("theme_settings.import_label");
pub const EXPORT_LABEL: ui_text::Text = ui_text::text!("theme_settings.export_label");
pub const RESET_LABEL: ui_text::Text = ui_text::text!("theme_settings.reset_label");
pub const CLOSE_LABEL: ui_text::Text = ui_text::text!("theme_settings.close_label");
pub const TOKENS_HEADING: ui_text::Text = ui_text::text!("theme_settings.tokens_heading");

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeAction {
    /// Apply was pressed: the text to read and use.
    pub apply: Option<String>,
    pub import: bool,
    pub export: bool,
    pub reset: bool,
}

#[derive(Default)]
pub struct ThemeScreen {
    pub open: bool,
    /// The text in the editor (what is typed, valid or not).
    pub text: String,
    /// Why the last Apply or import was refused, by line.
    pub problems: Vec<Problem>,
    /// What the last action did, shown under the title.
    pub notice: Option<String>,
    focus_text: bool,
    needs_initial_focus: bool,
    modal_focus: ModalFocus,
    return_focus: Option<egui::Id>,
}

impl ThemeScreen {
    pub fn text_id() -> egui::Id {
        egui::Id::new("theme_file_text")
    }

    /// Closes the page for a switch to another Settings page, and returns the control that
    /// opened Settings so the next page hands focus back to it when it closes.
    pub fn hand_over(&mut self) -> Option<egui::Id> {
        self.open = false;
        self.return_focus.take()
    }

    /// Opens the screen on `text`; `invoker` gets focus back when it closes.
    pub fn open_screen(&mut self, text: String, invoker: Option<egui::Id>) {
        self.open = true;
        self.text = text;
        self.problems.clear();
        self.notice = None;
        self.focus_text = false;
        self.needs_initial_focus = true;
        self.return_focus = invoker;
    }

    /// Shows what was refused and moves focus to the text.
    pub fn refuse(&mut self, problems: Vec<Problem>) {
        self.problems = problems;
        self.notice = None;
        self.focus_text = true;
        self.needs_initial_focus = false;
    }

    /// Shows `text` as the theme (after an apply, an import or a reset).
    pub fn show(&mut self, text: String, notice: &str) {
        self.text = text;
        self.problems.clear();
        self.notice = Some(notice.to_string());
    }

    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.open {
            self.modal_focus.filter_input(raw_input);
        }
    }

    pub fn render(&mut self, ctx: &egui::Context) -> ThemeAction {
        let mut action = ThemeAction::default();
        if !self.open {
            return action;
        }
        let mut order: Vec<egui::Id> = Vec::new();
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let (mut apply, mut import, mut export, mut reset) = (false, false, false, false);
        modal::backdrop(ctx, "theme_backdrop");
        modal::dialog_window(THEME_TITLE.get()).show(ctx, |ui| {
            ui.set_max_width(640.0);
            ui.heading(THEME_TITLE);
            crate::widgets::settings_nav::show(
                ui,
                crate::widgets::settings_nav::SettingsPage::Theme,
                &mut order,
            );
            if let Some(notice) = &self.notice {
                ui.label(notice);
            }
            ui.add(
                egui::Label::new(ui_text::tr!(
                    "theme_settings.one_token_rrggbb_line_per_colour"
                ))
                .wrap(),
            );
            if !self.problems.is_empty() {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    ui_text::tr!(
                        "theme_settings.problem_s_nothing_was_applied_fix",
                        problems = self.problems.len()
                    ),
                );
                egui::ScrollArea::vertical()
                    .id_source("theme_problems")
                    .max_height(100.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for p in &self.problems {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(p.to_string())
                                        .color(ui.visuals().error_fg_color),
                                )
                                .wrap(),
                            );
                        }
                    });
            }
            let label = ui.label(TEXT_LABEL);
            // A fixed height, so the dialog does not change size as the text does.
            egui::ScrollArea::vertical()
                .id_source("theme_text_scroll")
                .min_scrolled_height(260.0)
                .max_height(260.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let edit = ui
                        .add(
                            egui::TextEdit::multiline(&mut self.text)
                                .id(Self::text_id())
                                // Tab leaves the editor (egui's default inserts a tab
                                // character and traps the keyboard focus): a theme file
                                // needs none.
                                .lock_focus(false)
                                .font(egui::TextStyle::Monospace)
                                .desired_rows(12)
                                .desired_width(f32::INFINITY),
                        )
                        .on_hover_text(ui_text::tr!("theme_settings.one_colour_per_line_as_token"))
                        .labelled_by(label.id);
                    crate::widgets::selectable::focus_ring(ui, &edit);
                    order.push(edit.id);
                    if std::mem::take(&mut self.focus_text) {
                        edit.request_focus();
                    }
                });
            let tokens = egui::CollapsingHeader::new(TOKENS_HEADING)
                .default_open(false)
                .show_remembered(ui, "theme_settings/token_names", |ui| {
                    ui.label(ui_text::tr!(
                        "theme_settings.tokens_dark_and_light_are_the",
                        token_names = crate::theme_file::token_names().len()
                    ));
                    for name in crate::theme_file::token_names() {
                        ui.monospace(name);
                    }
                });
            order.push(tokens.header_response.id);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let a = ui
                    .button(APPLY_LABEL)
                    .on_hover_text(ui_text::tr!("theme_settings.use_these_colours_now"));
                let i = ui.button(IMPORT_LABEL).on_hover_text(ui_text::tr!(
                    "theme_settings.load_colours_from_a_theme_file"
                ));
                let e = ui
                    .button(EXPORT_LABEL)
                    .on_hover_text(ui_text::tr!("theme_settings.save_these_colours_to_a_theme"));
                let r = ui
                    .button(RESET_LABEL)
                    .on_hover_text(ui_text::tr!("theme_settings.go_back_to_the_colours_that"));
                let c = ui
                    .button(CLOSE_LABEL)
                    .on_hover_text(ui_text::tr!("theme_settings.close_this_page_escape"));
                order.extend([a.id, i.id, e.id, r.id, c.id]);
                if self.needs_initial_focus {
                    // The safe control first: closing changes nothing.
                    if c.has_focus() {
                        self.needs_initial_focus = false;
                    } else {
                        c.request_focus();
                    }
                }
                apply |= a.clicked();
                import |= i.clicked();
                export |= e.clicked();
                reset |= r.clicked();
                close |= c.clicked();
            });
        });
        self.modal_focus.cycle(ctx, &order);
        if apply {
            action.apply = Some(self.text.clone());
        }
        action.import = import;
        action.export = export;
        action.reset = reset;
        if close {
            self.open = false;
            if let Some(id) = self.return_focus.take() {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
        action
    }
}
