//! The window's chrome, drawn the way AVIDES draws its own (`crates/acd-ui/src/lib.rs` there):
//! a top bar with the mark, a project menu, a command bar and the utility buttons; a row of
//! numbered workflow steps, each with its state in words; a next-step bar; and cards for grouped
//! content. This module only paints; what a click does stays in `gui.rs`.

use crate::theme;
use crate::widgets::tool_button::{Icon, ICON_SIZE};

/// The soft 1 px line round a card or bar. It separates surfaces and is not a control boundary
/// (controls keep the 3:1 `line` token), so it is the `line` token faded into the surface.
pub fn hairline(visuals: &egui::Visuals) -> egui::Color32 {
    let t = theme::tokens_for(visuals);
    mix(theme::color32(t.fill), theme::color32(t.line), 0.28)
}

/// The fill of a card: the surface, a step toward the control fill.
pub fn card_fill(visuals: &egui::Visuals) -> egui::Color32 {
    let t = theme::tokens_for(visuals);
    mix(theme::color32(t.fill), theme::color32(t.control), 0.5)
}

/// `a` moved `t` of the way to `b`.
pub fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// The frame of a top or bottom bar: the surface fill, 1 px hairline, 12 px side margins.
pub fn bar_frame(ctx: &egui::Context) -> egui::Frame {
    let visuals = &ctx.style().visuals;
    egui::Frame::none()
        .fill(theme::color32(theme::tokens_for(visuals).fill))
        .stroke(egui::Stroke::new(1.0_f32, hairline(visuals)))
        .inner_margin(egui::Margin::symmetric(12.0, 0.0))
}

/// A card: a rounded, softly outlined surface with an optional small-caps title.
pub fn card<R>(
    ui: &mut egui::Ui,
    title: Option<&str>,
    add_body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let visuals = ui.visuals().clone();
    let t = theme::tokens_for(&visuals);
    egui::Frame::none()
        .fill(card_fill(&visuals))
        .stroke(egui::Stroke::new(1.0_f32, hairline(&visuals)))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(title) = title {
                ui.label(
                    egui::RichText::new(title.to_uppercase())
                        .size(11.5)
                        .color(theme::color32(t.mid)),
                );
                ui.add_space(4.0);
            }
            add_body(ui)
        })
        .inner
}

/// How a workflow step stands, for the glyph and words under its name.
pub struct StepLook<'a> {
    pub icon: Icon,
    pub label: &'a str,
    /// The state in words ("complete", "not started", ...), never colour alone.
    pub state: &'a str,
    pub selected: bool,
    pub enabled: bool,
    /// Icon only; the label and state move to the tooltip and the accessible name.
    pub compact: bool,
}

/// One workflow step: its icon, its name and, under it, its state in words. The current step is
/// a filled accent pill. A step that cannot open yet takes no keyboard focus. The painted label
/// is its own text shape so the step can be found by its name.
pub fn step(ui: &mut egui::Ui, look: &StepLook, tip: &str) -> egui::Response {
    let visuals = ui.visuals().clone();
    let t = theme::tokens_for(&visuals);
    let label_font = egui::FontId::proportional(13.5);
    let state_font = egui::FontId::proportional(10.5);
    let label_galley =
        ui.painter()
            .layout_no_wrap(look.label.to_string(), label_font, theme::color32(t.ink));
    let state_galley =
        ui.painter()
            .layout_no_wrap(look.state.to_string(), state_font, theme::color32(t.mid));
    let text_w = label_galley.size().x.max(state_galley.size().x);
    let height = 42.0;
    let width = if look.compact {
        16.0 + 24.0
    } else {
        10.0 + ICON_SIZE + 8.0 + text_w + 12.0
    };
    let sense = if look.enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), sense);
    let pill = rect.shrink2(egui::vec2(0.0, 3.0));
    let disabled_ui = !ui.is_enabled();
    let hovered = look.enabled && response.hovered();
    // Behind a modal the whole bar is disabled: egui fades what is painted, so no fill.
    let fill = if disabled_ui {
        egui::Color32::TRANSPARENT
    } else if look.selected {
        theme::color32(t.accent)
    } else if hovered {
        theme::color32(t.control)
    } else {
        egui::Color32::TRANSPARENT
    };
    let (main, sub) = if disabled_ui {
        // Behind a modal egui fades everything painted here; start from the brightest text.
        let c = theme::color32(t.ink);
        (c, c)
    } else if look.selected {
        let c = theme::color32(t.on_accent);
        (c, c)
    } else if look.enabled {
        (theme::color32(t.ink), theme::color32(t.mid))
    } else {
        (theme::color32(t.mid), theme::color32(t.mid))
    };
    let painter = ui.painter();
    painter.rect_filled(pill, egui::Rounding::same(pill.height() / 2.0), fill);
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(pill.left() + 10.0 + ICON_SIZE / 2.0, pill.center().y),
        egui::vec2(ICON_SIZE, ICON_SIZE),
    );
    let icon_rect = if look.compact {
        egui::Rect::from_center_size(pill.center(), egui::vec2(ICON_SIZE, ICON_SIZE))
    } else {
        icon_rect
    };
    crate::widgets::tool_button::paint_icon_at(painter, look.icon, icon_rect, main);
    crate::widgets::tool_button::record_drawn(look.icon, look.label, !look.compact, icon_rect);
    if !look.compact {
        let x = icon_rect.right() + 8.0;
        let label_pos = egui::pos2(
            x,
            pill.center().y - if look.state.is_empty() { 8.0 } else { 12.0 },
        );
        let state_pos = egui::pos2(x, pill.center().y + 2.0);
        painter.text(
            label_pos,
            egui::Align2::LEFT_TOP,
            look.label,
            egui::FontId::proportional(13.5),
            main,
        );
        painter.text(
            state_pos,
            egui::Align2::LEFT_TOP,
            look.state,
            egui::FontId::proportional(10.5),
            sub,
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            pill.expand(2.0),
            egui::Rounding::same(pill.height() / 2.0 + 2.0),
            egui::Stroke::new(2.0_f32, theme::color32(t.accent)),
        );
    }
    let name = format!("{}: {}", look.label, look.state);
    let selected = look.selected;
    let enabled = look.enabled;
    response.widget_info(|| {
        if enabled {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
        } else {
            // A step that cannot open yet is announced as a disabled label and takes no focus.
            egui::WidgetInfo::labeled(egui::WidgetType::Label, false, &name)
        }
    });
    response.on_hover_text(tip)
}

