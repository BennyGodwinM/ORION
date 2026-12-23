//! UIX-33: collapsible groups that stay as the user left them. Every collapsible group in a
//! panel (a section of options, a results block, a help block) is drawn with
//! [`GroupExt::show_remembered`]: when the user collapses or expands it, the choice is kept in
//! the app's group store, and the app writes that store to its state file, so the group is
//! still collapsed (or open) after a restart. The Model Tree keeps its own groups the same way
//! (`screens::project_tree`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The groups' open or closed state, by key. Shared between the app (which saves it) and the
/// frame (which reads and writes it through the `egui::Context`).
pub type GroupStore = Arc<Mutex<BTreeMap<String, bool>>>;

fn store_id() -> egui::Id {
    egui::Id::new("orion_group_store")
}

/// Hands the app's store to the frame; called at the start of each frame.
pub fn provide(ctx: &egui::Context, store: &GroupStore) {
    ctx.data_mut(|d| d.insert_temp(store_id(), store.clone()));
}

fn store(ctx: &egui::Context) -> Option<GroupStore> {
    ctx.data(|d| d.get_temp::<GroupStore>(store_id()))
}

#[cfg(test)]
thread_local! {
    /// UIX-37 audit: the rectangle of the body of each open group drawn since the last
    /// [`take_open_bodies`], so a test can tell which controls sit in a group.
    static OPEN_BODIES: std::cell::RefCell<Vec<egui::Rect>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
thread_local! {
    /// BAS-09 audit: draw every group open, so the fields inside closed ones are read too.
    static FORCE_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Holds every group open (or stops holding them) on this thread (tests only).
#[cfg(test)]
pub fn force_open_groups(on: bool) {
    FORCE_OPEN.with(|f| f.set(on));
}

/// The bodies of the open groups drawn since the last call (tests only).
#[cfg(test)]
pub fn take_open_bodies() -> Vec<egui::Rect> {
    OPEN_BODIES.with(|b| std::mem::take(&mut *b.borrow_mut()))
}

/// What a collapsible header does besides egui's own `show`.
pub trait GroupExt {
    /// Like `show`, but the group keeps the user's choice across restarts. `key` names the group
    /// (unique in the app: `screen/heading`).
    fn show_remembered<R>(
        self,
        ui: &mut egui::Ui,
        key: &str,
        add_body: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::collapsing_header::CollapsingResponse<R>;

    /// As `show_remembered`, but the choice is only kept while `remember` is true (a header held
    /// open by a search must not record "open").
    fn show_remembered_if<R>(
        self,
        ui: &mut egui::Ui,
        key: &str,
        remember: bool,
        add_body: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::collapsing_header::CollapsingResponse<R>;
}

impl GroupExt for egui::CollapsingHeader {
    fn show_remembered<R>(
        self,
        ui: &mut egui::Ui,
        key: &str,
        add_body: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::collapsing_header::CollapsingResponse<R> {
        self.show_remembered_if(ui, key, true, add_body)
    }

    fn show_remembered_if<R>(
        self,
        ui: &mut egui::Ui,
        key: &str,
        remember: bool,
        add_body: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::collapsing_header::CollapsingResponse<R> {
        use egui::collapsing_header::CollapsingState;
        let salt = egui::Id::new(("orion_group", key));
        // The header's own id: egui draws it in a vertical child of `ui` (id `child`) and hashes
        // the `id_source` once more. The twenty-group test fails if this ever drifts.
        let id = ui.id().with("child").with(egui::Id::new(salt));
        let ctx = ui.ctx().clone();
        #[cfg(test)]
        if FORCE_OPEN.with(|f| f.get()) {
            let mut state = CollapsingState::load_with_default_open(&ctx, id, true);
            state.set_open(true);
            state.store(&ctx);
            return self.id_source(salt).show(ui, add_body);
        }
        let store = if remember { store(&ctx) } else { None };
        if let Some(store) = &store {
            let kept = store.lock().ok().and_then(|s| s.get(key).copied());
            if let Some(open) = kept {
                let mut state = CollapsingState::load_with_default_open(&ctx, id, open);
                // Also stores when egui holds no state yet (the first frame after a restart).
                if CollapsingState::load(&ctx, id).is_none() || state.is_open() != open {
                    state.set_open(open);
                    state.store(&ctx);
                }
            }
        }
        let before = CollapsingState::load(&ctx, id).map(|s| s.is_open());
        let response = self.id_source(salt).show(ui, add_body);
        if let (Some(store), Some(before)) = (&store, before) {
            let after = CollapsingState::load(&ctx, id).map(|s| s.is_open());
            if let (Some(after), Ok(mut groups)) = (after, store.lock()) {
                if after != before {
                    groups.insert(key.to_string(), after);
                }
            }
        }
        #[cfg(test)]
        if let Some(body) = &response.body_response {
            OPEN_BODIES.with(|b| b.borrow_mut().push(body.rect));
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame drawing `keys` as groups (each with a label inside); `click` is a pointer press.
    fn frame(
        ctx: &egui::Context,
        store: &GroupStore,
        keys: &[String],
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 2400.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            provide(ctx, store);
            egui::CentralPanel::default().show(ctx, |ui| {
                for key in keys {
                    egui::CollapsingHeader::new(key.as_str())
                        .default_open(true)
                        .show_remembered(ui, key, |ui| {
                            ui.label(format!("body of {key}"));
                        });
                }
            });
        })
    }

    fn painted(out: &egui::FullOutput, text: &str) -> bool {
        fn walk(shape: &egui::Shape, text: &str) -> bool {
            match shape {
                egui::Shape::Text(t) => t.galley.text() == text,
                egui::Shape::Vec(v) => v.iter().any(|s| walk(s, text)),
                _ => false,
            }
        }
        out.shapes.iter().any(|c| walk(&c.shape, text))
    }

    fn click(ctx: &egui::Context, store: &GroupStore, keys: &[String], at: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, store, keys, vec![egui::Event::PointerMoved(at)]);
        frame(ctx, store, keys, vec![button(true)]);
        frame(ctx, store, keys, vec![button(false)]);
    }

    /// UIX-33: 20 groups the user collapses stay collapsed in a new context (a restart), the
    /// 20 the user left open stay open, and the store survives a JSON round trip (the state file).
    #[test]
    fn test_uix_33_twenty_collapsed_groups_stay_collapsed_after_a_restart() {
        let keys: Vec<String> = (0..40).map(|i| format!("group {i:02}")).collect();
        let store: GroupStore = Default::default();
        let ctx = egui::Context::default();
        ctx.style_mut(|s| s.animation_time = 0.0);
        frame(&ctx, &store, &keys, vec![]);
        // Collapse the even-numbered groups (20 of them), one at a time, from the top.
        for key in keys.iter().step_by(2) {
            let out = frame(&ctx, &store, &keys, vec![]);
            assert!(
                painted(&out, &format!("body of {key}")),
                "{key} starts open"
            );
            // A click on the header's label toggles the group.
            click(&ctx, &store, &keys, label_rect(&out, key).center());
            let out = frame(&ctx, &store, &keys, vec![]);
            assert!(!painted(&out, &format!("body of {key}")), "{key} collapsed");
        }
        let saved = serde_json::to_string(&*store.lock().unwrap()).unwrap();
        let kept: BTreeMap<String, bool> = serde_json::from_str(&saved).unwrap();
        assert_eq!(kept.values().filter(|open| !**open).count(), 20);

        // A restart: a new context (no egui memory) and a store read from the file.
        let store: GroupStore = Arc::new(Mutex::new(kept));
        let ctx = egui::Context::default();
        ctx.style_mut(|s| s.animation_time = 0.0);
        frame(&ctx, &store, &keys, vec![]);
        let out = frame(&ctx, &store, &keys, vec![]);
        for (n, key) in keys.iter().enumerate() {
            let open = painted(&out, &format!("body of {key}"));
            assert_eq!(open, n % 2 == 1, "{key} after the restart");
        }
    }

    /// The text's rectangle in the frame's shapes.
    fn label_rect(out: &egui::FullOutput, text: &str) -> egui::Rect {
        fn walk(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                egui::Shape::Vec(v) => v.iter().find_map(|s| walk(s, text)),
                _ => None,
            }
        }
        out.shapes
            .iter()
            .find_map(|c| walk(&c.shape, text))
            .unwrap_or_else(|| panic!("{text} not painted"))
    }

    /// A header held open by a search records nothing.
    #[test]
    fn test_uix_33_a_search_held_open_group_does_not_record() {
        let store: GroupStore = Default::default();
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 400.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    provide(ctx, &store);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        egui::CollapsingHeader::new("held")
                            .open(Some(true))
                            .show_remembered_if(ui, "held", false, |ui| {
                                ui.label("x");
                            });
                    });
                },
            );
        }
        assert!(store.lock().unwrap().is_empty());
    }
}
