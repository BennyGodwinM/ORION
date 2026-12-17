//! UIX-17: an accessibility scan. With AccessKit on, egui builds the tree the Windows screen
//! reader interface reads (role, name, state of each control). The scan walks every screen state
//! of the hover audit and lists each interactive node that has no name.

use super::*;
use egui::accesskit::{NodeId, Role};

/// The roles of the controls a person operates.
fn is_control(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::RadioButton
            | Role::ComboBox
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::Slider
            | Role::SpinButton
            | Role::Link
            | Role::Tab
            | Role::MenuItem
            | Role::ToggleButton
            | Role::Switch
    )
}

/// What the scan found on one screen state.
#[derive(Default)]
struct Scan {
    controls: usize,
    unnamed: Vec<String>,
}

/// The nodes of the tree after `updates` (each node of an update replaces the one of its id),
/// walked from the root.
fn scan_tree(
    nodes: &std::collections::HashMap<NodeId, egui::accesskit::Node>,
    root: NodeId,
) -> Scan {
    let mut scan = Scan::default();
    let mut stack = vec![root];
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(node) = nodes.get(&id) else { continue };
        stack.extend(node.children().iter().copied());
        if node.is_hidden() || !is_control(node.role()) {
            continue;
        }
        scan.controls += 1;
        let named = node.name().is_some_and(|n| !n.trim().is_empty())
            || node.labelled_by().iter().any(|l| {
                nodes
                    .get(l)
                    .and_then(|n| n.name())
                    .is_some_and(|n| !n.trim().is_empty())
            });
        if !named {
            scan.unnamed.push(format!(
                "{:?}{}",
                node.role(),
                node.value()
                    .map(|v| format!(" with value '{}'", v.chars().take(30).collect::<String>()))
                    .unwrap_or_default()
            ));
        }
    }
    scan
}

fn accessibility_report() -> (usize, usize, Vec<String>) {
    let mut nodes = std::collections::HashMap::new();
    let mut root = None;
    let (mut screens, mut controls) = (0, 0);
    let mut problems = Vec::new();
    super::tooltip_audit::walk_screens(&mut |name, _dialog, ctx, app, clock| {
        ctx.enable_accesskit();
        for _ in 0..4 {
            *clock += 0.1;
            let out = super::tooltip_audit::frame_at(ctx, app, vec![], *clock);
            if let Some(update) = out.platform_output.accesskit_update {
                if let Some(tree) = update.tree {
                    root = Some(tree.root);
                }
                for (id, node) in update.nodes {
                    nodes.insert(id, node);
                }
            }
        }
        let Some(root) = root else { return };
        let scan = scan_tree(&nodes, root);
        screens += 1;
        controls += scan.controls;
        for line in scan.unnamed {
            problems.push(format!("{name}: {line}"));
        }
    });
    problems.sort();
    problems.dedup();
    (screens, controls, problems)
}

/// UIX-17: every control of every screen state has a role and a name for the screen reader.
#[test]
fn test_uix_17_every_control_has_a_name_and_a_role() {
    let (screens, controls, problems) = accessibility_report();
    assert!(screens >= 30, "only {screens} screens were scanned");
    assert!(controls >= 300, "only {controls} controls were found");
    assert!(
        problems.is_empty(),
        "{} of {controls} controls have no name: {problems:#?}",
        problems.len()
    );
}

/// The scan itself works: a text field with no label, and a labelled one, are told apart.
#[test]
fn test_uix_17_scan_finds_a_field_without_a_name() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let (mut bare, mut labelled) = (String::new(), String::new());
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add(egui::TextEdit::singleline(&mut bare));
            let label = ui.label("Case name");
            ui.add(egui::TextEdit::singleline(&mut labelled))
                .labelled_by(label.id);
        });
    });
    let update = out.platform_output.accesskit_update.expect("a tree");
    let root = update.tree.expect("a root").root;
    let nodes: std::collections::HashMap<_, _> = update.nodes.into_iter().collect();
    let scan = scan_tree(&nodes, root);
    assert_eq!(scan.controls, 2);
    assert_eq!(scan.unnamed.len(), 1, "{:?}", scan.unnamed);
}

/// UIX-05: F1 opens the help, typing a word lists its topic and shows the topic's text, and
/// Escape closes it.
#[test]
fn test_uix_05_f1_opens_a_help_that_finds_a_topic_by_typing() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    let out = frame(&ctx, &mut app, vec![]);
    assert!(!text_list(&out).iter().any(|t| t == "Search help"));
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::F1, egui::Modifiers::NONE)],
    );
    frame(&ctx, &mut app, vec![]);
    let out = frame(&ctx, &mut app, vec![]);
    assert!(text_list(&out).iter().any(|t| t == "Search help"));
    // The cursor is already in the search box: type a word.
    frame(&ctx, &mut app, vec![egui::Event::Text("watertight".into())]);
    let out = frame(&ctx, &mut app, vec![]);
    let texts = text_list(&out);
    assert!(
        texts
            .iter()
            .any(|t| t == "Geometry: Repairing and wrapping a surface"),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.contains("closed (watertight) surface")),
        "{texts:?}"
    );
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    let out = frame(&ctx, &mut app, vec![]);
    assert!(!text_list(&out).iter().any(|t| t == "Search help"));
}
