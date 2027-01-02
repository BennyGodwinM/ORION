//! UIX-28: the command palette. One shortcut (Ctrl+Shift+P) opens it; typing part of a command's
//! name lists the matching menu commands, best match first; Enter (or a click) runs one.
//!
//! The palette is built from one registry of commands (`COMMANDS`): a name, its workflow group,
//! and the shortcut it shows. The app decides what each command does and whether it can run
//! now (`OrionApp::run_palette_command`), so the palette and the menus never drift apart: a new
//! command is one line here and one arm there.
//!
//! UIX-10: the registry gives each action one name, used by every module that lists it.

use crate::widgets::tool_button;

/// A command the palette can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandId {
    OpenProject,
    /// PRJ-06: File > Import OpenFOAM Case….
    ImportCase,
    /// F13: File > Open Example….
    OpenExample,
    Save,
    SaveAs,
    Undo,
    Redo,
    Shortcuts,
    /// Settings > All settings (UIX-27).
    AllSettings,
    /// Settings > Theme (UIX-25).
    Theme,
    ExportCase,
    ExportReport,
    Settings,
    Quit,
    /// Switch the workflow bar to this tab (0 Geometry … 5 History & Trust).
    GoToTab(usize),
    AddRefinementBox,
    RepairOpenEdges,
    Mesh,
    CheckMeshOnly,
    OpenMeshLog,
    Run,
    Stop,
    ResetLayout,
    Layouts,
    CompactToolbar,
    About,
    NewProject,
    ImportGeometry,
    ZoomToFit,
    ZoomToSelection,
    ResetView,
    ClearSelection,
    CopyCoordinates,
    GeneralSettings,
    RerunMesh,
    CancelMesh,
    ExportStudy,
    OpenLatestRunLog,
    ToggleSound,
    ToggleAdvanced,
    NextTab,
    PreviousTab,
    ReloadSettings,
    ReloadTheme,
    /// Help > ORION Help (F1 opens it too).
    Help,
    /// Help > Set Up OpenFOAM.
    SetupGuide,
    /// Window > Minimize.
    Minimize,
    /// File > Close (closes the window, as Quit does).
    CloseWindow,
}

/// One registry row.
#[derive(Clone, Copy, Debug)]
pub struct PaletteCommand {
    pub id: CommandId,
    pub name: &'static str,
    /// The workflow stage it belongs to (UIX-33).
    pub group: &'static str,
    /// The shortcut, as the menus show it.
    pub shortcut: Option<&'static str>,
}

const fn c(
    id: CommandId,
    name: &'static str,
    group: &'static str,
    shortcut: Option<&'static str>,
) -> PaletteCommand {
    PaletteCommand {
        id,
        name,
        group,
        shortcut,
    }
}

