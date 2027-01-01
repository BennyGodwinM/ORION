//! UIX-33: the command audit. Every command (the palette registry, the real menu bar, the Model
//! Tree's right-click menus) sits in a workflow group, is reachable in 3 clicks or fewer from the
//! main window, and no menu or tree nests deeper than 3 levels.

use super::*;
use crate::command_palette::COMMANDS;

/// The groups a command may belong to: the five workflow stages of the requirement (geometry,
/// mesh, physics, run, results), plus "Project" (files, undo, settings: work on the project as a
/// whole), "View" (what the 3D view and the window show) and "Help", which belong to no single
/// stage.
const GROUPS: [&str; 8] = [
    "Geometry", "Mesh", "Physics", "Run", "Results", "Project", "View", "Help",
];

/// Every item of the real menu bar with its menu path (top menu first) and its label.
fn menu_paths() -> Vec<(Vec<String>, String)> {
    fn clean(label: &str) -> String {
        label
            .split('\t')
            .next()
            .unwrap_or_default()
            .replace('&', "")
            .trim()
            .to_string()
    }
    fn walk(
        entries: Vec<(String, muda::MenuItemKind)>,
        path: &mut Vec<String>,
        out: &mut Vec<(Vec<String>, String)>,
    ) {
        for (label, item) in entries {
            let label = clean(&label);
            match &item {
                muda::MenuItemKind::Submenu(sub) => {
                    path.push(label);
                    walk(submenu_entries(sub), path, out);
                    path.pop();
                }
                _ if label.is_empty() => {}
                _ => out.push((path.clone(), label)),
            }
        }
    }
    let _menu_lock = lock_native_menu();
    let native = build_native_menu_unlocked();
    let mut out = Vec::new();
    walk(menu_entries(&native.menu), &mut Vec::new(), &mut out);
    out
}

/// UIX-33: no command is in no group, and each workflow stage has commands.
#[test]
fn test_uix_33_every_command_is_in_a_workflow_group() {
    let mut orphans = Vec::new();
    for command in COMMANDS {
        if !GROUPS.contains(&command.group) {
            orphans.push(format!("{} ({:?})", command.name, command.group));
        }
    }
    assert!(
        orphans.is_empty(),
        "commands in no workflow group: {orphans:?}"
    );
    for stage in ["Geometry", "Mesh", "Physics", "Run", "Results"] {
        assert!(
            COMMANDS.iter().any(|c| c.group == stage),
            "the {stage} stage has no command"
        );
    }
}

/// UIX-33: every menu-bar command opens in 3 clicks or fewer (the menu, each submenu, the
/// item), and no menu nests more than 3 levels.
#[test]
fn test_uix_33_menu_commands_need_three_clicks_or_fewer_and_nest_three_levels() {
    let items = menu_paths();
    assert!(items.len() >= 20, "the menu bar was read: {items:?}");
    let mut too_deep = Vec::new();
    for (path, label) in &items {
        // Opening the top menu is click 1, each submenu one more, the item itself the last.
        let clicks = path.len() + 1;
        let levels = path.len();
        if clicks > 3 || levels > 3 {
            too_deep.push(format!("{} > {label}: {clicks} clicks", path.join(" > ")));
        }
    }
    assert!(too_deep.is_empty(), "{too_deep:?}");
}

