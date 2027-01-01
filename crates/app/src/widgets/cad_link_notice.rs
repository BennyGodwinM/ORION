//! INT-07: the notice on the Geometry screen when the CAD file the geometry was read from has
//! changed on disk (offer to update) or can no longer be read. Heading and sentence, never
//! colour alone, each naming the next action.

use crate::cad_link::Check;

pub const CHANGED_HEADING: ui_text::Text =
    ui_text::text!("widgets.cad_link_notice.changed_heading");
pub const MISSING_HEADING: ui_text::Text =
    ui_text::text!("widgets.cad_link_notice.missing_heading");
pub const UPDATE_LABEL: ui_text::Text = ui_text::text!("widgets.cad_link_notice.update_label");
pub const KEEP_LABEL: ui_text::Text = ui_text::text!("widgets.cad_link_notice.keep_label");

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
        Check::Changed => Some(ui_text::tr!(
            "widgets.cad_link_notice.was_changed_after_it_was_imported",
            file_name = file_name
        )),
        Check::Missing => Some(ui_text::tr!(
            "widgets.cad_link_notice.is_not_at_the_place_it",
            file_name = file_name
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
        assert!(changed.contains("w.step") && changed.contains(UPDATE_LABEL.get()));
        let missing = text(&Check::Missing, "w.step").unwrap();
        assert!(missing.contains("w.step") && missing.contains("import it again"));
    }
}
