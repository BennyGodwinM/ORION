//! PRJ-02: "Start from" in the New Project dialog. The three case templates (external
//! aerodynamics, internal flow, icing preparation) were command-line only (`orion new-case`).
//! The picker lets a new project start from one: the project's case folder is written with the
//! same function the command uses (`case_templates::write_template`), and a note under the
//! project buttons lists the commands that take it to a result.

use crate::case_templates::{CaseTemplate, Written};
use crate::plugins::Addition;
use egui::Ui;

pub const PICKER_LABEL: ui_text::Text = ui_text::text!("template_picker.picker_label");
pub const EMPTY_LABEL: ui_text::Text = ui_text::text!("template_picker.empty_label");
pub const EMPTY_TEXT: ui_text::Text = ui_text::text!("template_picker.empty_text");
pub const HEADING: ui_text::Text = ui_text::text!("template_picker.heading");
pub const DISMISS_LABEL: ui_text::Text = ui_text::text!("template_picker.dismiss_label");
pub const UNITS_NOTE: ui_text::Text = ui_text::text!("template_picker.units_note");
/// The id of the "Start from" list.
pub const PICKER_ID: &str = "new_project_template";

/// The "Start from" list: an empty project, one of the templates, or a solver template a plugin
/// adds (INT-05), with what it writes below. Choosing one clears the others.
pub fn show(
    ui: &mut Ui,
    selected: &mut Option<CaseTemplate>,
    plugin_selected: &mut Option<Addition>,
    plugin_templates: &[Addition],
) {
    let label = ui.label(PICKER_LABEL);
    let shown = match (&*plugin_selected, *selected) {
        (Some(p), _) => p.title.clone(),
        (None, Some(t)) => t.label().to_string(),
        (None, None) => EMPTY_LABEL.to_string(),
    };
    egui::ComboBox::from_id_source(PICKER_ID)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if crate::widgets::selectable::selectable_label(
                ui,
                selected.is_none() && plugin_selected.is_none(),
                EMPTY_LABEL,
            )
            .on_hover_text(ui_text::tr!("template_picker.start_with_an_empty_project"))
            .clicked()
            {
                *selected = None;
                *plugin_selected = None;
            }
            for t in CaseTemplate::ALL {
                if crate::widgets::selectable::selectable_label(
                    ui,
                    plugin_selected.is_none() && *selected == Some(t),
                    t.label(),
                )
                .on_hover_text(crate::option_hints::case_template(t))
                .clicked()
                {
                    *selected = Some(t);
                    *plugin_selected = None;
                }
            }
            for p in plugin_templates {
                let text = ui_text::tr!(
                    "template_picker.plugin",
                    title = p.title,
                    plugin_name = p.plugin_name
                );
                if crate::widgets::selectable::selectable_label(
                    ui,
                    plugin_selected.as_ref() == Some(p),
                    text,
                )
                .on_hover_text(ui_text::tr!(
                    "template_picker.start_with_this_plug_in_template"
                ))
                .clicked()
                {
                    *selected = None;
                    *plugin_selected = Some(p.clone());
                }
            }
        })
        .response
        .labelled_by(label.id)
        .on_hover_text(ui_text::tr!(
            "template_picker.start_the_project_from_an_empty"
        ));
    ui.weak(match (&*plugin_selected, *selected) {
        (Some(p), _) if !p.description.is_empty() => p.description.as_str(),
        (Some(_), _) => ui_text::tr!("template_picker.a_solver_template_added_by_a"),
        (None, Some(t)) => t.description(),
        (None, None) => EMPTY_TEXT.get(),
    });
}

/// What the app keeps to show after a template was written into a new project.
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateNote {
    pub label: String,
    pub cells: u64,
    pub steps: Vec<String>,
    pub notes: Vec<String>,
    /// The problem, when the write failed.
    pub problem: Option<String>,
}

impl TemplateNote {
    pub fn written(w: Written) -> Self {
        Self {
            label: w.template.label().to_string(),
            cells: w.cells,
            steps: w.steps.iter().map(|s| s.to_string()).collect(),
            notes: w.notes,
            problem: None,
        }
    }

    /// INT-05: a solver template a plugin adds was written.
    pub fn written_plugin(w: crate::plugins::Written) -> Self {
        Self {
            label: w.title,
            cells: 0,
            steps: w.steps,
            notes: Vec::new(),
            problem: None,
        }
    }

    pub fn failed(label: &str, problems: &[String]) -> Self {
        Self {
            label: label.to_string(),
            cells: 0,
            steps: Vec::new(),
            notes: Vec::new(),
            problem: Some(problems.join(" ")),
        }
    }
}

/// The note under the project buttons. Returns true when the user dismissed it.
pub fn render_note(ui: &mut Ui, note: &TemplateNote) -> bool {
    let mut dismissed = false;
    ui.separator();
    ui.heading(HEADING);
    match &note.problem {
        Some(problem) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                ui_text::tr!(
                    "template_picker.the_template_could_not_be_written",
                    label = note.label,
                    problem = problem
                ),
            );
        }
        None => {
            ui.label(ui_text::tr!(
                "template_picker.was_written_into_the_project_s",
                label = note.label
            ));
            if note.cells > 0 {
                ui.label(ui_text::tr!(
                    "template_picker.the_mesh_has_cells",
                    cells = note.cells
                ));
            }
            ui.label(ui_text::tr!(
                "template_picker.run_these_commands_in_the_case"
            ));
            for (i, step) in note.steps.iter().enumerate() {
                ui.label(format!("{}. {step}", i + 1));
            }
            for n in &note.notes {
                ui.weak(n);
            }
            ui.weak(UNITS_NOTE);
        }
    }
    if ui
        .button(DISMISS_LABEL)
        .on_hover_text(ui_text::tr!("template_picker.hide_this_note"))
        .clicked()
    {
        dismissed = true;
    }
    dismissed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prj_02_picker_lists_empty_and_every_template() {
        let ctx = egui::Context::default();
        let mut selected = Some(CaseTemplate::InternalFlow);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| show(ui, &mut selected, &mut None, &[]));
        });
        assert_eq!(selected, Some(CaseTemplate::InternalFlow));
    }

    #[test]
    fn test_prj_02_a_failed_write_is_named_with_the_fix() {
        let note = TemplateNote::failed(
            CaseTemplate::IcingPreparation.label(),
            &["Disk full.".into()],
        );
        assert_eq!(note.problem.as_deref(), Some("Disk full."));
        assert!(note.steps.is_empty());
    }
}
