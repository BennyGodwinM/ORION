//! UIX-10: one word for one action, and one icon for one action, in all modules. The audit reads
//! the words of every place the app names an action: the native menus, the command palette, the
//! Model Tree's context menus, the 3D view's menu, every icon with its label, and the buttons,
//! checkboxes, tabs and links of 100 or more screen states.

use super::keyboard_audit::walk_all_screens;
use super::tooltip_audit::{controls, frame_at};
use super::*;
use crate::widgets::tool_button::take_drawn;
use std::collections::{BTreeMap, BTreeSet};

/// Pairs of verbs that name one action. An action's name may use only the first word of a pair
/// or only the second, never both. A pair is here only when the two words mean the same action
/// in this application ("Close" a window is not "Quit" the program, "Clear" a selection is not
/// "Delete" a file; "Reload from file" re-reads a file the user edited while "Refresh" looks
/// again at live data; "Pick" takes a point in the 3D view while "Select" chooses objects).
const SAME_ACTION: [(&str, &str); 20] = [
    ("remove", "delete"),
    ("cancel", "abort"),
    ("close", "dismiss"),
    ("open", "load"),
    ("save", "store"),
    ("browse", "choose"),
    ("create", "make"),
    ("apply", "confirm"),
    ("stop", "halt"),
    ("run", "execute"),
    ("show", "display"),
    ("hide", "conceal"),
    ("start", "begin"),
    ("reset", "restore"),
    ("edit", "modify"),
    ("add", "insert"),
    ("copy", "duplicate"),
    ("export", "download"),
    ("find", "search"),
    ("import", "upload"),
];

/// Where a word was read, for the report.
type Sources = BTreeMap<String, BTreeSet<String>>;

fn note(words: &mut Sources, source: &str, text: &str) {
    let first = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    if !first.is_empty() {
        words
            .entry(first)
            .or_default()
            .insert(format!("{source}: {}", text.trim()));
    }
}

/// The labels of every entry of a native menu, with its submenus' entries.
fn menu_labels(entries: Vec<(String, muda::MenuItemKind)>, out: &mut Vec<String>) {
    for (label, item) in entries {
        if let Some(sub) = item.as_submenu() {
            menu_labels(submenu_entries(sub), out);
        } else if item.as_predefined_menuitem().is_none() {
            out.push(label);
        }
    }
}

/// UIX-10 (UIX-10.1): across the menus, the palette, the tree, the 3D view menu, the icons and
/// the controls of every screen state, no action has two names from [`SAME_ACTION`].
#[test]
fn test_uix_10_one_word_per_action_across_menus_icons_tree_and_controls() {
    let mut words = Sources::new();
    // The native menus.
    {
        let _lock = lock_native_menu();
        let native = build_native_menu_unlocked();
        let mut labels = Vec::new();
        menu_labels(menu_entries(&native.menu), &mut labels);
        assert!(labels.len() >= 12, "{} menu items", labels.len());
        for l in &labels {
            note(&mut words, "menu", l);
        }
    }
    // The command palette.
    assert!(crate::command_palette::COMMANDS.len() >= 40);
    for c in crate::command_palette::COMMANDS {
        note(&mut words, "palette", c.name);
    }
    // The Model Tree's context menus and the 3D view's.
    let (dir, app) = super::menu_audit::full_tree_app();
    let mut tree_items = 0;
    for node in app.project_tree().walk() {
        for e in &node.menu {
            tree_items += 1;
            note(&mut words, "tree menu", &e.label);
        }
    }
    assert!(tree_items >= 20, "{tree_items} tree menu entries");
    for object in crate::view_menu::ViewObject::ALL {
        for c in crate::view_menu::commands(object, None) {
            note(&mut words, "view menu", c.label());
        }
    }
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);

    // Every icon with its label, and every control of every screen state.
    let mut icon_labels: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut label_icons: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut screens = 0;
    walk_all_screens(&mut |name, _dialog, ctx, app, clock| {
        screens += 1;
        take_drawn();
        for _ in 0..3 {
            *clock += 0.1;
            frame_at(ctx, app, vec![], *clock);
        }
        for d in take_drawn() {
            icon_labels
                .entry(format!("{:?}", d.icon))
                .or_default()
                .insert(d.label.clone());
            label_icons
                .entry(d.label.to_lowercase())
                .or_default()
                .insert(format!("{:?}", d.icon));
            note(&mut words, "icon", &d.label);
        }
        for c in controls(ctx) {
            // The words of a control that names an action: not the tabs (nouns), the field
            // values or the choices of a list.
            if matches!(c.kind.as_str(), "Button" | "Checkbox" | "Link") {
                note(&mut words, &format!("{name} {}", c.kind), &c.label);
            }
        }
    });
    assert!(screens >= 100, "{screens} screens");

    // One icon, one label; one label, one icon.
    let many_labels: Vec<_> = icon_labels.iter().filter(|(_, l)| l.len() > 1).collect();
    assert!(
        many_labels.is_empty(),
        "one icon, two names: {many_labels:?}"
    );
    let many_icons: Vec<_> = label_icons.iter().filter(|(_, i)| i.len() > 1).collect();
    assert!(many_icons.is_empty(), "one name, two icons: {many_icons:?}");

    // One word per action.
    let mut both = Vec::new();
    for (a, b) in SAME_ACTION {
        if words.contains_key(a) && words.contains_key(b) {
            let show = |w: &str| {
                words[w]
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" | ")
            };
            both.push(format!("{a} ({}) and {b} ({})", show(a), show(b)));
        }
    }
    assert!(both.is_empty(), "two words for one action: {both:#?}");
    assert!(
        words.len() >= 60,
        "only {} distinct first words",
        words.len()
    );
}
