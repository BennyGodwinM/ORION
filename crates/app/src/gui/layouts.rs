//! UIX-26: the built-in panel layouts (setup, meshing, monitoring) and the user's own named
//! layouts, saved in the app state file and recalled from View > Layouts… (or the header's
//! "Layouts" button). UIX-29: the default (Setup) layout's four regions — the Model Tree on the
//! left, the 3D Viewport in the centre, Properties on the right, and the Log below — with the
//! 3D Viewport taking more than half the window at 1920 by 1080.

use super::{blank_measurements, default_dock_layout, layout_is_usable, DOCK_PANELS};
use crate::widgets::tool_button::{self, Icon};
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

/// A saved layout read back; `None` when it holds a panel twice or one the app does not know.
/// A panel the layout does not hold is hidden by it.
pub fn recall(layout: &serde_json::Value) -> Option<DockState<String>> {
    serde_json::from_value::<DockState<String>>(reopen_windows(layout.clone()))
        .ok()
        .filter(layout_is_usable)
}

/// A floating panel's window starts collapsed unless the dock treats it as new (egui keeps
/// "collapsed" in memory the app does not save), so a layout read back marks its windows new.
pub fn reopen_windows(value: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, v)| {
                    let v = if key == "new" && v.is_boolean() {
                        Value::Bool(true)
                    } else {
                        reopen_windows(v)
                    };
                    (key, v)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(reopen_windows).collect()),
        other => other,
    }
}

/// What the user can do with one panel (from its tab's menu or the Layouts window).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    /// Take the panel out of the dock into its own window.
    Float,
    /// Put a floating panel back into the dock.
    Dock,
    /// Remove the panel from view (View > Layouts… brings it back).
    Hide,
    /// Bring a hidden panel back into the dock.
    Show,
}

/// Where the panel is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelState {
    Docked,
    Floating,
    Hidden,
}

impl PanelState {
    pub fn label(self) -> &'static str {
        match self {
            PanelState::Docked => "Docked",
            PanelState::Floating => "Floating",
            PanelState::Hidden => "Hidden",
        }
    }
}

/// Where `panel` is in `dock`.
pub fn panel_state(dock: &DockState<String>, panel: &str) -> PanelState {
    match dock.find_tab(&panel.to_string()) {
        None => PanelState::Hidden,
        Some((surface, _, _)) if surface == egui_dock::SurfaceIndex::main() => PanelState::Docked,
        Some(_) => PanelState::Floating,
    }
}

/// The size a floating panel opens at, in points.
const FLOAT_SIZE: egui::Vec2 = egui::vec2(360.0, 260.0);

/// Carries out `action` on `panel`; an action that does not fit the panel's state (Dock on a
/// docked panel) changes nothing.
pub fn apply_panel_action(dock: &mut DockState<String>, panel: &str, action: PanelAction) {
    let name = panel.to_string();
    let state = panel_state(dock, panel);
    let take_out = |dock: &mut DockState<String>| {
        if let Some(found) = dock.find_tab(&name) {
            dock.remove_tab(found);
        }
    };
    match (action, state) {
        (PanelAction::Float, PanelState::Docked) => {
            take_out(dock);
            let surface = dock.add_window(vec![name]);
            if let Some(window) = dock.get_window_state_mut(surface) {
                window.set_size(FLOAT_SIZE);
                // A little off the corner, so a second floating panel does not hide the first.
                let offset = 40.0 * surface.0 as f32;
                window.set_position(egui::pos2(200.0 + offset, 160.0 + offset));
            }
        }
        (PanelAction::Dock, PanelState::Floating) | (PanelAction::Show, PanelState::Hidden) => {
            take_out(dock);
            dock.main_surface_mut().push_to_first_leaf(name);
        }
        (PanelAction::Hide, PanelState::Docked | PanelState::Floating) => take_out(dock),
        _ => {}
    }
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
    /// One panel to float, dock, hide or show.
    pub panel: Option<(String, PanelAction)>,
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
                ui.label("Panels");
                for panel in DOCK_PANELS {
                    let state = panel_state(current, panel);
                    ui.horizontal(|ui| {
                        ui.label(format!("{panel}: {}", state.label()));
                        let buttons: &[(&str, PanelAction)] = match state {
                            PanelState::Docked => {
                                &[("Float", PanelAction::Float), ("Hide", PanelAction::Hide)]
                            }
                            PanelState::Floating => {
                                &[("Dock", PanelAction::Dock), ("Hide", PanelAction::Hide)]
                            }
                            PanelState::Hidden => &[("Show", PanelAction::Show)],
                        };
                        for (label, act) in buttons {
                            if ui
                                .button(*label)
                                .on_hover_text(format!("{label} the {panel} panel"))
                                .clicked()
                            {
                                action.panel = Some((panel.to_string(), *act));
                            }
                        }
                    });
                }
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
                    let save = tool_button::action_button(ui, Icon::Save, "Save")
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

/// The id egui gives the window of dock surface `surface` (`egui_dock` names it so).
fn window_id(surface: egui_dock::SurfaceIndex) -> egui::Id {
    format!("window {surface:?}").into()
}

/// Records where each floating panel's window is (the dock does not keep it): its top left and
/// the size to ask the dock for. Drops the record of a panel that is no longer floating.
pub fn note_floating(
    ctx: &egui::Context,
    dock: &DockState<String>,
    kept: &mut std::collections::BTreeMap<String, [f32; 4]>,
) {
    kept.retain(|panel, _| panel_state(dock, panel) == PanelState::Floating);
    // The window's frame adds its margin around the size the dock is asked for.
    let frame = egui::Frame::window(&ctx.style());
    let chrome = frame.total_margin().sum() + egui::Vec2::splat(frame.stroke.width);
    for panel in DOCK_PANELS {
        let Some((surface, _, _)) = dock.find_tab(&panel.to_string()) else {
            continue;
        };
        if surface == egui_dock::SurfaceIndex::main() {
            continue;
        }
        if let Some(rect) = ctx.memory(|m| m.area_rect(window_id(surface))) {
            kept.insert(
                panel.to_string(),
                [
                    rect.min.x,
                    rect.min.y,
                    rect.width() - chrome.x,
                    rect.height() - chrome.y,
                ],
            );
        }
    }
}

/// Puts each floating panel's window back where it was saved.
pub fn place_floating(
    dock: &mut DockState<String>,
    saved: &std::collections::BTreeMap<String, [f32; 4]>,
) {
    for (panel, [x, y, w, h]) in saved {
        let Some((surface, _, _)) = dock.find_tab(panel) else {
            continue;
        };
        if surface == egui_dock::SurfaceIndex::main() {
            continue;
        }
        if let Some(window) = dock.get_window_state_mut(surface) {
            window.set_position(egui::pos2(*x, *y));
            window.set_size(egui::vec2(*w, *h));
        }
    }
}
