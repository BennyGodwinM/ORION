//! Epic czhzI0d (TOR-06-7j3FtMm): the text S-02 (Mesh Workspace), S-04 (Run & Monitoring) and
//! S-05 (Post-Processing) show while the mesh is out of date. It is a heading and a sentence —
//! never colour alone — naming the change and the next action.

use crate::mesh_currency::{OutOfDate, NOTICE_HEADING};

/// Draws the notice when the mesh is out of date; returns whether it drew anything.
pub fn show(ui: &mut egui::Ui, mark: Option<&OutOfDate>) -> bool {
    let Some(mark) = mark else {
        return false;
    };
    let colour = ui.visuals().warn_fg_color;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(egui::RichText::new(NOTICE_HEADING).strong().color(colour));
        ui.label(egui::RichText::new(mark.notice_text()).color(colour));
    });
    true
}
