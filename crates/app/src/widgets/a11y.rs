//! UIX-17: names and roles for the widgets egui cannot describe by itself. A custom-painted area
//! (the 3D view, a preview, a plot) gets no role from egui, so the screen reader would read it as
//! an unnamed control.

use egui::accesskit::Role;

/// Gives the screen reader the role and the name of `response`'s widget. Does nothing when no
/// screen reader is connected.
pub fn name_control(response: &egui::Response, role: Role, name: &str) {
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_role(role);
        node.set_name(name);
    });
}

/// `Plot::show` for a plot that the screen reader can name.
pub trait ShowNamed {
    fn show_named<'a, R>(
        self,
        ui: &mut egui::Ui,
        name: &str,
        build: impl FnOnce(&mut egui_plot::PlotUi) -> R + 'a,
    ) -> egui_plot::PlotResponse<R>;
}

impl ShowNamed for egui_plot::Plot<'_> {
    fn show_named<'a, R>(
        self,
        ui: &mut egui::Ui,
        name: &str,
        build: impl FnOnce(&mut egui_plot::PlotUi) -> R + 'a,
    ) -> egui_plot::PlotResponse<R> {
        let shown = self.show(ui, build);
        name_control(&shown.response, Role::Canvas, name);
        shown
    }
}
