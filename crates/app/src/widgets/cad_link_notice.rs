//! INT-07: the notice on the Geometry screen when the CAD file the geometry was read from has
//! changed on disk (offer to update) or can no longer be read. Heading and sentence, never
//! colour alone, each naming the next action.

use crate::cad_link::Check;

pub const CHANGED_HEADING: &str = "The CAD file has changed";
pub const MISSING_HEADING: &str = "The CAD file cannot be found";
pub const UPDATE_LABEL: &str = "Update geometry";
pub const KEEP_LABEL: &str = "Keep current geometry";

/// What the user chose.
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Update,
    Keep,
}

/// The sentence under the heading.
pub fn text(check: &Check, file_name: &str) -> Option<String> {
    match check {
        Check::Unchanged => None,
        Check::Changed => Some(format!(
            "{file_name} was changed after it was imported. Update geometry reads it again; \
             patches and refinement boxes you set are cleared, and Undo brings them back."
        )),
        Check::Missing => Some(format!(
            "{file_name} is not at the place it was imported from. Move it back there, or import \
             it again from its new place."
        )),
    }
}

/// Draws the notice, if there is one, and returns the user's choice.
pub fn show(ui: &mut egui::Ui, check: &Check, file_name: &str) -> Option<Choice> {
    let sentence = text(check, file_name)?;
    let colour = ui.visuals().warn_fg_color;
    let heading = if *check == Check::Changed {
        CHANGED_HEADING
    } else {
        MISSING_HEADING
    };
    let mut choice = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new(heading).strong().color(colour));
        ui.label(sentence);
        if *check == Check::Changed {
            ui.horizontal(|ui| {
                if ui.button(UPDATE_LABEL).clicked() {
                    choice = Some(Choice::Update);
                }
                if ui.button(KEEP_LABEL).clicked() {
                    choice = Some(Choice::Keep);
                }
            });
        }
    });
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_int_07_the_notice_names_the_file_and_the_next_action() {
        assert_eq!(text(&Check::Unchanged, "w.step"), None);
        let changed = text(&Check::Changed, "w.step").unwrap();
        assert!(changed.contains("w.step") && changed.contains(UPDATE_LABEL));
        let missing = text(&Check::Missing, "w.step").unwrap();
        assert!(missing.contains("w.step") && missing.contains("import it again"));
    }
}
