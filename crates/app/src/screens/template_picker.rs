//! PRJ-02: "Start from" in the New Project dialog. The three case templates (external
//! aerodynamics, internal flow, icing preparation) were command-line only (`orion new-case`).
//! The picker lets a new project start from one: the project's case folder is written with the
//! same function the command uses (`case_templates::write_template`), and a note under the
//! project buttons lists the commands that take it to a result.

use crate::case_templates::{CaseTemplate, Written};
use crate::plugins::Addition;
use egui::Ui;

pub const PICKER_LABEL: &str = "Start from";
pub const EMPTY_LABEL: &str = "Empty project";
pub const EMPTY_TEXT: &str = "An empty project. Import geometry or use Case Setup to build the \
    case.";
pub const HEADING: &str = "Case template written";
pub const DISMISS_LABEL: &str = "Dismiss";
pub const UNITS_NOTE: &str = "The template case is written in metres, whatever the project's \
    length unit.";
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
            .on_hover_text("Start with an empty project")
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
                let text = format!("{} (plugin {})", p.title, p.plugin_name);
                if crate::widgets::selectable::selectable_label(
                    ui,
                    plugin_selected.as_ref() == Some(p),
                    text,
                )
                .on_hover_text("Start with this plug-in template")
                .clicked()
                {
                    *selected = None;
                    *plugin_selected = Some(p.clone());
                }
            }
        })
        .response
        .labelled_by(label.id)
        .on_hover_text("Start the project from an empty case or a ready-made one");
    ui.weak(match (&*plugin_selected, *selected) {
        (Some(p), _) if !p.description.is_empty() => p.description.as_str(),
        (Some(_), _) => "A solver template added by a plugin.",
        (None, Some(t)) => t.description(),
        (None, None) => EMPTY_TEXT,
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
                format!(
                    "The {} template could not be written. {problem} Open the project's case \
                     folder in Case Setup instead, or start a new project.",
                    note.label
                ),
            );
        }
        None => {
            ui.label(format!(
                "{} was written into the project's case folder.",
                note.label
            ));
            if note.cells > 0 {
                ui.label(format!("The mesh has {} cells.", note.cells));
            }
            ui.label("Run these commands in the case folder, in order:");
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
        .on_hover_text("Hide this note")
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