/// The button of the action that moves the work on: filled with the accent colour. Where the
/// surrounding UI is disabled (behind a dialog) it is a plain button, because egui fades what is
/// painted there.
pub fn primary_button<'a>(ui: &egui::Ui, label: &'a str) -> egui::Button<'a> {
    if !ui.is_enabled() {
        return egui::Button::new(label);
    }
    let t = theme::tokens_for(ui.visuals());
    egui::Button::new(egui::RichText::new(label).color(theme::color32(t.on_accent)))
        .fill(theme::color32(t.accent))
}

/// [`primary_button`] with an icon before the label.
pub fn primary_action(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    add: impl FnOnce(&mut egui::Ui, egui::Button<'static>) -> egui::Response,
) -> egui::Response {
    let t = theme::tokens_for(ui.visuals());
    let enabled = ui.is_enabled();
    let color = enabled.then(|| theme::color32(t.on_accent));
    crate::widgets::tool_button::with_icon(ui, icon, label, color, |ui, text| {
        let mut button = egui::Button::new(text);
        if enabled {
            button = button.fill(theme::color32(t.accent));
        }
        add(ui, button)
    })
}

/// A row of numbered steps for a wizard: the current one filled, finished ones marked "done" in
/// words. `steps` are the names; `current` is the index of the step being shown.
///
/// F26 (full-app test): a finished step is a control: clicking it (or Enter on it) goes back to
/// it, and the index of that step is returned. Steps still to do only show where the user is.
pub fn stepper(ui: &mut egui::Ui, steps: &[&str], current: usize) -> Option<usize> {
    let mut chosen = None;
    let visuals = ui.visuals().clone();
    let t = theme::tokens_for(&visuals);
    let disabled_ui = !ui.is_enabled();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, name) in steps.iter().enumerate() {
            let state = match i.cmp(&current) {
                std::cmp::Ordering::Less => "done",
                std::cmp::Ordering::Equal => "current",
                std::cmp::Ordering::Greater => ui_text::tr!("widgets.shell.to_do"),
            };
            let text = format!("{}  {}", i + 1, name);
            let font = egui::FontId::proportional(13.5);
            let galley =
                ui.painter()
                    .layout_no_wrap(text.clone(), font.clone(), theme::color32(t.ink));
            let state_font = egui::FontId::proportional(10.5);
            let state_galley = ui.painter().layout_no_wrap(
                state.to_string(),
                state_font.clone(),
                theme::color32(t.mid),
            );
            let width = 12.0 + galley.size().x + 8.0 + state_galley.size().x + 12.0;
            let done = i < current;
            let sense = if done {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), sense);
            let selected = i == current;
            let fill = if disabled_ui {
                egui::Color32::TRANSPARENT
            } else if selected {
                theme::color32(t.accent)
            } else if done && response.hovered() {
                ui.visuals().widgets.hovered.weak_bg_fill
            } else {
                theme::color32(t.control)
            };
            let (main, sub) = if disabled_ui {
                (theme::color32(t.ink), theme::color32(t.ink))
            } else if selected {
                (theme::color32(t.on_accent), theme::color32(t.on_accent))
            } else {
                (theme::color32(t.ink), theme::color32(t.mid))
            };
            let painter = ui.painter();
            // F26: a done step is a button back to it, so it has a button's border.
            let border = if done && !disabled_ui {
                ui.visuals().widgets.inactive.bg_stroke
            } else {
                egui::Stroke::NONE
            };
            painter.rect(
                rect,
                egui::Rounding::same(rect.height() / 2.0),
                fill,
                border,
            );
            painter.text(
                egui::pos2(rect.left() + 12.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                font,
                main,
            );
            painter.text(
                egui::pos2(rect.right() - 12.0, rect.center().y + 1.0),
                egui::Align2::RIGHT_CENTER,
                state,
                state_font,
                sub,
            );
            let name = ui_text::tr!(
                "widgets.shell.step_of",
                i = i + 1,
                steps = steps.len(),
                value = name,
                state = state
            );
            if done {
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        rect.expand(2.0),
                        egui::Rounding::same(rect.height() / 2.0 + 2.0),
                        ui.visuals().selection.stroke,
                    );
                }
                // The button is named by its step; "Step 1 of 4 … done" stays on the pill.
                let step = steps[i].to_string();
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &step)
                });
                let response = response
                    .on_hover_text(ui_text::tr!("widgets.shell.go_back_to_this_step"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    chosen = Some(i);
                }
            } else {
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &name)
                });
            }
        }
    });
    chosen
}

