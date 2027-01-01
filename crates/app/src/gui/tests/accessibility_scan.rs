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
    /// The names of the custom-painted areas and the panel tabs (role Canvas or Tab).
    painted: Vec<String>,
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
        if !node.is_hidden() && matches!(node.role(), Role::Canvas | Role::Tab) {
            scan.painted
                .extend(node.name().map(|n| format!("{:?} {n}", node.role())));
        }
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

fn accessibility_report() -> (
    usize,
    usize,
    Vec<String>,
    std::collections::BTreeSet<String>,
) {
    let mut nodes = std::collections::HashMap::new();
    let mut root = None;
    let (mut screens, mut controls) = (0, 0);
    let mut problems = Vec::new();
    let mut painted = std::collections::BTreeSet::new();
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
        painted.extend(scan.painted);
        for line in scan.unnamed {
            problems.push(format!("{name}: {line}"));
        }
    });
    problems.sort();
    problems.dedup();
    (screens, controls, problems, painted)
}

/// UIX-17: every control of every screen state has a role and a name for the screen reader.
#[test]
fn test_uix_17_every_control_has_a_name_and_a_role() {
    let (screens, controls, problems, painted) = accessibility_report();
    assert!(screens >= 30, "only {screens} screens were scanned");
    assert!(controls >= 300, "only {controls} controls were found");
    assert!(
        problems.is_empty(),
        "{} of {controls} controls have no name: {problems:#?}",
        problems.len()
    );
    // egui gives a custom-painted area no role of its own: ORION names them itself.
    for named in [
        "Tab 3D Viewport",
        "Tab Model Tree",
        "Canvas 3D view",
        "Canvas Residual plot",
        "Canvas Force coefficient plot",
    ] {
        assert!(painted.contains(named), "{named} is missing: {painted:#?}");
    }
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

/// UIX-07: the tour shows on the first start only, Skip ends it in under a second, and a
/// relaunch from the saved state does not show it again.
#[test]
fn test_uix_07_the_tour_shows_on_the_first_start_only_and_skip_ends_it() {
    let (dir, file) = temp_state_file("tour");
    let ctx = egui::Context::default();
    let mut app = OrionApp::from_state_file(Some(file.clone()), Mode::Dark, false, None);
    frame(&ctx, &mut app, vec![]);
    let out = frame(&ctx, &mut app, vec![]);
    let texts = text_list(&out);
    assert!(texts.iter().any(|t| t == "Tour: step 1 of 5"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Welcome to ORION"));
    // Next moves on and Back returns.
    let out = press(&ctx, &mut app, "Next");
    assert!(
        text_list(&out).iter().any(|t| t == "Tour: step 2 of 5"),
        "{:?}",
        text_list(&out)
    );
    let out = press(&ctx, &mut app, "Back");
    assert!(text_list(&out).iter().any(|t| t == "Tour: step 1 of 5"));
    // Skip ends it, within a second.
    let started = std::time::Instant::now();
    let out = press(&ctx, &mut app, "Skip tour");
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(!text_list(&out).iter().any(|t| t.starts_with("Tour: step")));
    assert!(app.tour.done);
    force_stop_launch(app);
    let saved: PersistedState = file.load().expect("state on disk");
    assert!(saved.tour_done);
    // The next start does not show it again.
    let mut again = OrionApp::from_state_file(Some(file.clone()), Mode::Dark, false, None);
    let out = frame(&ctx, &mut again, vec![]);
    assert!(!text_list(&out).iter().any(|t| t.starts_with("Tour: step")));
    force_stop_launch(again);
    let _ = std::fs::remove_dir_all(dir);
}

/// UIX-07: Escape skips the tour, and the last card's Done ends it.
#[test]
fn test_uix_07_escape_skips_and_done_ends_the_tour() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.tour.start();
    frame(&ctx, &mut app, vec![]);
    frame(
        &ctx,
        &mut app,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    assert!(!app.tour.is_open() && app.tour.done);

    let mut app = test_app();
    app.tour.start();
    frame(&ctx, &mut app, vec![]);
    for _ in 0..4 {
        press(&ctx, &mut app, "Next");
    }
    let out = frame(&ctx, &mut app, vec![]);
    assert!(text_list(&out).iter().any(|t| t == "Tour: step 5 of 5"));
    assert!(!text_list(&out).iter().any(|t| t == "Skip tour"));
    press(&ctx, &mut app, "Done");
    assert!(!app.tour.is_open() && app.tour.done);
}

/// Clicks the on-screen text `label` after drawing one frame, and returns the frame after.
fn press(ctx: &egui::Context, app: &mut OrionApp, label: &str) -> egui::FullOutput {
    // A centred window changes size for a few frames after it appears or changes.
    for _ in 0..6 {
        frame(ctx, app, vec![]);
    }
    let last = frame(ctx, app, vec![]);
    let pos = rect_of(&last, label).center();
    // From a point next to it first: a pointer that appears over a button shows its tooltip at
    // once in a test, and the tooltip takes the press.
    frame(
        ctx,
        app,
        vec![egui::Event::PointerMoved(pos + egui::vec2(1.0, 0.0))],
    );
    click(ctx, app, &last, label)
}
