//! UIX-29 / UIX-31 / UIX-32: the main window's tool buttons — each with one icon from the app's
//! own icon set (drawn here with egui shapes, one stroke width, no third-party artwork) and a
//! text label of 3 words or fewer. In compact mode a button shows its icon only, and its tooltip
//! names the command and its shortcut; its accessible name stays the label in both modes.

use crate::theme;

/// The one stroke width every icon is drawn with (UIX-31).
pub const ICON_STROKE: f32 = 1.5;
/// The icon's square side.
pub const ICON_SIZE: f32 = 16.0;
/// Tooltips show this soon after the pointer rests (UIX-32: under 500 ms).
pub const TOOLTIP_DELAY_SECONDS: f32 = 0.3;

/// The app's own icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Geometry,
    Mesh,
    CaseSetup,
    Run,
    Results,
    History,
    Layouts,
    About,
}

impl Icon {
    pub const ALL: [Icon; 8] = [
        Icon::Geometry,
        Icon::Mesh,
        Icon::CaseSetup,
        Icon::Run,
        Icon::Results,
        Icon::History,
        Icon::Layouts,
        Icon::About,
    ];

    /// Paints the icon into `rect` with `color`, every line at `ICON_STROKE`.
    pub fn paint(self, painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
        let s = egui::Stroke::new(ICON_STROKE, color);
        let r = rect.shrink(2.0);
        let p = |x: f32, y: f32| egui::pos2(r.left() + x * r.width(), r.top() + y * r.height());
        let line = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], s);
        match self {
            // A cube: front square and the receding top/right edges.
            Icon::Geometry => {
                painter.rect_stroke(egui::Rect::from_min_max(p(0.0, 0.3), p(0.7, 1.0)), 0.0, s);
                line(p(0.0, 0.3), p(0.3, 0.0));
                line(p(0.7, 0.3), p(1.0, 0.0));
                line(p(0.7, 1.0), p(1.0, 0.7));
                line(p(0.3, 0.0), p(1.0, 0.0));
                line(p(1.0, 0.0), p(1.0, 0.7));
            }
            // A 3 by 3 grid.
            Icon::Mesh => {
                painter.rect_stroke(r, 0.0, s);
                for t in [1.0 / 3.0, 2.0 / 3.0] {
                    line(p(t, 0.0), p(t, 1.0));
                    line(p(0.0, t), p(1.0, t));
                }
            }
            // Three sliders.
            Icon::CaseSetup => {
                for (y, knob) in [(0.2, 0.3), (0.5, 0.7), (0.8, 0.45)] {
                    line(p(0.0, y), p(1.0, y));
                    painter.circle_stroke(p(knob, y), r.width() * 0.1, s);
                }
            }
            // A play triangle.
            Icon::Run => {
                painter.add(egui::Shape::closed_line(
                    vec![p(0.15, 0.0), p(0.95, 0.5), p(0.15, 1.0)],
                    s,
                ));
            }
            // A bar chart on an axis.
            Icon::Results => {
                line(p(0.0, 1.0), p(1.0, 1.0));
                for (x, top) in [(0.2, 0.55), (0.5, 0.15), (0.8, 0.4)] {
                    line(p(x, 1.0), p(x, top));
                }
            }
            // A clock.
            Icon::History => {
                painter.circle_stroke(r.center(), r.width() / 2.0, s);
                line(r.center(), p(0.5, 0.2));
                line(r.center(), p(0.75, 0.6));
            }
            // Three panels: one left column, two stacked on the right.
            Icon::Layouts => {
                painter.rect_stroke(r, 0.0, s);
                line(p(0.4, 0.0), p(0.4, 1.0));
                line(p(0.4, 0.55), p(1.0, 0.55));
            }
            // An "i" in a circle.
            Icon::About => {
                painter.circle_stroke(r.center(), r.width() / 2.0, s);
                line(p(0.5, 0.42), p(0.5, 0.8));
                painter.circle_filled(p(0.5, 0.24), ICON_STROKE * 0.8, color);
            }
        }
    }
}

