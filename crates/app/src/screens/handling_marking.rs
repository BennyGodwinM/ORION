//! MIL-07: the project's handling marking — a DoD distribution statement (A to F), the
//! export-control warning, and the CUI banner, each optional. Set on History & Trust (a folded
//! section), shown above every tab while set, and put on every exported report and data file.

use crate::widgets::group::GroupExt;
use crate::widgets::tool_button::{self, Icon};
use project_store::marking::{Distribution, HandlingMarking, MarkingField};

pub const MARKING_HEADING: &str = "Handling marking";
pub const DISTRIBUTION_LABEL: &str = "Distribution statement";
pub const REASON_LABEL: &str = "Reason";
pub const DATE_LABEL: &str = "Date of determination";
pub const OFFICE_LABEL: &str = "Controlling office";
pub const EXPORT_CONTROL_LABEL: &str = "Export-controlled (DoDD 5230.25 warning)";
pub const CUI_LABEL: &str = "Controlled unclassified information (CUI banner)";
pub const SAVE_MARKING_LABEL: &str = "Save marking";
pub const NO_STATEMENT: &str = "None";

/// The marking editor: the saved marking (what the window shows and exports carry) and the
/// draft being edited.
#[derive(Default)]
pub struct MarkingEditor {
    pub saved: HandlingMarking,
    pub draft: HandlingMarking,
    /// The problems shown next to their fields after a Save that failed validation.
    pub errors: Vec<(MarkingField, String)>,
    /// The outcome of the last Save, shown under the button.
    pub status: Option<String>,
    /// Set when a Save failed validation: the first invalid field takes focus next frame.
    focus_first_invalid: bool,
}

impl MarkingEditor {
    /// The editor for a project whose saved marking is `saved`.
    pub fn with_saved(saved: HandlingMarking) -> Self {
        Self {
            draft: saved.clone(),
            saved,
            ..Self::default()
        }
    }

    /// Checks the draft. `Some(marking)` when it can be saved; otherwise the problems are kept
    /// for display next to their fields and focus moves to the first of them.
    pub fn validate_draft(&mut self) -> Option<HandlingMarking> {
        self.errors = self.draft.problems();
        if self.errors.is_empty() {
            Some(self.draft.clone())
        } else {
            self.status = None;
            self.focus_first_invalid = true;
            None
        }
    }

    /// Records a save that succeeded.
    pub fn saved_as(&mut self, marking: HandlingMarking) {
        self.status = Some(if marking.is_empty() {
            "Marking removed: exports carry no marking.".to_string()
        } else {
            "Marking saved: it is shown above every tab and put on every export.".to_string()
        });
        self.saved = marking;
    }

    fn error_for(&self, field: MarkingField) -> Option<&str> {
        self.errors
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, e)| e.as_str())
    }

    /// Draws the folded section; returns the marking to save when Save was clicked with a valid
    /// draft.
    pub fn render(&mut self, ui: &mut egui::Ui) -> Option<HandlingMarking> {
        let heading = match self.saved.banner() {
            Some(banner) => format!("{MARKING_HEADING} — {banner}"),
            None => format!("{MARKING_HEADING} — none"),
        };
        let mut save = None;
        egui::CollapsingHeader::new(heading)
            .default_open(false)
            .show_remembered(ui, "handling_marking/handling_marking", |ui| {
                save = self.render_body(ui);
            });
        save
    }

    fn render_body(&mut self, ui: &mut egui::Ui) -> Option<HandlingMarking> {
        ui.horizontal(|ui| {
            let label = ui.label(DISTRIBUTION_LABEL);
            let selected = self
                .draft
                .distribution
                .map_or(NO_STATEMENT.to_string(), |d| {
                    format!("Statement {}", d.letter())
                });
            egui::ComboBox::from_id_source("marking_distribution")
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    crate::widgets::selectable::selectable_value(
                        ui,
                        &mut self.draft.distribution,
                        None,
                        NO_STATEMENT,
                    )
                    .on_hover_text("Put no distribution statement on this project");
                    for d in Distribution::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.draft.distribution,
                            Some(d),
                            format!("Statement {}", d.letter()),
                        )
                        .on_hover_text(format!(
                            "Mark the project with distribution statement {}",
                            d.letter()
                        ));
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text("Choose the distribution statement for this project");
        });
        let needs_reason = self.draft.distribution.is_some_and(|d| d.needs_reason());
        let needs_office = self.draft.distribution.is_some_and(|d| d.needs_office());
        let error_color = ui.visuals().error_fg_color;
        let mut first_invalid = true;
        let fields: [(MarkingField, &str, bool, &str); 3] = [
            (
                MarkingField::Reason,
                REASON_LABEL,
                needs_reason,
                "e.g. Critical Technology",
            ),
            (
                MarkingField::Date,
                DATE_LABEL,
                needs_office,
                "e.g. 13 Dec 2026",
            ),
            (
                MarkingField::Office,
                OFFICE_LABEL,
                needs_office,
                "e.g. AFRL/RQ",
            ),
        ];
        for (field, label_text, shown, hint) in fields {
            if !shown {
                continue;
            }
            let error = self.error_for(field).map(str::to_string);
            let response = ui
                .horizontal(|ui| {
                    let label = ui.label(label_text);
                    let text = match field {
                        MarkingField::Reason => &mut self.draft.reason,
                        MarkingField::Date => &mut self.draft.date,
                        MarkingField::Office => &mut self.draft.office,
                    };
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .desired_width(260.0)
                            .hint_text(hint),
                    )
                    .labelled_by(label.id)
                    .on_hover_text(crate::widgets::enter_hover(label_text))
                })
                .inner;
            if let Some(error) = error {
                ui.colored_label(error_color, error);
                if self.focus_first_invalid && first_invalid {
                    response.request_focus();
                }
                first_invalid = false;
            }
        }
        self.focus_first_invalid = false;
        ui.checkbox(&mut self.draft.export_control, EXPORT_CONTROL_LABEL)
            .on_hover_text("Mark the project as holding export-controlled data");
        ui.checkbox(&mut self.draft.cui, CUI_LABEL)
            .on_hover_text("Mark the project as holding controlled unclassified information");
        if let Some(text) = self.draft.distribution_text() {
            ui.label(egui::RichText::new(text).small());
        }
        let mut save = None;
        ui.horizontal(|ui| {
            let changed = self.draft != self.saved;
            if tool_button::with_icon(ui, Icon::Save, SAVE_MARKING_LABEL, None, |ui, text| {
                crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    changed,
                    egui::Button::new(text),
                )
            })
            .on_hover_text("Save the marking with the project")
            .on_disabled_hover_text("Change the marking first, then save it")
            .clicked()
            {
                save = self.validate_draft();
            }
            if changed {
                ui.label("Unsaved marking changes.");
            }
        });
        if let Some(status) = &self.status {
            ui.label(status);
        }
        save
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mil_07_save_with_a_missing_field_shows_the_fix_and_keeps_the_saved_marking() {
        let mut editor = MarkingEditor::default();
        editor.draft.distribution = Some(Distribution::D);
        assert!(editor.validate_draft().is_none());
        assert_eq!(editor.errors.len(), 3);
        assert!(editor.error_for(MarkingField::Reason).is_some());
        assert!(editor.saved.is_empty());
        editor.draft.reason = "Critical Technology".into();
        editor.draft.date = "13 Dec 2026".into();
        editor.draft.office = "AFRL/RQ".into();
        let marking = editor.validate_draft().unwrap();
        editor.saved_as(marking.clone());
        assert_eq!(editor.saved, marking);
        assert!(editor.errors.is_empty());
    }
}