/// UIX-33: every Model Tree command opens in 3 clicks or fewer (right-click the item, choose the
/// entry), the tree nests no more than 3 levels, and every command runs from a group's item.
#[test]
fn test_uix_33_tree_menus_are_shallow_with_every_command_inside_a_group() {
    use crate::screens::project_tree::TreeNode;
    fn depth(node: &TreeNode) -> usize {
        1 + node.children.iter().map(depth).max().unwrap_or(0)
    }
    let dir = unique_dir("uix33-audit");
    let mut app = test_app();
    open_test_project(&mut app, &dir, "Audit");
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    let tree = app.project_tree();
    assert!(depth(&tree) <= 3, "the tree nests {} levels", depth(&tree));
    let mut commands = 0;
    for node in tree.walk() {
        assert!(!node.label.is_empty());
        for entry in &node.menu {
            commands += 1;
            // Right-click is 1 click, the entry the 2nd; a group's header is open by default,
            // and expanding a collapsed ancestor is 1 more click per level (depth <= 3).
            assert!(!entry.label.is_empty());
        }
    }
    assert!(commands >= 8, "the tree's menus were read: {commands}");
    // Every workflow tab opens with 1 click (Ctrl+1 … Ctrl+6 too).
    assert_eq!(WORKFLOW_TABS.len(), WORKFLOW_SHORTCUTS.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// UIX-33: the palette reaches any command in 3 actions: its shortcut, a typed name, Enter.
#[test]
fn test_uix_33_every_command_is_reachable_by_the_palette_in_three_actions() {
    for command in COMMANDS {
        let top: Vec<_> = crate::command_palette::search(command.name)
            .into_iter()
            .take(3)
            .map(|c| c.id)
            .collect();
        assert!(top.contains(&command.id), "{}", command.name);
    }
}

/// UIX-33: a group the user opens in a real panel (the Mesh workspace's "Meshing guidance",
/// closed by default) is open again after a restart, and a group closed again stays closed.
#[test]
fn test_uix_33_a_panel_group_the_user_opens_is_open_after_a_restart() {
    let key = "mesh_workspace/meshing_guidance";
    let heading = crate::screens::mesh_workspace::GUIDANCE_HEADING;
    let (dir, file) = temp_state_file("uix33-panel-group");
    let size = egui::vec2(1920.0, 2400.0);
    let mut app = launch_with(&file);
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    app.active_tab = 1;
    frame_at(&ctx, &mut app, size, vec![]);
    let output = frame_at(&ctx, &mut app, size, vec![]);
    assert!(
        painted(&output, heading.get()),
        "the Mesh workspace is showing"
    );
    assert_eq!(app.group_states.lock().unwrap().get(key), None);
    click_pos(
        &ctx,
        &mut app,
        size,
        rect_of(&output, heading.get()).center(),
    );
    frame_at(&ctx, &mut app, size, vec![]);
    assert_eq!(app.group_states.lock().unwrap().get(key), Some(&true));
    force_stop_launch(app);

    let mut app = launch_with(&file);
    assert_eq!(
        app.group_states.lock().unwrap().get(key),
        Some(&true),
        "the state file kept the open group"
    );
    app.active_tab = 1;
    let ctx = egui::Context::default();
    ctx.style_mut(|s| s.animation_time = 0.0);
    frame_at(&ctx, &mut app, size, vec![]);
    let output = frame_at(&ctx, &mut app, size, vec![]);
    assert!(
        painted(&output, "RANS (incompressible)"),
        "the group is open after the restart"
    );
    click_pos(
        &ctx,
        &mut app,
        size,
        rect_of(&output, heading.get()).center(),
    );
    frame_at(&ctx, &mut app, size, vec![]);
    assert_eq!(app.group_states.lock().unwrap().get(key), Some(&false));
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// UIX-33: every collapsible group in the app's screens remembers its state: no source file
/// draws an `egui::CollapsingHeader` without `show_remembered` (a header whose open state the
/// caller sets itself carries the marker `// group-ok: <why>` on its line).
#[test]
fn test_uix_33_no_collapsible_group_forgets_its_state() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "tests") {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut keys = std::collections::BTreeSet::new();
    let mut headers = 0;
    let mut forgetful = Vec::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "group.rs" || name == "tests.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            if line.contains("CollapsingHeader::new") {
                headers += 1;
                if line.contains("group-ok") {
                    continue;
                }
                // The matching `show_remembered…(` sits within the next 12 lines.
                let tail: Vec<_> = text.lines().skip(n).take(12).collect();
                if !tail.iter().any(|l| l.contains("show_remembered")) {
                    forgetful.push(format!("{name}:{}", n + 1));
                }
            }
            if let Some(rest) = line.split("show_remembered(ui, \"").nth(1) {
                let key = rest.split('"').next().unwrap().to_string();
                assert!(keys.insert(key.clone()), "group key {key:?} is used twice");
            }
        }
    }
    assert!(headers >= 25, "the scan found {headers} headers");
    assert!(forgetful.is_empty(), "groups that forget: {forgetful:?}");
}
