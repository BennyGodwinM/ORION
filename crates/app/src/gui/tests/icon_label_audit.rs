//! UIX-01: every icon shows a text label in the default setting, and the user can hide the
//! labels. The audit lists every icon the app draws on each walked screen (main screens, every
//! Case Setup step, dialogs, a running and a converged run) and checks each has its label beside
//! it; a source scan checks no icon is drawn outside the two tool-button functions that record it.

use super::tooltip_audit::{frame_at, walk_screens};
use super::*;
use crate::widgets::tool_button::{take_drawn, Icon};

#[test]
fn test_uix_01_every_icon_shows_its_label_by_default() {
    let mut problems = Vec::new();
    let mut screens = 0;
    let mut icons = 0;
    let mut kinds = std::collections::HashSet::new();
    walk_screens(&mut |name, _dialog, ctx, app, clock| {
        assert!(
            !app.compact_toolbar,
            "{name}: the walk uses the default setting"
        );
        take_drawn();
        *clock += 0.1;
        frame_at(ctx, app, vec![], *clock);
        let drawn = take_drawn();
        screens += 1;
        icons += drawn.len();
        for d in drawn {
            kinds.insert(format!("{:?}", d.icon));
            if !d.label_shown || d.label.trim().is_empty() {
                problems.push(format!("{name}: {:?} icon has no label", d.icon));
            }
        }
    });
    assert!(screens >= 30, "only {screens} screens walked");
    assert!(
        icons >= screens * 7,
        "only {icons} icons drawn on {screens} screens"
    );
    // Every icon of the toolbar and the workflow bar was seen. The icons of ordinary buttons
    // are audited by `icon_set_audit`.
    for icon in [
        Icon::Geometry,
        Icon::Mesh,
        Icon::CaseSetup,
        Icon::Run,
        Icon::Results,
        Icon::History,
        Icon::Layouts,
    ] {
        assert!(kinds.contains(&format!("{icon:?}")), "{icon:?} never drawn");
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// A fresh install starts with the labels on; the View menu's compact toolbar hides them and the
/// choice survives a restart.
#[test]
fn test_uix_01_labels_on_by_default_and_hideable() {
    let (dir, file) = temp_state_file("uix01-labels");
    let mut app = launch_with(&file);
    assert!(!app.compact_toolbar, "labels are on in a fresh install");
    let ctx = egui::Context::default();
    let size = egui::vec2(1920.0, 1080.0);
    take_drawn();
    tooltip_audit::frame_at(&ctx, &mut app, vec![], 1.0);
    let drawn = take_drawn();
    assert!(!drawn.is_empty() && drawn.iter().all(|d| d.label_shown));
    let id = app.native_menu.compact_toolbar_id.clone();
    app.menu_event_sender.send(muda::MenuEvent { id }).unwrap();
    super::frame_at(&ctx, &mut app, size, vec![]);
    take_drawn();
    super::frame_at(&ctx, &mut app, size, vec![]);
    let drawn = take_drawn();
    assert!(app.compact_toolbar);
    assert!(!drawn.is_empty() && drawn.iter().all(|d| !d.label_shown));
    force_stop_launch(app);
    let app = launch_with(&file);
    assert!(
        app.compact_toolbar,
        "the hidden labels stay hidden after a restart"
    );
    force_stop_launch(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// No source file paints an icon except tool_button.rs, whose drawing functions record each
/// icon for this audit and `icon_set_audit`. The project tree draws no icons (text rows only).
#[test]
fn test_uix_01_icons_are_only_drawn_by_the_tool_buttons() {
    fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&root, &mut files);
    let mut offenders = Vec::new();
    for f in files {
        let name = f
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if name == "widgets/tool_button.rs" || name.contains("tests") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, line) in text.lines().enumerate() {
            if line.contains("icon.paint(") || (line.contains("Icon::") && line.contains(".paint("))
            {
                offenders.push(format!("{name}:{}", n + 1));
            }
        }
        if name == "screens/project_tree.rs" {
            assert!(
                !text.contains("tool_button::Icon"),
                "the tree draws no icons"
            );
        }
    }
    assert!(
        offenders.is_empty(),
        "icons painted outside tool_button.rs: {offenders:?}"
    );
}
