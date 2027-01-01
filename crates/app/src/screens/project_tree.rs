//! PRJ-08: the Model Tree panel's project tree — the geometry (patches, refinement boxes), the
//! mesh, the case setup, the runs and the results — where every item has a right-click menu.
//! The tree is built from the app's state each frame (`gui.rs::project_tree`) and a menu entry
//! hands back a `TreeCommand` for `gui.rs` to carry out.

/// What a menu entry asks the app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeCommand {
    /// Switch the workflow bar to this tab (0 Geometry … 5 History & Trust).
    OpenTab(usize),
    /// Ask to repair the geometry's open edges (opens the Repair confirmation).
    RepairGeometry,
    /// Select the faces of the named patch on the Geometry Workspace.
    SelectPatch(String),
    /// Add a refinement box around the body.
    AddRefinementBox,
    /// Open the last meshing log.
    OpenMeshLog,
    /// File > Export Case….
    ExportCase,
    /// Open this Run History row's solver log.
    OpenRunLog(usize),
    /// File > Export Report….
    ExportReport,
    /// UIX-34: write the study's results table as CSV (Case Setup, Study).
    ExportStudy,
    /// UIX-34: put this study case's folder (by name) in the run queue.
    QueueStudyCase(String),
    /// UIX-34: cancel this queued case (by queue id) before it starts.
    CancelQueued(u64),
    /// UIX-34: remove this probe (by index) from the running case's controlDict.
    RemoveProbe(usize),
}

impl TreeCommand {
    /// BAS-05: whether the Delete key runs this entry (it removes the item).
    pub fn is_removal(&self) -> bool {
        matches!(self, Self::RemoveProbe(_) | Self::CancelQueued(_))
    }
}

/// One menu entry: its text, its command, and whether it can be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuEntry {
    pub label: String,
    pub command: TreeCommand,
    pub enabled: bool,
}

impl MenuEntry {
    pub fn new(label: impl Into<String>, command: TreeCommand, enabled: bool) -> Self {
        Self {
            label: label.into(),
            command,
            enabled,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeNode {
    pub label: String,
    pub menu: Vec<MenuEntry>,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn new(label: impl Into<String>, menu: Vec<MenuEntry>) -> Self {
        Self {
            label: label.into(),
            menu,
            children: Vec::new(),
        }
    }

    pub fn with_children(mut self, children: Vec<TreeNode>) -> Self {
        self.children = children;
        self
    }

    /// Every node, depth first (the tree's own order).
    pub fn walk(&self) -> Vec<&TreeNode> {
        let mut out = vec![self];
        for child in &self.children {
            out.extend(child.walk());
        }
        out
    }
}

/// Draws `node` and its children (open by default). Right-clicking an item opens its menu;
/// choosing an entry returns its command. UIX-33: `collapsed` holds the groups the user has
/// collapsed (by `group_key`); it is updated as groups are toggled, and the app saves it so they
/// stay collapsed after a restart.
pub fn ui(
    ui: &mut egui::Ui,
    node: &TreeNode,
    collapsed: &mut std::collections::BTreeSet<String>,
) -> Option<TreeCommand> {
    let mut chosen = None;
    show(ui, node, &mut chosen, 0, "", collapsed);
    chosen
}

/// UIX-33: a group's key — its labels from the tree's top joined by `/`. The top group (the
/// project, whose label carries the project name) is keyed by its depth, so a renamed project
/// keeps its groups' state.
pub fn group_key(parent: &str, depth: usize, label: &str) -> String {
    if depth == 0 {
        "project".to_string()
    } else {
        format!("{parent}/{label}")
    }
}

fn show(
    ui: &mut egui::Ui,
    node: &TreeNode,
    chosen: &mut Option<TreeCommand>,
    depth: usize,
    parent: &str,
    collapsed: &mut std::collections::BTreeSet<String>,
) {
    let item = |ui: &mut egui::Ui, chosen: &mut Option<TreeCommand>| {
        // Wrapped, never cut: the Model Tree panel is narrow at the minimum window size.
        let response = ui.add(
            egui::Label::new(&node.label)
                .wrap()
                .sense(egui::Sense::click()),
        );
        // BAS-05: the Delete key on a focused item runs its removal entry (Remove probe,
        // Cancel a queued case), the same as choosing it from the menu.
        if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if let Some(entry) = node
                .menu
                .iter()
                .find(|e| e.enabled && e.command.is_removal())
            {
                *chosen = Some(entry.command.clone());
            }
        }
        response.context_menu(|ui| {
            for entry in &node.menu {
                if crate::widgets::skippable::add_enabled_skippable(
                    ui,
                    entry.enabled,
                    egui::Button::new(&entry.label),
                )
                .clicked()
                {
                    *chosen = Some(entry.command.clone());
                    ui.close_menu();
                }
            }
        });
    };
    if node.children.is_empty() {
        item(ui, chosen);
        return;
    }
    let key = group_key(parent, depth, &node.label);
    let id = ui.make_persistent_id(("project_tree", &key));
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
    state.set_open(!collapsed.contains(&key));
    let (fold, _, _) = state.show_header(ui, |ui| item(ui, chosen)).body(|ui| {
        for child in &node.children {
            show(ui, child, chosen, depth + 1, &key, collapsed);
        }
    });
    fold.on_hover_text(ui_text::tr!("project_tree.show_or_hide_the_items_under"));
    let open =
        egui::collapsing_header::CollapsingState::load(ui.ctx(), id).is_none_or(|s| s.is_open());
    if open {
        collapsed.remove(&key);
    } else {
        collapsed.insert(key);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn sample() -> TreeNode {
        TreeNode::new(
            "Project 'Wing'",
            vec![MenuEntry::new(
                "Open Geometry",
                TreeCommand::OpenTab(0),
                true,
            )],
        )
        .with_children(vec![
            TreeNode::new(
                "Mesh",
                vec![
                    MenuEntry::new("Open Mesh Workspace", TreeCommand::OpenTab(1), true),
                    MenuEntry::new("Open mesh log", TreeCommand::OpenMeshLog, false),
                ],
            ),
            TreeNode::new(
                "Runs",
                vec![MenuEntry::new(
                    "Open Run & Monitor",
                    TreeCommand::OpenTab(3),
                    true,
                )],
            )
            .with_children(vec![TreeNode::new(
                "run-1 · Converged",
                vec![MenuEntry::new("Open log", TreeCommand::OpenRunLog(0), true)],
            )]),
        ])
    }

    fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
        fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut out);
        }
        out
    }