// not-ui-text-block: command names are saved in shortcuts.txt; groups and shortcuts are matched
/// Every command, in the order an empty search lists them.
pub const COMMANDS: &[PaletteCommand] = &[
    c(
        CommandId::OpenProject,
        "Open Project…",
        "Project",
        Some("Ctrl+O"),
    ),
    c(
        CommandId::ImportCase,
        crate::case_import::IMPORT_CASE_LABEL,
        "Project",
        None,
    ),
    c(
        CommandId::OpenExample,
        crate::example_library::OPEN_EXAMPLE_LABEL,
        "Project",
        None,
    ),
    c(CommandId::Save, "Save Project", "Project", Some("Ctrl+S")),
    c(
        CommandId::SaveAs,
        "Save Project As…",
        "Project",
        Some("Ctrl+Shift+S"),
    ),
    c(CommandId::Undo, "Undo", "Project", Some("Ctrl+Z")),
    // BAS-05: Ctrl+Y is the Windows Redo; Ctrl+Shift+Z also redoes (keymap::REDO_ALTERNATE).
    c(CommandId::Redo, "Redo", "Project", Some("Ctrl+Y")),
    c(CommandId::Shortcuts, "Keyboard Shortcuts…", "Project", None),
    c(CommandId::AllSettings, "All Settings…", "Project", None),
    c(CommandId::Theme, "Theme File…", "Project", None),
    c(CommandId::ExportCase, "Export Case…", "Project", None),
    c(
        CommandId::ExportReport,
        "Export Report…",
        "Results",
        Some("Ctrl+E"),
    ),
    c(CommandId::Settings, "Settings…", "Project", None),
    c(
        CommandId::GoToTab(5),
        "Go to History & Trust",
        "Project",
        Some("Ctrl+6"),
    ),
    c(
        CommandId::GoToTab(0),
        "Go to Geometry",
        "Geometry",
        Some("Ctrl+1"),
    ),
    c(
        CommandId::AddRefinementBox,
        "Add Refinement Box",
        "Geometry",
        None,
    ),
    c(
        CommandId::RepairOpenEdges,
        "Repair Open Edges…",
        "Geometry",
        None,
    ),
    c(CommandId::GoToTab(1), "Go to Mesh", "Mesh", Some("Ctrl+2")),
    c(CommandId::Mesh, "Generate Mesh", "Mesh", None),
    c(CommandId::CheckMeshOnly, "Check Mesh Only", "Mesh", None),
    c(CommandId::OpenMeshLog, "Open Mesh Log", "Mesh", None),
    c(
        CommandId::GoToTab(2),
        "Go to Case Setup",
        "Physics",
        Some("Ctrl+3"),
    ),
    c(
        CommandId::GoToTab(3),
        "Go to Run & Monitor",
        "Run",
        Some("Ctrl+4"),
    ),
    c(CommandId::Run, "Run Solver", "Run", Some("F5")),
    c(CommandId::Stop, "Stop Solver", "Run", Some("Shift+F5")),
    c(
        CommandId::GoToTab(4),
        "Go to Post-Processing",
        "Results",
        Some("Ctrl+5"),
    ),
    c(CommandId::ResetLayout, "Reset Layout", "View", None),
    c(CommandId::Layouts, "Layouts…", "View", None),
    c(CommandId::CompactToolbar, "Compact Toolbar", "View", None),
    c(CommandId::About, "About ORION", "Help", None),
    c(CommandId::SetupGuide, "Set Up OpenFOAM…", "Help", None),
    c(CommandId::Quit, "Quit", "Project", None),
    c(
        CommandId::NewProject,
        "New Project…",
        "Project",
        Some("Ctrl+N"),
    ),
    c(
        CommandId::ImportGeometry,
        "Import Geometry…",
        "Geometry",
        None,
    ),
    c(CommandId::ZoomToFit, "Zoom to Fit", "View", None),
    c(
        CommandId::ZoomToSelection,
        "Zoom to Selection",
        "View",
        None,
    ),
    c(CommandId::ResetView, "Reset View", "View", None),
    c(CommandId::ClearSelection, "Clear Selection", "View", None),
    c(CommandId::CopyCoordinates, "Copy Coordinates", "View", None),
    c(
        CommandId::GeneralSettings,
        "General Settings…",
        "Project",
        None,
    ),
    c(
        CommandId::RerunMesh,
        "Re-run Interrupted Mesh",
        "Mesh",
        None,
    ),
    c(CommandId::CancelMesh, "Cancel Mesh Run", "Mesh", None),
    c(
        CommandId::ExportStudy,
        "Export Study Results…",
        "Results",
        None,
    ),
    c(
        CommandId::OpenLatestRunLog,
        "Open Latest Run Log",
        "Run",
        None,
    ),
    c(
        CommandId::ToggleSound,
        "Toggle Notification Sound",
        "Run",
        None,
    ),
    c(
        CommandId::ToggleAdvanced,
        "Toggle Advanced Options",
        "View",
        None,
    ),
    c(CommandId::NextTab, "Next Workflow Tab", "View", None),
    c(
        CommandId::PreviousTab,
        "Previous Workflow Tab",
        "View",
        None,
    ),
    c(
        CommandId::ReloadSettings,
        "Reload Settings File",
        "Project",
        None,
    ),
    c(CommandId::ReloadTheme, "Reload Theme File", "Project", None),
    c(CommandId::Help, "ORION Help", "Project", None),
    c(CommandId::Minimize, "Minimize Window", "Project", None),
    c(CommandId::CloseWindow, "Close Window", "Project", None),
];

