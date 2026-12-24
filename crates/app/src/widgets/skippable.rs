//! Issue #177: disabled controls that do not trap the Tab key.
//!
//! egui 0.28 hands Tab focus to a disabled widget and then drops it (`Context::create_widget`
//! calls `interested_in_focus` before it looks at `enabled`, and then `surrender_focus`es a
//! disabled widget), so the Tab that lands on a disabled button leaves nothing focused and the
//! walk starts again from the menu bar: every control after it, in the Geometry Workspace the Log
//! panel and the panel gutters, is out of reach going forward (WCAG 2.1.2, 2.4.3). Every place the
//! app disables something goes through this module, and `tests/no_raw_add_enabled.rs` fails if a
//! raw `add_enabled` / `add_enabled_ui` appears anywhere else. A disabled control is still drawn
//! disabled and still announced as disabled (its accessibility node says so); it is only not a
//! Tab stop. When egui is upgraded, re-check whether the behaviour is fixed upstream (the issue
//! recording it is linked from the PR) and, if it is, these can go back to plain `add_enabled`.

/// `ui.add_enabled(enabled, button)`, except that a disabled button is not a Tab stop: it gets a
/// sense that cannot take focus (`Sense::hover`), so Tab steps over it as it would over a label.
pub fn add_enabled_skippable(
    ui: &mut egui::Ui,
    enabled: bool,
    button: egui::Button<'_>,
) -> egui::Response {
    if enabled {
        ui.add(button)
    } else {
        ui.add_enabled(false, button.sense(egui::Sense::hover()))
    }
}

/// A disabled label (the workflow bar's tabs that cannot be opened yet). A label has no focusable
/// sense, so this is plain `add_enabled(false, ..)`; it lives here so the one place the app calls
/// `add_enabled` is this module.
pub fn add_disabled_label(
    ui: &mut egui::Ui,
    text: impl Into<egui::WidgetText>,
    hover: &str,
) -> egui::Response {
    let response = ui
        .add_enabled(false, egui::Label::new(text))
        .on_disabled_hover_text(hover);
    #[cfg(test)]
    DISABLED_LABELS.with(|l| l.borrow_mut().insert(response.id));
    response
}

#[cfg(test)]
thread_local! {
    /// UIX-06 audit: the labels drawn by [`add_disabled_label`], which stand in for controls.
    static DISABLED_LABELS: std::cell::RefCell<std::collections::HashSet<egui::Id>> =
        Default::default();
}

/// Whether `id` was drawn by [`add_disabled_label`] on this thread (tests only).
#[cfg(test)]
pub fn is_disabled_label(id: egui::Id) -> bool {
    DISABLED_LABELS.with(|l| l.borrow().contains(&id))
}

/// Draws `add_contents` disabled while a modal dialog is open (`modal_open`), and normally
/// otherwise. This is the only use of a disabled group in the app, and it cannot trap Tab: while
/// a modal is open the app routes Tab inside the dialog (`filter_modal_input`), so egui's own Tab
/// walk never runs over the disabled group behind it.
pub fn add_enabled_ui_behind_modal<R>(
    ui: &mut egui::Ui,
    modal_open: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    ui.add_enabled_ui(!modal_open, add_contents)
}

/// A button that disables itself when it is pressed (a busy "Browse…", "New Convergence Study…")
/// loses the keyboard focus it had: egui drops focus from a disabled widget, so the next Tab would
/// start again from the menu bar (WCAG 2.4.3). Call this after both buttons are drawn: when
/// `disabled` has just lost its focus because it was disabled (not because the user clicked or
/// tabbed away), focus moves to `neighbour`, the nearest control that is still enabled.
pub fn hand_focus_to(disabled: &egui::Response, neighbour: &egui::Response) {
    let ctx = &disabled.ctx;
    let user_moved_it = ctx.input(|i| i.pointer.any_pressed() || i.key_pressed(egui::Key::Tab));
    if disabled.lost_focus()
        && !disabled.enabled()
        && neighbour.enabled()
        && !user_moved_it
        && ctx.memory(|m| m.focused()).is_none()
    {
        neighbour.request_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// One frame of: "first", the busy-able button, its neighbour, "third". Returns the ids.
    fn frame(
        ctx: &egui::Context,
        busy: bool,
        events: Vec<egui::Event>,
        handoff: bool,
    ) -> ([egui::Id; 4], bool) {
        let mut ids = [egui::Id::NULL; 4];
        let mut clicked = false;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let first = ui.button("first");
                let button = add_enabled_skippable(ui, !busy, egui::Button::new("Browse…"));
                let neighbour = ui.button("Close");
                let third = ui.button("third");
                if handoff {
                    hand_focus_to(&button, &neighbour);
                }
                clicked = button.clicked();
                ids = [first.id, button.id, neighbour.id, third.id];
            });
        });
        (ids, clicked)
    }

    fn focused(ctx: &egui::Context) -> Option<egui::Id> {
        ctx.memory(|m| m.focused())
    }

    /// Issue #177 review: a button that disables itself after a keyboard press hands its focus to
    /// the next enabled control, so the next Tab moves on instead of wrapping to the start; and
    /// without the hand-off focus is lost (the problem).
    #[test]
    fn test_issue_177_a_button_that_disables_itself_hands_focus_to_its_neighbour() {
        for handoff in [true, false] {
            let ctx = egui::Context::default();
            let (ids, _) = frame(&ctx, false, vec![], handoff);
            // Tab to "first", Tab to the button.
            frame(&ctx, false, vec![key(egui::Key::Tab)], handoff);
            frame(&ctx, false, vec![], handoff);
            frame(&ctx, false, vec![key(egui::Key::Tab)], handoff);
            frame(&ctx, false, vec![], handoff);
            assert_eq!(focused(&ctx), Some(ids[1]), "the button has focus");
            // Enter presses it; the owner now marks it busy (disabled).
            let (_, clicked) = frame(&ctx, false, vec![key(egui::Key::Enter)], handoff);
            assert!(clicked, "Enter pressed the focused button");
            frame(&ctx, true, vec![], handoff);
            frame(&ctx, true, vec![], handoff);
            if handoff {
                assert_eq!(focused(&ctx), Some(ids[2]), "focus moved to the neighbour");
                frame(&ctx, true, vec![key(egui::Key::Tab)], handoff);
                frame(&ctx, true, vec![], handoff);
                assert_eq!(
                    focused(&ctx),
                    Some(ids[3]),
                    "Tab goes on to the next control"
                );
            } else {
                assert_eq!(focused(&ctx), None, "without the hand-off focus is dropped");
            }
        }
    }

    /// A disabled button made by the helper is not a Tab stop, and is still disabled for
    /// assistive technology.
    #[test]
    fn test_issue_177_a_disabled_button_is_not_a_tab_stop_but_is_disabled() {
        let ctx = egui::Context::default();
        let (ids, _) = frame(&ctx, true, vec![], false);
        let mut visited = Vec::new();
        for _ in 0..4 {
            frame(&ctx, true, vec![key(egui::Key::Tab)], false);
            frame(&ctx, true, vec![], false);
            visited.push(focused(&ctx));
        }
        assert!(
            !visited.contains(&Some(ids[1])),
            "the disabled button was a Tab stop: {visited:?}"
        );
        assert!(
            visited.contains(&Some(ids[2])) && visited.contains(&Some(ids[3])),
            "Tab steps over it to the controls after it: {visited:?}"
        );
        assert!(
            !ctx.read_response(ids[1]).unwrap().enabled(),
            "it is still announced as disabled"
        );
    }
}
