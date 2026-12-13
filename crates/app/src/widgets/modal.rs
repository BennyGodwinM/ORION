//! Shared plumbing for modal dialogs (UX Baseline "Keyboard & focus"): Tab/Shift+Tab presses
//! are taken out of the frame's raw input while the dialog is open (so egui's own traversal
//! cannot move focus onto the disabled controls behind it) and replayed as a cycle through the
//! dialog's own controls; a dimmed, click-absorbing backdrop covers the rest of the window.
//! The same pattern `MeshWorkspace`'s Override dialog uses.

#[derive(Debug, Default)]
pub struct ModalFocus {
    pending_tabs: Vec<bool>,
}

impl ModalFocus {
    /// Call before the frame runs (`eframe::App::raw_input_hook`) while the dialog is open.
    pub fn filter_input(&mut self, raw_input: &mut egui::RawInput) {
        raw_input.events.retain(|event| match event {
            egui::Event::Key {
                key: egui::Key::Tab,
                pressed,
                modifiers,
                ..
            } => {
                if *pressed {
                    self.pending_tabs.push(modifiers.shift);
                }
                false
            }
            _ => true,
        });
    }

    /// Moves focus one step through `order` (wrapping) for each Tab taken by `filter_input`;
    /// focus outside the dialog lands on its first (Tab) or last (Shift+Tab) control.
    pub fn cycle(&mut self, ctx: &egui::Context, order: &[egui::Id]) {
        if order.is_empty() {
            self.pending_tabs.clear();
            return;
        }
        for shift in std::mem::take(&mut self.pending_tabs) {
            let focused = ctx.memory(|m| m.focused());
            let current = focused.and_then(|f| order.iter().position(|id| *id == f));
            let next = match (current, shift) {
                (Some(i), false) => (i + 1) % order.len(),
                (Some(i), true) => (i + order.len() - 1) % order.len(),
                (None, false) => 0,
                (None, true) => order.len() - 1,
            };
            ctx.memory_mut(|m| m.request_focus(order[next]));
        }
    }
}

/// A dimmed, click-absorbing backdrop under a modal dialog.
pub fn backdrop(ctx: &egui::Context, id: &str) {
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .fixed_pos(ctx.screen_rect().min)
        .movable(false)
        .interactable(true)
        .show(ctx, |ui| {
            let rect = ctx.screen_rect();
            ui.painter()
                .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(96));
            ui.allocate_rect(rect, egui::Sense::click());
        });
}

/// The modal dialog window itself: centred, fixed, drawn above the backdrop.
pub fn dialog_window(title: &str) -> egui::Window<'_> {
    egui::Window::new(title)
        .order(egui::Order::Tooltip)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .movable(false)
}