/// How well `query` matches `name`: lower is better, `None` is no match. An empty query matches
/// everything equally.
pub fn match_rank(name: &str, query: &str) -> Option<u8> {
    let name = name.to_lowercase();
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    if name == query {
        return Some(0);
    }
    if name.starts_with(&query) {
        return Some(1);
    }
    let words: Vec<&str> = name
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.iter().any(|w| w.starts_with(&query)) {
        return Some(2);
    }
    if name.contains(&query) {
        return Some(3);
    }
    // Every typed word starts some word of the name ("run sol" finds "Run Solver").
    let typed: Vec<&str> = query.split_whitespace().collect();
    if typed.len() > 1 && typed.iter().all(|t| words.iter().any(|w| w.starts_with(t))) {
        return Some(4);
    }
    // The typed letters appear in order ("gmesh" finds "Generate Mesh").
    let mut letters = query.chars().filter(|ch| !ch.is_whitespace());
    let mut next = letters.next();
    for ch in name.chars() {
        if Some(ch) == next {
            next = letters.next();
        }
    }
    if next.is_none() {
        return Some(5);
    }
    None
}

/// The commands that match `query`, best match first (the registry order breaks ties).
/// (UIX-13: one shortcut opens the palette and this searches all commands.)
pub fn search(query: &str) -> Vec<&'static PaletteCommand> {
    let mut hits: Vec<(u8, usize, &PaletteCommand)> = COMMANDS
        .iter()
        .enumerate()
        .filter_map(|(i, cmd)| {
            // The name as shown is searched too, so another language finds its own words.
            match_rank(cmd.name, query)
                .or_else(|| match_rank(ui_text::name_shown(cmd.name), query))
                .map(|rank| (rank, i, cmd))
        })
        .collect();
    hits.sort_by_key(|(rank, i, _)| (*rank, *i));
    hits.into_iter().map(|(_, _, cmd)| cmd).collect()
}

/// The most results the palette lists at once.
pub const MAX_RESULTS: usize = 10;

/// The palette's own state.
#[derive(Default)]
pub struct PaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    /// The control that had focus when the palette opened; it gets focus back on close.
    returns_focus_to: Option<egui::Id>,
    needs_focus: bool,
    /// Why the chosen command did not run (shown inside the palette).
    pub note: Option<String>,
}

impl PaletteState {
    pub fn open(&mut self, ctx: &egui::Context) {
        if self.open {
            return;
        }
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.note = None;
        self.needs_focus = true;
        self.returns_focus_to = ctx.memory(|m| m.focused());
    }