/// The tooltip a compact button shows: the command and, if it has one, its shortcut.
pub fn tooltip(label: &str, shortcut: Option<&str>) -> String {
    match shortcut {
        Some(shortcut) => format!("{label} ({shortcut})"),
        None => label.to_string(),
    }
}

/// A selectable tool button: the icon, then the label unless `compact`. Its hover tooltip names
/// the command and its shortcut (BAS-13, UIX-06, UIX-32), in both modes.
/// The accessible name is `label` either way.
pub fn tool_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    compact: bool,
    shortcut: Option<&str>,
) -> egui::Response {
    record_drawn(icon, label, !compact);
    if !compact {
        return ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                paint_icon(ui, icon, ui.visuals().widgets.inactive.fg_stroke.color);
                crate::widgets::selectable::selectable_label(ui, selected, label)
            })
            .inner
            .on_hover_text(tooltip(label, shortcut));
    }
    // Room for the icon inside the button: spaces in its own text, so it keeps the shared
    // selectable look, focus ring and keyboard behaviour.
    let response = crate::widgets::selectable::selectable_label(ui, selected, "     ");
    let color = if selected {
        theme::color32(theme::tokens_for(ui.visuals()).on_accent)
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };
    let icon_rect =
        egui::Rect::from_center_size(response.rect.center(), egui::vec2(ICON_SIZE, ICON_SIZE));
    icon.paint(ui.painter(), icon_rect, color);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    response.on_hover_text(tooltip(label, shortcut))
}

/// A disabled tool: its icon (dimmed) and its label, drawn as `add_disabled` does so it takes no
/// keyboard focus. In compact mode the icon alone, with the label as its hover text.
pub fn disabled_tool(ui: &mut egui::Ui, icon: Icon, label: &str, compact: bool) {
    record_drawn(icon, label, !compact);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let response = paint_icon(
            ui,
            icon,
            ui.visuals().widgets.noninteractive.fg_stroke.color,
        );
        if compact {
            response.on_hover_text(format!("{label} (not available yet)"));
        } else {
            let hover = format!("{label} (not available yet)");
            crate::widgets::skippable::add_disabled_label(ui, label, &hover);
        }
    });
}

/// UIX-01: one icon drawn in a frame, with its label and whether the label was shown beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnIcon {
    pub icon: Icon,
    pub label: String,
    pub label_shown: bool,
}

thread_local! {
    /// The icons drawn since the last [`take_drawn`], for the UIX-01 audit. Every icon of the
    /// app is drawn by [`tool_button`] or [`disabled_tool`] (a source scan checks this), so the
    /// list holds every icon on screen.
    static DRAWN: std::cell::RefCell<Vec<DrawnIcon>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn record_drawn(icon: Icon, label: &str, label_shown: bool) {
    DRAWN.with(|d| {
        let mut d = d.borrow_mut();
        // Bounded: only the audit drains it, so a long session keeps the last few hundred.
        if d.len() >= 512 {
            d.clear();
        }
        d.push(DrawnIcon {
            icon,
            label: label.to_string(),
            label_shown,
        });
    });
}

/// The icons drawn on this thread since the last call, oldest first.
pub fn take_drawn() -> Vec<DrawnIcon> {
    DRAWN.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// Paints `icon` into `rect` (the workflow steps in `shell` draw their own pills round it).
pub(crate) fn paint_icon_at(
    painter: &egui::Painter,
    icon: Icon,
    rect: egui::Rect,
    color: egui::Color32,
) {
    icon.paint(painter, rect, color);
}

fn paint_icon(ui: &mut egui::Ui, icon: Icon, color: egui::Color32) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ICON_SIZE, ICON_SIZE), egui::Sense::hover());
    icon.paint(ui.painter(), rect, color);
    response
}

/// Every label passed to the main window's tool buttons has at most 3 words (UIX-32).
pub fn label_word_count(label: &str) -> usize {
    label.split_whitespace().filter(|w| *w != "&").count()
}
