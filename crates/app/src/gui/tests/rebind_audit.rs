//! UIX-27.2: rebind 20 commands, restart, and run each from its new shortcut. A count of the
//! commands that fail after the restart is 0: each new key combination reaches exactly its own
//! command, and the old default no longer does.

use super::*;
use crate::keymap::{entries, Bound, Keymap, Shortcut};

/// The 20 commands rebound: workflow tabs, view, files and toggles that run without a dialog.
const REBOUND: [&str; 20] = [
    "Go to Geometry",
    "Go to Mesh",
    "Go to Case Setup",
    "Go to Run & Monitor",
    "Go to Post-Processing",
    "Go to History & Trust",
    "Compact Toolbar",
    "Reset Layout",
    "Zoom to Fit",
    "Zoom to Selection",
    "Reset View",
    "Clear Selection",
    "Copy Coordinates",
    "Reload Theme File",
    "Cancel Mesh Run",
    "Toggle Notification Sound",
    "Toggle Advanced Options",
    "Next Workflow Tab",
    "Previous Workflow Tab",
    "Reload Settings File",
];

const KEYS: [egui::Key; 20] = [
    egui::Key::A,
    egui::Key::B,
    egui::Key::C,
    egui::Key::D,
    egui::Key::E,
    egui::Key::F,
    egui::Key::G,
    egui::Key::H,
    egui::Key::I,
    egui::Key::J,
    egui::Key::K,
    egui::Key::L,
    egui::Key::M,
    egui::Key::N,
    egui::Key::O,
    egui::Key::P,
    egui::Key::Q,
    egui::Key::R,
    egui::Key::S,
    egui::Key::T,
];

fn fired() -> Vec<Bound> {
    super::super::FIRED_BOUND.with(|f| std::mem::take(&mut *f.borrow_mut()))
}

#[test]
fn test_uix_27_twenty_rebound_commands_run_from_their_new_shortcut_after_a_restart() {
    let (dir, file) = temp_state_file("uix27-twenty");
    let mut app = launch_with(&file);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    // The 20 rebinds, made the way the screen does: a keymap saved through Settings > Shortcuts.
    let mut keymap = Keymap::default();
    let mut defaults = Vec::new();
    let table = entries();
    for (name, key) in REBOUND.iter().zip(KEYS) {
        let entry = table
            .iter()
            .find(|e| e.name == *name)
            .unwrap_or_else(|| panic!("{name} is a command"));
        defaults.push(entry.default.and_then(|d| Shortcut::parse(d).ok()));
        let shortcut = Shortcut {
            ctrl: true,
            shift: false,
            alt: true,
            key,
        };
        keymap.set(name, Some(shortcut));
    }
    assert!(keymap.conflicts().is_empty());
    app.apply_keymap(keymap);
    force_stop_launch(app);

    // Restart: the keymap is read back from `shortcuts.txt`.
    let mut app = launch_with(&file);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    fired();
    let modifiers = egui::Modifiers::COMMAND | egui::Modifiers::ALT;
    let mut failed = Vec::new();
    for ((name, key), default) in REBOUND.iter().zip(KEYS).zip(&defaults) {
        let entry = table.iter().find(|e| e.name == *name).unwrap();
        fired();
        frame(&ctx, &mut app, vec![super::key(key, modifiers)]);
        let got = fired();
        if got != vec![entry.action] {
            failed.push(format!("{name}: Ctrl+Alt+{key:?} ran {got:?}"));
        }
        // The old default no longer reaches the command.
        if let Some(old) = default {
            let mut mods = egui::Modifiers::NONE;
            if old.ctrl {
                mods = mods | egui::Modifiers::COMMAND;
            }
            if old.shift {
                mods = mods | egui::Modifiers::SHIFT;
            }
            if old.alt {
                mods = mods | egui::Modifiers::ALT;
            }
            fired();
            frame(&ctx, &mut app, vec![super::key(old.key, mods)]);
            if fired().contains(&entry.action) {
                failed.push(format!("{name}: the old shortcut {old} still runs it"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}