    /// Right-clicks `item`, then clicks `entry` in its menu; returns the command chosen.
    pub(crate) fn choose(tree: &TreeNode, item: &str, entry: &str) -> Option<TreeCommand> {
        let ctx = egui::Context::default();
        let mut chosen = None;
        let mut frame = |events: Vec<egui::Event>| {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        if let Some(c) = super::ui(ui, tree, &mut Default::default()) {
                            chosen = Some(c);
                        }
                    });
                },
            );
            texts(&out)
        };
        let press = |pos, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let shown = frame(vec![]);
        let shown = if shown.is_empty() {
            frame(vec![])
        } else {
            shown
        };
        let at = shown
            .iter()
            .find(|(t, _)| t == item)
            .unwrap_or_else(|| panic!("{item:?} not in the tree"))
            .1
            .center();
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![press(at, egui::PointerButton::Secondary, true)]);
        frame(vec![press(at, egui::PointerButton::Secondary, false)]);
        let shown = frame(vec![]);
        let at = shown
            .iter()
            .rev()
            .find(|(t, _)| t == entry)
            .unwrap_or_else(|| panic!("{entry:?} not in {item:?}'s menu"))
            .1
            .center();
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![press(at, egui::PointerButton::Primary, true)]);
        frame(vec![press(at, egui::PointerButton::Primary, false)]);
        frame(vec![]);
        chosen
    }

    #[test]
    fn test_right_click_menu_entries_return_their_commands() {
        let tree = sample();
        assert_eq!(
            choose(&tree, "Mesh", "Open Mesh Workspace"),
            Some(TreeCommand::OpenTab(1))
        );
        assert_eq!(
            choose(&tree, "run-1 · Converged", "Open log"),
            Some(TreeCommand::OpenRunLog(0))
        );
        assert_eq!(
            choose(&tree, "Project 'Wing'", "Open Geometry"),
            Some(TreeCommand::OpenTab(0))
        );
        // A disabled entry does nothing.
        assert_eq!(choose(&tree, "Mesh", "Open mesh log"), None);
    }

    /// BAS-05: the Delete key on a focused item runs its removal entry; an item without one,
    /// or an unfocused item, does nothing.
    #[test]
    fn test_bas_05_delete_key_removes_the_focused_item() {
        let tree = TreeNode::new("Probes (2)", vec![]).with_children(vec![
            TreeNode::new(
                "Probe 0 (0 0 0)",
                vec![
                    MenuEntry::new("Remove probe", TreeCommand::RemoveProbe(0), true),
                    MenuEntry::new("Open Run & Monitor", TreeCommand::OpenTab(3), true),
                ],
            ),
            TreeNode::new(
                "Probe 1 (1 0 0)",
                vec![MenuEntry::new(
                    "Remove probe",
                    TreeCommand::RemoveProbe(1),
                    true,
                )],
            ),
        ]);
        let ctx = egui::Context::default();
        let run = |events: Vec<egui::Event>| {
            let mut chosen = None;
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        chosen = super::ui(ui, &tree, &mut Default::default());
                    });
                },
            );
            (texts(&out), chosen)
        };
        let delete = || egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        run(vec![]);
        let (shown, _) = run(vec![]);
        assert_eq!(run(vec![delete()]).1, None, "nothing focused: no removal");
        let at = shown
            .iter()
            .find(|(t, _)| t == "Probe 1 (1 0 0)")
            .expect("probe 1 shown")
            .1
            .center();
        let id = ctx
            .viewport(|v| {
                let w = &v.prev_frame.widgets;
                w.layer_ids()
                    .flat_map(|l| w.get_layer(l))
                    .find(|r| r.interact_rect.contains(at) && r.sense.click)
                    .map(|r| r.id)
            })
            .expect("the item is a widget");
        ctx.memory_mut(|m| m.request_focus(id));
        run(vec![]);
        assert_eq!(run(vec![delete()]).1, Some(TreeCommand::RemoveProbe(1)));
    }

    #[test]
    fn test_walk_is_depth_first() {
        let tree = sample();
        let labels: Vec<&str> = tree.walk().iter().map(|n| n.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Project 'Wing'", "Mesh", "Runs", "run-1 · Converged"]
        );
    }
}
