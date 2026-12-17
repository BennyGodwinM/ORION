//! UIX-26: the built-in panel layouts (setup, meshing, monitoring) and the user's own named
//! layouts, saved in the app state file and recalled from View > Layouts… (or the header's
//! "Layouts" button). UIX-29: the default (Setup) layout's four regions — the Model Tree on the
//! left, the 3D Viewport in the centre, Properties on the right, and the Log below — with the
//! 3D Viewport taking more than half the window at 1920 by 1080.

use super::{blank_measurements, default_dock_layout, layout_has_each_panel_once};
use egui_dock::{DockState, NodeIndex};

/// The most named layouts kept; saving past it asks the user to reuse a name.
pub const MAX_NAMED_LAYOUTS: usize = 20;

/// The built-in layouts, in the order the Layouts window lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltInLayout {
    Setup,
    Meshing,
    Monitoring,
}

impl BuiltInLayout {
    pub const ALL: [BuiltInLayout; 3] = [
        BuiltInLayout::Setup,
        BuiltInLayout::Meshing,
        BuiltInLayout::Monitoring,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BuiltInLayout::Setup => "Setup",
            BuiltInLayout::Meshing => "Meshing",
            BuiltInLayout::Monitoring => "Monitoring",
        }
    }

    /// The layout's panels. Each holds every dock panel exactly once.
    pub fn dock_state(self) -> DockState<String> {
        match self {
            // The default: tree left, viewport centre, properties right, log below.
            BuiltInLayout::Setup => default_dock_layout(),
            // Meshing: the viewport as large as it gets; tree and properties share the right
            // column as tabs, so the resolution fields have room beside the view.
            BuiltInLayout::Meshing => {
                let mut state = DockState::new(vec!["3D Viewport".to_string()]);
                let surface = state.main_surface_mut();
                let [viewport, _side] = surface.split_right(
                    NodeIndex::root(),
                    0.72,
                    vec!["Properties".to_string(), "Model Tree".to_string()],
                );
                let _ = surface.split_below(viewport, 0.82, vec!["Log".to_string()]);
                state
            }
            // Monitoring: the log and plots get the bottom half; the viewport stays on top.
            BuiltInLayout::Monitoring => {
                let mut state = DockState::new(vec!["3D Viewport".to_string()]);
                let surface = state.main_surface_mut();
                let [viewport, _props] =
                    surface.split_right(NodeIndex::root(), 0.8, vec!["Properties".to_string()]);
                let [viewport, _tree] =
                    surface.split_left(viewport, 0.2, vec!["Model Tree".to_string()]);
                let _ = surface.split_below(viewport, 0.5, vec!["Log".to_string()]);
                state
            }
        }
    }
}

/// A user's saved layout: its name and `egui_dock`'s state as JSON.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NamedLayout {
    pub name: String,
    pub layout: serde_json::Value,
}

/// The current layout as JSON, for saving under a name (sizes kept as they are).
pub fn layout_json(layout: &DockState<String>) -> Option<serde_json::Value> {
    serde_json::to_value(layout).ok().map(blank_measurements)
}

/// A saved layout read back; `None` when it no longer holds each panel exactly once.
pub fn recall(layout: &serde_json::Value) -> Option<DockState<String>> {
    serde_json::from_value::<DockState<String>>(layout.clone())
        .ok()
        .filter(layout_has_each_panel_once)
}

/// Saves `current` as `name` into `saved`. A name already used is replaced (the user typed it
/// to save over it; the window says so beside the field). Returns the error to show next to
/// the name field: what is wrong and the fix.
pub fn save_named(
    saved: &mut Vec<NamedLayout>,
    name: &str,
    current: &DockState<String>,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a layout name.".to_string());
    }
    if name.chars().count() > 40 {
        return Err("Layout names are at most 40 characters. Enter a shorter name.".to_string());
    }
    let Some(layout) = layout_json(current) else {
        return Err("The current layout could not be saved. Try View > Reset Layout.".to_string());
    };
    if let Some(existing) = saved.iter_mut().find(|l| l.name == name) {
        existing.layout = layout;
        return Ok(());
    }
    if saved.len() >= MAX_NAMED_LAYOUTS {
        return Err(format!(
            "{MAX_NAMED_LAYOUTS} layouts are saved already. Enter the name of one to replace it."
        ));
    }
    saved.push(NamedLayout {
        name: name.to_string(),
        layout,
    });
    Ok(())
}