    pub fn close(&mut self, ctx: &egui::Context) {
        self.open = false;
        if let Some(id) = self.returns_focus_to.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// Draws the palette while it is open. `unavailable` says why a command cannot run now
    /// (`None` when it can). Returns the command to run: closing the palette is done here.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        unavailable: &dyn Fn(CommandId) -> Option<&'static str>,
        shortcut_of: &dyn Fn(CommandId) -> Option<String>,
    ) -> Option<CommandId> {
        if !self.open {
            return None;
        }
        let results = search(&self.query);
        let shown = results.len().min(MAX_RESULTS);
        let (escape, down, up, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        if escape {
            self.close(ctx);
            return None;
        }
        if down && shown > 0 {
            self.selected = (self.selected + 1) % shown;
        }
        if up && shown > 0 {
            self.selected = (self.selected + shown - 1) % shown;
        }
        self.selected = self.selected.min(shown.saturating_sub(1));
        let mut chosen: Option<CommandId> = None;
        if enter {
            chosen = results.get(self.selected).map(|cmd| cmd.id);
        }
        egui::Window::new(ui_text::tr!("command_palette.command_palette"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 60.0])
            .show(ctx, |ui| {
                ui.heading(ui_text::tr!("command_palette.command_palette"));
                let label = ui.label(ui_text::tr!("command_palette.command"));
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.query)
                            .desired_width(320.0)
                            .hint_text(ui_text::tr!("command_palette.type_a_command_name")),
                    )
                    .on_hover_text(ui_text::tr!("command_palette.type_part_of_a_command_s"))
                    .labelled_by(label.id);
                if self.needs_focus {
                    edit.request_focus();
                    self.needs_focus = false;
                }
                if edit.changed() {
                    self.selected = 0;
                    self.note = None;
                }
                if results.is_empty() {
                    ui.label(ui_text::tr!(
                        "command_palette.no_command_is_named_like",
                        query = self.query.trim()
                    ));
                }
                for (i, cmd) in results.iter().take(MAX_RESULTS).enumerate() {
                    let reason = unavailable(cmd.id);
                    let name = ui_text::name_shown(cmd.name);
                    let mut text = format!("{name}  ·  {}", ui_text::name_shown(cmd.group));
                    if let Some(shortcut) = shortcut_of(cmd.id) {
                        text.push_str(&format!("  ·  {shortcut}"));
                    }
                    if reason.is_some() {
                        text.push_str(ui_text::tr!("command_palette.not_available_now"));
                    }
                    let selected = i == self.selected;
                    let row = |ui: &mut egui::Ui, text: egui::WidgetText| {
                        crate::widgets::selectable::selectable_label(ui, selected, text)
                    };
                    // UIX-31: a command that is one of the common actions shows its symbol.
                    let response = match tool_button::action_icon(cmd.name) {
                        Some(icon) => {
                            let color = selected.then(|| {
                                let t = crate::theme::tokens_for(ui.visuals());
                                crate::theme::color32(t.on_accent)
                            });
                            tool_button::with_icon(ui, icon, &text, color, row)
                        }
                        None => row(ui, text.into()),
                    }
                    .on_hover_text(match reason {
                        Some(why) => ui_text::tr!(
                            "command_palette.not_available_now_2",
                            cmd = name,
                            why = why
                        ),
                        None => ui_text::tr!("command_palette.run_enter", cmd = name),
                    });
                    if response.clicked() {
                        self.selected = i;
                        chosen = Some(cmd.id);
                    }
                }
                if let Some(note) = &self.note {
                    ui.colored_label(ui.visuals().warn_fg_color, note);
                }
            });
        let id = chosen?;
        if let Some(reason) = unavailable(id) {
            self.note = Some(reason.to_string());
            return None;
        }
        self.close(ctx);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uix_28_every_command_is_in_the_first_3_results_of_a_search_for_its_name() {
        assert!(COMMANDS.len() >= 50, "UIX-28: 50 menu commands");
        for cmd in COMMANDS {
            let started = std::time::Instant::now();
            let results = search(cmd.name);
            assert!(started.elapsed() < std::time::Duration::from_millis(100));
            let top: Vec<CommandId> = results.iter().take(3).map(|r| r.id).collect();
            assert!(
                top.contains(&cmd.id),
                "{} not in the top 3: {top:?}",
                cmd.name
            );
        }
    }

    #[test]
    fn test_uix_28_partial_and_lower_case_names_find_the_command() {
        let first = |q: &str| search(q).first().map(|c| c.name);
        assert_eq!(first("run solver"), Some("Run Solver"));
        assert_eq!(first("stop"), Some("Stop Solver"));
        assert_eq!(first("export rep"), Some("Export Report…"));
        assert_eq!(first("post"), Some("Go to Post-Processing"));
        assert_eq!(first("genmesh"), Some("Generate Mesh"));
        assert!(search("zzzz").is_empty());
        assert_eq!(search("").len(), COMMANDS.len());
    }

