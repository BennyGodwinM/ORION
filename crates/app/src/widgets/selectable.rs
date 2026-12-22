//! Selectable rows and tabs with readable selected text (issue #47, TOR-01-BFxMmJO,
//! TOR-01-x9cOO3y).
//!
//! egui paints a selected `SelectableLabel`'s text in `selection.stroke` over
//! `selection.bg_fill`. Both are the theme's `accent`, and both are shared with other widgets:
//! the fill is the text-edit selection highlight, and the stroke is the focused text-edit
//! frame. So instead of changing them globally, these helpers draw a selectable label with
//! `on_accent` text in a local scope only.

use crate::theme;

/// A selectable label whose selected state draws `on_accent` text on the `accent` fill.
pub fn selectable_label(
    ui: &mut egui::Ui,
    selected: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let on_accent = theme::color32(theme::tokens_for(ui.visuals()).on_accent);
    ui.scope(|ui| {
        ui.visuals_mut().selection.stroke.color = on_accent;
        #[allow(clippy::disallowed_methods)] // the one sanctioned use (clippy.toml)
        ui.add(egui::SelectableLabel::new(selected, text))
    })
    .inner
}

/// A link that shows where the keyboard focus is: egui underlines a link only under the pointer,
/// so a link reached by Tab would show no mark (UIX-15).
pub fn link(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let response = ui.link(text);
    focus_ring(ui, &response);
    response
}

/// Draws a ring round a control that has the keyboard focus but paints no mark of its own
/// (UIX-15): a link, or a multi-line text editor.
pub fn focus_ring(ui: &egui::Ui, response: &egui::Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            2.0,
            ui.visuals().selection.stroke,
        );
    }
}

/// In a wrapping row, starts a new row when `text` (as a selectable label) would not fit on
/// this one, so a choice moves down whole instead of breaking inside its own text.
pub fn wrap_row_before(ui: &mut egui::Ui, text: &str) {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let width = ui.fonts(|f| {
        f.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
            .size()
            .x
    }) + 2.0 * ui.spacing().button_padding.x
        + ui.spacing().item_spacing.x;
    if ui.max_rect().right() - ui.cursor().left() < width {
        ui.end_row();
    }
}

/// `egui::Ui::selectable_value`, drawn with [`selectable_label`].
pub fn selectable_value<V: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut V,
    value: V,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let mut response = selectable_label(ui, *current == value, text);
    if response.clicked() && *current != value {
        *current = value;
        response.mark_changed();
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{contrast_ratio, egui_visuals, Mode, DARK, LIGHT};

    /// TOR-01-BFxMmJO / TOR-01-x9cOO3y (issue #47): a selected item (the workflow bar's
    /// current tab, a selected patch row, a chosen combo entry) must be readable. This renders
    /// a real selected label through `selectable_label` with the theme's visuals. It reads back
    /// the colour painted for its text and the fill of the rect painted *at the label's own
    /// rect* (not some other rect on screen), and measures their contrast.
    #[test]
    fn test_tor_01_bfxmmjo_selected_label_text_contrasts_with_its_fill() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            let ctx = egui::Context::default();
            ctx.set_visuals(egui_visuals(tokens, mode));
            let mut label_rect = None;
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    label_rect = Some(selectable_label(ui, true, "Geometry").rect);
                });
            });
            let label_rect = label_rect.expect("the label was laid out");

            let mut text_color = None;
            let mut fill_at_label = None;
            fn walk(
                shape: &egui::Shape,
                label_rect: egui::Rect,
                text: &mut Option<egui::Color32>,
                fill: &mut Option<egui::Color32>,
            ) {
                match shape {
                    egui::Shape::Text(t) => {
                        // A section coloured `PLACEHOLDER` is painted in the shape's
                        // `fallback_color` (egui 0.28): read the colour actually painted.
                        let section = t.galley.job.sections[0].format.color;
                        *text = Some(t.override_text_color.unwrap_or(
                            if section == egui::Color32::PLACEHOLDER {
                                t.fallback_color
                            } else {
                                section
                            },
                        ));
                    }
                    egui::Shape::Rect(r)
                        if r.fill.a() > 0 && r.rect.contains_rect(label_rect.shrink(0.5)) =>
                    {
                        // The innermost (last-painted) filled rect around the label.
                        *fill = Some(r.fill);
                    }
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, label_rect, text, fill)),
                    _ => {}
                }
            }
            for clipped in &output.shapes {
                walk(
                    &clipped.shape,
                    label_rect,
                    &mut text_color,
                    &mut fill_at_label,
                );
            }
            let text = text_color.expect("the selected label painted its text");
            let fill = fill_at_label.expect("a fill was painted behind the selected label");
            assert_eq!(
                (fill.r(), fill.g(), fill.b()),
                tokens.accent,
                "the selected label's own fill is the selection fill, not the panel"
            );
            let ratio = contrast_ratio(
                (text.r(), text.g(), text.b()),
                (fill.r(), fill.g(), fill.b()),
            );
            assert!(
                ratio >= 4.5,
                "selected text contrast {ratio:.2}:1 < 4.5:1 for {mode:?} (text {text:?} on {fill:?})"
            );
        }
    }

    /// The text-edit selection highlight (egui paints `selection.bg_fill` at 50% over the
    /// field) keeps the strong `accent`, and the focused text-edit frame (`selection.stroke`)
    /// keeps the `accent` focus colour. Issue #47 must not trade either away.
    #[test]
    fn test_text_edit_highlight_and_focus_keep_accent() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            let v = egui_visuals(tokens, mode);
            let rgb = |c: egui::Color32| (c.r(), c.g(), c.b());
            assert_eq!(rgb(v.selection.bg_fill), tokens.accent);
            assert_eq!(rgb(v.selection.stroke.color), tokens.accent);
            assert!(contrast_ratio(tokens.accent, tokens.fill) >= 3.0);
        }
    }

    #[test]
    fn test_selectable_value_sets_the_value_on_click() {
        let ctx = egui::Context::default();
        let mut current = 1;
        let mut rect = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                rect = Some(selectable_value(ui, &mut current, 2, "Two").rect);
            });
        });
        let pos = rect.unwrap().center();
        for pressed in [true, false] {
            let input = egui::RawInput {
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    selectable_value(ui, &mut current, 2, "Two");
                });
            });
        }
        assert_eq!(current, 2);
    }
}