/// The command bar in the middle of the top bar: a field-shaped button that opens the palette.
pub fn command_bar(ui: &mut egui::Ui, center_x: f32, width: f32, shortcut: &str) -> egui::Response {
    let bar = ui.max_rect();
    // A language with longer words widens the bar so the hint clears the label (UIX-41.2); where
    // it still cannot, the shortcut is left to the tooltip.
    let text_width = |text: &str, font: egui::FontId| {
        ui.fonts(|f| {
            f.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
                .size()
                .x
        })
    };
    let needed = 14.0
        + ICON_SIZE
        + text_width(
            ui_text::tr!("widgets.shell.search_or_run_a_command"),
            egui::FontId::proportional(13.0),
        )
        + 12.0
        + text_width(shortcut, egui::FontId::monospace(11.0))
        + 10.0;
    let width = width.max(needed.min(bar.width() * 0.4));
    let rect = egui::Rect::from_center_size(
        egui::pos2(center_x, bar.center().y),
        egui::vec2(width, 26.0),
    );
    let response = ui.interact(rect, egui::Id::new("command_bar"), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            ui_text::tr!("widgets.shell.search_commands"),
        )
    });
    let visuals = ui.visuals().clone();
    let t = theme::tokens_for(&visuals);
    let hovered = response.hovered();
    let painter = ui.painter();
    painter.rect(
        rect,
        egui::Rounding::same(theme::CONTROL_RADIUS),
        theme::color32(t.control),
        egui::Stroke::new(
            1.0_f32,
            if hovered || response.has_focus() {
                theme::color32(t.accent)
            } else {
                theme::color32(t.line)
            },
        ),
    );
    crate::widgets::tool_button::overlay_icon(
        painter,
        Icon::Search,
        egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(8.0 + ICON_SIZE / 2.0, 0.0),
            egui::Vec2::splat(ICON_SIZE),
        ),
        // Behind a dialog egui fades it, so it starts from the brightest text (as the steps do).
        theme::color32(if ui.is_enabled() { t.mid } else { t.ink }),
        ui_text::tr!("widgets.shell.search_commands"),
    );
    painter.text(
        rect.left_center() + egui::vec2(14.0 + ICON_SIZE, 0.0),
        egui::Align2::LEFT_CENTER,
        ui_text::tr!("widgets.shell.search_or_run_a_command"),
        egui::FontId::proportional(13.0),
        theme::color32(t.mid),
    );
    if needed <= width {
        painter.text(
            rect.right_center() - egui::vec2(10.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            shortcut,
            egui::FontId::monospace(11.0),
            theme::color32(t.mid),
        );
    }
    response
        .on_hover_text(ui_text::tr!(
            "widgets.shell.search_or_run_any_command",
            shortcut = shortcut
        ))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The ORION mark, drawn small: the app icon as a texture loaded once.
pub fn logo(ui: &mut egui::Ui, size: f32) {
    let id = egui::Id::new("orion_logo_texture");
    let texture = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = texture.unwrap_or_else(|| {
        let image = image_from_png(LOGO_PNG);
        let handle = ui
            .ctx()
            .load_texture("orion_logo", image, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, handle.clone()));
        handle
    });
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter().image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

const LOGO_PNG: &[u8] = include_bytes!("../../../../assets/brand/icons/orion-64.png");

fn image_from_png(bytes: &[u8]) -> egui::ColorImage {
    match eframe::icon_data::from_png_bytes(bytes) {
        Ok(icon) => egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        ),
        Err(_) => egui::ColorImage::new([1, 1], egui::Color32::TRANSPARENT),
    }
}