/// What the Layouts window asks the app to do this frame.
#[derive(Debug, Default)]
pub struct LayoutsAction {
    pub apply: Option<DockState<String>>,
    pub close: bool,
}

/// The Layouts window's own state.
#[derive(Debug, Default)]
pub struct LayoutsWindow {
    pub open: bool,
    pub name: String,
    pub error: Option<String>,
    pub notice: Option<String>,
    focus_name: bool,
}

impl LayoutsWindow {
    pub fn open(&mut self) {
        self.open = true;
        self.error = None;
        self.notice = None;
        self.focus_name = true;
    }

    /// Draws the window. Escape closes it.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        saved: &mut Vec<NamedLayout>,
        current: &DockState<String>,
    ) -> LayoutsAction {
        let mut action = LayoutsAction::default();
        if !self.open {
            return action;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            action.close = true;
            return action;
        }
        egui::Window::new("Layouts")
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("Layouts");
                ui.label("Built-in");
                ui.horizontal(|ui| {
                    for built_in in BuiltInLayout::ALL {
                        if ui
                            .button(built_in.label())
                            .on_hover_text(format!("Use the {} layout", built_in.label()))
                            .clicked()
                        {
                            action.apply = Some(built_in.dock_state());
                            self.notice = Some(format!("{} layout applied.", built_in.label()));
                        }
                    }
                });
                ui.separator();
                ui.label("Saved");
                if saved.is_empty() {
                    ui.weak("No saved layouts. Name the current layout below and click Save.");
                }
                for named in saved.iter() {
                    ui.horizontal(|ui| {
                        ui.label(&named.name);
                        if ui
                            .button("Apply")
                            .on_hover_text(format!("Use the saved layout '{}'", named.name))
                            .clicked()
                        {
                            match recall(&named.layout) {
                                Some(layout) => {
                                    action.apply = Some(layout);
                                    self.notice = Some(format!("'{}' applied.", named.name));
                                }
                                None => {
                                    self.error = Some(format!(
                                        "'{}' cannot be applied: it does not hold every panel. \
                                         Save the layout again.",
                                        named.name
                                    ));
                                }
                            }
                        }
                    });
                }
                ui.separator();
                let label = ui.label("Layout name");
                let field = ui
                    .text_edit_singleline(&mut self.name)
                    .on_hover_text("The name to save the current panel layout under")
                    .labelled_by(label.id);
                if std::mem::take(&mut self.focus_name) {
                    field.request_focus();
                }
                if saved.iter().any(|l| l.name == self.name.trim()) {
                    ui.weak("Saving replaces the layout with this name.");
                }
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                ui.horizontal(|ui| {
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let save = ui
                        .button("Save")
                        .on_hover_text("Save the current panel layout under this name (Enter)");
                    if save.clicked() || enter {
                        match save_named(saved, &self.name, current) {
                            Ok(()) => {
                                self.notice = Some(format!("'{}' saved.", self.name.trim()));
                                self.error = None;
                            }
                            Err(e) => {
                                self.error = Some(e);
                                self.focus_name = true;
                            }
                        }
                    }
                    if ui
                        .button("Close")
                        .on_hover_text("Close the Layouts window (Escape)")
                        .clicked()
                    {
                        self.open = false;
                        action.close = true;
                    }
                });
                if let Some(notice) = &self.notice {
                    ui.label(notice);
                }
            });
        action
    }
}