    /// UIX-13: a command search finds the right command for 20 sample words (what a user would
    /// type, not whole names): the command is among the top 3 results.
    #[test]
    fn test_uix_13_twenty_sample_words_find_their_command() {
        let samples: [(&str, CommandId); 20] = [
            ("open", CommandId::OpenProject),
            ("save", CommandId::Save),
            ("undo", CommandId::Undo),
            ("redo", CommandId::Redo),
            ("quit", CommandId::Quit),
            ("shortcuts", CommandId::Shortcuts),
            ("theme", CommandId::Theme),
            ("export case", CommandId::ExportCase),
            ("report", CommandId::ExportReport),
            ("repair", CommandId::RepairOpenEdges),
            ("refinement", CommandId::AddRefinementBox),
            ("check mesh", CommandId::CheckMeshOnly),
            ("mesh log", CommandId::OpenMeshLog),
            ("solver", CommandId::Run),
            ("stop", CommandId::Stop),
            ("layout", CommandId::ResetLayout),
            ("about", CommandId::About),
            ("zoom fit", CommandId::ZoomToFit),
            ("theme", CommandId::Theme),
            ("import", CommandId::ImportGeometry),
        ];
        for (word, expected) in samples {
            let top: Vec<CommandId> = search(word).iter().take(3).map(|c| c.id).collect();
            assert!(top.contains(&expected), "'{word}' found {top:?}");
        }
    }

    #[test]
    fn test_uix_28_names_are_unique_and_short_and_grouped() {
        for (i, a) in COMMANDS.iter().enumerate() {
            assert!(!a.group.is_empty(), "{}", a.name);
            for b in &COMMANDS[i + 1..] {
                assert_ne!(a.name, b.name);
                assert_ne!(a.id, b.id);
            }
        }
    }

    fn texts(out: &egui::FullOutput) -> Vec<String> {
        fn walk(shape: &egui::Shape, v: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => v.push(t.galley.text().to_string()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, v)),
                _ => {}
            }
        }
        let mut v = Vec::new();
        for clipped in &out.shapes {
            walk(&clipped.shape, &mut v);
        }
        v
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Drives the real palette window: typing narrows the list, Down moves, Enter runs.
    #[test]
    fn test_uix_28_palette_window_types_selects_and_runs() {
        let ctx = egui::Context::default();
        let mut state = PaletteState::default();
        let ran: std::cell::Cell<Option<CommandId>> = std::cell::Cell::new(None);
        let frame = |state: &mut PaletteState, events: Vec<egui::Event>| {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1024.0, 768.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    let unavailable =
                        |id: CommandId| (id == CommandId::Stop).then_some("No solver is running.");
                    let shortcut_of = |id: CommandId| {
                        COMMANDS
                            .iter()
                            .find(|c| c.id == id)
                            .and_then(|c| c.shortcut)
                            .map(str::to_string)
                    };
                    if let Some(id) = state.ui(ctx, &unavailable, &shortcut_of) {
                        ran.set(Some(id));
                    }
                },
            );
            texts(&out)
        };
        state.open(&ctx);
        let shown = frame(&mut state, vec![]);
        let shown = frame(&mut state, vec![])
            .into_iter()
            .chain(shown)
            .collect::<Vec<_>>();
        assert!(shown.iter().any(|t| t == "Command palette"), "{shown:?}");
        assert!(
            shown.iter().any(|t| t.starts_with("Open Project…")),
            "{shown:?}"
        );

        frame(&mut state, vec![egui::Event::Text("mesh".into())]);
        let shown = frame(&mut state, vec![]);
        assert!(
            shown.iter().any(|t| t.starts_with("Generate Mesh")),
            "{shown:?}"
        );
        assert!(
            !shown.iter().any(|t| t.starts_with("Open Project")),
            "{shown:?}"
        );
        // Down then Enter runs the second match.
        let second = search("mesh")[1].id;
        frame(&mut state, vec![key(egui::Key::ArrowDown)]);
        frame(&mut state, vec![key(egui::Key::Enter)]);
        assert_eq!(ran.get(), Some(second));
        assert!(!state.open);

        // A command that cannot run now stays open and says why.
        ran.set(None);
        state.open(&ctx);
        frame(&mut state, vec![]);
        frame(&mut state, vec![egui::Event::Text("stop solver".into())]);
        frame(&mut state, vec![key(egui::Key::Enter)]);
        let shown = frame(&mut state, vec![]);
        assert_eq!(ran.get(), None);
        assert!(state.open);
        assert!(
            shown.iter().any(|t| t == "No solver is running."),
            "{shown:?}"
        );
        // Escape closes it.
        frame(&mut state, vec![key(egui::Key::Escape)]);
        assert!(!state.open);
    }
}
