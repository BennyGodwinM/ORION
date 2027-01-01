//! PHY-22: the Case Setup Review step's "Generated files" preview and raw editor. Every file
//! Solve writes from the wizard can be previewed; the user can edit its raw text, and Save runs
//! the OpenFOAM dictionary syntax check first: a syntax error blocks the save and names the line.
//! A saved edit replaces the generated text whenever the case is written, until reverted.

use crate::widgets::tool_button::{self, Icon};
use case_writer::dict_syntax;
use case_writer::wizard_state::WizardState;
use meshing::case_writer::LengthUnit;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawFileEditor {
    pub open: bool,
    /// The case-relative path being previewed.
    pub selected: Option<String>,
    /// The editor's text (the saved edit, or the generated text, until changed).
    pub text: String,
    /// The text `text` was loaded from, so "unsaved changes" can be shown.
    pub loaded: String,
    /// Why the last Save was refused ("Line 4: …"), shown under the editor.
    pub error: Option<String>,
    /// Set when the last Save succeeded, shown until the next change.
    pub saved_note: Option<String>,
}

pub fn editor_id() -> egui::Id {
    egui::Id::new("raw_file_editor_text")
}

/// What a frame of the editor asks the wizard to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawEditAction {
    None,
    /// Store this text as the raw edit of this path (it passed the syntax check).
    Save {
        path: String,
        text: String,
    },
    /// Drop the raw edit of this path.
    Revert {
        path: String,
    },
}

impl RawFileEditor {
    /// Loads `path` into the editor: its saved raw edit if any, otherwise the generated text.
    pub fn select(&mut self, path: &str, wizard: &WizardState, generated: &[(&str, String)]) {
        let text = wizard
            .raw_overrides
            .get(path)
            .cloned()
            .or_else(|| {
                generated
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, t)| t.clone())
            })
            .unwrap_or_default();
        self.selected = Some(path.to_string());
        self.text = text.clone();
        self.loaded = text;
        self.error = None;
        self.saved_note = None;
    }

    /// Checks the editor's text; on success returns the save to apply, on a syntax error keeps
    /// it unsaved and records "Line N: …".
    pub fn try_save(&mut self) -> RawEditAction {
        let Some(path) = self.selected.clone() else {
            return RawEditAction::None;
        };
        match dict_syntax::check(&self.text) {
            Ok(()) => {
                self.error = None;
                self.loaded = self.text.clone();
                self.saved_note = Some(ui_text::tr!(
                    "raw_file_editor.saved_solve_writes_your_edit_of",
                    path = path
                ));
                RawEditAction::Save {
                    path,
                    text: self.text.clone(),
                }
            }
            Err(e) => {
                self.error = Some(ui_text::tr!(
                    "raw_file_editor.not_saved_fix_that_line_then",
                    e = e
                ));
                self.saved_note = None;
                RawEditAction::None
            }
        }
    }

    /// Draws the section. `generated` is `generated_files` for the current wizard, or the reason
    /// it cannot be generated yet.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        wizard: &WizardState,
        unit: Option<LengthUnit>,
    ) -> RawEditAction {
        let mut action = RawEditAction::None;
        let title = ui_text::tr!("raw_file_editor.generated_files_preview_and_edit");
        let header = egui::CollapsingHeader::new(title) // group-ok: open state is set by the screen
            .open(Some(self.open))
            .show(ui, |ui| {
                let generated = match case_writer::dict_writer::generated_files(wizard, unit) {
                    Ok(files) => files,
                    Err(_) => {
                        ui.label(ui_text::tr!(
                            "raw_file_editor.the_files_can_be_previewed_once"
                        ));
                        return;
                    }
                };
                if self
                    .selected
                    .as_deref()
                    .is_none_or(|s| !generated.iter().any(|(p, _)| *p == s))
                {
                    self.select(generated[0].0, wizard, &generated);
                }
                ui.horizontal_wrapped(|ui| {
                    for (path, _) in &generated {
                        let edited = wizard.raw_overrides.contains_key(*path);
                        let label = if edited {
                            ui_text::tr!("raw_file_editor.edited", path = path)
                        } else {
                            path.to_string()
                        };
                        let selected = self.selected.as_deref() == Some(*path);
                        if crate::widgets::selectable::selectable_label(ui, selected, label)
                            .on_hover_text(ui_text::tr!(
                                "raw_file_editor.open_this_file_in_the_editor"
                            ))
                            .clicked()
                            && !selected
                        {
                            self.select(path, wizard, &generated);
                        }
                    }
                });
                let Some(path) = self.selected.clone() else {
                    return;
                };
                let label = ui.label(ui_text::tr!("raw_file_editor.raw_text_of", path = path));
                let response = egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .id_source("raw_file_editor_scroll")
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.text)
                                .id(editor_id())
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(16),
                        )
                        .labelled_by(label.id)
                    })
                    .inner;
                if response.changed() {
                    self.saved_note = None;
                }
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                if let Some(note) = &self.saved_note {
                    ui.label(note);
                }
                if self.text != self.loaded {
                    ui.label(ui_text::tr!("raw_file_editor.unsaved_changes"));
                }
                ui.horizontal(|ui| {
                    if tool_button::action_button(
                        ui,
                        Icon::Save,
                        ui_text::tr!("raw_file_editor.save_edit"),
                    )
                    .clicked()
                    {
                        action = self.try_save();
                        if self.error.is_some() {
                            response.request_focus();
                        }
                    }
                    let edited = wizard.raw_overrides.contains_key(&path);
                    if crate::widgets::skippable::add_enabled_skippable(
                        ui,
                        edited || self.text != self.loaded,
                        egui::Button::new(ui_text::tr!("raw_file_editor.revert_to_generated")),
                    )
                    .clicked()
                    {
                        let generated_text = generated
                            .iter()
                            .find(|(p, _)| *p == path)
                            .map(|(_, t)| t.clone())
                            .unwrap_or_default();
                        self.text = generated_text.clone();
                        self.loaded = generated_text;
                        self.error = None;
                        self.saved_note = None;
                        if edited {
                            action = RawEditAction::Revert { path: path.clone() };
                        }
                    }
                });
            });
        if header.header_response.clicked() {
            self.open = !self.open;
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor_with(text: &str) -> RawFileEditor {
        RawFileEditor {
            selected: Some("system/fvSchemes".into()),
            text: text.into(),
            ..Default::default()
        }
    }

    /// PHY-22 pass criterion: a syntax error in the raw editor blocks the save and shows the line.
    #[test]
    fn test_phy22_syntax_error_blocks_save_and_shows_line() {
        let mut editor = editor_with(
            "FoamFile\n{\n    version 2.0;\n}\nddtSchemes\n{\n    default steadyState\n}\n",
        );
        assert_eq!(editor.try_save(), RawEditAction::None);
        let error = editor.error.clone().unwrap();
        assert!(error.contains("Line 7"), "{error}");
        assert!(error.contains("Fix that line"), "{error}");
        assert!(editor.saved_note.is_none());
    }

    #[test]
    fn test_valid_edit_is_saved() {
        let mut editor = editor_with("ddtSchemes\n{\n    default steadyState;\n}\n");
        assert_eq!(
            editor.try_save(),
            RawEditAction::Save {
                path: "system/fvSchemes".into(),
                text: "ddtSchemes\n{\n    default steadyState;\n}\n".into()
            }
        );
        assert!(editor.error.is_none());
        assert_eq!(editor.loaded, editor.text);
    }
}
