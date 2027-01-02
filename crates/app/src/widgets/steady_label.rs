//! Full-app test item 5: a status label in a table whose cell keeps one width whatever the
//! status says. An egui `Grid` sizes its columns from the frame before, so a status that grows
//! ("Running" to "Finished (not converged)") overlaps the next column for the frame it changes
//! in; reserving the widest status's width up front means the column never has to grow.

/// The width `text` takes in the body font.
pub fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.fonts(|f| {
        f.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
            .size()
            .x
    })
}

/// The widest of `texts` in the body font.
pub fn widest(ui: &egui::Ui, texts: impl IntoIterator<Item = String>) -> f32 {
    texts
        .into_iter()
        .map(|t| text_width(ui, &t))
        .fold(0.0, f32::max)
}

/// `text` as a label in a cell at least `min_width` wide.
pub fn label(
    ui: &mut egui::Ui,
    text: impl Into<egui::WidgetText>,
    min_width: f32,
) -> egui::Response {
    ui.scope(|ui| {
        ui.set_min_width(min_width);
        ui.label(text)
    })
    .inner
}
