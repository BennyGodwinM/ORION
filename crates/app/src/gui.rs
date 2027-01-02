//! The application shell: window chrome, native menu bar, workflow bar, docking layout, and
//! window-state persistence. Composes the Geometry Workspace reference screen.
//!
//! Reliability (Epic l44GpCB): every edit is detected once per frame from a cheap fingerprint
//! of the project state and pushed onto the undo stack; it stays unsaved (the title bar shows a
//! `*`) until File > Save (BAS-01/02). While there are unsaved changes, a 60-second (default)
//! autosave writes rotating recovery segments, never the project file (REL-01/02). Both kinds of
//! write go through one background writer thread. An unclean shutdown is detected
//! on relaunch and offered for recovery in a modal dialog drawn over whichever tab is active.

use crate::project_state::{run_history_file_name, ProjectState, Screens, ScreensMut};
use crate::recent_projects::{RecentAction, RecentProjects};
use crate::run_notification::RunNotice;
use crate::screens::case_setup_wizard::CaseSetupWizard;
use crate::screens::general_settings::{GeneralSettings, GeneralSettingsScreen};
use crate::screens::geometry_workspace::{
    new_project_open_button_id, GeometryWorkspace, RecoverChoice, ScreenState, MIN_WINDOW_SIZE,
    RETRY_LABEL,
};
use crate::screens::history_trust::{HistoryTrust, ScreenState as HistoryScreenState};
use crate::screens::mesh_workspace::{MeshWorkspace, ScreenState as MeshScreenState};
use crate::screens::openfoam_settings::{DetectionState, OpenFoamChoice, OpenFoamSettings};
use crate::screens::post_processing::{
    PostProcessing, RunSignal, ScreenState as PostProcessingScreenState,
};
use crate::screens::run_monitoring::{
    RunMonitoring, RunMonitoringEvent, ScreenState as RunScreenState,
};
use crate::single_instance;
use crate::state_file::{StateFile, StateSaver};
use crate::theme::{self, Mode};
use crate::view_menu::ViewCommand;
use crate::viewport::MeshViewport;
use crate::widgets::error_banner::{take_open_settings_request, ErrorBanner};
use crate::widgets::group::GroupExt;
use crate::widgets::tool_button::{self, Icon};
use crate::window_placement;
use egui_dock::{DockArea, DockState, Node, NodeIndex, TabViewer};
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use project_store::autosave::{BackgroundWriter, WriteTarget};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Desktop conventions: File > Open Project… and its standard Windows shortcut.
/// BAS-05/UIX-28: File > New Project… (Ctrl+N), the first File item.
const NEW_PROJECT_MENU_TEXT: ui_text::Text = ui_text::text!("gui.new_project_menu_text");
const OPEN_PROJECT_MENU_TEXT: ui_text::Text = ui_text::text!("gui.open_project_menu_text");
const OPEN_PROJECT_ACCELERATOR: (Modifiers, Code) = (Modifiers::CONTROL, Code::KeyO);

/// BAS-01 / BAS-02: File > Save (Ctrl+S) and File > Save As… (Ctrl+Shift+S), the standard
/// Windows commands. Edits stay unsaved until Save.
const SAVE_MENU_TEXT: ui_text::Text = ui_text::text!("gui.save_menu_text");
const SAVE_ACCELERATOR: (Modifiers, Code) = (Modifiers::CONTROL, Code::KeyS);
const SAVE_AS_MENU_TEXT: ui_text::Text = ui_text::text!("gui.save_as_menu_text");
/// The Geometry workspace's buttons for the same two commands (named for the project, so they
/// are not confused with a dialog's own Save).
const SAVE_PROJECT_BUTTON: ui_text::Text = ui_text::text!("gui.save_project_button");
const SAVE_PROJECT_AS_BUTTON: ui_text::Text = ui_text::text!("gui.save_project_as_button");
const SAVE_AS_ACCELERATOR: (Modifiers, Code) =
    (Modifiers::CONTROL.union(Modifiers::SHIFT), Code::KeyS);

/// Desktop conventions / TOR-05-7Bqk6Wh: File > Export Report… (Ctrl+E) — the same action as
/// Post-Processing's "Export Report…" button.
const EXPORT_REPORT_MENU_TEXT: ui_text::Text = ui_text::text!("gui.export_report_menu_text");
const EXPORT_REPORT_ACCELERATOR: (Modifiers, Code) = (Modifiers::CONTROL, Code::KeyE);

/// Desktop conventions: Run > Run (F5) and Run > Stop (Shift+F5) — the standard Windows
/// start/stop-debugging keys, for starting and stopping the solver.
const RUN_MENU_TEXT: ui_text::Text = ui_text::text!("gui.run_menu_text");
const STOP_MENU_TEXT: ui_text::Text = ui_text::text!("gui.stop_menu_text");
const RUN_ACCELERATOR: (Option<Modifiers>, Code) = (None, Code::F5);
const STOP_ACCELERATOR: (Option<Modifiers>, Code) = (Some(Modifiers::SHIFT), Code::F5);

/// TOR-01-pjmjYL8: File > Quit.
const QUIT_MENU_TEXT: ui_text::Text = ui_text::text!("gui.quit_menu_text");
const SETUP_MENU_TEXT: ui_text::Text = ui_text::text!("gui.setup_menu_text");

/// TOR-04-tELvvgt: File > Settings… — no accelerator (Windows has no standard one for
/// Settings).
const SETTINGS_MENU_TEXT: ui_text::Text = ui_text::text!("gui.settings_menu_text");
/// PRJ-07: File > Export Case… writes a clean, portable copy of the project's case.
const EXPORT_CASE_MENU_TEXT: ui_text::Text = ui_text::text!("gui.export_case_menu_text");

/// The native menu bar plus the ids of its custom (non-predefined) items, whose clicks
/// `MenuRouter` routes.
struct NativeMenu {
    /// Destroyed only in `Drop`, under the test lock (see `lock_native_menus`).
    menu: std::mem::ManuallyDrop<Menu>,
    about_id: muda::MenuId,
    help_id: muda::MenuId,
    setup_id: muda::MenuId,
    new_project_id: muda::MenuId,
    open_project_id: muda::MenuId,
    import_case_id: muda::MenuId,
    /// F13: File > Open Example….
    open_example_id: muda::MenuId,
    save_id: muda::MenuId,
    save_as_id: muda::MenuId,
    export_report_id: muda::MenuId,
    settings_id: muda::MenuId,
    export_case_id: muda::MenuId,
    run_id: muda::MenuId,
    stop_id: muda::MenuId,
    #[cfg_attr(not(windows), allow(dead_code))] // Read only by the Windows menu wiring.
    quit_id: muda::MenuId,
    /// Issue #53: View > Reset Layout.
    reset_layout_id: muda::MenuId,
    layouts_id: muda::MenuId,
    compact_toolbar_id: muda::MenuId,
}

/// Issue #53: View > Reset Layout — puts every dock panel back where it starts.
const RESET_LAYOUT_MENU_TEXT: ui_text::Text = ui_text::text!("gui.reset_layout_menu_text");
/// UIX-26: View > Layouts… opens the built-in and named layouts.
const LAYOUTS_MENU_TEXT: ui_text::Text = ui_text::text!("gui.layouts_menu_text");

impl NativeMenu {
    /// UIX-27: shows the shortcuts now in force beside the menu items that have one (the
    /// items themselves are fixed; a rebound command shows its new accelerator, an unbound
    /// one shows none). The key presses are read from egui's input, not from the menu.
    fn set_accelerators(&self, keymap: &crate::keymap::Keymap) {
        use crate::command_palette::CommandId as C;
        let pairs: [(&muda::MenuId, C); 9] = [
            (&self.new_project_id, C::NewProject),
            (&self.open_project_id, C::OpenProject),
            (&self.import_case_id, C::ImportCase),
            (&self.open_example_id, C::OpenExample),
            (&self.save_id, C::Save),
            (&self.save_as_id, C::SaveAs),
            (&self.export_report_id, C::ExportReport),
            (&self.run_id, C::Run),
            (&self.stop_id, C::Stop),
        ];
        fn visit(items: Vec<muda::MenuItemKind>, f: &mut dyn FnMut(&MenuItem)) {
            for item in items {
                match item {
                    muda::MenuItemKind::MenuItem(i) => f(&i),
                    muda::MenuItemKind::Submenu(sub) => visit(sub.items(), f),
                    _ => {}
                }
            }
        }
        visit(self.menu.items(), &mut |item| {
            if let Some((_, command)) = pairs.iter().find(|(id, _)| *id == item.id()) {
                let accelerator = keymap
                    .shortcut_of(crate::keymap::Bound::Command(*command))
                    .and_then(|s| s.to_string().parse::<Accelerator>().ok());
                let _ = item.set_accelerator(accelerator);
            }
        });
    }
}

impl Drop for NativeMenu {
    fn drop(&mut self) {
        #[cfg(test)]
        let _guard = lock_native_menus();
        // SAFETY: `menu` is dropped exactly once, here, and never used afterwards.
        unsafe { std::mem::ManuallyDrop::drop(&mut self.menu) };
    }
}

/// TOR-01-pjmjYL8 / TOR-01-i2wX5oD: a real native Windows menu bar with standard roles and
/// accelerators — `egui` alone has no OS menu bar, hence `muda`. Predefined items like Undo are
/// OS-handled and never need routing.
fn build_native_menu() -> NativeMenu {
    // Unit tests build, inspect, and destroy native menus on parallel threads; the Win32 menu
    // calls behind `muda` are not safe to interleave, so tests serialize every one of them on
    // one lock.
    #[cfg(test)]
    let _guard = lock_native_menus();
    build_native_menu_unlocked()
}

/// Serializes native-menu construction, inspection, and destruction in unit tests.
/// MON-09: how long a live run waits before the next frame. A run is polled every 100 ms, but
/// when a frame (paint included) costs more than a thirtieth of that wait the wait grows to 30
/// times the cost, up to one second, so the window keeps to about 3 percent of one core (the
/// requirement is under 5) with 20 plotted variables. A click or key still draws at once.
pub(crate) fn live_repaint_interval(frame_cost: std::time::Duration) -> std::time::Duration {
    (frame_cost * 30).clamp(
        std::time::Duration::from_millis(100),
        std::time::Duration::from_secs(1),
    )
}

#[cfg(test)]
static NATIVE_MENU_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
thread_local! {
    /// `true` while this thread holds `NATIVE_MENU_LOCK`, so a menu dropped inside a test's
    /// own locked section does not deadlock re-taking it.
    static HOLDS_NATIVE_MENU_LOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Holds `NATIVE_MENU_LOCK` for this thread until dropped.
#[cfg(test)]
pub(crate) struct NativeMenuLock {
    _guard: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for NativeMenuLock {
    fn drop(&mut self) {
        HOLDS_NATIVE_MENU_LOCK.with(|h| h.set(false));
    }
}

/// Takes `NATIVE_MENU_LOCK` unless this thread already holds it (then `None`: the outer holder
/// still covers this call).
#[cfg(test)]
pub(crate) fn lock_native_menus() -> Option<NativeMenuLock> {
    if HOLDS_NATIVE_MENU_LOCK.with(|h| h.get()) {
        return None;
    }
    let guard = NATIVE_MENU_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    HOLDS_NATIVE_MENU_LOCK.with(|h| h.set(true));
    Some(NativeMenuLock { _guard: guard })
}

/// Issue #50: routes each native-menu click the moment the window's menu handler receives it.
/// `muda` handles menu clicks itself, outside `winit`, so a click alone never wakes the event
/// loop: without this, a click waits unread until something else repaints the window.
///
/// Quit (TOR-01-pjmjYL8) posts WM_CLOSE straight to the window — exactly what File > Close
/// sends — so it takes the same clean exit (eframe's `save()`, then `on_exit()`), needs no
/// frame to run, and works even while the window is minimized, when eframe skips repaints.
/// Every other item is queued for `ui_frame` and the UI is woken to handle it.
#[cfg_attr(not(windows), allow(dead_code))] // Read only by the Windows menu wiring.
struct MenuRouter {
    quit_id: muda::MenuId,
    events: std::sync::mpsc::Sender<muda::MenuEvent>,
    wake: Box<dyn Fn() + Send + Sync>,
    close_window: Box<dyn Fn() + Send + Sync>,
}

#[cfg_attr(not(windows), allow(dead_code))] // Read only by the Windows menu wiring.
impl MenuRouter {
    fn route(&self, event: muda::MenuEvent) {
        if event.id == self.quit_id {
            (self.close_window)();
            return;
        }
        let _ = self.events.send(event);
        (self.wake)();
    }
}

/// Asks `hwnd` to close, as File > Close (muda's predefined Close Window) does. A minimized
/// window is handled by the close hook every close goes through
/// (`window_close::restore_minimized_on_close`, issue #66).
#[cfg(windows)]
fn post_close_message(hwnd: isize) {
    crate::window_close::post_close(hwnd);
}

fn build_native_menu_unlocked() -> NativeMenu {
    let menu = Menu::new();

    let file_menu = Submenu::new(ui_text::tr!("gui.file"), true);
    let new_project_item = MenuItem::new(
        NEW_PROJECT_MENU_TEXT,
        true,
        Some(Accelerator::new(Some(Modifiers::CONTROL), Code::KeyN)),
    );
    let _ = file_menu.append(&new_project_item);
    let (modifiers, code) = OPEN_PROJECT_ACCELERATOR;
    let open_project_item = MenuItem::new(
        OPEN_PROJECT_MENU_TEXT,
        true,
        Some(Accelerator::new(Some(modifiers), code)),
    );
    let _ = file_menu.append(&open_project_item);
    let import_case_item = MenuItem::new(
        crate::case_import::IMPORT_CASE_LABEL,
        true,
        None::<Accelerator>,
    );
    let _ = file_menu.append(&import_case_item);
    let open_example_item = MenuItem::new(
        crate::example_library::OPEN_EXAMPLE_LABEL,
        true,
        None::<Accelerator>,
    );
    let _ = file_menu.append(&open_example_item);
    let (modifiers, code) = SAVE_ACCELERATOR;
    let save_item = MenuItem::new(
        SAVE_MENU_TEXT,
        true,
        Some(Accelerator::new(Some(modifiers), code)),
    );
    let _ = file_menu.append(&save_item);
    let (modifiers, code) = SAVE_AS_ACCELERATOR;
    let save_as_item = MenuItem::new(
        SAVE_AS_MENU_TEXT,
        true,
        Some(Accelerator::new(Some(modifiers), code)),
    );
    let _ = file_menu.append(&save_as_item);
    let (modifiers, code) = EXPORT_REPORT_ACCELERATOR;
    let export_report_item = MenuItem::new(
        EXPORT_REPORT_MENU_TEXT,
        true,
        Some(Accelerator::new(Some(modifiers), code)),
    );
    let _ = file_menu.append(&export_report_item);
    let export_case_item = MenuItem::new(EXPORT_CASE_MENU_TEXT, true, None::<Accelerator>);
    let _ = file_menu.append(&export_case_item);
    let settings_item = MenuItem::new(SETTINGS_MENU_TEXT, true, None::<Accelerator>);
    let _ = file_menu.append(&settings_item);
    let _ = file_menu.append(&PredefinedMenuItem::separator());
    let _ = file_menu.append(&PredefinedMenuItem::close_window(Some(ui_text::tr!(
        "gui.close"
    ))));
    // Issue #50: not `PredefinedMenuItem::quit` — on Windows that only posts WM_QUIT, which
    // winit's event loop ignores, so the app kept running. A plain item, routed by
    // `handle_menu_event` to the same clean-exit path as File > Close.
    let quit_item = MenuItem::new(QUIT_MENU_TEXT, true, None::<Accelerator>);
    let _ = file_menu.append(&quit_item);

    let edit_menu = Submenu::new(ui_text::tr!("gui.edit"), true);
    let _ = edit_menu.append(&PredefinedMenuItem::undo(Some(ui_text::tr!("gui.undo"))));
    let _ = edit_menu.append(&PredefinedMenuItem::redo(Some(ui_text::tr!("gui.redo"))));
    let _ = edit_menu.append(&PredefinedMenuItem::separator());
    let _ = edit_menu.append(&PredefinedMenuItem::cut(Some(ui_text::tr!("gui.cut"))));
    let _ = edit_menu.append(&PredefinedMenuItem::copy(Some(ui_text::tr!("gui.copy"))));
    let _ = edit_menu.append(&PredefinedMenuItem::paste(Some(ui_text::tr!("gui.paste"))));
    let _ = edit_menu.append(&PredefinedMenuItem::select_all(Some(ui_text::tr!(
        "gui.select_all"
    ))));

    let view_menu = Submenu::new(ui_text::tr!("gui.view"), true);
    let reset_layout_item = MenuItem::new(RESET_LAYOUT_MENU_TEXT, true, None::<Accelerator>);
    let _ = view_menu.append(&reset_layout_item);
    let layouts_item = MenuItem::new(LAYOUTS_MENU_TEXT, true, None::<Accelerator>);
    let _ = view_menu.append(&layouts_item);
    let compact_item = MenuItem::new(COMPACT_TOOLBAR_MENU_TEXT, true, None::<Accelerator>);
    let _ = view_menu.append(&compact_item);

    let run_menu = Submenu::new(ui_text::tr!("gui.run_menu_text"), true);
    let run_item = MenuItem::new(
        RUN_MENU_TEXT,
        true,
        Some(Accelerator::new(RUN_ACCELERATOR.0, RUN_ACCELERATOR.1)),
    );
    let stop_item = MenuItem::new(
        STOP_MENU_TEXT,
        true,
        Some(Accelerator::new(STOP_ACCELERATOR.0, STOP_ACCELERATOR.1)),
    );
    let _ = run_menu.append(&run_item);
    let _ = run_menu.append(&stop_item);

    let window_menu = Submenu::new(ui_text::tr!("gui.window"), true);
    let _ = window_menu.append(&PredefinedMenuItem::minimize(Some(ui_text::tr!(
        "gui.minimize"
    ))));

    let help_menu = Submenu::new(ui_text::tr!("gui.help"), true);
    let help_item = MenuItem::new(
        ui_text::tr!("gui.orion_help"),
        true,
        Some(Accelerator::new(None, Code::F1)),
    );
    let _ = help_menu.append(&help_item);
    let setup_item = MenuItem::new(SETUP_MENU_TEXT, true, None::<Accelerator>);
    let _ = help_menu.append(&setup_item);
    let about_item = MenuItem::new(ui_text::tr!("gui.about_orion"), true, None::<Accelerator>);
    let _ = help_menu.append(&about_item);

    let _ = menu.append(&file_menu);
    let _ = menu.append(&edit_menu);
    let _ = menu.append(&view_menu);
    let _ = menu.append(&run_menu);
    let _ = menu.append(&window_menu);
    let _ = menu.append(&help_menu);

    NativeMenu {
        menu: std::mem::ManuallyDrop::new(menu),
        about_id: about_item.id().clone(),
        help_id: help_item.id().clone(),
        setup_id: setup_item.id().clone(),
        new_project_id: new_project_item.id().clone(),
        open_project_id: open_project_item.id().clone(),
        import_case_id: import_case_item.id().clone(),
        open_example_id: open_example_item.id().clone(),
        save_id: save_item.id().clone(),
        save_as_id: save_as_item.id().clone(),
        export_report_id: export_report_item.id().clone(),
        settings_id: settings_item.id().clone(),
        export_case_id: export_case_item.id().clone(),
        run_id: run_item.id().clone(),
        stop_id: stop_item.id().clone(),
        quit_id: quit_item.id().clone(),
        reset_layout_id: reset_layout_item.id().clone(),
        layouts_id: layouts_item.id().clone(),
        compact_toolbar_id: compact_item.id().clone(),
    }
}

/// Issue #57 review: what ORION is doing with the case. When it changes, ORION may
/// have written the Case Setup files, so `case_files_as_written` is read again.
#[derive(Clone, Debug, PartialEq)]
struct CaseActivity {
    case_dir: PathBuf,
    meshing: bool,
    mesh_stamp: Option<u64>,
    written_stamp: Option<u64>,
    solved: bool,
    running: bool,
    run_state: String,
}

/// BAS-02: what the "Save changes?" prompt holds back until the user saves or discards.
#[derive(Clone, Debug, PartialEq)]
enum LeaveAction {
    Close,
    Open(PathBuf),
    NewProject,
    /// F24 (full-app test): File > Import OpenFOAM Case… asks first, so Cancel leaves nothing
    /// behind (the import used to write the new project before the question).
    ImportCase,
    /// F13: File > Open Example… asks first too; the example is copied only after Save or Discard.
    OpenExample(crate::example_library::Example),
}

#[derive(Clone, Copy)]
enum UnsavedChoice {
    Save,
    Discard,
    Cancel,
}

/// Now, in nanoseconds since the Unix epoch (a save stamp).
fn unix_now_ns() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Issue #57: which way an undo-stack step goes — names the action and its shortcut in a
/// refusal.
#[derive(Clone, Copy)]
enum UndoDirection {
    Undo,
    Redo,
}

impl UndoDirection {
    fn verb(self) -> &'static str {
        match self {
            Self::Undo => "undo",
            Self::Redo => "redo",
        }
    }

    fn command(self) -> crate::command_palette::CommandId {
        match self {
            Self::Undo => crate::command_palette::CommandId::Undo,
            Self::Redo => crate::command_palette::CommandId::Redo,
        }
    }

    fn shortcut(self) -> &'static str {
        match self {
            Self::Undo => "Ctrl+Z",
            Self::Redo => "Ctrl+Y",
        }
    }
}

/// UIX-29/UIX-32: each workflow tab's icon, in `WORKFLOW_TABS` order.
const WORKFLOW_ICONS: [crate::widgets::tool_button::Icon; 6] = {
    use crate::widgets::tool_button::Icon;
    [
        Icon::Geometry,
        Icon::Mesh,
        Icon::CaseSetup,
        Icon::Run,
        Icon::Results,
        Icon::History,
    ]
};

/// UIX-32: Ctrl+1 … Ctrl+6 open the workflow tabs (shown in each tab's compact tooltip).
#[cfg(test)]
const WORKFLOW_SHORTCUTS: [&str; 6] = ["Ctrl+1", "Ctrl+2", "Ctrl+3", "Ctrl+4", "Ctrl+5", "Ctrl+6"];
#[cfg(test)]
const WORKFLOW_KEYS: [egui::Key; 6] = [
    egui::Key::Num1,
    egui::Key::Num2,
    egui::Key::Num3,
    egui::Key::Num4,
    egui::Key::Num5,
    egui::Key::Num6,
];

/// UIX-32: View > Compact Toolbar switches the workflow bar to icons only.
const COMPACT_TOOLBAR_MENU_TEXT: ui_text::Text = ui_text::text!("gui.compact_toolbar_menu_text");

/// The heading of the optional tools at the bottom of Case Setup.
const ADDON_TOOLS_HEADING: ui_text::Text = ui_text::text!("gui.addon_tools_heading");
/// What is inside it, so nobody has to open it to find out.
const ADDON_TOOLS_NOTE: ui_text::Text = ui_text::text!("gui.addon_tools_note");

const WORKFLOW_TABS: [ui_text::Text; 6] = [
    ui_text::text!("gui.geometry"),
    ui_text::text!("gui.mesh"),
    ui_text::text!("gui.case_setup"),
    ui_text::text!("gui.run_monitor"),
    ui_text::text!("gui.post_processing"),
    ui_text::text!("gui.history_trust"),
];

/// Persisted across relaunches in the app's own crash-safe state file (`state_file`,
/// TOR-01-vMMxqON): window size, position, maximized state, the active workflow tab, and the
/// last project.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
struct PersistedState {
    /// The window's normal rectangle and maximized state, as Windows reports them.
    window: Option<window_placement::Placement>,
    active_tab: usize,
    /// TOR-08-9pSr1Ek / TOR-08-YN7t1Kz: the project directory/name open at last exit —
    /// relaunch reopens it, or (if its lock file is still present) offers to recover it.
    last_project_dir: Option<PathBuf>,
    last_project_name: Option<String>,
    /// TOR-04-WjjeUwT: the OpenFOAM installation chosen in Settings > OpenFOAM, and the ones
    /// added there with Browse… (also read by `run-script --headless`).
    #[serde(default)]
    openfoam: OpenFoamChoice,
    /// Issue #124 (BAS-14, UIX-26, TOR-01-2br2JLj): how the Geometry Workspace's panels are
    /// docked, resized and tabbed — `egui_dock`'s own state as JSON (a `Value`, so the state
    /// file can tell a changed layout from an unchanged one) — restored on the next start.
    #[serde(default)]
    layout: Option<serde_json::Value>,
    /// Issue #73 (BAS-12): the theme, the default unit for new projects, and the autosave
    /// interval, set in Settings > General.
    #[serde(default)]
    general: GeneralSettings,
    /// Issue #149 review: see `UnrecordedHistory`.
    #[serde(default)]
    unrecorded_history: Vec<UnrecordedHistory>,
    /// BAS-04: the last 10 projects opened or created, newest first.
    #[serde(default)]
    recent_projects: RecentProjects,
    /// MON-03: the residual fields cleared from Run & Monitoring's plot.
    #[serde(default)]
    hidden_residuals: Vec<String>,
    /// MON-23: the saved monitoring layouts.
    #[serde(default)]
    monitor_layouts:
        std::collections::BTreeMap<String, crate::screens::monitor_layouts::MonitorLayout>,
    /// UIX-26: the user's named layouts (View > Layouts…).
    #[serde(default)]
    named_layouts: Vec<layouts::NamedLayout>,
    /// UIX-33: the Model Tree groups the user collapsed (`project_tree::group_key`).
    #[serde(default)]
    collapsed_tree_groups: Vec<String>,
    /// UIX-33: every other collapsible group's open or closed state the user chose
    /// (`widgets::group`), by group key.
    #[serde(default)]
    group_states: std::collections::BTreeMap<String, bool>,
    /// UIX-26: where each floating panel's window is: x, y, width, height in points.
    #[serde(default)]
    floating_panels: std::collections::BTreeMap<String, [f32; 4]>,
    /// UIX-32: the workflow bar shows icons only (View > Compact Toolbar).
    #[serde(default)]
    compact_toolbar: bool,
    /// UIX-07: the first-start tour has been shown (and ended or skipped).
    #[serde(default)]
    tour_done: bool,
}

// not-ui-text-block: dock tab names saved in the layout
/// The panels of the Geometry Workspace's dock (each exactly once in a usable layout).
const DOCK_PANELS: [&str; 4] = ["3D Viewport", "Model Tree", "Properties", "Log"];

/// The dock layout as the state file keeps it: split fractions, tabs and active tabs only.
/// `egui_dock` also serialises what it measured last frame (each node's rectangle, the tab bar
/// scroll) and which node has focus; those change with every window resize or click, and are
/// recomputed on the next frame, so they are blanked (to an empty rectangle, as in a layout that has not been
/// drawn yet holds) — a resize then does not look like a changed layout. `None` when the layout
/// is the default one (nothing to keep) or cannot be serialised.
fn layout_to_json(layout: &DockState<String>) -> Option<serde_json::Value> {
    let json = match serde_json::to_value(layout) {
        Ok(json) => blank_measurements(json),
        Err(e) => {
            tracing::error!("the dock layout could not be saved: {e}");
            return None;
        }
    };
    let default = serde_json::to_value(default_dock_layout())
        .ok()
        .map(blank_measurements);
    if default.as_ref() == Some(&json) {
        None
    } else {
        Some(json)
    }
}

fn blank_measurements(value: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, v)| {
                    let v = match key.as_str() {
                        "rect" | "viewport" => serde_json::json!(
                            {"min": {"x": 0.0, "y": 0.0}, "max": {"x": 0.0, "y": 0.0}}
                        ),
                        "scroll" => serde_json::json!(0.0),
                        "focused_node" | "focused_surface" => Value::Null,
                        _ => blank_measurements(v),
                    };
                    (key, v)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(blank_measurements).collect()),
        other => other,
    }
}

/// The layout saved by the last run, or — with none saved, or a saved one that cannot be used
/// (unreadable, or not holding each panel exactly once: a file from another version, a hand
/// edit) — the default layout. A saved layout that is refused is said so in the log.
fn restored_layout(saved: Option<&serde_json::Value>) -> DockState<String> {
    let Some(saved) = saved else {
        return default_dock_layout();
    };
    match serde_json::from_value::<DockState<String>>(layouts::reopen_windows(saved.clone())) {
        Ok(layout) if layout_is_usable(&layout) => layout,
        Ok(_) => {
            tracing::warn!(
                "the saved dock layout holds an unknown or repeated panel; using the default \
                 layout"
            );
            default_dock_layout()
        }
        Err(e) => {
            tracing::warn!(
                "the saved dock layout could not be read ({e}); using the default layout"
            );
            default_dock_layout()
        }
    }
}

/// UIX-26: a layout the user can have: each panel at most once (a hidden panel is simply not in
/// it), no panel the app does not know, and every active tab in range. Docked and floating
/// panels both count.
fn layout_is_usable(layout: &DockState<String>) -> bool {
    let mut tabs: Vec<&str> = layout.iter_all_tabs().map(|(_, t)| t.as_str()).collect();
    tabs.sort_unstable();
    let unique = tabs.windows(2).all(|w| w[0] != w[1]);
    let known = tabs.iter().all(|t| DOCK_PANELS.contains(t));
    let active_in_range = layout.iter_all_nodes().all(|(_, node)| match node {
        Node::Leaf { tabs, active, .. } => active.0 < tabs.len(),
        _ => true,
    });
    unique && known && active_in_range
}

#[cfg(test)]
fn layout_has_each_panel_once(layout: &DockState<String>) -> bool {
    let mut tabs: Vec<&str> = layout.iter_all_tabs().map(|(_, t)| t.as_str()).collect();
    tabs.sort_unstable();
    let mut wanted = DOCK_PANELS;
    wanted.sort_unstable();
    let active_in_range = layout.iter_all_nodes().all(|(_, node)| match node {
        Node::Leaf { tabs, active, .. } => active.0 < tabs.len(),
        _ => true,
    });
    active_in_range && tabs == wanted
}

/// How installations are found: `wsl.exe` in the app. Unit tests never touch the machine's
/// WSL2 — they get the fixture probe (v2406 and 11 in "Ubuntu"), and swap in others.
#[cfg(not(test))]
fn default_installation_probe() -> std::sync::Arc<dyn wsl2_bridge::installation::InstallationProbe>
{
    std::sync::Arc::new(wsl2_bridge::installation::WslProbe)
}

#[cfg(test)]
fn default_installation_probe() -> std::sync::Arc<dyn wsl2_bridge::installation::InstallationProbe>
{
    std::sync::Arc::new(stub_backend::FixtureProbe::reference())
}

/// The `eframe` app name.
const APP_ID: &str = "orion";

impl OrionApp {
    /// ARC-06: runs OpenFOAM (meshing, solving, installation detection) through `backend`.
    pub fn use_execution_backend(&mut self, backend: ExecutionBackend) {
        if backend == ExecutionBackend::Stub {
            tracing::warn!(
                "running with the test execution backend: no OpenFOAM process is started"
            );
            self.solver_backend = Box::new(|_| Box::new(stub_solver_backend()));
            self.notifier = std::sync::Arc::new(crate::run_notification::NullNotifier);
            self.mesh_backend = Box::new(|_| {
                Box::new(
                    stub_backend::StubBackend::new()
                        .with_golden_snappy_log()
                        .with_exit_code(0),
                )
            });
            self.openfoam
                .set_probe(std::sync::Arc::new(stub_backend::FixtureProbe::reference()));
        }
    }
}

fn project_file_path(dir: &Path, name: &str) -> PathBuf {
    project_store::project_file::project_file_path(dir, name)
}

/// VER-18: backs up a project whose file an update would migrate (a StokesFOAM-era name or an
/// older format version), then renames a project saved before the rename to ORION
/// (`<name>.stokesfoam.json`) to its ORION file name, so it opens like any other. If the backup
/// cannot be written nothing is migrated and the banner says what to do. A rename failure is
/// logged; opening then reports the missing file as usual.
fn migrate_legacy_project(dir: &Path, name: &str) -> Result<(), ErrorBanner> {
    match project_store::format_backup::backup_before_migration(dir, name) {
        Ok(Some(_)) => tracing::info!("backed up the project file before migrating it"),
        Ok(None) => {}
        Err(e) => {
            tracing::error!("the project file could not be backed up: {e}");
            return Err(ErrorBanner::new(
                ui_text::tr!("gui.could_not_open_project_its_backup", name = name),
                ui_text::tr!("gui.free_disk_space_or_make_the"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
    }
    match project_store::project_file::migrate_legacy_project_file(dir, name) {
        Ok(true) => tracing::info!("renamed a StokesFOAM project file to its ORION name"),
        Ok(false) => {}
        Err(e) => tracing::warn!("a StokesFOAM project file could not be renamed: {e}"),
    }
    Ok(())
}

/// The key a Mesh Workspace pick scene is being built for, and its thread.
type MeshPickJob = (
    (u64, usize, usize),
    std::thread::JoinHandle<crate::picking::PickScene>,
);

/// A project file at least this large is read on a background thread.
const BACKGROUND_OPEN_BYTES: u64 = 2 * 1024 * 1024;

/// What reading a project's files gives back.
struct ProjectRead {
    state: ProjectState,
    saved_at: u64,
    interrupted: bool,
}

enum ProjectReadError {
    Shown(ErrorBanner),
    /// The file failed its checksum: the banner offering a backup is the window's to build.
    Damaged,
}

/// A project being read on its background thread.
struct ProjectOpenJob {
    dir: std::path::PathBuf,
    name: String,
    force_switch: bool,
    handle: std::thread::JoinHandle<Result<ProjectRead, ProjectReadError>>,
}

/// BAS-08: everything opening a project does with its files, none of it with the window's
/// state, so a large project is read on a background thread. `ours` says this window already
/// holds the project's lock.
fn read_project(dir: &Path, name: &str, ours: bool) -> Result<ProjectRead, ProjectReadError> {
    migrate_legacy_project(dir, name).map_err(ProjectReadError::Shown)?;
    let path = project_file_path(dir, name);
    // Issue #149: a project another window holds open is not opened here — two windows
    // saving the same file would overwrite each other. (A lock this window holds is its own.)
    if !ours {
        match project_store::lock::is_held(&path) {
            Ok(false) => {}
            Ok(true) => {
                tracing::warn!("open refused: the project is open in another window");
                return Err(ProjectReadError::Shown(ErrorBanner::new(
                    ui_text::tr!("gui.could_not_open_project_it_is", name = name),
                    ui_text::tr!("gui.close_it_in_that_window_or"),
                    ui_text::tr!("gui.dismiss"),
                )));
            }
            Err(e) => return Err(ProjectReadError::Shown(lock_unreadable_banner(name, &e))),
        }
    }
    // Epic czhzI0d (TOR-06-1nZkFiD): a roll-back or suppression the last session did not finish
    // is undone before the project is read.
    let interrupted =
        crate::history_actions::recover_interrupted(dir, name).map_err(ProjectReadError::Shown)?;
    let (state, saved_at) = match project_store::autosave::load_stamped::<ProjectState>(&path) {
        Ok(found) => found,
        // REL-10: a damaged file (checksum mismatch) is named as such, and the newest
        // backup that reads whole is offered.
        Err(e) if project_store::autosave::is_checksum_mismatch(&e) => {
            tracing::error!("project file failed its checksum check");
            return Err(ProjectReadError::Damaged);
        }
        // VER-18 / ARC-08: a file from a newer ORION is not read, so a save cannot drop
        // the settings this build does not know.
        Err(e) if project_store::autosave::newer_format(&e).is_some() => {
            tracing::error!("project file refused: {e}");
            return Err(ProjectReadError::Shown(newer_format_banner(name, &e)));
        }
        Err(e) => {
            tracing::error!("project file could not be read: {e}");
            // BAS-06: a file that is simply not there is said so, not as an OS error code.
            let why = if e.kind() == std::io::ErrorKind::NotFound {
                ui_text::tr!("gui.its_project_file_was_not_found").to_string()
            } else {
                ui_text::tr!("gui.its_project_file_could_not_be", e = e)
            };
            return Err(ProjectReadError::Shown(ErrorBanner::new(
                ui_text::tr!("gui.could_not_open_project", name = name, why = why),
                ui_text::tr!("gui.use_file_open_project_to_choose"),
                ui_text::tr!("gui.dismiss"),
            )));
        }
    };
    // An opened project file is untrusted input (hand-edited or crafted) — validate before
    // `apply` indexes into its mesh/patches or writes its patch names into a generated
    // OpenFOAM dict (`meshing::case_writer`).
    if let Err(problem) = state.validate() {
        tracing::error!("project file rejected: {problem}");
        return Err(ProjectReadError::Shown(ErrorBanner::new(
            ui_text::tr!(
                "gui.could_not_open_project_the_file",
                name = name,
                problem = problem
            ),
            ui_text::tr!("gui.use_file_open_project_to_choose_2"),
            ui_text::tr!("gui.dismiss"),
        )));
    }
    Ok(ProjectRead {
        state,
        saved_at,
        interrupted,
    })
}

/// Epic czhzI0d: what a history action running on its background thread hands back — the
/// snapshotter it borrowed, and what it did.
struct HistoryJobDone {
    snapshotter: crate::case_snapshots::Snapshotter,
    result: Result<crate::history_actions::Applied, ErrorBanner>,
}

/// Epic czhzI0d: a roll-back or suppression being carried out off the UI thread. The window is
/// disabled behind it (`any_modal_open`), so nothing changes the case until it has finished.
struct HistoryJob {
    handle: std::thread::JoinHandle<HistoryJobDone>,
    /// The case as it was, for the undo stack.
    before: ProjectState,
    request: crate::history_requests::HistoryRequest,
}

#[cfg(test)]
thread_local! {
    /// UIX-27 audit: every shortcut-bound command `run_bound_command` was asked to run.
    static FIRED_BOUND: std::cell::RefCell<Vec<crate::keymap::Bound>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

struct OrionApp {
    mode: Mode,
    /// Issue #73: the colours last applied to the window (`None` until the first frame).
    applied_mode: Option<Mode>,
    /// What Windows is set to: read once at startup (`Mode::follow_system`), then whatever eframe
    /// last reported (`note_system_theme`) — Windows tells winit when the setting changes, and
    /// the window wakes for it, so nothing polls.
    system_seen: Mode,
    active_tab: usize,
    geometry: GeometryWorkspace,
    mesh: MeshWorkspace,
    case_setup: CaseSetupWizard,
    run_monitoring: RunMonitoring,
    post_processing: PostProcessing,
    history_trust: HistoryTrust,
    /// `true` once `history_trust.open()` has run since the History & Trust tab was last
    /// entered (or the project changed) — the log is re-read every time the tab is entered, so
    /// edits made on other screens since then appear, but not on every frame.
    history_trust_opened: bool,
    /// The workflow tab rendered on the previous frame (detects entering History & Trust).
    previous_tab: Option<usize>,
    viewport: MeshViewport,
    /// UIX-36: what the Mesh Workspace view's pick scene was built from (mesh revision, patch
    /// count, topology pointer), and the input whose "Pick" button is armed there.
    mesh_pick_key: Option<(u64, usize, usize)>,
    /// BAS-08: the Mesh Workspace pick scene of a large surface, being built for this key.
    mesh_pick_job: Option<MeshPickJob>,
    mesh_pick_armed: Option<crate::picking::PickTarget>,
    /// UIX-36: what the last pick in the Mesh Workspace view did, or why it did nothing.
    mesh_pick_note: Option<String>,
    /// UIX-35: the query panel's rows for the last pick no input was armed to take.
    mesh_query: Option<Vec<(String, String)>>,
    /// MSH-41: the Mesh Workspace's mesh statistics section.
    mesh_statistics: crate::screens::mesh_statistics::MeshStatistics,
    post_viewport: MeshViewport,
    /// F19: what the Mesh view's surface was last built from (the model's data address and
    /// triangle count, then each highlight overlay's and its colour), so it is rebuilt only
    /// when that changes.
    mesh_view_key: Option<Vec<usize>>,
    /// MON-13: the live field view on Run & Monitoring.
    live_view: crate::screens::post_processing::LiveFieldView,
    show_about: bool,
    /// The About dialog has had its first frame (it takes focus once, when it opens).
    about_focused: bool,
    /// TOR-08-DCa18VD: the real undo/redo stack — every state-changing action pushes a
    /// `ProjectState` snapshot.
    undo: project_store::undo::UndoStack<ProjectState>,
    /// The project state as of the last detected edit, and its fingerprint — per-frame edit
    /// detection compares fingerprints only, and clones the state only when it changed.
    last_snapshot: ProjectState,
    last_fingerprint: u64,
    reduced_motion: bool,
    /// Issue #146: whether the "first frame drawn" log line has been written.
    first_frame_logged: bool,
    /// MON-09: the CPU time of the last frame as the window system measured it (paint included);
    /// a live run repaints less often when frames are dear (`live_repaint_interval`).
    last_frame_cost: std::time::Duration,
    /// TOR-08-EV9wIAO / TOR-08-9pSr1Ek: the open project's directory/name (the dir doubles as
    /// where the lock file, recovery segments, and `<name>.orion.json` all live), and when
    /// autosave last ran.
    open_project_dir: Option<PathBuf>,
    /// Issue #149: the exclusive lock on the open project (`project_store::lock`), held until the
    /// project is left or the app exits cleanly; the OS drops it with the process however that ends.
    project_lock: Option<project_store::lock::ProjectLock>,
    /// Issue #149: the window's repaint handle (`wake_on_write_failure`), for failures noticed on
    /// the UI thread itself.
    wake_ctx: Option<egui::Context>,
    open_project_name: Option<String>,
    /// TOR-08-9pSr1Ek: the project an unclean shutdown left behind, while the "Recover
    /// Project?" dialog decides its fate. Nothing is saved or autosaved meanwhile.
    pending_recovery: Option<(PathBuf, String)>,
    last_autosave: Instant,
    recovery_generation: project_store::autosave::Generation,
    /// TOR-08-EV9wIAO: the one thread every project save and autosave is written on.
    writer: BackgroundWriter,
    /// TOR-08-LkkHBWw: what recovery could not restore, and what to do next.
    recovery_banner: Option<ErrorBanner>,
    /// A failed open/save/autosave/lock: the problem and the next action.
    project_banner: Option<ErrorBanner>,
    /// REL-09: the low-disk warning was shown and the disk has not recovered since, so the
    /// next autosave does not raise it again after it was dismissed.
    low_disk_warned: bool,
    /// Issue #49 / TOR-06-euXu5ZG: edits outside Case Setup not yet written to the change
    /// history, and when the last one was made (they are written once edits pause).
    pending_state_edits: crate::state_history::PendingEdits,
    /// Epic czhzI0d: the case before the first of the queued edits and after the latest one — what
    /// their snapshots are made from when they are written (`assign_state_snapshots`).
    pending_state_before: Option<ProjectState>,
    pending_state_after: Option<ProjectState>,
    /// Epic czhzI0d: records and applies the snapshots of the open project; `None` with no project
    /// open, or while a history action holds it on its background thread.
    snapshotter: Option<crate::case_snapshots::Snapshotter>,
    /// Epic czhzI0d: a roll-back or suppression being carried out on its background thread.
    history_job: Option<HistoryJob>,
    /// INT-07 / BAS-08: the CAD link being written on its background thread.
    cad_link_save: Option<std::thread::JoinHandle<()>>,
    /// BAS-08: a large project being read before it is put on screen.
    project_open: Option<ProjectOpenJob>,
    /// Epic czhzI0d: the snapshot count and size last read from the store, and when.
    snapshot_stats: Option<(Instant, usize, f64)>,
    last_state_edit_at: Option<Instant>,
    /// Issue #49 review: a mouse button is down or a text field has focus — an edit may still
    /// be going on (a drag, a typed value), so its history entry and its project-file save are
    /// held back and written together when it ends (`flush_settled_state_history`).
    interaction_active: bool,
    /// The project state whose save waits for its change-history entries (see above): history
    /// and state are always written together, so after a crash they agree.
    deferred_save: Option<ProjectState>,
    /// Issue #149: the change history cannot be written, so the project save is held (its file
    /// never gets ahead of its history) until it can, or the user saves anyway.
    history_hold: bool,
    /// Issue #149: the project was saved ahead of its history (save anyway); the marker file
    /// naming what the history is missing is on disk until the history catches up.
    history_behind: bool,
    /// Issue #149 review: why the history cannot be written (shown on the hold strip).
    history_hold_reason: String,
    /// Issue #149 review: the marker on disk also holds edits of an earlier session that could
    /// not be added to the history when the project was opened.
    marker_from_earlier_session: bool,
    /// Issue #149 review: see `UnrecordedHistory`.
    unrecorded_history: Vec<UnrecordedHistory>,
    /// BAS-04: see `PersistedState::recent_projects`.
    recent_projects: RecentProjects,
    /// Issue #149 round 4: the strip is folded to its title (this run only; nothing is cleared),
    /// and the "Discard this record?" confirmation is open, still to take focus.
    unrecorded_collapsed: bool,
    unrecorded_confirm_open: bool,
    /// BAS-16: the first-start check's setup guide.
    setup_guide: crate::screens::setup_guide::SetupGuide,
    unrecorded_confirm_needs_focus: bool,
    /// Issue #177: Tab stays inside the "Discard this record?" confirmation while it is open.
    unrecorded_confirm_focus: crate::widgets::modal::ModalFocus,
    /// UX Baseline: the control that opened the discard confirmation, focused again on Cancel.
    unrecorded_confirm_return: Option<egui::Id>,
    /// Issue #183: the workflow bar's open tab takes focus next frame (the control that had it
    /// went away).
    focus_active_tab: bool,
    /// Issue #149: set while the user-confirmed "save anyway and switch" runs.
    force_switch: bool,
    /// Issue #149: what the project banner's action does, kept with the banner it belongs to —
    /// a click acts only while that same banner is still the one showing.
    banner_action: Option<(ErrorBanner, BannerAction)>,
    /// Issue #149: the open "Save anyway and switch?" confirmation (Cancel is the default,
    /// Escape cancels), and whether it still has to take focus.
    switch_confirm: Option<SwitchTarget>,
    switch_confirm_needs_focus: bool,
    /// Issue #177: Tab stays inside the "Save anyway and switch?" confirmation while it is open.
    switch_confirm_focus: crate::widgets::modal::ModalFocus,
    /// The refusal banner and action that opened the switch confirmation, restored on Cancel.
    switch_confirm_banner: Option<(ErrorBanner, BannerAction)>,
    /// BAS-02 / RUN-07: the "Stop the solve and close?" confirmation, opened when the window is
    /// asked to close while a solve runs (Cancel is the default, Escape cancels).
    close_confirm_open: bool,
    close_confirm_needs_focus: bool,
    close_confirm_focus: crate::widgets::modal::ModalFocus,
    /// The user chose "Stop and close": the window closes once the solver has stopped.
    close_after_stop: bool,
    /// REL-17: the user chose "Keep running and close": the detached solver stays running and
    /// the window closes without stopping it.
    close_leave_running: bool,
    /// Closing the window while a study's cases are copied cancels the copy (its folder is
    /// removed) and closes once that has ended.
    close_after_study_cancel: bool,
    /// BAS-02: the fingerprint of the project state as last saved to (or opened from) the
    /// project file. The project has unsaved changes while the current state differs from it;
    /// `None` with no project open, or when the state on screen was never saved (a recovery).
    saved_fingerprint: Option<u64>,
    /// REL-01: the fingerprint of the state last written to a recovery segment — an unchanged
    /// state is not written again.
    autosaved_fingerprint: Option<u64>,
    /// BAS-02: the open "Save changes?" prompt (Save / Discard / Cancel; Cancel is the default
    /// and Escape cancels), and what goes ahead once the user has saved or discarded.
    unsaved_confirm: Option<LeaveAction>,
    unsaved_confirm_needs_focus: bool,
    unsaved_confirm_focus: crate::widgets::modal::ModalFocus,
    /// BAS-02: the user answered Save or Discard to closing the window: the close goes ahead.
    close_unsaved_resolved: bool,
    /// BAS-02: the user chose Discard for leaving the project: its unsaved edits are not saved
    /// on the way out, even if its change history cannot be written. Cleared by the next edit.
    discard_on_leave: bool,
    /// BAS-01: asks where to save a copy of the project (File > Save As…, a native Save dialog;
    /// tests return a path directly). Gets the suggested file name.
    save_as_dialog: ReportPathPicker,
    /// BAS-01: the Save As copy running in the background, shown with its progress.
    save_as_job: Option<crate::save_as::CopyJob>,
    /// PHY-29 / PHY-31: the study's case folders being copied (Run study).
    study_run: Option<crate::study_run::StudyRun>,
    /// PHY-32: the Study results section under the Study matrix.
    study_results: crate::screens::study_results::StudyResultsView,
    /// ADV-32 / FAA-11: the Droplet tracking section under the Study results.
    droplets: crate::screens::droplet_tracking::DropletForm,
    /// ADV-36 / ADV-37 / ADV-38: the Pipe flow section under the Droplet tracking section.
    pipe_flow: crate::screens::pipe_flow::PipeForm,
    adv_templates: crate::screens::advanced_templates::TemplateForm,
    /// NUM-11 / INT-12 / INT-14 / PRJ-03 / NUM-08: the Study panel's design, optimization, branch
    /// and comparison tools.
    design_tools: crate::screens::design_tools::DesignTools,
    /// PRJ-02: what was written into the case folder of a project started from a template.
    template_note: Option<crate::screens::template_picker::TemplateNote>,
    /// Set when the switch confirmation is cancelled: the restored banner's action takes focus.
    refocus_project_banner: bool,
    /// Issue #57: the last Undo/Redo refusal put in `project_banner`, so the next successful
    /// step clears it (and nothing else).
    undo_refusal: Option<ErrorBanner>,
    /// Issue #57 review: the Case Setup files as ORION last left them, and what it was
    /// doing then (`track_case_file_writes`).
    case_files_as_written: Option<crate::case_files::SetupFileStamps>,
    case_activity: Option<CaseActivity>,
    _instance_guard: Option<single_instance::InstanceGuard>,
    native_menu: NativeMenu,
    native_menu_attached: bool,
    /// Issue #50: native-menu clicks `MenuRouter` queued for `ui_frame`, and the sending end
    /// the router is given once the menu is attached to the real window.
    menu_events: std::sync::mpsc::Receiver<muda::MenuEvent>,
    #[cfg_attr(not(windows), allow(dead_code))] // Read only by the Windows menu wiring.
    menu_event_sender: std::sync::mpsc::Sender<muda::MenuEvent>,
    /// The title last sent to the window — a title command is sent only when it changes, so an
    /// idle window does not repaint every frame.
    last_title: String,
    dock_state: DockState<String>,
    /// UIX-26: the user's named layouts and the window that saves and recalls them.
    named_layouts: Vec<layouts::NamedLayout>,
    layouts_window: layouts::LayoutsWindow,
    /// UIX-05: the searchable help (F1, Help > ORION Help, the Help button).
    help_window: crate::help_page::HelpWindow,
    /// UIX-07: the guided tour of the first start.
    tour: crate::tour::Tour,
    /// UIX-33: the Model Tree groups the user collapsed, kept across restarts.
    collapsed_tree_groups: std::collections::BTreeSet<String>,
    /// UIX-26: a Float, Dock or Hide chosen from a panel tab's menu this frame, applied once the
    /// dock has been drawn.
    pending_panel_action: Option<(String, layouts::PanelAction)>,
    /// UIX-26: where each floating panel's window was last drawn (x, y, width, height).
    floating_panels: std::collections::BTreeMap<String, [f32; 4]>,
    /// UIX-33: the other collapsible groups' state, kept across restarts.
    group_states: crate::widgets::group::GroupStore,
    /// UIX-32: icons only in the workflow bar.
    compact_toolbar: bool,
    /// UIX-28: the command palette (Ctrl+Shift+P).
    palette: crate::command_palette::PaletteState,
    /// TOR-01-vMMxqON: the window's live placement, read from the real window each frame once
    /// the saved one has been restored — `save()` persists this, not placeholders.
    window: Option<window_placement::Placement>,
    /// The real window, once it exists (the first frame); `None` in tests.
    hwnd: Option<isize>,
    /// Set once from `PersistedState` on startup; applied to the real window on the first
    /// frame, then cleared.
    pending_restore: Option<PersistedState>,
    /// Saves the state to the state file (`None` in most tests: nothing is saved).
    state_saver: Option<StateSaver>,
    /// The state last handed to `state_saver` — nothing is re-saved until it changes.
    last_saved_state: Option<PersistedState>,
    /// How many state saves have been queued (a test reads it: the file is written off-thread).
    #[cfg(test)]
    saves_queued: usize,
    /// Makes the backend each solver run is driven through — the real WSL2 bridge; tests
    /// substitute the stub backend here and drive the very same screen code.
    solver_backend: SolverBackendFactory,
    /// RUN-16: raises the notification a run's end calls for (tests substitute a recorder).
    notifier: std::sync::Arc<dyn crate::run_notification::RunNotifier>,
    /// TOR-02-beIdTso: makes the backend each mesh run is driven through — the real WSL2
    /// bridge; tests substitute the stub backend here and drive the very same screen code.
    mesh_backend: SolverBackendFactory,
    /// RUN-01: the stage the one-button run is at while it meshes ahead of the solver.
    pipeline: Option<crate::run_pipeline::PipelineStage>,
    /// RUN-01: whether the Run screen's "no mesh yet" hint shows, read from the case folder at
    /// most twice a second (a frame does no file work).
    needs_mesh_hint: Option<(Instant, bool)>,
    /// RUN-01: the pitzDaily template copy running on its worker thread, with its stop flag.
    template_load: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    /// Epic 5VCJdAl: Settings > OpenFOAM — the chosen installation every mesh, run and
    /// study uses.
    openfoam: OpenFoamSettings,
    /// Issue #73: Settings > General — theme, default unit, autosave interval.
    general: GeneralSettingsScreen,
    /// UIX-27: the keyboard shortcuts in force, read from `shortcuts.txt` at launch.
    keymap: crate::keymap::Keymap,
    /// Where `shortcuts.txt` lives (beside the app state); `None` in tests and when there is
    /// no app-data folder: the shortcuts are then kept for the session only.
    keymap_path: Option<PathBuf>,
    /// Lines of `shortcuts.txt` that could not be used, for Settings > Shortcuts.
    keymap_problems: Vec<crate::keymap::LineProblem>,
    /// Settings > Shortcuts (UIX-27).
    shortcuts: crate::screens::shortcuts_settings::ShortcutsScreen,
    /// UIX-27: the settings in force (the same 20 values `settings.txt` and Settings > All
    /// settings show).
    settings: crate::app_settings::Values,
    /// Where `settings.txt` lives; `None` in tests and when there is no app-data folder.
    settings_path: Option<PathBuf>,
    /// Lines of `settings.txt` that could not be used, for Settings > All settings.
    settings_problems: Vec<crate::app_settings::LineProblem>,
    /// Settings > All settings (UIX-27).
    all_settings: crate::screens::all_settings::AllSettingsScreen,
    /// VER-22/23: Help > About > Check for Updates.
    update: crate::screens::update_dialog::UpdateDialog,
    /// VER-14: the consent prompt for the last crash's report.
    crash_prompt: crate::screens::crash_prompt::CrashPrompt,
    /// UIX-25: Settings > Theme, the theme file (`theme.txt` beside `settings.txt`).
    theme_screen: crate::screens::theme_settings::ThemeScreen,
    theme_path: Option<PathBuf>,
    theme_problems: Vec<crate::theme_file::Problem>,
    theme_import_dialog: ReportPathPicker,
    theme_export_dialog: ReportPathPicker,
    /// TOR-02-beIdTso / TOR-04-RGQuJRC: the project core count both screens last agreed on.
    project_cores: crate::widgets::core_count::CoreCountField,
    /// Opens a run's solver log in the OS text viewer (Notepad); tests record the path instead.
    log_opener: LogOpener,
    /// Added to `Instant::now()` for every elapsed-time decision (S-04's Cancel-after-10-s);
    /// zero in the app, advanced by tests instead of sleeping.
    clock_offset: std::time::Duration,
    /// `true` for the frame the Post-Processing tab is entered — S-05 then re-checks the case
    /// folder for results from a run made outside the application.
    post_processing_entered: bool,
    /// Issue #138: the state every screen has at launch with no project open (the detected core
    /// count included) — what a project created while another is open starts from.
    new_project_state: ProjectState,
    /// Asks where to save the Post-Processing report (a native Save dialog in the app; tests
    /// return a path directly). Gets the suggested file name.
    report_save_dialog: ReportPathPicker,
    /// PHY-28: asks where to save the study's cases table (CSV); tests return a path directly.
    study_csv_dialog: ReportPathPicker,
    /// INT-13: the native Open dialog for another study's results table.
    study_csv_open_dialog: ReportPathPicker,
    /// MIL-01: the native Save dialog for the V&V report (Markdown); tests return a path.
    vv_report_dialog: ReportPathPicker,
    /// PST-05: the native Save dialog for a Plot Over Line CSV.
    line_csv_dialog: ReportPathPicker,
    vtk_save_dialog: ReportPathPicker,
    /// INT-10: the Save dialog for Post-Processing's Export CGNS….
    cgns_save_dialog: ReportPathPicker,
    /// INT-09 / INT-10: the Save dialog of Export mesh… (Gmsh or VTK).
    mesh_export_dialog: ReportPathPicker,
    mesh_export_rx: Option<std::sync::mpsc::Receiver<String>>,
    /// PRJ-06: asks for the case folder and then the folder for the new project (native
    /// dialogs; tests return paths).
    case_import_dialog: Box<dyn FnMut() -> Option<(PathBuf, PathBuf)>>,
    case_import_rx: Option<CaseImportResult>,
    /// PRJ-06: the report of the last import, while its window is open.
    case_import_report: Option<Vec<String>>,
    case_import_report_needs_focus: bool,
    /// F13: the "Open Example" picker, while it is open.
    example_picker: Option<crate::example_library::Picker>,
    /// F13: the import under way is an example's (it opens on Run & Monitor).
    opening_example: bool,
    /// F7: the tab (and Case Setup step) whose body was scrolled last frame.
    body_scroll_key: Option<(usize, usize)>,
    image_save_dialog: ReportPathPicker,
    cell_csv_dialog: ReportPathPicker,
    /// PST-11: the native folder picker for the run to compare with.
    compare_dialog: ReportPathPicker,
    /// PST-12: asks for the folder an animation's frames go to.
    animation_dialog: ReportPathPicker,
    /// INT-06: the native Save / Open dialogs for a case setup text file.
    setup_file_save_dialog: ReportPathPicker,
    setup_file_open_dialog: ReportPathPicker,
    /// ORN-C-004: asks for a design-point file to import (a native picker; tests substitute one).
    design_point_dialog: ReportPathPicker,
    /// ADV-34: asks for one chemistry file, given a title naming it (a native picker; tests
    /// substitute one).
    chemistry_dialog: ReportPathPicker,
    /// ADV-34: a CHEMKIN conversion running on a worker thread.
    chemkin_load: Option<
        std::sync::mpsc::Receiver<Result<case_writer::chemistry_import::ImportedChemistry, String>>,
    >,
    /// PRJ-07: asks where to export the case — given the default folder name, returns the new
    /// folder to create (a native folder picker; tests substitute a scratch folder).
    case_export_dialog: ReportPathPicker,
    /// PRJ-07: the last case export's outcome, shown above every tab until dismissed.
    export_note: Option<String>,
    /// INT-24: the settings folder whose `access.log` gets a line for each project open, run
    /// start and export (none in tests and when the account has no settings folder).
    access_dir: Option<PathBuf>,
    /// MIL-07: the open project's handling marking and its editor (History & Trust).
    marking: crate::screens::handling_marking::MarkingEditor,
    /// PRJ-10 / PRJ-11: notes, tags and search (History & Trust).
    notes_panel: Box<crate::screens::project_notes::NotesPanel>,
    compare_panel: Box<crate::screens::state_comparison::ComparePanel>,
    comments_panel: Box<crate::screens::history_comments::CommentsPanel>,
    /// REL-07: the project's kept versions (History & Trust).
    versions: crate::screens::project_versions::VersionsPanel,
    /// RUN-10: the user's run queue (Run & Monitoring).
    run_queue: crate::screens::run_queue::RunQueuePanel,
    /// F22: the Run queue cases already written to the project's Run History.
    queue_recorded: std::collections::HashSet<u64>,
    /// RUN-10: asks for a case folder to queue (a native folder picker; tests substitute one).
    queue_folder_dialog: Box<dyn FnMut() -> Option<PathBuf>>,
    /// PHY-17: asks for the previous case a mapped start maps from (a test replaces it).
    map_source_dialog: Box<dyn FnMut() -> Option<PathBuf>>,
    /// RUN-10: makes each queued case's backend (on the queue's worker thread).
    queue_backend: QueueBackendFactory,
}

/// RUN-10: makes a backend for a queued case, on the queue's own worker thread.
type QueueBackendFactory = std::sync::Arc<
    dyn Fn(&wsl2_bridge::OpenFoamInstallation) -> Box<dyn wsl2_bridge::Backend + Send>
        + Send
        + Sync,
>;

/// Makes a backend for the chosen OpenFOAM installation (Epic 5VCJdAl).
/// ARC-06: what the GUI runs OpenFOAM through. WSL2 is the default; `Stub` is the test
/// backend (`--backend stub`), which answers like a solver and a mesher without starting any
/// process — swapped in by this setting alone, with no change to the GUI code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum ExecutionBackend {
    #[default]
    Wsl2,
    Stub,
}

// not-ui-text-block: solver log lines of the test backend
/// ARC-06: the test backend's solver — a short steady run whose residuals fall below the
/// convergence criterion, then a clean exit.
fn stub_solver_backend() -> stub_backend::StubBackend {
    let batches = (1..=5u32)
        .map(|i| {
            let r = 10f64.powi(-(i as i32 + 1));
            // Each field its own level, so the plot shows four lines rather than one.
            let (ux, uy, uz, p) = (r, r * 0.5, r * 0.25, r * 4.0);
            vec![
                format!("Time = {i}"),
                format!("smoothSolver:  Solving for Ux, Initial residual = {ux}, Final residual = {ux}, No Iterations 2"),
                format!("smoothSolver:  Solving for Uy, Initial residual = {uy}, Final residual = {uy}, No Iterations 2"),
                format!("smoothSolver:  Solving for Uz, Initial residual = {uz}, Final residual = {uz}, No Iterations 2"),
                format!("GAMG:  Solving for p, Initial residual = {p}, Final residual = {p}, No Iterations 4"),
                "ExecutionTime = 0.1 s  ClockTime = 0 s".to_string(),
            ]
        })
        .collect();
    // UIX-18: solver runs only, so a parallel run's decomposePar does not swallow the
    // residuals (the plot was empty and the run "not converged" with more than one core).
    stub_backend::StubBackend::new()
        .with_solver_output_per_poll(batches)
        .with_exit_code(0)
}

type SolverBackendFactory =
    Box<dyn Fn(&wsl2_bridge::OpenFoamInstallation) -> Box<dyn wsl2_bridge::Backend + Send>>;
type LogOpener = Box<dyn FnMut(&Path) -> std::io::Result<()>>;
type ReportPathPicker = Box<dyn FnMut(&str) -> Option<PathBuf>>;

/// Opens `path` in Notepad (Windows' always-present text viewer).
fn open_in_notepad(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("notepad")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            ui_text::tr!("gui.opening_a_log_needs_windows"),
        ))
    }
}

#[cfg(test)]
thread_local! {
    /// BAS-05 test: the file the next File > Open Project… picks instead of showing the native
    /// dialog (a test cannot answer a real Windows dialog).
    pub(crate) static TEST_OPEN_PICK: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// BAS-01: the native Save As dialog for a copy of the project, in the project's file type.
fn save_as_dialog(default_name: &str) -> Option<PathBuf> {
    let (filter_name, extensions) = project_open_filter();
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.save_project_as"))
        .add_filter(filter_name, extensions)
        .set_file_name(default_name)
        .save_file()
}

/// PRJ-06: what the import's worker thread sends back.
type CaseImportResult = std::sync::mpsc::Receiver<Result<crate::case_import::ImportReport, String>>;

/// PRJ-06: the native folder pickers of File > Import OpenFOAM Case….
fn import_case_dialog() -> Option<(PathBuf, PathBuf)> {
    let case = rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.choose_the_openfoam_case_folder_to"))
        .pick_folder()?;
    let into = rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.choose_the_folder_for_the_new"))
        .pick_folder()?;
    Some((case, into))
}

/// PRJ-07: a native folder picker for where the exported case goes; the export is a new
/// folder named `default_name` inside the chosen one.
fn export_case_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_case_to_folder"))
        .pick_folder()
        .map(|parent| {
            let mut dest = parent.join(default_name);
            let mut n = 2;
            while dest.exists() {
                dest = parent.join(format!("{default_name}-{n}"));
                n += 1;
            }
            dest
        })
}

/// TOR-05-7Bqk6Wh / Desktop conventions: the native Save dialog for the report, filtered to
/// text files.
fn save_report_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_file_name(default_name)
        .add_filter(ui_text::tr!("gui.pdf_report"), &["pdf"])
        .add_filter(ui_text::tr!("gui.text_report"), &["txt"])
        .save_file()
}

/// PST-05: the native Save dialog for a Plot Over Line CSV.
fn save_line_csv_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_line"))
        .set_file_name(default_name)
        .add_filter(ui_text::tr!("gui.csv_comma_separated_values"), &["csv"])
        .save_file()
}

/// PST-13: the native Save dialog for the VTK export, filtered to `.vtu`.
fn save_vtk_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_vtk"))
        .set_file_name(default_name)
        .add_filter(ui_text::tr!("gui.vtk_unstructured_grid_paraview"), &["vtu"])
        .save_file()
}

/// INT-10: the native Save dialog for Post-Processing's Export CGNS….
fn save_cgns_dialog(default_name: &str) -> Option<PathBuf> {
    let (name, extensions) = crate::mesh_export::CGNS_FILTER;
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_cgns"))
        .set_file_name(default_name)
        .add_filter(name, extensions)
        .save_file()
}

/// INT-09 / INT-10: the native Save dialog for the mesh; the file's extension picks the format.
fn save_mesh_dialog(default_name: &str) -> Option<PathBuf> {
    let (gmsh_name, gmsh) = crate::mesh_export::GMSH_FILTER;
    let (vtk_name, vtk) = crate::mesh_export::VTK_FILTER;
    let (cgns_name, cgns) = crate::mesh_export::CGNS_FILTER;
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_mesh"))
        .set_file_name(default_name)
        .add_filter(gmsh_name, gmsh)
        .add_filter(vtk_name, vtk)
        .add_filter(cgns_name, cgns)
        .save_file()
}

/// PST-13: the native Save dialog for the 3D view image, filtered to `.png`.
fn save_image_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_image"))
        .set_file_name(default_name)
        .add_filter(ui_text::tr!("gui.png_image"), &["png"])
        .save_file()
}

/// PST-13: the native Save dialog for the cell values CSV.
fn save_cell_values_csv_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_cell_values"))
        .set_file_name(default_name)
        .add_filter(ui_text::tr!("gui.csv_comma_separated_values"), &["csv"])
        .save_file()
}

/// PHY-28: the native Save dialog for the study's cases table, filtered to CSV files.
fn save_cases_csv_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_study_cases"))
        .set_file_name(default_name)
        .add_filter(ui_text::tr!("gui.csv_comma_separated_values"), &["csv"])
        .save_file()
}

/// INT-06: the native Save (or Open) dialog for a case setup text file, filtered to TOML.
fn theme_file_dialog(default_name: &str, save: bool) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new()
        .add_filter(ui_text::tr!("gui.orion_theme_file_text"), &["txt", "theme"])
        .set_file_name(default_name);
    if save {
        dialog
            .set_title(ui_text::tr!("gui.export_theme"))
            .save_file()
    } else {
        dialog
            .set_title(ui_text::tr!("gui.import_theme"))
            .pick_file()
    }
}

fn setup_file_dialog(default_name: &str, save: bool) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new()
        .add_filter(ui_text::tr!("gui.orion_case_setup_toml"), &["toml"])
        .set_file_name(default_name);
    if save {
        dialog
            .set_title(ui_text::tr!("gui.export_case_setup"))
            .save_file()
    } else {
        dialog
            .set_title(ui_text::tr!("gui.import_case_setup"))
            .pick_file()
    }
}

/// FAA-06: the warning for a project whose runs were made by an ORION version with a
/// result-affecting problem; `None` when none is affected, or no run history exists.
pub(crate) fn known_problem_banner(dir: &Path, name: &str) -> Option<ErrorBanner> {
    let problems = match crate::known_problems::bundled() {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("{e}");
            return Some(ErrorBanner::new(
                e,
                ui_text::tr!("gui.reinstall_orion_then_open_the_project"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
    };
    let warnings = crate::known_problems::project_warnings(dir, name, &problems);
    (!warnings.is_empty()).then(|| {
        ErrorBanner::new(
            warnings.join(" "),
            ui_text::tr!("gui.repeat_the_affected_runs_with_a"),
            ui_text::tr!("gui.dismiss"),
        )
    })
}

/// MIL-01: the native Save dialog for the V&V report, filtered to Markdown.
fn save_vv_report_dialog(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(ui_text::tr!("gui.export_v_v_report"))
        .set_file_name(default_name)
        .add_filter(ui_text::tr!("gui.markdown"), &["md"])
        .save_file()
}

/// INT-13: the native Open dialog for another study's exported results table.
fn open_study_csv_dialog(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(ui_text::tr!("gui.csv_comma_separated_values"), &["csv"])
        .pick_file()
}

/// TOR-01-vMMxqON (docking half): the model tree / 3D viewport / properties / log panel
/// arrangement every later UI epic's screen composes into, via `egui_dock`.
/// The gutter between docked panels, in points: wide enough to grab without a grab zone that
/// reaches into the panels (issue #123).
const DOCK_SEPARATOR_WIDTH: f32 = 5.0;

/// The dock's style (issue #123). A separator's grab zone is the gutter itself and never reaches
/// into a panel beside it. egui_dock rounds the panel edges to whole physical pixels but not the
/// grab zone, so the zone can poke up to half a pixel into a panel; shrinking it by one physical
/// pixel (a negative `extra_interact_width`, which egui_dock applies as `expand2`) keeps it inside
/// the rounded gutter at every scale (the rounded edge is never more than half a physical pixel
/// from the exact one, so the zone, trimmed by half a pixel a side, always lies inside it). The
/// gutter is 5 points, so the zone stays about 4 points wide. The other half of "does not reach
/// into the panels" is `set_interact_radius`: egui snaps a press within 5 points of a small
/// click-and-drag widget (the separator) over the panel background under the pointer.
fn dock_style(
    ui_style: &egui::Style,
    pixels_per_point: f32,
    focus_color: egui::Color32,
) -> egui_dock::Style {
    let mut dock_style = egui_dock::Style::from_egui(ui_style);
    dock_style.separator.width = DOCK_SEPARATOR_WIDTH;
    dock_style.separator.extra_interact_width = -1.0 / pixels_per_point;
    // Issue #177: egui_dock draws a focused gutter in its "hovered" colour; it is the theme's
    // focus colour (`theme::gutter_focus_color`), so keyboard focus on a gutter is visible.
    dock_style.separator.color_hovered = focus_color;
    dock_style.separator.color_dragged = focus_color;
    // UIX-31: egui_dock's own close cross (1 pt strokes) is not drawn; `on_tab_button` draws the
    // Close icon of ORION's set in its place.
    dock_style.buttons.close_tab_color = egui::Color32::TRANSPARENT;
    dock_style.buttons.close_tab_active_color = egui::Color32::TRANSPARENT;
    dock_style
}

// not-ui-text-block: dock tab names saved in the layout
fn default_dock_layout() -> DockState<String> {
    let mut state = DockState::new(vec!["3D Viewport".to_string()]);
    let surface = state.main_surface_mut();
    // UIX-29: the 3D Viewport gets 0.87 x 0.86 x 0.88 of the dock area, over half the window
    // at 1920 by 1080 once the header, the bars and the tab bars are taken off.
    let [viewport, _props] =
        surface.split_right(NodeIndex::root(), 0.87, vec!["Properties".to_string()]);
    let [viewport, _tree] = surface.split_left(viewport, 0.16, vec!["Model Tree".to_string()]);
    let [_viewport, _log] = surface.split_below(viewport, 0.88, vec!["Log".to_string()]);
    state
}

struct GeometryDockViewer<'a> {
    app: &'a mut OrionApp,
}

impl<'a> TabViewer for GeometryDockViewer<'a> {
    type Tab = String;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        ui_text::name_shown(tab).into()
    }

    /// UIX-06 / UIX-26: a panel's tab and its close button say what they do, and a right-click
    /// on the tab floats, docks or hides the panel. This menu stands in for egui_dock's own
    /// (`tab_context_menus(false)`), whose entries take no hover text.
    fn on_tab_button(&mut self, tab: &mut Self::Tab, response: &egui::Response) {
        use egui::accesskit::Role;
        crate::widgets::a11y::name_control(response, Role::Tab, ui_text::name_shown(tab));
        let close_id = response.id.with("close-button");
        response.ctx.accesskit_node_builder(close_id, |node| {
            node.set_role(Role::Button);
            node.set_name(ui_text::tr!("gui.close_2", tab = ui_text::name_shown(tab)));
        });
        // egui_dock puts the close button in the square at the tab's right end.
        let close_from = response.rect.right() - response.rect.height();
        let on_close = response.contains_pointer()
            && response
                .ctx
                .pointer_hover_pos()
                .is_some_and(|p| p.x >= close_from);
        let visuals = response.ctx.style().visuals.clone();
        let color = if on_close {
            visuals.strong_text_color()
        } else {
            visuals.text_color()
        };
        let centre = egui::pos2(
            response.rect.right() - response.rect.height() / 2.0,
            response.rect.center().y,
        );
        let painter = response
            .ctx
            .layer_painter(response.layer_id)
            .with_clip_rect(response.interact_rect);
        tool_button::overlay_icon(
            &painter,
            Icon::Close,
            egui::Rect::from_center_size(centre, egui::Vec2::splat(tool_button::ICON_SIZE)),
            color,
            ui_text::tr!("gui.close"),
        );
        if on_close {
            egui::show_tooltip_text(
                &response.ctx,
                response.layer_id,
                response.id.with("close-hint"),
                ui_text::tr!("gui.hide_this_panel_view_layouts_shows"),
            );
        } else {
            response
                .clone()
                .on_hover_text(ui_text::tr!("gui.show_this_panel_drag_to_move"));
        }
        // A panel outside the main surface is drawn in a window above the background.
        let floating = response.layer_id.order != egui::Order::Background;
        response.context_menu(|ui| {
            let choice = if floating {
                (
                    ui_text::tr!("gui.dock_panel"),
                    ui_text::tr!("gui.put_this_panel_back_in_the"),
                    layouts::PanelAction::Dock,
                )
            } else {
                (
                    ui_text::tr!("gui.float_panel"),
                    ui_text::tr!("gui.move_this_panel_into_a_window"),
                    layouts::PanelAction::Float,
                )
            };
            let hide = (
                ui_text::tr!("gui.hide_panel"),
                ui_text::tr!("gui.close_this_panel_view_layouts_shows"),
                layouts::PanelAction::Hide,
            );
            for (label, hint, action) in [choice, hide] {
                if ui.button(label).on_hover_text(hint).clicked() {
                    self.app.pending_panel_action = Some((tab.clone(), action));
                    ui.close_menu();
                }
            }
        });
    }

    /// The panels wrap their text to their width and scroll down, never sideways.
    fn scroll_bars(&self, tab: &Self::Tab) -> [bool; 2] {
        // Imported geometry lays its view and its tools side by side, each scrolling on its own.
        let own_layout = tab == "3D Viewport" && self.app.geometry.state == ScreenState::Populated;
        [tab == "Log", !own_layout]
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab.as_str() {
            "3D Viewport" => self.app.render_geometry_workspace(ui),
            "Model Tree" => {
                // PRJ-08: the whole project, each item with a right-click menu.
                let tree = self.app.project_tree();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(command) = crate::screens::project_tree::ui(
                            ui,
                            &tree,
                            &mut self.app.collapsed_tree_groups,
                        ) {
                            self.app.run_tree_command(command);
                        }
                    });
            }
            "Properties" => {
                ui.label(ui_text::tr!("gui.no_selection"));
            }
            "Log" => {
                // Issue #53: the application's own log lines (what it writes to stderr), newest
                // at the bottom.
                // Issue #125: sized by the line count; only the rows on screen are copied.
                let line_count = crate::logging::recent_line_count();
                if line_count == 0 {
                    ui.label(ui_text::tr!("gui.orion_log_output_appears_here"));
                } else {
                    let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .stick_to_bottom(true)
                        .show_rows(ui, row_height, line_count, |ui, rows| {
                            for line in crate::logging::recent_lines_in(rows) {
                                ui.monospace(line);
                            }
                        });
                }
            }
            _ => {}
        }
    }
}

/// What the next-step bar shows.
struct NextStep {
    message: String,
    /// The tab to open and the button's label.
    button: Option<(usize, String)>,
}

impl OrionApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        instance_guard: single_instance::InstanceGuard,
        state_file: Option<StateFile>,
    ) -> Self {
        let mode = Mode::follow_system();
        cc.egui_ctx.set_visuals(crate::theme_file::visuals(mode));
        theme::apply_style(&cc.egui_ctx);

        Self::from_state_file(
            state_file,
            mode,
            detect_reduced_motion(),
            Some(instance_guard),
        )
    }

    /// Everything `new` does with the state file: reads the state the previous run saved
    /// (TOR-01-vMMxqON, TOR-08-9pSr1Ek), builds the app from it, and saves every later change
    /// back to the same file. `None`: nothing is restored or saved.
    fn from_state_file(
        file: Option<StateFile>,
        mode: Mode,
        reduced_motion: bool,
        instance_guard: Option<single_instance::InstanceGuard>,
    ) -> Self {
        let persisted: PersistedState = file.as_ref().and_then(|f| f.load()).unwrap_or_default();
        // UIX-07: the tour shows on the first start only, and only for a real launch (one that
        // keeps a state file, which is where "has been shown" is kept).
        let first_start = file.is_some() && !persisted.tour_done;
        let mut app = Self::from_persisted(persisted, mode, reduced_motion, instance_guard);
        if first_start {
            app.tour.start();
        }
        app.keymap_path = file
            .as_ref()
            .and_then(|f| f.path().parent())
            .map(|dir| dir.join(crate::keymap::SHORTCUTS_FILE_NAME));
        app.reload_keymap();
        app.native_menu.set_accelerators(&app.keymap);
        app.settings_path = file
            .as_ref()
            .and_then(|f| f.path().parent())
            .map(|dir| dir.join(crate::app_settings::SETTINGS_FILE_NAME));
        app.load_settings_file();
        if let Some(dir) = file.as_ref().and_then(|f| f.path().parent()) {
            app.update.target.app_dir = Some(dir.to_path_buf());
            app.crash_prompt.check(dir);
        }
        app.theme_path = app
            .settings_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|dir| dir.join(crate::theme_file::THEME_FILE_NAME));
        app.load_theme_file();
        app.state_saver = file.and_then(|f| match StateSaver::new(f) {
            Ok(saver) => Some(saver),
            Err(err) => {
                tracing::warn!("could not start the state saver ({err}); state will not be saved");
                None
            }
        });
        app
    }

    /// TOR-01-vMMxqON / TOR-08-9pSr1Ek: queues the state for saving whenever it changes — the
    /// project just opened, the window just moved — so a crash a moment later still leaves it
    /// recorded. The write itself happens off the UI thread.
    fn save_state_if_changed(&mut self) {
        let state = self.persisted_state();
        if self.last_saved_state.as_ref() == Some(&state) {
            return;
        }
        if let Some(saver) = &self.state_saver {
            match serde_json::to_vec_pretty(&state) {
                Ok(bytes) => {
                    #[cfg(test)]
                    {
                        self.saves_queued += 1;
                    }
                    saver.save(bytes)
                }
                Err(err) => tracing::warn!("could not encode the app state ({err})"),
            }
        }
        self.last_saved_state = Some(state);
    }

    /// Builds the app exactly as a launch does from the state the previous run persisted —
    /// what `new` calls, and what relaunch tests construct directly.
    ///
    /// TOR-08-9pSr1Ek: if the last project's lock file is still present, the previous run never
    /// reached a clean `on_exit` (force-kill, crash, power cut), so the "Recover Project?"
    /// dialog opens and nothing is loaded or saved until the user chooses. TOR-08-YN7t1Kz:
    /// otherwise the last project is loaded and its lock re-taken — restoring only its name
    /// without loading it would let the first edit overwrite the file with an empty project.
    fn from_persisted(
        persisted: PersistedState,
        mode: Mode,
        reduced_motion: bool,
        instance_guard: Option<single_instance::InstanceGuard>,
    ) -> Self {
        let mut dock_state = restored_layout(persisted.layout.as_ref());
        layouts::place_floating(&mut dock_state, &persisted.floating_panels);
        let mut last_saved = persisted.clone();
        last_saved.layout = layout_to_json(&dock_state);
        let geometry = GeometryWorkspace::default();
        let mesh = MeshWorkspace::default();
        let case_setup = CaseSetupWizard::default();
        let run_monitoring = RunMonitoring::default();
        let last_snapshot = ProjectState::capture(Screens {
            geometry: &geometry,
            mesh: &mesh,
            case_setup: &case_setup,
            run: &run_monitoring,
        });
        let writer = BackgroundWriter::new()
            .expect("could not start the project writer thread (the OS refused a new thread)");
        let (menu_event_sender, menu_events) = std::sync::mpsc::channel();

        let mut app = Self {
            mode,
            active_tab: persisted.active_tab.min(WORKFLOW_TABS.len() - 1),
            geometry,
            mesh,
            case_setup,
            run_monitoring,
            post_processing: PostProcessing::default(),
            history_trust: HistoryTrust::default(),
            history_trust_opened: false,
            previous_tab: None,
            viewport: MeshViewport::new(),
            mesh_pick_key: None,
            mesh_pick_job: None,
            mesh_pick_armed: None,
            mesh_pick_note: None,
            mesh_query: None,
            mesh_statistics: Default::default(),
            post_viewport: MeshViewport::new(),
            mesh_view_key: None,
            live_view: Default::default(),
            show_about: false,
            about_focused: false,
            undo: project_store::undo::UndoStack::new(),
            last_snapshot,
            last_fingerprint: 0,
            reduced_motion,
            first_frame_logged: false,
            last_frame_cost: std::time::Duration::ZERO,
            open_project_dir: None,
            project_lock: None,
            wake_ctx: None,
            open_project_name: None,
            pending_recovery: None,
            last_autosave: Instant::now(),
            recovery_generation: project_store::autosave::Generation::A,
            writer,
            recovery_banner: None,
            project_banner: None,
            low_disk_warned: false,
            pending_state_edits: Default::default(),
            pending_state_before: None,
            pending_state_after: None,
            snapshotter: None,
            history_job: None,
            cad_link_save: None,
            project_open: None,
            snapshot_stats: None,
            last_state_edit_at: None,
            interaction_active: false,
            deferred_save: None,
            history_hold: false,
            history_behind: false,
            history_hold_reason: String::new(),
            marker_from_earlier_session: false,
            unrecorded_history: Vec::new(),
            recent_projects: RecentProjects::default(),
            unrecorded_collapsed: false,
            unrecorded_confirm_open: false,
            setup_guide: Default::default(),
            unrecorded_confirm_needs_focus: false,
            unrecorded_confirm_focus: crate::widgets::modal::ModalFocus::default(),
            unrecorded_confirm_return: None,
            focus_active_tab: false,
            force_switch: false,
            banner_action: None,
            switch_confirm: None,
            switch_confirm_needs_focus: false,
            switch_confirm_focus: crate::widgets::modal::ModalFocus::default(),
            close_confirm_open: false,
            close_confirm_needs_focus: false,
            close_confirm_focus: crate::widgets::modal::ModalFocus::default(),
            close_after_stop: false,
            close_leave_running: false,
            close_after_study_cancel: false,
            saved_fingerprint: None,
            autosaved_fingerprint: None,
            unsaved_confirm: None,
            unsaved_confirm_needs_focus: false,
            unsaved_confirm_focus: crate::widgets::modal::ModalFocus::default(),
            close_unsaved_resolved: false,
            discard_on_leave: false,
            save_as_dialog: Box::new(save_as_dialog),
            save_as_job: None,
            study_run: None,
            study_results: Default::default(),
            droplets: Default::default(),
            pipe_flow: Default::default(),
            adv_templates: Default::default(),
            design_tools: Default::default(),
            template_note: None,
            switch_confirm_banner: None,
            refocus_project_banner: false,
            undo_refusal: None,
            case_files_as_written: None,
            case_activity: None,
            _instance_guard: instance_guard,
            native_menu: build_native_menu(),
            native_menu_attached: false,
            menu_events,
            menu_event_sender,
            last_title: String::new(),
            dock_state,
            named_layouts: persisted.named_layouts.clone(),
            collapsed_tree_groups: persisted.collapsed_tree_groups.iter().cloned().collect(),
            pending_panel_action: None,
            floating_panels: persisted.floating_panels.clone(),
            group_states: std::sync::Arc::new(std::sync::Mutex::new(
                persisted.group_states.clone(),
            )),
            compact_toolbar: persisted.compact_toolbar,
            palette: Default::default(),
            layouts_window: layouts::LayoutsWindow::default(),
            help_window: crate::help_page::HelpWindow::default(),
            tour: crate::tour::Tour::default(),
            window: persisted.window,
            hwnd: None,
            pending_restore: None,
            state_saver: None,
            last_saved_state: Some(last_saved),
            #[cfg(test)]
            saves_queued: 0,
            solver_backend: Box::new(|installation| {
                Box::new(wsl2_bridge::Wsl2Bridge::for_installation(installation))
            }),
            notifier: crate::run_notification::default_notifier(),
            mesh_backend: Box::new(|installation| {
                Box::new(wsl2_bridge::Wsl2Bridge::for_installation(installation))
            }),
            pipeline: None,
            needs_mesh_hint: None,
            template_load: None,
            openfoam: OpenFoamSettings::new(
                default_installation_probe(),
                persisted.openfoam.clone(),
            ),
            general: GeneralSettingsScreen::new(persisted.general),
            keymap: Default::default(),
            keymap_path: None,
            keymap_problems: Vec::new(),
            shortcuts: Default::default(),
            settings: Default::default(),
            settings_path: None,
            settings_problems: Vec::new(),
            all_settings: Default::default(),
            update: Default::default(),
            crash_prompt: Default::default(),
            theme_screen: Default::default(),
            theme_path: None,
            theme_problems: Vec::new(),
            theme_import_dialog: Box::new(|name| theme_file_dialog(name, false)),
            theme_export_dialog: Box::new(|name| theme_file_dialog(name, true)),
            // The system theme as of startup is the `mode` this is built with (`new` reads
            // Windows); eframe's reports replace it (`note_system_theme`).
            system_seen: mode,
            applied_mode: None,
            project_cores: crate::widgets::core_count::CoreCountField::detect(),
            log_opener: Box::new(open_in_notepad),
            clock_offset: std::time::Duration::ZERO,
            post_processing_entered: false,
            report_save_dialog: Box::new(save_report_dialog),
            study_csv_dialog: Box::new(save_cases_csv_dialog),
            study_csv_open_dialog: Box::new(open_study_csv_dialog),
            vv_report_dialog: Box::new(save_vv_report_dialog),
            line_csv_dialog: Box::new(save_line_csv_dialog),
            vtk_save_dialog: Box::new(save_vtk_dialog),
            cgns_save_dialog: Box::new(save_cgns_dialog),
            mesh_export_dialog: Box::new(save_mesh_dialog),
            mesh_export_rx: None,
            case_import_dialog: Box::new(import_case_dialog),
            case_import_rx: None,
            case_import_report: None,
            example_picker: None,
            opening_example: false,
            body_scroll_key: None,
            case_import_report_needs_focus: false,
            image_save_dialog: Box::new(save_image_dialog),
            cell_csv_dialog: Box::new(save_cell_values_csv_dialog),
            compare_dialog: Box::new(|_| {
                rfd::FileDialog::new()
                    .set_title(ui_text::tr!("gui.compare_with_another_run_case_folder"))
                    .pick_folder()
            }),
            animation_dialog: Box::new(|_| {
                rfd::FileDialog::new()
                    .set_title(ui_text::tr!("gui.animation_frames_choose_or_create_a"))
                    .pick_folder()
            }),
            setup_file_save_dialog: Box::new(|name| setup_file_dialog(name, true)),
            setup_file_open_dialog: Box::new(|name| setup_file_dialog(name, false)),
            chemistry_dialog: Box::new(|title| rfd::FileDialog::new().set_title(title).pick_file()),
            chemkin_load: None,
            design_point_dialog: Box::new(|name| {
                rfd::FileDialog::new()
                    .add_filter(ui_text::tr!("gui.design_point_json"), &["json"])
                    .set_file_name(name)
                    .set_title(ui_text::tr!("gui.import_design_point"))
                    .pick_file()
            }),
            marking: Default::default(),
            notes_panel: Default::default(),
            compare_panel: Default::default(),
            comments_panel: Default::default(),
            versions: Default::default(),
            case_export_dialog: Box::new(export_case_dialog),
            export_note: None,
            access_dir: None,
            run_queue: Default::default(),
            queue_recorded: Default::default(),
            queue_folder_dialog: Box::new(|| {
                rfd::FileDialog::new()
                    .set_title(ui_text::tr!("gui.choose_a_case_folder_to_queue"))
                    .pick_folder()
            }),
            map_source_dialog: Box::new(|| {
                rfd::FileDialog::new()
                    .set_title(ui_text::tr!("gui.choose_the_previous_case_to_map"))
                    .pick_folder()
            }),
            queue_backend: std::sync::Arc::new(|installation| {
                Box::new(wsl2_bridge::Wsl2Bridge::for_installation(installation))
            }),
            new_project_state: ProjectState::default(),
        };
        // TOR-04-RGQuJRC: the project core count defaults to this machine's physical cores − 1.
        app.set_detected_physical_cores(crate::widgets::core_count::detected_physical_cores());
        app.new_project_state = app.current_project_state();
        app.last_fingerprint = app.fingerprint();
        app.recent_projects = persisted.recent_projects.clone();
        app.tour.done = persisted.tour_done;
        app.run_monitoring.hidden_residuals = persisted.hidden_residuals.iter().cloned().collect();
        app.run_monitoring.saved_layouts = persisted.monitor_layouts.clone();

        if let (Some(dir), Some(name)) = (&persisted.last_project_dir, &persisted.last_project_name)
        {
            if crate::project::name_problem(name).is_none() {
                match migrate_legacy_project(dir, name) {
                    Err(banner) => app.project_banner = Some(banner),
                    Ok(()) => match project_store::lock::was_unclean_shutdown(&project_file_path(
                        dir, name,
                    )) {
                        Ok(true) => {
                            tracing::warn!("unclean shutdown detected; offering recovery");
                            app.pending_recovery = Some((dir.clone(), name.clone()));
                            app.geometry.recover_dialog_open = true;
                            app.geometry.recover_needs_initial_focus = true;
                        }
                        Ok(false) => {
                            if let Err(banner) = app.open_project_at(dir, name) {
                                app.project_banner = Some(banner);
                            }
                        }
                        // Issue #149: a lock that cannot be examined is not "free": the project is
                        // not opened on a guess.
                        Err(e) => app.project_banner = Some(lock_unreadable_banner(name, &e)),
                    },
                }
            }
        }
        app.carry_unrecorded_history(&persisted.unrecorded_history);
        app.pending_restore = Some(persisted);
        app
    }

    /// Issue #149 review: edits an earlier session saved in a project but could neither add to its
    /// change history nor record in a marker file. They are carried — written back to the state
    /// file with everything else — and shown on a strip until the user has seen them, so opening
    /// or recovering a project (which have banners of their own) never loses them.
    fn carry_unrecorded_history(&mut self, unrecorded: &[UnrecordedHistory]) {
        for u in unrecorded {
            tracing::warn!(
                "'{}' was saved with edits missing from its change history: {}",
                u.project_name,
                u.edits.join("; ")
            );
        }
        self.unrecorded_history = unrecorded
            .iter()
            .cloned()
            .map(|mut u| {
                u.earlier_session = true;
                u
            })
            .collect();
    }

    /// The state `save()` persists. TOR-08-9pSr1Ek: while the Recover Project? prompt is
    /// waiting, the project awaiting recovery is recorded as the last project — so a second crash
    /// before the user answers still leaves it to recover.
    fn persisted_state(&self) -> PersistedState {
        let (last_project_dir, last_project_name) = match &self.pending_recovery {
            Some((dir, name)) => (Some(dir.clone()), Some(name.clone())),
            None => (
                self.open_project_dir.clone(),
                self.open_project_name.clone(),
            ),
        };
        PersistedState {
            window: self.window,
            active_tab: self.active_tab,
            last_project_dir,
            last_project_name,
            openfoam: self.openfoam.choice.clone(),
            layout: layout_to_json(&self.dock_state),
            general: self.general.saved,
            unrecorded_history: self.unrecorded_history.clone(),
            recent_projects: self.recent_projects.clone(),
            hidden_residuals: self
                .run_monitoring
                .hidden_residuals
                .iter()
                .cloned()
                .collect(),
            monitor_layouts: self.run_monitoring.saved_layouts.clone(),
            named_layouts: self.named_layouts.clone(),
            collapsed_tree_groups: self.collapsed_tree_groups.iter().cloned().collect(),
            floating_panels: self.floating_panels.clone(),
            group_states: self
                .group_states
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default(),
            compact_toolbar: self.compact_toolbar,
            tour_done: self.tour.done,
        }
    }

    /// TOR-01-vMMxqON: on the first frame with a real window, restores the saved placement
    /// (normal rectangle clamped onto a visible display, then maximized if it was), and from
    /// then on records the window's live placement every frame. Nothing is recorded before
    /// the restore, so the default creation rectangle can never overwrite the saved one.
    fn sync_window_placement(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        if let Some(persisted) = self.pending_restore.take() {
            if let Some(placement) = persisted.window {
                // Never below the layout floor (UX Baseline): the same minimum the window has.
                if !window_placement::apply(hwnd, placement, MIN_WINDOW_SIZE) {
                    tracing::warn!("could not restore the window's last size and position");
                }
            }
        }
        if let Some(placement) = window_placement::read(hwnd) {
            self.window = Some(placement);
        }
    }

    /// Attaches the native menu bar to the real window HWND once it exists, and from then on
    /// routes its clicks through `MenuRouter` (issue #50). `eframe`/`winit` only exposes the
    /// handle after the window is created, so this runs on the first frame rather than in
    /// `new()` — and no menu click is possible before it.
    #[cfg(windows)]
    fn attach_native_menu_if_needed(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.native_menu_attached {
            return;
        }
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = frame.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                let hwnd: isize = win32.hwnd.into();
                let _ = self.native_menu.menu.init_for_hwnd(hwnd);
                self.native_menu_attached = true;
                self.hwnd = Some(hwnd);
                // Issue #70 / TOR-01-4yTl4vG: the menu bar just took its height out of the client
                // area — restore the 1024 x 768 minimum, and enforce it (menu bar included) on
                // every user resize from now on.
                crate::window_min_size::enforce_min_client(hwnd, MIN_WINDOW_SIZE);
                crate::window_min_size::grow_to_min_client(hwnd, MIN_WINDOW_SIZE);
                // Issue #66: taskbar Close / Alt+F4 / any WM_CLOSE works while minimized.
                crate::window_close::restore_minimized_on_close(hwnd);
                // REL-06: Windows ending the session writes a recovery copy first.
                let session_ctx = ctx.clone();
                crate::session_end::set_wake(Box::new(move || session_ctx.request_repaint()));
                crate::session_end::watch(hwnd);
                let router = self.menu_router(ctx, Box::new(move || post_close_message(hwnd)));
                muda::MenuEvent::set_event_handler(Some(move |event| router.route(event)));
                self.wake_on_write_failure(ctx);
            }
        }
    }

    #[cfg(not(windows))]
    fn attach_native_menu_if_needed(&mut self, ctx: &egui::Context, _frame: &eframe::Frame) {
        if !self.native_menu_attached {
            self.native_menu_attached = true;
            self.wake_on_write_failure(ctx);
        }
    }

    /// A failed project save or autosave wakes the UI at once, so its banner
    /// (`report_write_failures`) shows without waiting for other input — an idle window no
    /// longer repaints on its own (issue #50).
    fn wake_on_write_failure(&mut self, ctx: &egui::Context) {
        // Issue #149: also kept, so a change-history write that fails on the UI thread (where the
        // project save then waits for it) wakes an idle window the same way.
        self.wake_ctx = Some(ctx.clone());
        let ctx = ctx.clone();
        self.writer.on_failure(move || ctx.request_repaint());
    }

    /// The router for this app's native menu: queues clicks for `ui_frame` and wakes `ctx`;
    /// Quit runs `close_window`.
    #[cfg_attr(not(windows), allow(dead_code))] // Read only by the Windows menu wiring.
    fn menu_router(
        &self,
        ctx: &egui::Context,
        close_window: Box<dyn Fn() + Send + Sync>,
    ) -> MenuRouter {
        let ctx = ctx.clone();
        MenuRouter {
            quit_id: self.native_menu.quit_id.clone(),
            events: self.menu_event_sender.clone(),
            wake: Box::new(move || ctx.request_repaint()),
            close_window,
        }
    }

    fn screens(&self) -> Screens<'_> {
        Screens {
            geometry: &self.geometry,
            mesh: &self.mesh,
            case_setup: &self.case_setup,
            run: &self.run_monitoring,
        }
    }

    fn apply_state(&mut self, state: &ProjectState) {
        state.apply(ScreensMut {
            geometry: &mut self.geometry,
            mesh: &mut self.mesh,
            case_setup: &mut self.case_setup,
            run: &mut self.run_monitoring,
        });
        // One project core count: the restored value is the one both screens and the project show.
        self.project_cores = self.mesh.cores.clone();
        self.run_monitoring.cores = self.mesh.cores.clone();
    }

    /// TOR-08-DCa18VD: the live state every screen currently shows, as a single comparable,
    /// restorable snapshot.
    fn current_project_state(&self) -> ProjectState {
        let mut state = ProjectState::capture(self.screens());
        // TOR-02-beIdTso / TOR-04-RGQuJRC: there is one project core count. An edit to either
        // screen's field reaches the other only at the next frame's `sync_project_core_count`,
        // so a snapshot taken in between (autosave, undo, save) resolves it the same way here
        // rather than recording two different counts.
        let shared = self.shared_core_count();
        state.mesh.num_cores = shared;
        state.run.num_cores = shared;
        state
    }

    /// The value `sync_project_core_count` will give both screens: whichever screen's field
    /// differs from the project count is the one the user just changed.
    fn shared_core_count(&self) -> Option<u32> {
        if self.mesh.cores != self.project_cores {
            self.mesh.cores.value
        } else if self.run_monitoring.cores != self.project_cores {
            self.run_monitoring.cores.value
        } else {
            self.project_cores.value
        }
    }

    fn fingerprint(&self) -> u64 {
        crate::project_state::fingerprint(self.screens())
    }

    /// TOR-08-YN7t1Kz: the project state plus its change history and run history, as the
    /// open project's own files hold them.
    #[cfg(test)]
    fn full_project_state(&self) -> crate::project_state::FullProjectState {
        let change_history = match (&self.open_project_dir, &self.open_project_name) {
            (Some(dir), Some(name)) => change_history::ChangeLog::load(dir, name)
                .map(|log| log.entries().to_vec())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        crate::project_state::FullProjectState {
            state: self.current_project_state(),
            change_history,
            run_history: self.run_monitoring.history.clone(),
        }
    }

    /// Re-baselines edit detection on the current state — after a change that must not itself
    /// count as an edit (undo/redo, project load, recovery).
    fn resync_snapshot(&mut self) {
        self.last_snapshot = self.current_project_state();
        self.last_fingerprint = self.fingerprint();
    }

    /// Generic edit-detection: runs `render`, then — if the state's fingerprint changed since
    /// the last detected edit — pushes the *pre*-edit snapshot onto the undo stack and saves
    /// the new state. This covers every mutating action on every screen (patch naming,
    /// domain/refinement edits, a completed mesh run, an override, a case-setup field, …) with
    /// no per-action special-casing, since every one of them is reflected in `ProjectState`.
    /// A frame with no edit costs one fingerprint, never a clone of the project.
    fn with_undo_snapshot(&mut self, render: impl FnOnce(&mut Self)) {
        render(self);
        self.sync_project_core_count();
        let fingerprint = self.fingerprint();
        if fingerprint == self.last_fingerprint {
            return;
        }
        let after = self.current_project_state();
        let before = std::mem::replace(&mut self.last_snapshot, after.clone());
        self.last_fingerprint = fingerprint;
        // Issue #49 / TOR-06-euXu5ZG: the edit's fields, old and new, for the change history.
        self.record_state_edits(&before, &after);
        self.undo.push(before);
        // BAS-02: a new edit after "Discard" is not part of what the user agreed to lose.
        self.discard_on_leave = false;
        // BAS-02 / TOR-08-YN7t1Kz: an edit is not saved — it stays unsaved (the title bar shows
        // the marker) until File > Save. Its change-history entry is written now; while a drag
        // or a typed value is still going on, it waits for the edit to end (one entry per edit,
        // issue #49 review). A failed write is reported by the next frame's flush, not mid-edit.
        if !(self.interaction_active && !self.pending_state_edits.is_empty()) {
            self.last_state_edit_at = None;
            let _ = self.append_pending_state_history(false);
        }
    }

    /// BAS-02: the open project has edits that are not in its project file.
    fn has_unsaved_changes(&self) -> bool {
        self.open_project_name.is_some()
            && self.pending_recovery.is_none()
            && self.saved_fingerprint != Some(self.last_fingerprint)
    }

    /// The Project menu in the top bar: the commands that start, open and save a project, the
    /// same ones the command palette and the native menu run.
    fn project_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use crate::command_palette::CommandId as C;
        let items = [
            (
                ui_text::tr!("gui.new_project"),
                C::NewProject,
                ui_text::tr!("gui.start_a_new_project_empty_or"),
            ),
            (
                ui_text::tr!("gui.open_project"),
                C::OpenProject,
                ui_text::tr!("gui.choose_a_saved_project_and_open"),
            ),
            (
                ui_text::tr!("gui.open_example_menu"),
                C::OpenExample,
                ui_text::tr!("gui.copy_an_example_case_and_open_it"),
            ),
            (
                ui_text::tr!("gui.save_menu_text"),
                C::Save,
                ui_text::tr!("gui.write_the_project_to_its_folder"),
            ),
            (
                ui_text::tr!("gui.save_as"),
                C::SaveAs,
                ui_text::tr!("gui.copy_the_project_to_another_folder"),
            ),
            (
                ui_text::tr!("gui.import_geometry"),
                C::ImportGeometry,
                ui_text::tr!("gui.read_a_geometry_file_into_the"),
            ),
            (
                ui_text::tr!("gui.export_case"),
                C::ExportCase,
                ui_text::tr!("gui.copy_the_openfoam_case_to_a"),
            ),
        ];
        let mut chosen = None;
        let menu = ui.menu_button(ui_text::tr!("gui.project"), |ui| {
            for (label, id, hint) in items {
                let why = self.palette_unavailable(id);
                let shortcut = self
                    .keymap
                    .display_of(crate::keymap::Bound::Command(id))
                    .unwrap_or_default();
                let add = |ui: &mut egui::Ui, mut button: egui::Button<'static>| {
                    if !shortcut.is_empty() {
                        button = button.shortcut_text(shortcut.clone());
                    }
                    crate::widgets::skippable::add_enabled_skippable(ui, why.is_none(), button)
                };
                let response = match tool_button::action_icon(label) {
                    Some(icon) => tool_button::with_icon(ui, icon, label, None, |ui, text| {
                        add(ui, egui::Button::new(text))
                    }),
                    None => add(ui, egui::Button::new(label)),
                };
                let response = match why {
                    Some(why) => response.on_disabled_hover_text(why),
                    None => response.on_hover_text(hint),
                };
                if response.clicked() {
                    chosen = Some(id);
                    ui.close_menu();
                }
            }
        });
        menu.response
            .on_hover_text(ui_text::tr!("gui.start_open_or_save_a_project"));
        if let Some(id) = chosen {
            self.run_palette_command(id, ctx);
        }
    }

    /// The next-step bar: one sentence on what to do now and, when another step is ready, the
    /// button that opens it.
    fn next_step(&self) -> NextStep {
        let mut step = self.next_step_buttons();
        // The sentence names the exact thing to do and why a locked step is locked
        // (`workflow_state::next_step`); a step with errors keeps its own warning.
        let has_errors = self.workflow_states().get(self.active_tab)
            == Some(&crate::workflow_state::StepState::HasErrors);
        if self.active_tab < 5 && !has_errors {
            step.message = self.next_step_text();
        }
        step
    }

    /// The tab the next-step button opens, and a generic sentence for it.
    fn next_step_buttons(&self) -> NextStep {
        use crate::workflow_state::StepState;
        const HINTS: [ui_text::Text; 5] = [
            ui_text::text!("gui.import_a_geometry_file_then_check"),
            ui_text::text!("gui.choose_the_mesh_resolution_and_generate"),
            ui_text::text!("gui.answer_the_physics_questions_and_write"),
            ui_text::text!("gui.start_the_run_and_watch_the"),
            ui_text::text!("gui.open_the_results_and_check_the"),
        ];
        let states = self.workflow_states();
        let tab = self.active_tab;
        if tab >= 5 {
            return NextStep {
                message: ui_text::tr!("gui.history_trust_keeps_every_change_run").into(),
                button: None,
            };
        }
        if states[tab] == StepState::Complete && tab + 1 < 5 && self.tab_enabled(tab + 1) {
            return NextStep {
                message: ui_text::tr!(
                    "gui.is_complete",
                    tab = WORKFLOW_TABS[tab],
                    tab2 = HINTS[tab + 1]
                ),
                button: Some((
                    tab + 1,
                    ui_text::tr!("gui.next", tab = WORKFLOW_TABS[tab + 1]),
                )),
            };
        }
        // A step never started behind a complete one was skipped on purpose (Geometry, when
        // a mesh was imported), so it is not the next thing to do.
        let first_open = (0..5).find(|i| {
            states[*i] != StepState::Complete
                && !(states[*i] == StepState::NotStarted
                    && states[*i + 1..].contains(&StepState::Complete))
        });
        if let Some(i) = first_open.filter(|i| *i != tab && self.tab_enabled(*i)) {
            return NextStep {
                message: ui_text::tr!("gui.next_2", i = HINTS[i]),
                button: Some((i, ui_text::tr!("gui.go_to", i = WORKFLOW_TABS[i]))),
            };
        }
        let message = if states[tab] == StepState::HasErrors {
            ui_text::tr!(
                "gui.has_errors_fix_them_before_you",
                tab = WORKFLOW_TABS[tab]
            )
        } else {
            HINTS[tab].to_string()
        };
        NextStep {
            message,
            button: None,
        }
    }

    /// UIX-12: what the status bar says now.
    /// UIX-02: the state of the five workflow steps, read off the screens.
    fn workflow_states(&self) -> [crate::workflow_state::StepState; 5] {
        use crate::workflow_state::Screen as S;
        let geometry = |s: ScreenState| match s {
            ScreenState::Loading => S::Loading,
            ScreenState::Empty => S::Empty,
            ScreenState::Error => S::Error,
            ScreenState::Populated => S::Populated,
        };
        type MeshState = crate::screens::mesh_workspace::ScreenState;
        let mesh = match self.mesh.state {
            MeshState::Loading => S::Loading,
            MeshState::Empty => S::Empty,
            MeshState::Error => S::Error,
            MeshState::Populated => S::Populated,
        };
        type PostState = crate::screens::post_processing::ScreenState;
        let results = match self.post_processing.state {
            // Results still loaded from the project open before this one are not this
            // project's (the screen catches up when its tab is next shown).
            _ if self.post_processing.case_dir != self.mesh.case_dir => S::Empty,
            PostState::Loading => S::Loading,
            PostState::Empty => S::Empty,
            PostState::Error => S::Error,
            PostState::Populated => S::Populated,
        };
        let setup = match self.case_setup.state {
            crate::screens::case_setup_wizard::ScreenState::Empty => S::Empty,
            crate::screens::case_setup_wizard::ScreenState::Error => S::Error,
            crate::screens::case_setup_wizard::ScreenState::Populated => S::Populated,
        };
        crate::workflow_state::step_states(&crate::workflow_state::Inputs {
            geometry: geometry(self.geometry.state),
            geometry_open_edges: self.geometry.imported_mesh.is_some()
                && self.geometry.watertight_loop_count > 0
                && self.geometry.pending_repair.is_none(),
            mesh,
            mesh_failed: self
                .mesh
                .last_outcome
                .as_ref()
                .is_some_and(|o| o.stage_failed.is_some()),
            mesh_made: self.mesh.last_outcome.is_some(),
            setup,
            setup_solved: self.case_setup.solved,
            run: self.run_monitoring.shown_run_status(),
            results,
        })
    }

    /// The line "Next: ..." under the workflow bar.
    fn next_step_text(&self) -> String {
        type MeshState = crate::screens::mesh_workspace::ScreenState;
        crate::workflow_state::next_step(&crate::workflow_state::NextInputs {
            project_open: self.open_project_name.is_some(),
            geometry_imported: self.geometry.imported_mesh.is_some(),
            geometry_open_edges: self.geometry.imported_mesh.is_some()
                && self.geometry.watertight_loop_count > 0
                && self.geometry.pending_repair.is_none(),
            patches_named: self.geometry.patches.patches.len(),
            mesh_running: self.mesh.state == MeshState::Loading,
            mesh_made: self.mesh.last_outcome.is_some(),
            mesh_failed: self
                .mesh
                .last_outcome
                .as_ref()
                .is_some_and(|o| o.stage_failed.is_some()),
            setup_unlocked: self.mesh.case_setup_unlocked(),
            setup_started: self.case_setup.state
                != crate::screens::case_setup_wizard::ScreenState::Empty,
            setup_solved: self.case_setup.solved,
            run: self.run_monitoring.shown_run_status(),
            results_shown: self.post_processing.state
                == crate::screens::post_processing::ScreenState::Populated,
        })
    }

    fn status_items(&self) -> crate::status_bar::StatusItems {
        use crate::status_bar as sb;
        let length_unit = self.geometry.length_units().map(|u| u.to_string());
        sb::StatusItems {
            solver: sb::solver_text(
                self.run_monitoring.shown_run_status(),
                self.run_monitoring.shown_latest_iteration(),
            ),
            mesh: sb::mesh_text(self.mesh.last_outcome.as_ref()),
            units: sb::units_text(self.case_setup.wizard.unit_system, length_unit.as_deref()),
            autosave: sb::autosave_text(
                self.open_project_name.is_some(),
                self.pending_recovery.is_some(),
                self.has_unsaved_changes(),
                self.autosaved_fingerprint == Some(self.last_fingerprint),
                self.general.saved.autosave_interval().as_secs(),
            ),
        }
    }

    /// BAS-02: the state on screen is what the project file now holds.
    /// The edit detection (`with_undo_snapshot`) catches up with the same state at the end of
    /// the frame, so a save made inside a screen's frame needs nothing more.
    fn mark_saved(&mut self) {
        self.sync_project_core_count();
        self.saved_fingerprint = Some(self.fingerprint());
        self.discard_on_leave = false;
    }

    /// BAS-01 / BAS-02: File > Save (Ctrl+S). Writes the change-history entries still queued,
    /// then the project state to the project file (atomically, TOR-08-4IgNFBl), and waits for
    /// the write so the unsaved marker only goes once the file holds the state. If the change
    /// history cannot be written, the project is saved anyway and what its history is missing
    /// is kept in a marker file beside it (issue #149) — an explicit Save never loses work to
    /// the history. With no project open, Save is Save As…. Returns whether the project file
    /// now holds the state on screen; a failure is shown on the project banner.
    fn save_project(&mut self) -> bool {
        if self.open_project_name.is_none() {
            self.start_save_as();
            return false;
        }
        if self.pending_recovery.is_some() || self.save_as_job.is_some() {
            return false;
        }
        self.sync_project_core_count();
        let state = self.current_project_state();
        match self.settle_queued_history() {
            Ok(()) if !self.history_hold => {
                // Anything the writer still holds from before — and any failure it already
                // reported — is shown for what it is and set apart, so only this save counts.
                self.writer.flush();
                let earlier = self.writer.drain_reports();
                self.show_write_reports(earlier);
                self.save_project_file(state);
                self.writer.flush();
                let reports = self.writer.drain_reports();
                let failed = reports
                    .iter()
                    .any(|r| r.target == WriteTarget::ProjectFile && r.error.is_some());
                self.show_write_reports(reports);
                if failed {
                    return false;
                }
            }
            result => {
                if let Err(e) = &result {
                    self.hold_project_save(e);
                }
                self.deferred_save = Some(state);
                let _ = self.save_project_anyway();
                if self.deferred_save.is_some() {
                    return false;
                }
            }
        }
        self.mark_saved();
        tracing::info!("project saved");
        true
    }

    /// Queues an atomic save of `state` to the open project's file on the background writer.
    /// A no-op with no project open (or while a recovery decision is pending).
    fn save_project_file(&mut self, state: ProjectState) {
        if self.pending_recovery.is_some() {
            return;
        }
        if let (Some(dir), Some(name)) = (&self.open_project_dir, &self.open_project_name) {
            // REL-07: every explicit save is also kept as a version (the last 5).
            self.writer.save_keeping_version(
                WriteTarget::ProjectFile,
                project_file_path(dir, name),
                state,
                (
                    dir.clone(),
                    name.clone(),
                    project_store::versions::VersionKind::Save,
                ),
            );
            self.versions.listed = None;
        }
    }

    /// BAS-03: one step back through the setup edits; `do_redo` steps forward again.
    fn do_undo(&mut self) {
        if self.history_job.is_some() {
            return;
        }
        self.sync_project_core_count();
        let current = self.current_project_state();
        if let Some(previous) = self.undo.undo(current) {
            if let Err(previous) = self.restore_step(previous, UndoDirection::Undo) {
                // Refused: put the stacks back exactly as they were (the current state returns
                // to the redo stack's top and comes back off it).
                let _ = self.undo.redo(*previous);
            }
        }
    }

    fn do_redo(&mut self) {
        if self.history_job.is_some() {
            return;
        }
        self.sync_project_core_count();
        let current = self.current_project_state();
        if let Some(next) = self.undo.redo(current) {
            if let Err(next) = self.restore_step(next, UndoDirection::Redo) {
                let _ = self.undo.undo(*next);
            }
        }
    }

    /// Issue #57 (TOR-08-DCa18VD, TOR-04-alxx3vv's "a validated case ready to solve"): restores
    /// an undo/redo state only when the case files on disk can match it. Otherwise it changes
    /// nothing, names the reason in the project banner, and hands `target` back (boxed: it is large).
    ///
    /// - The mesh: a state that describes a mesh run whose files have since been replaced (a
    ///   later re-mesh) is refused, because undo cannot bring back an earlier mesh.
    /// - The Case Setup files: when `target` says the case was written ("Write case") but the files
    ///   on disk differ (a re-mesh replaced controlDict, fvSchemes, and fvSolution with their
    ///   meshing versions), they are written again from `target`'s Case Setup values — exactly
    ///   what "Write case" writes — so Run starts a case that matches the screen.
    fn restore_step(
        &mut self,
        target: ProjectState,
        direction: UndoDirection,
    ) -> Result<(), Box<ProjectState>> {
        let setup_before = crate::case_files::setup_stamp(&self.mesh.case_dir);
        let before = self.current_project_state();
        match self.reconcile_case_files(target.clone(), direction) {
            Ok(target) => {
                // A refusal shown by an earlier step no longer holds once a step succeeds.
                if self.project_banner.is_some() && self.project_banner == self.undo_refusal {
                    self.project_banner = None;
                }
                self.undo_refusal = None;
                self.apply_state(&target);
                // Issue #57 review: the step changed what the screens say about the case, which
                // is not ORION writing its files; only a rewrite it just did is.
                if crate::case_files::setup_stamp(&self.mesh.case_dir) != setup_before {
                    self.case_files_as_written = Some(crate::case_files::SetupFileStamps::read(
                        &self.mesh.case_dir,
                    ));
                }
                self.case_activity = Some(self.case_activity_now());
                // An undone Case Setup value is still an edit to the case: recorded like any
                // other.
                self.case_setup.commit_edits();
                // Issue #49: so is an undone geometry, mesh-setting or core-count value; it is
                // written at once, as its own step, after anything made before it. Only a step
                // that was applied is recorded (a refused one changed nothing).
                self.flush_state_history();
                self.record_state_edits(&before, &target);
                self.flush_state_history();
                // BAS-02: an undone or redone step is an edit like any other: unsaved until Save.
                self.resync_snapshot();
                Ok(())
            }
            Err(banner) => {
                tracing::warn!("{}: refused — {}", direction.verb(), banner.problem);
                self.undo_refusal = Some(banner.clone());
                self.project_banner = Some(banner);
                Err(Box::new(target))
            }
        }
    }

    /// Issue #57: checks (and, for the Case Setup files, writes) the case directory so it
    /// matches `target`. Returns `target` with its stamps updated, or the refusal.
    fn reconcile_case_files(
        &self,
        mut target: ProjectState,
        direction: UndoDirection,
    ) -> Result<ProjectState, ErrorBanner> {
        let case_dir = self.mesh.case_dir.clone();
        let verb = direction.verb();
        let shortcut = self
            .keymap
            .display_of(crate::keymap::Bound::Command(direction.command()))
            .unwrap_or_else(|| direction.shortcut().to_string());
        let busy = if self.mesh.state == MeshScreenState::Loading {
            Some(ui_text::tr!("gui.meshing_is_running"))
        } else if self.run_monitoring.is_running() {
            Some(ui_text::tr!("gui.the_solver_is_running"))
        } else {
            None
        };
        let refuse_busy = |busy: &str| {
            ErrorBanner::new(
                ui_text::tr!(
                    "gui.cannot_while_this_step_depends_on",
                    verb = verb,
                    busy = busy
                ),
                ui_text::tr!("gui.wait_for_it_to_finish_or", shortcut = shortcut),
                ui_text::tr!("gui.dismiss"),
            )
        };
        // The mesh check reads constant/polyMesh: never while a mesher may be half-way through
        // writing it. A state from before the stamps were recorded (`disk_stamp: None`, a
        // project saved before issue #57) has no mesh to check, so the check is skipped.
        let checks_mesh = target.mesh.last_outcome.is_some() && target.mesh.disk_stamp.is_some();
        if checks_mesh && self.mesh.state == MeshScreenState::Loading {
            return Err(refuse_busy(ui_text::tr!("gui.meshing_is_running")));
        }
        if checks_mesh {
            if let Some(stamp) = target.mesh.disk_stamp {
                if crate::case_files::mesh_stamp(&case_dir) != stamp {
                    return Err(ErrorBanner::new(
                        ui_text::tr!("gui.cannot_the_mesh_on_disk_is", verb = verb),
                        ui_text::tr!("gui.to_use_other_mesh_settings_change"),
                        ui_text::tr!("gui.dismiss"),
                    ));
                }
            }
        }
        let needs_write = target.case_setup.solved
            && target.case_setup.written_stamp != Some(crate::case_files::setup_stamp(&case_dir));
        if !needs_write {
            return Ok(target);
        }
        if let Some(busy) = busy {
            return Err(refuse_busy(busy));
        }
        // Never overwrite a hand edit silently: a Case Setup file that differs from what
        // ORION last left on disk was changed by someone else, and stays as it is.
        let edited: Vec<&str> = match &self.case_files_as_written {
            Some(written) => written.changed_on_disk(&case_dir),
            None => crate::case_files::SETUP_FILES.to_vec(),
        };
        if !edited.is_empty() {
            return Err(ErrorBanner::new(
                ui_text::tr!(
                    "gui.cannot_this_step_needs_the_case",
                    verb = verb,
                    edited = edited.join(", "),
                    else_value = if edited.len() == 1 { "it" } else { "them" }
                ),
                ui_text::tr!("gui.to_keep_that_edit_leave_the"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
        // All-or-nothing: `write_case` writes the files one by one, so a failure part-way puts
        // every file back as it was.
        let backup = crate::case_files::SetupBackup::take(&case_dir);
        match case_writer::dict_writer::write_case(
            &case_dir,
            &target.case_setup.wizard,
            self.case_setup.length_unit,
        ) {
            Ok(()) => {
                tracing::info!("{verb}: Case Setup files written again to match the case");
                target.case_setup.written_stamp = Some(crate::case_files::setup_stamp(&case_dir));
                Ok(target)
            }
            Err(errors) => {
                let not_restored = backup.restore();
                let reason = errors
                    .into_iter()
                    .next()
                    .map(|e| e.message)
                    .unwrap_or_else(|| {
                        ui_text::tr!("gui.the_case_could_not_be_written").to_string()
                    });
                let restored = if not_restored.is_empty() {
                    ui_text::tr!("gui.every_file_was_put_back_as").to_string()
                } else {
                    tracing::error!(
                        "{verb}: {} file(s) could not be put back",
                        not_restored.len()
                    );
                    ui_text::tr!(
                        "gui.could_not_be_put_back_click",
                        not_restored = not_restored.len()
                    )
                };
                Err(ErrorBanner::new(
                    ui_text::tr!(
                        "gui.cannot_the_case_files_for_that",
                        verb = verb,
                        reason = reason,
                        restored = restored
                    ),
                    ui_text::tr!("gui.fix_the_problem_named_above_then", shortcut = shortcut),
                    ui_text::tr!("gui.dismiss"),
                ))
            }
        }
    }

    /// Issue #57 review: keeps `case_files_as_written` — the Case Setup files as ORION
    /// last left them — up to date. Whenever something ORION does may have written them
    /// (a project opened, a mesh run starting or ending, Solve, a History rebuild, a run
    /// starting or stopping, an undo/redo rewrite), they are read again; between those, a
    /// change on disk is someone else's.
    fn track_case_file_writes(&mut self) {
        let activity = self.case_activity_now();
        if self.case_activity.as_ref() != Some(&activity) {
            self.case_files_as_written = Some(crate::case_files::SetupFileStamps::read(
                &self.mesh.case_dir,
            ));
            self.case_activity = Some(activity);
        }
    }

    fn case_activity_now(&self) -> CaseActivity {
        CaseActivity {
            case_dir: self.mesh.case_dir.clone(),
            meshing: self.mesh.state == MeshScreenState::Loading,
            mesh_stamp: self.mesh.disk_stamp,
            written_stamp: self.case_setup.written_stamp,
            solved: self.case_setup.solved,
            running: self.run_monitoring.is_running(),
            run_state: format!("{:?}", self.run_monitoring.state),
        }
    }

    /// Issue #49 / TOR-06-euXu5ZG: queues the change-history entries for going from `before` to
    /// `after` (geometry, patches, domain, refinement boxes, material point, mesh settings, core
    /// count). Only an open project has a change history to record them in.
    fn record_state_edits(&mut self, before: &ProjectState, after: &ProjectState) {
        if self.open_project_dir.is_none() {
            return;
        }
        let entries = crate::state_history::changes(before, after, &change_history::now_rfc3339());
        if !entries.is_empty() {
            self.pending_state_edits.push(entries);
            // Epic czhzI0d: the snapshots of these edits are made from the case before the first
            // and after the latest. A new surface starts being stored now, off the UI thread, so
            // it is ready when the edit is written.
            if self.pending_state_before.is_none() {
                self.pending_state_before = Some(before.clone());
            }
            self.pending_state_after = Some(after.clone());
            if let Some(snapshotter) = self.snapshotter.as_mut() {
                if let Err(e) = snapshotter.is_ready(after) {
                    tracing::warn!("snapshot: the geometry could not be stored ahead of time: {e}");
                }
            }
            self.last_state_edit_at = Some(self.now());
        }
    }

    /// The fallback for an interaction that stays open without editing (a text field left
    /// focused, a button held): its queued edit is written after this long with no further edit.
    /// The normal end of an edit is the mouse release or the field losing focus.
    const STATE_EDIT_FALLBACK: std::time::Duration = std::time::Duration::from_secs(5);

    /// Whether an edit may still be going on: a mouse button is down (a drag) or a text field
    /// has focus (a value being typed). A focused `TextEdit` publishes where its caret is
    /// (`PlatformOutput::ime`) in the frame it is drawn; a focused button does not — it is not
    /// a value being typed — so `Context::wants_keyboard_input`, true for either, is not used.
    /// Read after the frame's widgets ran.
    fn interaction_in_progress(ctx: &egui::Context) -> bool {
        ctx.input(|i| i.pointer.any_down()) || ctx.output(|o| o.ime.is_some())
    }

    /// Writes the queued edits (and the saved state waiting for them) when the interaction that
    /// made them ends — the mouse released, the field no longer focused — so a slow drag or slow
    /// typing is one entry; after `STATE_EDIT_FALLBACK` otherwise. Keeps frames coming until
    /// then (an idle window does not repaint by itself).
    fn flush_settled_state_history(&mut self, ctx: &egui::Context) {
        let Some(at) = self.last_state_edit_at else {
            return;
        };
        let waited = self.now().saturating_duration_since(at);
        if !Self::interaction_in_progress(ctx) || waited >= Self::STATE_EDIT_FALLBACK {
            self.flush_state_history();
        } else {
            ctx.request_repaint_after(Self::STATE_EDIT_FALLBACK - waited);
        }
    }

    /// Issue #49: appends the queued edits to the change history (one all-or-nothing append),
    /// as `flush_case_history` does for Case Setup's: a failed write is shown with the next
    /// action, and the edits are written ahead of the next ones.
    fn flush_state_history(&mut self) {
        self.last_state_edit_at = None;
        let written = self.append_pending_state_history(true);
        // The state whose save waited for these entries goes to disk right after them, so a
        // crash never leaves the saved project ahead of its change history. Issue #149: if they
        // could not be written, the save keeps waiting — for the next flush (the next edit, or
        // the exit) — rather than going ahead of them.
        if written {
            if let Some(state) = self.deferred_save.take() {
                self.save_project_file(state);
            }
        }
    }

    /// Appends the queued state edits to the change history file (see `flush_state_history`).
    /// A failed write keeps the entries queued; `report` shows the banner now, otherwise the
    /// next frame's flush retries and shows it. Returns whether nothing is left waiting — the
    /// edits were written (or there were none).
    fn append_pending_state_history(&mut self, report: bool) -> bool {
        if self.pending_state_edits.is_empty() {
            self.clear_pending_state_snapshots();
            return true;
        }
        let original = self.pending_state_edits.take();
        let (Some(dir), Some(name)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
        ) else {
            return true;
        };
        // Epic czhzI0d: each entry gets the snapshot of the case right after it. A large surface
        // still being stored on its background thread holds the entry back (never the frame).
        let mut entries = original.clone();
        match self.assign_state_snapshots(&mut entries, &dir, &name, false) {
            Ok(true) => {}
            Ok(false) => {
                self.pending_state_edits.requeue(original);
                self.last_state_edit_at = Some(self.now());
                if let Some(ctx) = &self.wake_ctx {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
                return false;
            }
            Err(e) => {
                entries = original.clone();
                self.snapshots_not_kept(&e);
            }
        }
        match change_history::append_entries(&dir, &name, &entries) {
            Ok(()) => {
                tracing::info!("change history: {} edit(s) recorded", entries.len());
                self.clear_pending_state_snapshots();
                self.history_caught_up();
                true
            }
            Err(e) => {
                tracing::error!("change history: edits could not be recorded: {e}");
                self.hold_project_save(&e);
                if !report {
                    self.last_state_edit_at = Some(self.now());
                    // The save waits for this entry: nothing is queued on the writer thread to
                    // fail and wake an idle window, so the retry frame is asked for here.
                    if let Some(ctx) = &self.wake_ctx {
                        ctx.request_repaint();
                    }
                }
                // Without the snapshot data given above: they are made again on the retry.
                self.pending_state_edits.requeue(original);
                false
            }
        }
    }

    fn clear_pending_state_snapshots(&mut self) {
        self.pending_state_before = None;
        self.pending_state_after = None;
    }

    /// Epic czhzI0d (TOR-06-xNpQNiR): gives `entries` (the queued edits, about to be appended to
    /// the history of `dir`/`name`) their category and a snapshot of the case after each, numbered
    /// like the entry. `Ok(false)` while a large surface is still being stored (`wait` is false);
    /// with `wait` the call blocks for it. With no snapshotter the entries are left as they are.
    fn assign_state_snapshots(
        &mut self,
        entries: &mut [change_history::ChangeEntry],
        dir: &Path,
        name: &str,
        wait: bool,
    ) -> std::io::Result<bool> {
        let (Some(snapshotter), Some(before), Some(after)) = (
            self.snapshotter.as_mut(),
            self.pending_state_before.as_ref(),
            self.pending_state_after.as_ref(),
        ) else {
            return Ok(true);
        };
        if !wait && !(snapshotter.is_ready(before)? && snapshotter.is_ready(after)?) {
            return Ok(false);
        }
        // A history that cannot even be counted cannot be appended to either: that failure is
        // reported by the append, not as a snapshot problem.
        let Ok(lines) = change_history::history_line_count(dir, name) else {
            return Ok(true);
        };
        snapshotter.assign_project_edits(lines as u64 + 1, before, after, entries)?;
        Ok(true)
    }

    /// Epic czhzI0d: the snapshot of the case after each of `entries` (Case Setup's committed
    /// edits), numbered like the entries; see `assign_state_snapshots`.
    fn assign_case_snapshots(
        &mut self,
        entries: &mut [change_history::ChangeEntry],
        dir: &Path,
        name: &str,
    ) -> std::io::Result<()> {
        if self.snapshotter.is_none() || self.open_project_dir.is_none() {
            return Ok(());
        }
        let state = self.current_project_state();
        let Ok(lines) = change_history::history_line_count(dir, name) else {
            return Ok(());
        };
        match self.snapshotter.as_mut() {
            Some(snapshotter) => snapshotter.assign_current(lines as u64 + 1, &state, entries),
            None => Ok(()),
        }
    }

    /// Epic czhzI0d: lends the History & Trust screen the snapshot store and the project as it
    /// stands, for the entries its Case Setup suppress, restore and resolve record (they are
    /// applied by the screen, so their snapshot is taken there). Not while a roll-back runs.
    fn lend_legacy_snapshots(&mut self) {
        if self.history_job.is_some() || self.history_trust.legacy_snapshots.is_some() {
            return;
        }
        if let Some(snapshotter) = self.snapshotter.take() {
            let base = self.current_project_state();
            self.history_trust.legacy_snapshots =
                Some(crate::screens::history_trust::LegacySnapshots { snapshotter, base });
        }
    }

    fn take_back_legacy_snapshots(&mut self) {
        if let Some(lent) = self.history_trust.legacy_snapshots.take() {
            self.snapshotter = Some(lent.snapshotter);
        }
    }

    /// Epic czhzI0d: snapshots could not be kept for edits being recorded; the edits are recorded
    /// without them, and cannot be rolled back to or suppressed.
    fn snapshots_not_kept(&mut self, error: &std::io::Error) {
        tracing::error!("snapshots could not be kept: {error}");
        self.project_banner = Some(ErrorBanner::new(
            ui_text::tr!("gui.the_change_history_was_written_but", error = error),
            ui_text::tr!("gui.check_the_project_folder_is_writable"),
            ui_text::tr!("gui.dismiss"),
        ));
    }

    /// Issue #149: the change history cannot be written, so the project save waits for it (the
    /// saved project is never ahead of its history). The window shows a strip, drawn from this
    /// flag and not from the banner slot (which any other message can overwrite), until the
    /// history catches up or the user saves anyway; recovery copies keep being written meanwhile.
    fn hold_project_save(&mut self, error: &std::io::Error) {
        self.history_hold = true;
        self.history_hold_reason = error.to_string();
    }

    /// Issue #149: the change history was written: lifts the hold, and — when the project had
    /// been saved ahead of it — settles the marker once nothing is left unwritten: removed when
    /// this session's edits were all it held, applied first when it also holds edits of an
    /// earlier session that could not be added when the project was opened.
    fn history_caught_up(&mut self) {
        self.history_hold = false;
        if !self.history_behind || !self.unwritten_history().is_empty() {
            return;
        }
        let (Some(dir), Some(name)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
        ) else {
            return;
        };
        let settled = if self.marker_from_earlier_session {
            change_history::reconcile_behind_marker(&dir, &name).map(|_| ())
        } else {
            change_history::clear_behind_marker(&dir, &name)
        };
        match settled {
            Ok(()) => {
                self.history_behind = false;
                self.marker_from_earlier_session = false;
                // Only what this run recorded: an earlier session's list is the user's to
                // acknowledge.
                self.unrecorded_history.retain(|u| {
                    u.earlier_session || !(u.project_dir == dir && u.project_name == name)
                });
            }
            Err(e) => tracing::warn!("history marker could not be settled: {e}"),
        }
    }

    /// Every change-history entry queued for the open project and not yet written, without
    /// taking them.
    fn unwritten_history(&mut self) -> Vec<change_history::ChangeEntry> {
        let mut entries = self.pending_state_edits.take();
        self.pending_state_edits.requeue(entries.clone());
        let case = self.case_setup.take_all_history();
        self.case_setup.requeue_pending_history(case.clone());
        entries.extend(case);
        entries
    }

    /// Issue #149: saves the project although its change history could not be written, so work
    /// is never lost to a history that cannot be. What the history is missing is added to a
    /// marker file beside the project (read, applied and removed the next time it is opened, or
    /// settled once the history catches up) — after the writer has put the project on disk, so a
    /// crash in between never leaves a marker saying edits are in a project that lacks them.
    /// A project that could not be saved is an error and nothing else changes. The project is
    /// saved even when the marker cannot be written; that failure is returned and shown, and
    /// kept in the app's state file for the next launch.
    fn save_project_anyway(&mut self) -> std::io::Result<()> {
        let (Some(dir), Some(name)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
        ) else {
            return Ok(());
        };
        let entries = self.unwritten_history();
        let state = self
            .deferred_save
            .take()
            .unwrap_or_else(|| self.current_project_state());
        // Anything the writer still holds from before — and any failure it already reported —
        // is shown for what it is and set apart, so only this save's result counts below.
        self.writer.flush();
        let earlier = self.writer.drain_reports();
        self.show_write_reports(earlier);
        self.save_project_file(state.clone());
        self.writer.flush();
        let reports = self.writer.drain_reports();
        let save_failed = reports
            .iter()
            .any(|r| r.target == WriteTarget::ProjectFile && r.error.is_some());
        self.show_write_reports(reports);
        if save_failed {
            self.deferred_save = Some(state);
            return Err(std::io::Error::other(ui_text::tr!(
                "gui.the_project_could_not_be_saved"
            )));
        }
        self.history_hold = false;
        let marker = if entries.is_empty() {
            Ok(None)
        } else {
            change_history::write_behind_marker(&dir, &name, &entries)
        };
        match &marker {
            Ok(None) if entries.is_empty() => {}
            Ok(set_aside) => {
                let aside_name = set_aside
                    .as_ref()
                    .and_then(|path| path.file_name().map(|f| f.to_string_lossy().into_owned()));
                let unreadable_note = aside_name
                    .map(|file| ui_text::tr!("gui.an_earlier_marker_of_missing_edits", file = file))
                    .unwrap_or_default();
                self.history_behind = true;
                tracing::warn!(
                    "project saved ahead of its change history ({} edit(s) pending)",
                    entries.len()
                );
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "gui.the_project_was_saved_but_not",
                        entries = if entries.len() == 1 {
                            ui_text::tr!("gui.n_1_edit_is").to_string()
                        } else {
                            ui_text::tr!("gui.edits_are", entries = entries.len())
                        }
                    ),
                    ui_text::tr!(
                        "gui.they_are_kept_beside_the_project",
                        unreadable_note = unreadable_note
                    ),
                    ui_text::tr!("gui.dismiss"),
                ));
            }
            Err(e) => {
                tracing::error!("history marker could not be written: {e}");
                self.unrecorded_history.retain(|u| {
                    u.earlier_session || !(u.project_dir == dir && u.project_name == name)
                });
                self.unrecorded_history.push(UnrecordedHistory {
                    earlier_session: false,
                    project_dir: dir.clone(),
                    project_name: name.clone(),
                    edits: entries
                        .iter()
                        .take(10)
                        .map(|e| e.description.clone())
                        .collect(),
                    total_edits: entries.len(),
                });
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!("gui.the_project_was_saved_but_its", e = e),
                    ui_text::tr!("gui.make_the_project_folder_writable_the"),
                    ui_text::tr!("gui.dismiss"),
                ));
            }
        }
        marker.map(|_| ())
    }

    /// Issue #149: the open project is being left although its change history cannot be written
    /// (the user confirmed): saves it as it is, keeps what the history is missing in its marker
    /// file, and empties the queues so nothing reaches the next project's log. Fails — leaving
    /// everything queued — if the marker cannot be written.
    fn leave_ahead_of_history(&mut self) -> std::io::Result<()> {
        self.save_project_anyway()?;
        let _ = self.pending_state_edits.take();
        self.clear_pending_state_snapshots();
        let _ = self.case_setup.take_all_history();
        self.last_state_edit_at = None;
        self.history_behind = false;
        self.history_hold = false;
        Ok(())
    }

    /// TOR-06-euXu5ZG / RUN-08: appends the Case Setup's committed field edits and the run
    /// parameters changed mid-run to the project's change history (one all-or-nothing append). A failed write is logged and shown with the next
    /// action; the edits stay queued and are written ahead of the next committed edit, never
    /// dropped.
    fn flush_case_history(&mut self) {
        let mut entries = self.case_setup.take_pending_history();
        // RUN-08: run parameters changed during a run are recorded the same way (and, on a
        // failed write, requeued with the Case Setup edits).
        entries.extend(self.run_monitoring.take_pending_history());
        if entries.is_empty() {
            return;
        }
        // Issue #49: edits made before these Case Setup ones are written first, in order.
        self.flush_state_history();
        let (dir, name) = self.project_dir_and_name();
        // Epic czhzI0d: with the snapshot of the case after them (the originals are queued again
        // if the write fails, so no half-made snapshot data stays on them).
        let original = entries.clone();
        if let Err(e) = self.assign_case_snapshots(&mut entries, &dir, &name) {
            entries = original.clone();
            self.snapshots_not_kept(&e);
        }
        match change_history::append_entries(&dir, &name, &entries) {
            Ok(()) => {
                tracing::info!("change history: {} field edit(s) recorded", entries.len());
                self.history_caught_up();
            }
            Err(e) => {
                tracing::error!("change history: field edits could not be recorded: {e}");
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!("gui.the_change_history_could_not_be", e = e),
                    ui_text::tr!("gui.check_the_project_folder_is_writable_2"),
                    ui_text::tr!("gui.dismiss"),
                ));
                self.case_setup.requeue_pending_history(original);
            }
        }
    }

    /// Epic czhzI0d (TOR-06-1nZkFiD): tells the user that the project was put back to how it was
    /// before a roll-back or suppression the last session did not finish.
    fn show_interrupted_history_action(&mut self) {
        let mine = crate::history_actions::interrupted_banner();
        self.recovery_banner = Some(match self.recovery_banner.take() {
            None => mine,
            Some(other) => ErrorBanner::new(
                format!("{} {}", mine.problem, other.problem),
                other.next_action,
                ui_text::tr!("gui.dismiss"),
            ),
        });
    }

    /// Epic czhzI0d: what the History & Trust screen is told each frame — the mesher or solver
    /// that is running, and the size of the snapshot store (read at most every two seconds).
    fn history_context(&mut self) -> crate::history_requests::HistoryContext {
        let running_job = if self.mesh.state == MeshScreenState::Loading {
            Some(ui_text::tr!("gui.the_mesh_run").to_string())
        } else if self.run_monitoring.is_running() {
            Some(ui_text::tr!("gui.the_solver_run").to_string())
        } else {
            None
        };
        let stale = self
            .snapshot_stats
            .is_none_or(|(at, _, _)| self.now().saturating_duration_since(at).as_secs() >= 2);
        if stale && self.active_tab == 5 {
            if let Some(snapshotter) = &self.snapshotter {
                let store = snapshotter.store();
                if let (Ok(count), Ok(bytes)) = (store.entry_count(), store.size_bytes()) {
                    self.snapshot_stats = Some((self.now(), count, bytes as f64 / 1_000_000.0));
                }
            }
        }
        crate::history_requests::HistoryContext {
            running_job,
            snapshot_count: self.snapshot_stats.map(|(_, count, _)| count),
            snapshot_megabytes: self.snapshot_stats.map(|(_, _, mb)| mb),
        }
    }

    /// Epic czhzI0d: once a frame — finishes a roll-back or suppression whose background thread has
    /// ended, hands the screen its context, and starts the request the screen left.
    fn drive_history_requests(&mut self, ctx: &egui::Context) {
        if let Some(job) = self.history_job.take() {
            if job.handle.is_finished() {
                self.finish_history_job(job);
            } else {
                self.history_job = Some(job);
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
        self.history_trust.context = self.history_context();
        if self.history_job.is_some() {
            return;
        }
        if let Some(request) = self.history_trust.pending_request.take() {
            self.start_history_request(request, ctx);
        }
    }

    /// Epic czhzI0d: carries `request` out on a background thread (the surface is read, the case
    /// rebuilt and checked, and the files written off the UI thread), after everything queued has
    /// been written, so the history on disk is the history the action works from.
    fn start_history_request(
        &mut self,
        request: crate::history_requests::HistoryRequest,
        ctx: &egui::Context,
    ) {
        let refuse = |app: &mut Self, banner: ErrorBanner| {
            app.history_trust.finish_request(Err(banner));
        };
        let (Some(dir), Some(name)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
        ) else {
            return refuse(
                self,
                ErrorBanner::new(
                    ui_text::tr!("gui.could_not_change_the_case_from"),
                    ui_text::tr!("gui.open_or_create_a_project_then"),
                    ui_text::tr!("gui.dismiss"),
                ),
            );
        };
        if let Some(job) = self.history_context().running_job {
            return refuse(
                self,
                crate::history_actions::refused_while_running(&job, &request),
            );
        }
        // What the user typed or dragged last is part of the case: written first.
        self.case_setup.commit_edits();
        self.flush_case_history();
        self.flush_state_history();
        if self.history_hold || !self.unwritten_history().is_empty() {
            return refuse(
                self,
                ErrorBanner::new(
                    ui_text::tr!("gui.could_not_change_the_case_from_2"),
                    ui_text::tr!("gui.check_the_project_folder_is_writable_3"),
                    ui_text::tr!("gui.dismiss"),
                ),
            );
        }
        let live = self.current_project_state();
        if !project_file_path(&dir, &name).exists() {
            self.save_project_file(live.clone());
        }
        // No queued save may land after the action's own.
        self.writer.flush();
        let reports = self.writer.drain_reports();
        self.show_write_reports(reports);
        let log = match change_history::ChangeLog::load(&dir, &name) {
            Ok(log) => log,
            Err(e) => {
                return refuse(
                    self,
                    ErrorBanner::new(
                        ui_text::tr!("gui.could_not_change_the_case_from_3", e = e),
                        ui_text::tr!("gui.check_the_project_folder_then_reopen"),
                        ui_text::tr!("gui.dismiss"),
                    ),
                )
            }
        };
        if !crate::history_actions::handles(&log, &request) {
            return refuse(
                self,
                ErrorBanner::new(
                    ui_text::tr!("gui.this_change_is_a_case_setup"),
                    ui_text::tr!("gui.use_the_button_on_the_change"),
                    ui_text::tr!("gui.dismiss"),
                ),
            );
        }
        let snapshotter = match self.snapshotter.take() {
            Some(snapshotter) => snapshotter,
            None => match crate::case_snapshots::Snapshotter::open(&dir, &name) {
                Ok(snapshotter) => snapshotter,
                Err(e) => {
                    return refuse(
                        self,
                        ErrorBanner::new(
                            ui_text::tr!("gui.could_not_change_the_case_from_4", e = e),
                            ui_text::tr!("gui.check_the_project_folder_is_writable_4"),
                            ui_text::tr!("gui.dismiss"),
                        ),
                    )
                }
            },
        };
        let (before, wake, request_kept) = (live.clone(), ctx.clone(), request.clone());
        let spawned = std::thread::Builder::new()
            .name("orion-history".to_string())
            .spawn(move || {
                let (mut snapshotter, mut log) = (snapshotter, log);
                let result = crate::history_actions::carry_out(
                    &request,
                    &live,
                    &mut log,
                    &mut snapshotter,
                    &dir,
                    &name,
                    None,
                );
                wake.request_repaint();
                HistoryJobDone {
                    snapshotter,
                    result,
                }
            });
        match spawned {
            Ok(handle) => {
                self.history_job = Some(HistoryJob {
                    handle,
                    before,
                    request: request_kept,
                })
            }
            Err(e) => {
                // The snapshotter went with the closure; the next use opens it again.
                tracing::error!("history action could not start a thread: {e}");
                refuse(
                    self,
                    ErrorBanner::new(
                        ui_text::tr!("gui.could_not_change_the_case_from_5"),
                        ui_text::tr!("gui.close_other_programs_then_try_again"),
                        ui_text::tr!("gui.dismiss"),
                    ),
                );
            }
        }
    }

    /// Epic czhzI0d: a roll-back or suppression has finished on its thread: the new case goes on
    /// every screen, without counting as an edit, and the screen is told what happened.
    fn finish_history_job(&mut self, job: HistoryJob) {
        let done = match job.handle.join() {
            Ok(done) => done,
            Err(_) => {
                tracing::error!("a history action stopped unexpectedly");
                if let (Some(dir), Some(name)) = (&self.open_project_dir, &self.open_project_name) {
                    self.snapshotter = crate::case_snapshots::Snapshotter::open(dir, name).ok();
                }
                self.history_trust_opened = false;
                self.history_trust.finish_request(Err(ErrorBanner::new(
                    ui_text::tr!("gui.the_roll_back_or_suppression_stopped"),
                    ui_text::tr!("gui.reopen_the_project_then_try_again"),
                    ui_text::tr!("gui.dismiss"),
                )));
                return;
            }
        };
        self.snapshotter = Some(done.snapshotter);
        self.snapshot_stats = None;
        // The table reads the history again the next frame it is shown.
        self.history_trust_opened = false;
        match done.result {
            Ok(applied) => {
                self.apply_state(&applied.state);
                // The new values are the case, not edits to record.
                self.case_setup.rebaseline_history();
                self.undo.push(job.before);
                self.resync_snapshot();
                tracing::info!("history action done: {}", applied.outcome.summary);
                // The mesh-currency check is told after every action: it marks the mesh out of
                // date, or clears the mark when the case equals the state the mesh was built from.
                let how = match job.request {
                    crate::history_requests::HistoryRequest::RollBack { .. }
                    | crate::history_requests::HistoryRequest::UndoRollback { .. } => {
                        crate::mesh_currency::HowChanged::RolledBack
                    }
                    _ => crate::mesh_currency::HowChanged::Suppressed,
                };
                self.note_case_changed(
                    applied.change_id,
                    applied.outcome.summary.clone(),
                    Some(how),
                );
                self.history_trust.finish_request(Ok(applied.outcome));
            }
            Err(banner) => {
                tracing::warn!("history action refused: {}", banner.problem);
                self.history_trust.finish_request(Err(banner));
            }
        }
    }

    /// Issue #149: before the app leaves the open project for another, writes the change-history
    /// edits still queued for it — the state edits, then Case Setup's, committed or left over from
    /// an earlier failed write — to *its own* log, and then the project save that waited for them.
    /// On a failed write it stops with every unwritten entry still queued, so the caller refuses
    /// the switch: nothing is lost, and nothing can be appended to the next project's log.
    fn settle_open_project_history(&mut self) -> std::io::Result<()> {
        match self.settle_queued_history() {
            // BAS-02: the user discarded the edits: nothing of them is saved on the way out.
            Err(e) if self.discard_on_leave => {
                tracing::warn!("leaving a discarded project with its history behind: {e}");
                let _ = self.pending_state_edits.take();
                let _ = self.case_setup.take_all_history();
                self.last_state_edit_at = None;
                self.history_hold = false;
                Ok(())
            }
            Err(e) if self.force_switch => {
                tracing::warn!("leaving the open project ahead of its change history: {e}");
                self.leave_ahead_of_history()
            }
            result => result,
        }
    }

    fn settle_queued_history(&mut self) -> std::io::Result<()> {
        let (Some(dir), Some(name)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
        ) else {
            return Ok(());
        };
        let original_state = self.pending_state_edits.take();
        if !original_state.is_empty() {
            let mut state_edits = original_state.clone();
            if let Err(e) = self.assign_state_snapshots(&mut state_edits, &dir, &name, true) {
                state_edits = original_state.clone();
                self.snapshots_not_kept(&e);
            }
            if let Err(e) = change_history::append_entries(&dir, &name, &state_edits) {
                self.pending_state_edits.requeue(original_state);
                return Err(e);
            }
        }
        self.clear_pending_state_snapshots();
        let original_case = self.case_setup.take_all_history();
        if !original_case.is_empty() {
            let mut case_edits = original_case.clone();
            if let Err(e) = self.assign_case_snapshots(&mut case_edits, &dir, &name) {
                case_edits = original_case.clone();
                self.snapshots_not_kept(&e);
            }
            if let Err(e) = change_history::append_entries(&dir, &name, &case_edits) {
                self.case_setup.requeue_pending_history(original_case);
                return Err(e);
            }
        }
        self.last_state_edit_at = None;
        if let Some(state) = self.deferred_save.take() {
            self.save_project_file(state);
        }
        Ok(())
    }

    /// Issue #149: a project was opened or recovered from a copy saved at `saved_at_unix_ns`; the
    /// change history may hold edits made after it (the history of an edit is written before the
    /// project is, so a crash in between leaves the log ahead). One recovery note in the log marks
    /// them, so they are not mistaken for part of the project.
    fn note_unsaved_history(&self, dir: &Path, name: &str, saved_at_unix_ns: u64) {
        match change_history::note_unsaved_edits(
            dir,
            name,
            saved_at_unix_ns,
            crate::state_history::PROJECT_EDIT_KIND,
        ) {
            Ok(0) => {}
            Ok(n) => tracing::warn!(
                "change history: {n} edit(s) recorded after the last save are noted as not in the project"
            ),
            Err(e) => tracing::error!("change history: unsaved edits could not be noted: {e}"),
        }
    }

    /// Issue #149 (review): a project saved ahead of its change history (the history could not be
    /// written, and the project was saved anyway, or the app was closed that way) left a marker
    /// naming the edits the history is missing. Opening the project writes them to the log with
    /// a note and says which they were; a marker that cannot be applied stays for the next open,
    /// and is reported.
    fn reconcile_history_marker(&mut self, dir: &Path, name: &str) {
        // What these flags say is about the project just opened.
        self.history_behind = false;
        self.marker_from_earlier_session = false;
        let banner = match change_history::reconcile_behind_marker(dir, name) {
            Ok(missing) if missing.is_empty() => return,
            Ok(missing) => {
                tracing::warn!(
                    "change history: {} edit(s) the last session could not record were added",
                    missing.len()
                );
                ErrorBanner::new(
                    ui_text::tr!(
                        "gui.the_last_session_ended_with_this",
                        missing = if missing.len() == 1 {
                            ui_text::tr!("gui.n_1_edit_was").to_string()
                        } else {
                            ui_text::tr!("gui.edits_were", missing = missing.len())
                        },
                        missing2 = missing.join("; "),
                        tr = if missing.len() == 1 {
                            ui_text::tr!("gui.it_was")
                        } else {
                            ui_text::tr!("gui.they_were")
                        }
                    ),
                    ui_text::tr!("gui.check_the_change_history_in_history"),
                    ui_text::tr!("gui.dismiss"),
                )
            }
            Err(e) => {
                tracing::error!("change history: the missing edits could not be added: {e}");
                // The marker stays on disk with the earlier session's edits: this session's
                // own marker adds to it, and a later write of the history applies it.
                self.history_behind = true;
                self.marker_from_earlier_session = true;
                ErrorBanner::new(
                    ui_text::tr!("gui.this_project_was_saved_while_its", e = e),
                    ui_text::tr!("gui.make_the_project_folder_writable_and"),
                    ui_text::tr!("gui.dismiss"),
                )
            }
        };
        self.recovery_banner = Some(banner);
    }

    /// Issue #98: clears S-02/S-04 refusals once a usable installation is chosen and no
    /// detection is running (see the call in `ui_frame`). If Settings > OpenFOAM is open, its
    /// "Open Settings" invoker is about to disappear, so focus goes to the restored Mesh/Run
    /// control when the screen closes instead (UX Baseline "Keyboard & focus").
    fn clear_settled_refusals(&mut self, ctx: &egui::Context) {
        if self.openfoam.is_busy() || self.openfoam.usable().is_err() {
            return;
        }
        let cleared_mesh = self.mesh.clear_refusal();
        let cleared_run = self.run_monitoring.clear_refusal();
        if !(cleared_mesh || cleared_run) {
            return;
        }
        tracing::info!("OpenFOAM installation chosen; Mesh/Run refusal cleared");
        if self.openfoam.open {
            self.openfoam.forget_return_focus();
            // Issue #125: focus goes to the restored control of the screen the user is on (the
            // one Settings was opened over). A flag set on the other screen would only fire
            // later, when that screen is next shown, and pull focus there out of nowhere.
            match self.active_tab {
                1 if cleared_mesh => self.mesh.focus_restored_control(),
                3 if cleared_run => self.run_monitoring.focus_restored_control(),
                _ => {}
            }
        }
        ctx.request_repaint();
    }

    fn open_new_project_dialog(&mut self) {
        // The dialog is drawn by the Geometry screen, so File > New project (Ctrl+N) from any
        // other tab shows nothing unless that tab is brought forward.
        self.active_tab = 0;
        self.geometry.new_project_dialog_open = true;
        // INT-05: plugins installed since the last time are listed.
        self.geometry.plugins_found = None;
        // Issue #73 (TOR-01-9BmPO3r): the unit set in Settings > General is preselected.
        self.geometry.new_project_units = self.general.saved.default_unit;
        // Issue #53: a fresh dialog — an error from an earlier, cancelled attempt is not shown
        // against a field the user has not touched yet.
        self.geometry.new_project_name_error = None;
        // UX baseline: a modal moves focus inside on open, so typing goes into the name field.
        self.geometry.new_project_focus_name_field = true;
    }

    /// TOR-08-EV9wIAO / TOR-08-9pSr1Ek: registers `dir`/`name` as the open project (so saves,
    /// autosave, and the next launch's crash check know where to look), acquires its lock file,
    /// and loads its Run History.
    /// INT-24: one line in the access log for something the user started that works on the
    /// project: no path and no name, only the event and that it stayed on this computer.
    fn log_access(&self, event: &str) {
        if let Some(dir) = &self.access_dir {
            crate::access_log::record(dir, "local", event, "no-network-use");
        }
    }

    fn open_project(&mut self, dir: PathBuf, name: String) {
        self.log_access("project-open");
        // Issue #49: edits not yet written belong to the project they were made in.
        self.flush_state_history();
        if let (Some(old_dir), Some(old_name)) = (&self.open_project_dir, &self.open_project_name) {
            if (old_dir, old_name) != (&dir, &name) {
                self.writer.flush();
                self.run_monitoring.leave_project();
                if let Some(old_lock) = self.project_lock.take() {
                    old_lock.release();
                }
            }
        }
        // Issue #149: the lock is taken exclusively (and kept until this project is left). A
        // project another window has open is refused before this point, when it is opened
        // (`load_project`); getting here with it held means it was taken meanwhile.
        let project_path = project_file_path(&dir, &name);
        let already_held = self
            .project_lock
            .as_ref()
            .is_some_and(|lock| lock.is_for(&project_path));
        if !already_held {
            match project_store::lock::acquire_lock(&project_path) {
                Ok(lock) => self.project_lock = Some(lock),
                Err(e @ project_store::lock::LockError::HeldElsewhere { .. }) => {
                    tracing::error!("project lock is held by another window: {e}");
                    self.project_banner = Some(ErrorBanner::new(
                        ui_text::tr!("gui.this_project_is_open_in_another", e = e),
                        ui_text::tr!("gui.close_the_project_in_one_of"),
                        ui_text::tr!("gui.dismiss"),
                    ));
                }
                Err(e) => {
                    tracing::error!("project lock could not be written: {e}");
                    self.project_banner = Some(ErrorBanner::new(
                        ui_text::tr!("gui.crash_protection_is_off_for_this", e = e),
                        ui_text::tr!("gui.check_the_project_folder_is_writable_4"),
                        ui_text::tr!("gui.dismiss"),
                    ));
                }
            }
        }
        // REL-07: the versions shown are this project's.
        self.versions = Default::default();
        // INT-21: the project's own OpenFOAM installation becomes the one in use.
        self.adopt_project_installation(&dir, &name);
        // MIL-07: the project's own handling marking. One that cannot be read is reported, so a
        // marked project is never taken for an unmarked one without the user knowing.
        self.marking = match project_store::marking::HandlingMarking::load(&dir, &name) {
            Ok(marking) => crate::screens::handling_marking::MarkingEditor::with_saved(marking),
            Err(e) => {
                tracing::error!("handling marking could not be read: {e}");
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!("gui.the_project_s_handling_marking_could", e = e),
                    ui_text::tr!("gui.set_it_again_under_history_trust"),
                    ui_text::tr!("gui.dismiss"),
                ));
                Default::default()
            }
        };
        if let Err(problem) = self
            .run_monitoring
            .load_history(dir.join(run_history_file_name(&name)))
        {
            tracing::error!("run history could not be loaded: {problem}");
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.the_project_opened_but", problem = problem),
                ui_text::tr!("gui.close_other_programs_using_the_project"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
        // PRJ-01: a project folder that was zipped, moved and opened elsewhere has run records
        // pointing at the old place; they are pointed at this folder and saved that way.
        if crate::save_as::relocate_run_history(&mut self.run_monitoring.history, &dir, &name) {
            if let Err(e) = self
                .run_monitoring
                .history
                .save(&dir.join(run_history_file_name(&name)))
            {
                tracing::warn!("the moved run history could not be saved: {e}");
            }
        }
        // PRJ-01 / ARC-07: each project meshes and solves in its own case folder, inside the
        // project folder. Work already in flight keeps the folder it started in (the mesher and
        // the solver session hold their own copy of the path).
        self.mesh.case_dir = crate::project::case_dir(&dir, &name);
        // BAS-04: every project opened or created goes to the top of the recent list.
        self.recent_projects.record(&dir, &name);
        // Epic czhzI0d: the snapshots of this project (kept in a folder beside it).
        self.snapshotter = match crate::case_snapshots::Snapshotter::open(&dir, &name) {
            Ok(snapshotter) => Some(snapshotter),
            Err(e) => {
                tracing::error!("snapshots cannot be kept for this project: {e}");
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!("gui.changes_to_this_project_cannot_be", e = e),
                    ui_text::tr!("gui.check_the_project_folder_is_writable_4"),
                    ui_text::tr!("gui.dismiss"),
                ));
                None
            }
        };
        self.snapshot_stats = None;
        self.clear_pending_state_snapshots();
        // FAA-06: results from a version with a result-affecting problem are named on open.
        if self.project_banner.is_none() {
            self.project_banner = known_problem_banner(&dir, &name);
        }
        self.open_project_dir = Some(dir);
        self.open_project_name = Some(name);
        // BAS-02: nothing of the new project is known to be saved until its caller says so.
        self.saved_fingerprint = None;
        self.autosaved_fingerprint = None;
        self.discard_on_leave = false;
        self.last_autosave = Instant::now();
        self.recovery_generation = project_store::autosave::Generation::A;
        // A new/switched project has its own history file — re-open it next time the tab shows.
        self.history_trust_opened = false;
    }

    /// TOR-08-YN7t1Kz: loads `<dir>/<name>.orion.json`, validates it, restores every
    /// screen from it, and opens the project. On failure nothing is changed and the returned
    /// banner names the problem and the next action.
    fn load_project(&mut self, dir: &Path, name: &str) -> Result<(), ErrorBanner> {
        let read = read_project(dir, name, self.holds_lock_of(dir, name));
        self.apply_read_project(dir, name, read)
    }

    fn holds_lock_of(&self, dir: &Path, name: &str) -> bool {
        let path = project_file_path(dir, name);
        self.project_lock
            .as_ref()
            .is_some_and(|lock| lock.is_for(&path))
    }

    /// Opens a project from the window: a large one is read on a background thread (BAS-08), with
    /// the window saying so and taking no input until it is on screen.
    fn open_project_at(&mut self, dir: &Path, name: &str) -> Result<(), ErrorBanner> {
        let size = std::fs::metadata(project_file_path(dir, name)).map_or(0, |m| m.len());
        if size < BACKGROUND_OPEN_BYTES {
            return self.load_project(dir, name);
        }
        let ours = self.holds_lock_of(dir, name);
        let (thread_dir, thread_name) = (dir.to_path_buf(), name.to_string());
        self.project_open = Some(ProjectOpenJob {
            dir: dir.to_path_buf(),
            name: name.to_string(),
            force_switch: self.force_switch,
            handle: std::thread::spawn(move || read_project(&thread_dir, &thread_name, ours)),
        });
        Ok(())
    }

    /// Puts a project read in the background on screen once it has arrived.
    fn poll_project_open(&mut self, ctx: &egui::Context) {
        let Some(job) = self.project_open.take() else {
            return;
        };
        if !job.handle.is_finished() {
            self.project_open = Some(job);
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        let read = job.handle.join().unwrap_or_else(|_| {
            Err(ProjectReadError::Shown(ErrorBanner::new(
                ui_text::tr!("gui.open_read_failed", name = job.name),
                ui_text::tr!("gui.open_read_failed_next"),
                ui_text::tr!("gui.dismiss"),
            )))
        });
        self.force_switch = job.force_switch;
        // Only a failure is shown: a notice the switch itself raised stays.
        if let Err(banner) = self.apply_read_project(&job.dir, &job.name, read) {
            self.project_banner = Some(banner);
        }
        self.force_switch = false;
    }

    fn apply_read_project(
        &mut self,
        dir: &Path,
        name: &str,
        read: Result<ProjectRead, ProjectReadError>,
    ) -> Result<(), ErrorBanner> {
        let ProjectRead {
            state,
            saved_at,
            interrupted,
        } = match read {
            Ok(read) => read,
            Err(ProjectReadError::Damaged) => return Err(self.damaged_project_banner(dir, name)),
            Err(ProjectReadError::Shown(banner)) => return Err(banner),
        };
        // Issue #149: leaving another open project: its queued change-history edits go to its
        // own log first, or the open is refused with that project untouched (they would
        // otherwise be written to this project's log with the next flush).
        let leaving_other = self.open_project_dir.is_some()
            && (self.open_project_dir.as_deref() != Some(dir)
                || self.open_project_name.as_deref() != Some(name));
        if leaving_other {
            if let Err(e) = self.settle_open_project_history() {
                let current = self.open_project_name.clone().unwrap_or_default();
                tracing::error!(
                    "open refused: the open project's change history could not be written: {e}"
                );
                let banner = ErrorBanner::new(
                    ui_text::tr!(
                        "gui.could_not_open_project_the_change",
                        name = name,
                        current = current,
                        e = e
                    ),
                    ui_text::tr!(
                        "gui.check_the_project_folder_is_writable_5",
                        current = current
                    ),
                    ui_text::tr!("gui.save_anyway_and_switch"),
                );
                self.banner_action = Some((
                    banner.clone(),
                    BannerAction::SaveAnywayAndSwitch(SwitchTarget::Open {
                        dir: dir.to_path_buf(),
                        name: name.to_string(),
                    }),
                ));
                return Err(banner);
            }
        }
        self.apply_state(&state);
        // Notes about the last import or study belong to the project they were made in.
        self.case_setup.setup_note = None;
        self.case_setup.study.matrix.run_note = None;
        self.adopt_mesh_basis_if_missing();
        // A loaded state is the starting point for change recording, not an edit.
        self.case_setup.rebaseline_history();
        self.open_project(dir.to_path_buf(), name.to_string());
        // INT-07: the link to the CAD file the geometry was read from, saved beside the project.
        // A save still being written for it must land before it is read.
        self.finish_cad_link_save();
        self.geometry.cad_link = crate::cad_link::load(dir, name);
        self.geometry.restore_parametric();
        self.geometry.cad_check = crate::cad_link::Check::Unchanged;
        self.geometry.cad_link_unsaved = false;
        self.undo = project_store::undo::UndoStack::new();
        self.resync_snapshot();
        // BAS-02: what was opened is what the project file holds.
        self.mark_saved();
        // REL-02: a project opened cleanly was closed cleanly, so recovery copies of it are of
        // edits the user saved or discarded then. Removed, so a later crash never offers them.
        self.remove_recovery_segments(dir, name);
        // Issue #149: edits the history got but the project never did (a crash between the two).
        self.note_unsaved_history(dir, name, saved_at);
        self.reconcile_history_marker(dir, name);
        if interrupted {
            self.show_interrupted_history_action();
        }
        tracing::info!("project opened");
        self.reattach_running_solver();
        Ok(())
    }

    /// INT-21: makes the installation saved with project `name` the one meshing, runs and
    /// studies use (Settings > OpenFOAM shows it). A project with none saved (made before
    /// projects kept one) is given the current choice.
    fn adopt_project_installation(&mut self, dir: &Path, name: &str) {
        match crate::project_openfoam::load(dir, name) {
            Some(own) => {
                if self.openfoam.choice.chosen.as_ref() != Some(&own) {
                    tracing::info!(
                        "project uses its own OpenFOAM installation ({} in {})",
                        own.version.display_name(),
                        own.distribution
                    );
                    self.openfoam.choice.chosen = Some(own.clone());
                    self.openfoam.pending = Some(own);
                }
            }
            None => {
                if let Some(current) = self.openfoam.choice.chosen.clone() {
                    if let Err(e) = crate::project_openfoam::save(dir, name, &current) {
                        tracing::warn!("the project's OpenFOAM installation was not saved: {e}");
                    }
                }
            }
        }
    }

    /// INT-21: Settings > OpenFOAM saved a choice; the open project keeps it.
    fn save_project_installation(&mut self) {
        let (Some(dir), Some(name), Some(chosen)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
            self.openfoam.choice.chosen.clone(),
        ) else {
            return;
        };
        if let Err(e) = crate::project_openfoam::save(&dir, &name, &chosen) {
            tracing::warn!("the project's OpenFOAM installation was not saved: {e}");
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!(
                    "gui.the_openfoam_installation_was_not_saved",
                    name = name,
                    kind = e.kind()
                ),
                ui_text::tr!("gui.check_the_project_folder_is_writable_6"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
    }

    /// REL-02: removes the open project's recovery segments (both generations, in the recovery
    /// folder and at the legacy place beside the project file); a failure is
    /// only logged — a stale segment is older than the next one written.
    fn remove_recovery_segments(&mut self, dir: &Path, name: &str) {
        // A segment still queued on the writer would otherwise land after the removal.
        self.writer.flush();
        let _ = self.writer.drain_reports();
        for path in project_store::autosave::all_segment_paths(dir, name) {
            if let Err(e) = std::fs::remove_file(&path) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!("an old recovery copy could not be removed: {e}");
                }
            }
        }
        // The recovery folder goes once no project in this folder has a segment in it.
        let _ = std::fs::remove_dir(dir.join(project_store::autosave::RECOVERY_FOLDER));
        self.autosaved_fingerprint = None;
    }

    /// REL-11: a solve of this project's case that kept running while the app was closed is
    /// reconnected as the project opens, and Run & Monitor shows it. Needs a usable
    /// installation (the one the solve runs in); with none, the row stays Running and the
    /// next open tries again.
    fn reattach_running_solver(&mut self) {
        let case_dir = self.mesh.case_dir.clone();
        if self
            .run_monitoring
            .history
            .reattachable(&case_dir)
            .is_none()
        {
            return;
        }
        let Ok(installation) = self.openfoam.usable() else {
            return;
        };
        let backend = (self.solver_backend)(&installation);
        if self
            .run_monitoring
            .reattach_run(&case_dir, &installation, move || backend)
        {
            self.active_tab = 3;
        }
    }

    /// Opens a project file the user picked (File > Open Project…, Ctrl+O, or the button).
    fn open_project_file(&mut self, path: &Path) {
        let parsed = path.parent().zip(
            path.file_name()
                .and_then(|f| f.to_str())
                .and_then(project_store::project_file::project_name_from_file_name),
        );
        let result = match parsed {
            Some((dir, name)) => {
                let (dir, name) = (dir.to_path_buf(), name.to_string());
                self.open_project_at(&dir, &name)
            }
            None => Err(ErrorBanner::new(
                ui_text::tr!("gui.could_not_open_this_file_it"),
                ui_text::tr!("gui.choose_a_file_whose_name_ends"),
                ui_text::tr!("gui.dismiss"),
            )),
        };
        self.project_banner = result.err();
    }

    /// TOR-08-EV9wIAO / REL-01 / REL-02: hands the current state to the background writer for one
    /// of the two rotating recovery segments — never the project file, which only File > Save
    /// writes — once the autosave interval has elapsed and only while there are unsaved changes
    /// not already in a segment —
    /// called once a frame with the frame's clock; a no-op with no project open, before the
    /// interval elapses, or while the "Recover Project?" dialog is deciding what the project's
    /// state even is (TOR-08-jXiRL4l: autosaving then would overwrite the recoverable state
    /// with an empty one). Only a snapshot is taken here; serializing and writing happen on
    /// the writer thread, so the frame never waits on the disk.
    fn maybe_autosave_at(&mut self, now: Instant) {
        if !self.autosave_active() {
            return;
        }
        let (Some(dir), Some(name)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
        ) else {
            return;
        };
        // Issue #73 (TOR-08-UzI6Vgm): the interval is the one set in Settings > General.
        if now.saturating_duration_since(self.last_autosave)
            < self.general.saved.autosave_interval()
        {
            return;
        }
        // VER-04 / REL-01: an edit still going on has not reached the change history, and a
        // recovery segment ahead of the history is not wanted — so its entries are written
        // first. The autosave never waits for the edit to end: typing or dragging that goes on
        // longer than the interval would otherwise hold it off and lose all of it in a crash.
        // Issue #149: while the history cannot be written at all, recovery copies are written
        // anyway; the note a recovery adds names the edits the history never got.
        if !self.pending_state_edits.is_empty() && !self.history_hold {
            self.flush_state_history();
        }
        self.last_autosave = now;
        // REL-01: an unchanged state is already in a segment.
        if self.autosaved_fingerprint == Some(self.last_fingerprint) {
            return;
        }
        self.autosaved_fingerprint = Some(self.last_fingerprint);
        let state = self.current_project_state();
        // Writes only the current generation, then flips — the other generation keeps last
        // tick's state, the older-but-valid fallback TOR-08-LkkHBWw's recovery needs if this
        // tick's write is itself the damaged one.
        self.writer
            .write_recovery_segment(&dir, &name, state, self.recovery_generation);
        self.recovery_generation = self.recovery_generation.next();
    }

    /// REL-06: Windows is ending the session (shutdown, restart, sign-out). Writes a recovery
    /// copy of the open project's unsaved changes at once — ignoring the autosave interval —
    /// finishes every pending write, and lets Windows go on. Nothing is asked and the project
    /// file is not written: the lock file stays, so the next launch finds the unclean end and
    /// offers the recovery copy, exactly as after a forced stop.
    fn save_for_session_end(&mut self) {
        tracing::info!("Windows is ending the session: writing a recovery copy first");
        self.flush_state_history();
        if self.autosave_active() {
            if let (Some(dir), Some(name)) = (
                self.open_project_dir.clone(),
                self.open_project_name.clone(),
            ) {
                let state = self.current_project_state();
                self.writer
                    .write_recovery_segment(&dir, &name, state, self.recovery_generation);
                self.recovery_generation = self.recovery_generation.next();
                self.autosaved_fingerprint = Some(self.last_fingerprint);
                self.last_autosave = Instant::now();
            }
        }
        self.writer.flush();
        self.save_state_if_changed();
        if let Some(saver) = &mut self.state_saver {
            saver.flush();
        }
        if let Some(hwnd) = self.hwnd {
            crate::session_end::finished(hwnd);
        }
    }

    /// The one condition both autosaving and scheduling the next autosave use: a project is open
    /// and no Recover Project? decision is pending. Were the two to differ, a frame could be
    /// scheduled for an autosave that never runs — and, overdue forever, repaint nonstop.
    fn autosave_active(&self) -> bool {
        // REL-01: only a project with unsaved changes is autosaved.
        self.has_unsaved_changes()
            && self.open_project_dir.is_some()
            && self.open_project_name.is_some()
            && self.pending_recovery.is_none()
            && !self.geometry.recover_dialog_open
    }

    /// TOR-08-EV9wIAO / TOR-08-jXiRL4l: with a project open, wakes the UI when the next autosave
    /// is due. Autosave runs inside a frame, and an idle window no longer repaints on its own
    /// (issue #50) — without this, edits followed by inactivity would never be autosaved.
    fn schedule_next_autosave(&self, ctx: &egui::Context) {
        if !self.autosave_active() {
            return;
        }
        let due = self
            .general
            .saved
            .autosave_interval()
            .saturating_sub(self.last_autosave.elapsed());
        ctx.request_repaint_after(due);
    }

    /// Surfaces failed background writes: logged (no paths) and shown on the project banner.
    fn report_write_failures(&mut self) {
        let reports = self.writer.drain_reports();
        self.show_write_reports(reports);
    }

    /// Names each failed background write on the project banner.
    fn show_write_reports(&mut self, reports: Vec<project_store::autosave::WriteReport>) {
        for report in reports {
            if report.error.is_none() {
                match report.low_disk {
                    // REL-09.1: under 5 GB free, warn once until the disk recovers.
                    Some(low) if !self.low_disk_warned => {
                        self.low_disk_warned = true;
                        tracing::warn!("disk space is low: {low}");
                        self.project_banner = Some(ErrorBanner::new(
                            ui_text::tr!("gui.disk_space_is_low", low = low),
                            ui_text::tr!("gui.free_some_space_on_the_disk"),
                            ui_text::tr!("gui.dismiss"),
                        ));
                    }
                    Some(_) => {}
                    None => self.low_disk_warned = false,
                }
                continue;
            }
            let Some(error) = report.error else {
                continue;
            };
            let what = match report.target {
                WriteTarget::ProjectFile => ui_text::tr!("gui.the_project_could_not_be_saved_2"),
                WriteTarget::RecoverySegment => {
                    ui_text::tr!("gui.the_autosave_could_not_be_written")
                }
            };
            tracing::error!("{what}: {error}");
            self.project_banner = Some(ErrorBanner::new(
                format!("{what}: {error}."),
                ui_text::tr!("gui.check_the_project_folder_is_writable_7"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
    }

    /// Issue #73 (TOR-01-6l9iSS9, TOR-01-gyEHbsC; BAS-12, UIX-23): draws with the colours the
    /// theme setting asks for: always Dark now (`ThemeChoice::mode`).
    ///
    /// Event-driven, no polling (so an idle window sleeps): Windows reports a change of its
    /// dark/light setting to winit (`WM_SETTINGCHANGE` → `ThemeChanged`), which wakes the window
    /// and which eframe stores in `frame.info().system_theme` (`note_system_theme`) — and answers
    /// by resetting the visuals to plain egui's, whatever the theme setting. So the colours are
    /// applied again whenever the wanted ones change *or* the visuals on the context are no
    /// longer ours (`visuals_are_ours`).
    fn apply_theme(&mut self, ctx: &egui::Context) {
        let wanted = self.general.saved.theme.mode(self.system_seen);
        if self.applied_mode != Some(wanted) || !visuals_are_ours(ctx, wanted) {
            ctx.set_visuals(crate::theme_file::visuals(wanted));
            self.mode = wanted;
            self.applied_mode = Some(wanted);
        }
    }

    /// What eframe knows of the system theme this frame (`frame.info().system_theme`, set at
    /// startup and on every `ThemeChanged`); `None` leaves what was seen before.
    fn note_system_theme(&mut self, reported: Option<eframe::Theme>) {
        if let Some(theme) = reported {
            self.system_seen = mode_from_theme(theme);
        }
    }

    /// Keyboard & focus: any modal dialog open disables every other control.
    fn any_modal_open(&self) -> bool {
        self.openfoam.open
            || self.update.open
            || self.crash_prompt.open
            || self.general.open
            || self.shortcuts.open
            || self.mesh.modal_open()
            || self.geometry.recover_dialog_open
            || self.switch_confirm.is_some()
            || self.close_confirm_open
            || self.unsaved_confirm.is_some()
            || self.case_import_report.is_some()
            || self.example_picker.is_some()
            || self.save_as_job.is_some()
            || self.unrecorded_confirm_open
            || self.setup_guide.open
            || self.run_monitoring.modal_open()
            || self.case_setup.modal_open()
            || self.history_trust.modal_open()
            || self.history_trust.convergence.modal_open()
            || self.history_job.is_some()
            || self.project_open.is_some()
            || self.palette.open
    }

    /// TOR-01-x9cOO3y / BAS-02: the page title, with the Windows unsaved marker (a leading `*`)
    /// while the open project has unsaved changes.
    fn window_title(&self) -> String {
        let title = window_title_for_tab(self.active_tab);
        if self.has_unsaved_changes() {
            format!("{UNSAVED_MARKER}{title}")
        } else {
            title
        }
    }

    /// TOR-02-hE7TqDN: the Case Setup tab (index 2) stays disabled until the Mesh Workspace's
    /// gate unlocks it. TOR-04-alxx3vv's Given ("a validated case ready to solve") gates the
    /// Run & Monitor tab (index 3) behind the Case Setup Wizard's own `solved` flag. Every
    /// other tab is always enabled (their own gates, if any, are later epics' jobs).
    fn tab_enabled(&self, index: usize) -> bool {
        match index {
            2 => self.mesh.case_setup_unlocked(),
            3 => self.case_setup.solved,
            _ => true,
        }
    }

    /// Why a step that is not enabled is locked.
    fn locked_step_reason(tab: usize) -> &'static str {
        match tab {
            2 => ui_text::tr!("gui.case_setup_opens_once_the_mesh"),
            _ => ui_text::tr!("gui.run_monitor_opens_once_the_case"),
        }
    }

    /// One frame of the whole window — everything `update()` does once the native menu is
    /// attached, so tests drive exactly this with synthetic input.
    fn ui_frame(
        &mut self,
        ctx: &egui::Context,
        wgpu_render_state: Option<&egui_wgpu::RenderState>,
    ) {
        self.poll_mesh_export(ctx);
        self.poll_case_import(ctx);
        self.poll_project_open(ctx);
        if crate::session_end::take() {
            self.save_for_session_end();
        }
        // UIX-33: the collapsible groups read and record their state in the app's store.
        crate::widgets::group::provide(ctx, &self.group_states);
        // TOR-01-vMMxqON: restore the saved window placement, then track the live one.
        self.sync_window_placement();
        // UIX-36: the Geometry screen's 3D view draws with the same GPU state.
        if self.geometry.render_state.is_none() {
            self.geometry.render_state = wgpu_render_state.cloned();
        }

        // Issue #50: only when the title changes — a viewport command requests a repaint, so
        // sending it every frame kept an idle window repainting (and burning CPU) forever.
        let title = self.window_title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        let modal_open = self.any_modal_open();
        while let Ok(event) = self.menu_events.try_recv() {
            self.handle_menu_event(&event.id, modal_open);
        }

        apply_reduced_motion(ctx, self.reduced_motion);
        apply_tooltip_delay(ctx);
        self.apply_theme(ctx);

        // Issue #98: a Mesh/Run refusal stops holding the moment a usable installation is chosen
        // (Save in S-07, the automatic choice, Refresh) — clear it so S-02/S-04 offer Mesh/Run
        // again without a relaunch. Never while a detection runs: until it settles, a chosen
        // installation that is in fact missing still reads as usable (`chosen_missing` needs a
        // finished listing), and a ChosenMissing refusal must not vanish on Open Settings or
        // Refresh. It is decided again on the first frame after the detection settles.
        self.clear_settled_refusals(ctx);
        // Issue #125: S-02's "Cannot mesh" banner for an invalid S-01 value goes once every S-01
        // value is valid again (after the user fixes the field on S-01), not only on dismissal.
        if self.mesh.showing_s01_field_banner()
            && crate::screens::geometry_workspace::first_invalid_s01_field(
                &self.geometry.domain,
                &self.geometry.refinement_boxes,
            )
            .is_none()
            && self.mesh.clear_s01_field_banner()
        {
            ctx.request_repaint();
        }

        // UIX-27: every shortcut comes from the keymap (`shortcuts.txt`, Settings > Shortcuts).
        if !modal_open {
            let fired = ctx.input(|i| self.keymap.pressed(i));
            for bound in fired {
                self.run_bound_command(bound, ctx);
            }
        }

        // TOR-04-pSBKRkN / TOR-04-bUeOlDv: the installations are looked for once at startup (on a
        // background thread), so the single one is chosen without opening Settings > OpenFOAM.
        if self.openfoam.detection == DetectionState::NotStarted {
            let wake_ctx = ctx.clone();
            self.openfoam
                .set_wake(std::sync::Arc::new(move || wake_ctx.request_repaint()));
            self.openfoam.start_detection();
            // BAS-16: this startup detection is the first-start check.
            self.setup_guide.watching = true;
        }
        // TOR-04-YpbpMsh: the convergence study uses the chosen installation too.
        self.history_trust.convergence.installation =
            self.openfoam.usable().map_err(|refusal| refusal.banner());

        self.report_write_failures();
        self.maybe_autosave_at(Instant::now());
        self.schedule_next_autosave(ctx);

        // TOR-04-alxx3vv / TOR-04-TOXhzlQ: the active run is polled every frame whichever tab
        // is showing, so its plot, history record, and convergence never wait on S-04 being
        // open — and a convergence opens Post-Processing from wherever the user is.
        self.poll_active_run(ctx);
        self.record_finished_queue_cases();
        if self.geometry.poll_material_point() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        self.drive_pipeline(ctx);

        // Keyboard & focus: a modal dialog disables every other control so Tab can only move
        // between the dialog's own controls.
        let modal_open = self.any_modal_open();
        self.geometry.modal_open = modal_open;
        // MIL-07: the handling marking stays in view above every tab while one is set.
        if let Some(banner) = self.marking.saved.banner() {
            egui::TopBottomPanel::top("handling_marking_banner").show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(banner).strong());
                });
            });
        }
        // UIX-12: the status bar: solver state, mesh size, unit system and autosave state.
        let status = self.status_items();
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                crate::widgets::shell::bar_frame(ctx)
                    .inner_margin(egui::Margin::symmetric(12.0, 4.0)),
            )
            .show(ctx, |ui| {
                let mid = theme::color32(theme::tokens_for(ui.visuals()).mid);
                ui.horizontal_wrapped(|ui| {
                    for (i, text) in status.all().iter().enumerate() {
                        if i > 0 {
                            ui.label(egui::RichText::new("\u{b7}").small().color(mid));
                        }
                        ui.label(egui::RichText::new(*text).small().color(mid));
                    }
                });
            });
        // The next-step bar: what to do now and one button to get there.
        let next = self.next_step();
        let mut go_next = None;
        egui::TopBottomPanel::bottom("next_step_bar")
            .exact_height(32.0)
            .frame(crate::widgets::shell::bar_frame(ctx))
            .show(ctx, |ui| {
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal_open, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some((tab, label)) = &next.button {
                            let button =
                                egui::Button::new(egui::RichText::new(label.as_str()).color(
                                    theme::color32(theme::tokens_for(ui.visuals()).on_accent),
                                ))
                                .fill(theme::color32(theme::tokens_for(ui.visuals()).accent));
                            if ui
                                .add(button)
                                .on_hover_text(ui_text::tr!("gui.open_the_next_step_of_the"))
                                .clicked()
                            {
                                go_next = Some(*tab);
                            }
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(next.message.as_str())
                                        .color(theme::color32(theme::tokens_for(ui.visuals()).mid)),
                                )
                                .truncate(),
                            );
                        });
                    });
                });
            });
        if let Some(tab) = go_next {
            self.active_tab = tab;
        }
        // The top bar: the mark, the Project menu, the command bar and the utility buttons.
        egui::TopBottomPanel::top("top_bar")
            .exact_height(42.0)
            .frame(crate::widgets::shell::bar_frame(ctx))
            .show(ctx, |ui| {
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal_open, |ui| {
                    let full = ui.max_rect();
                    let palette_shortcut = self
                        .keymap
                        .display_of(crate::keymap::Bound::Palette)
                        .unwrap_or_default();
                    let wide = full.width() >= 880.0;
                    let mut open_palette = false;
                    if wide {
                        let width = 360.0_f32.min(full.width() * 0.34);
                        open_palette = crate::widgets::shell::command_bar(
                            ui,
                            full.center().x,
                            width,
                            &palette_shortcut,
                        )
                        .clicked();
                    }
                    ui.horizontal_centered(|ui| {
                        // TOR-01-x9cOO3y: the brand mark is chrome, not a document heading: the
                        // page has exactly one `ui.heading`, rendered in the central panel.
                        crate::widgets::shell::logo(ui, 24.0);
                        ui.label(
                            egui::RichText::new("ORION")
                                .strong()
                                .size(16.0)
                                .color(theme::color32(theme::tokens_for(ui.visuals()).ink)),
                        );
                        ui.add_space(6.0);
                        self.project_menu(ui, ctx);
                        // The right-hand group sits at the right edge: the gap is the room left
                        // over, using the group's width from the last frame.
                        let text_w = |text: &str| {
                            ui.fonts(|f| {
                                f.layout_no_wrap(
                                    text.to_string(),
                                    egui::TextStyle::Button.resolve(ui.style()),
                                    egui::Color32::WHITE,
                                )
                                .size()
                                .x
                            })
                        };
                        let pad = 2.0 * ui.spacing().button_padding.x;
                        let gap = ui.spacing().item_spacing.x;
                        let estimate = text_w(&ui_text::tr!(
                            "gui.orion_v",
                            env = env!("CARGO_PKG_VERSION")
                        )) + pad
                            + text_w(ui_text::tr!("gui.help"))
                            + pad
                            + if self.compact_toolbar {
                                crate::widgets::tool_button::ICON_SIZE + pad
                            } else {
                                crate::widgets::tool_button::ICON_SIZE
                                    + 2.0
                                    + text_w(ui_text::tr!("gui.layouts"))
                                    + pad
                            }
                            + 2.0 * gap;
                        let right_width = estimate + 8.0;
                        ui.add_space((ui.available_width() - right_width).max(8.0));
                        if !wide
                            && tool_button::action_button(
                                ui,
                                Icon::Search,
                                ui_text::tr!("gui.search"),
                            )
                            .on_hover_text(ui_text::tr!(
                                "gui.search_or_run_a_command",
                                palette_shortcut = palette_shortcut
                            ))
                            .clicked()
                        {
                            open_palette = true;
                        }
                        // UIX-26: the layouts, one click from the main window.
                        if crate::widgets::tool_button::tool_button(
                            ui,
                            crate::widgets::tool_button::Icon::Layouts,
                            ui_text::tr!("gui.layouts"),
                            self.layouts_window.open,
                            self.compact_toolbar,
                            None,
                        )
                        .clicked()
                        {
                            self.layouts_window.open();
                        }
                        if tool_button::action_button(ui, Icon::Help, ui_text::tr!("gui.help"))
                            .on_hover_text(ui_text::tr!("gui.open_the_searchable_help_f1"))
                            .clicked()
                        {
                            self.help_window.open();
                        }
                        if ui
                            .button(ui_text::tr!("gui.orion_v", env = env!("CARGO_PKG_VERSION")))
                            .on_hover_text(ui_text::tr!(
                                "gui.open_the_about_window_version_licences"
                            ))
                            .clicked()
                        {
                            self.show_about = true;
                        }
                    });
                    if open_palette {
                        self.palette.open(ctx);
                    }
                });
            });
        // The workflow steps, each with its state in words (UIX-02 / UIX-18).
        egui::TopBottomPanel::top("workflow_bar")
            .exact_height(44.0)
            .frame(crate::widgets::shell::bar_frame(ctx))
            .show(ctx, |ui| {
                // TOR-01-4yTl4vG: the steps scroll sideways instead of clipping at the 1024px
                // minimum width.
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal_open, |ui| {
                    egui::ScrollArea::horizontal()
                        .id_source("workflow_steps_scroll")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let compact = self.compact_toolbar;
                                let states = self.workflow_states();
                                for (i, tab) in WORKFLOW_TABS.iter().enumerate() {
                                    // UIX-32 / UIX-27: the keymap's "Go to ..." shortcuts open
                                    // the steps.
                                    let tab_shortcut =
                                        self.keymap.display_of(crate::keymap::Bound::Command(
                                            crate::command_palette::CommandId::GoToTab(i),
                                        ));
                                    let state = states.get(i).map_or("", |s| s.label());
                                    let enabled = self.tab_enabled(i);
                                    let tip = match (enabled, &tab_shortcut) {
                                        (false, _) => Self::locked_step_reason(i).to_string(),
                                        (true, Some(key)) => format!("{tab} ({key})"),
                                        (true, None) => tab.to_string(),
                                    };
                                    let response = crate::widgets::shell::step(
                                        ui,
                                        &crate::widgets::shell::StepLook {
                                            icon: WORKFLOW_ICONS[i],
                                            label: tab,
                                            state,
                                            selected: self.active_tab == i,
                                            enabled,
                                            compact,
                                        },
                                        &tip,
                                    );
                                    // Issue #183: the discard confirmation removed the button
                                    // that opened it, so focus goes to the open screen's step.
                                    if self.active_tab == i
                                        && enabled
                                        && std::mem::take(&mut self.focus_active_tab)
                                    {
                                        response.request_focus();
                                    }
                                    if enabled && response.clicked() {
                                        self.active_tab = i;
                                    }
                                }
                            });
                        });
                });
            });

        // Issue #149 review: the held project save is shown for as long as it is held, drawn
        // from the flag itself — a later message on the banner slot cannot hide it.
        if self.history_hold {
            egui::TopBottomPanel::top("history_hold_strip").show(ctx, |ui| {
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal_open, |ui| {
                    ui.colored_label(ui.visuals().error_fg_color, HISTORY_HOLD_TITLE);
                    ui.label(ui_text::tr!(
                        "gui.the_change_history_cannot_be_written",
                        history_hold_reason = self.history_hold_reason
                    ));
                    if tool_button::action_button(ui, Icon::Save, SAVE_ANYWAY_LABEL.get()).clicked()
                    {
                        self.save_project();
                    }
                });
            });
        }

        // Issue #149 review: edits that no history and no marker records, kept until seen. Its own
        // strip: opening or recovering a project cannot overwrite it.
        if !self.unrecorded_history.is_empty() {
            egui::TopBottomPanel::top("unrecorded_history_strip").show(ctx, |ui| {
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal_open, |ui| {
                    ui.colored_label(ui.visuals().error_fg_color, UNRECORDED_TITLE);
                    if self.unrecorded_collapsed {
                        // Out of the way, but kept: the record is not cleared by hiding it.
                        if ui.button(UNRECORDED_SHOW_LABEL).clicked() {
                            self.unrecorded_collapsed = false;
                        }
                        return;
                    }
                    for u in &self.unrecorded_history {
                        ui.label(ui_text::tr!(
                            "gui.was_saved_with_its_change_history",
                            project_name = u.project_name,
                            edit_count = if u.edit_count() == 1 {
                                ui_text::tr!("gui.n_1_edit").to_string()
                            } else {
                                ui_text::tr!("gui.edits", edit_count = u.edit_count())
                            },
                            described = u.described()
                        ));
                    }
                    ui.label(ui_text::tr!("gui.the_history_could_not_be_written"));
                    ui.horizontal(|ui| {
                        if ui.button(UNRECORDED_HIDE_LABEL).clicked() {
                            self.unrecorded_collapsed = true;
                        }
                        let discard = ui.button(UNRECORDED_DISCARD_LABEL);
                        if discard.clicked() {
                            self.unrecorded_confirm_return = Some(discard.id);
                            self.unrecorded_confirm_open = true;
                            self.unrecorded_confirm_needs_focus = true;
                        }
                    });
                });
            });
        }
        self.render_unrecorded_confirm(ctx);

        // TOR-08-LkkHBWw and failed saves: banners shown above every tab.
        if self.recovery_banner.is_some()
            || self.project_banner.is_some()
            || self.export_note.is_some()
        {
            egui::TopBottomPanel::top("project_banners").show(ctx, |ui| {
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal_open, |ui| {
                    if let Some(note) = &self.export_note {
                        let mut dismiss = false;
                        ui.horizontal_wrapped(|ui| {
                            ui.label(note);
                            dismiss = ui.button(ui_text::tr!("gui.dismiss")).clicked();
                        });
                        if dismiss {
                            self.export_note = None;
                        }
                    }
                    if let Some(banner) = self.recovery_banner.clone() {
                        if ui
                            .push_id("recovery_banner", |ui| banner.ui(ui))
                            .inner
                            .clicked()
                        {
                            self.recovery_banner = None;
                        }
                    }
                    if let Some(banner) = self.project_banner.clone() {
                        let response = ui.push_id("project_banner", |ui| banner.ui(ui)).inner;
                        // UX Baseline: a cancelled confirmation returns focus to its invoker.
                        if std::mem::take(&mut self.refocus_project_banner) {
                            response.request_focus();
                        }
                        if response.clicked() {
                            let clicked = self.project_banner.take();
                            // Issue #149: the action belongs to the banner it was made for.
                            if let (Some(clicked), Some((banner, action))) =
                                (clicked, self.banner_action.take())
                            {
                                if clicked == banner {
                                    // Kept so Cancel in the confirmation can put it back.
                                    self.switch_confirm_banner =
                                        Some((banner.clone(), action.clone()));
                                    self.run_banner_action(action);
                                }
                            }
                        }
                    }
                });
            });
        }

        self.render_switch_confirm(ctx);
        // BAS-02 / RUN-07: closing the window while a solve runs asks first.
        if ctx.input(|i| i.viewport().close_requested()) && self.close_requested() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.render_close_confirm(ctx);
        self.render_unsaved_confirm(ctx);
        self.poll_save_as();
        self.poll_study_run();
        self.render_save_as_progress(ctx);
        if self.close_after_stop && !self.run_monitoring.is_running() {
            self.close_after_stop = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.close_after_study_cancel && self.study_run.is_none() {
            self.close_after_study_cancel = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // TOR-08-DCa18VD: a single generic hook catches every mutating action on every screen
        // without per-action special-casing — see `with_undo_snapshot`.
        let active_tab = self.active_tab;
        if self.previous_tab != Some(active_tab) {
            // Leaving Case Setup completes whatever field was still being edited there (its
            // widget is no longer drawn, so it can never report losing focus).
            if self.previous_tab == Some(2) {
                self.case_setup.commit_edits();
            }
            // TOR-06-euXu5ZG: entering History & Trust re-reads the log, so every edit made
            // since it was last shown is listed.
            if active_tab == 5 {
                self.history_trust_opened = false;
            }
            // TOR-05-jOrfkkV: entering Post-Processing re-checks the case folder for results.
            if active_tab == 4 {
                self.post_processing_entered = true;
            }
            // TOR-04-5XAwmFI: opening Run & Monitoring re-reads the project's Run History, so
            // headless runs recorded since it was last shown are listed.
            if active_tab == 3 {
                if let Err(problem) = self.run_monitoring.reload_history() {
                    tracing::error!("run history could not be reloaded");
                    self.run_monitoring.show_history_problem(ErrorBanner::new(
                        ui_text::tr!("gui.the_run_history_could_not_be", problem = problem),
                        ui_text::tr!("gui.close_other_programs_using_the_project_2"),
                        ui_text::tr!("gui.dismiss"),
                    ));
                }
            }
            self.previous_tab = Some(active_tab);
            // Written before the History & Trust log is re-read below.
            self.flush_state_history();
            self.flush_case_history();
        }
        self.with_undo_snapshot(|app| {
            egui::CentralPanel::default().show(ctx, |ui| {
                // Keyboard & focus: while a modal dialog is open, nothing behind it can take
                // focus or clicks.
                crate::widgets::skippable::add_enabled_ui_behind_modal(ui, modal_open, |ui| {
                    ui.heading(page_heading_for_tab(active_tab));
                    if active_tab == 0 {
                        let mut dock_state =
                            std::mem::replace(&mut app.dock_state, DockState::new(vec![]));
                        // Issue #123: the separator's grab zone stays inside its gutter (see
                        // `dock_style`), so a press at a panel's edge goes to the panel.
                        let dock_style = dock_style(
                            ui.style().as_ref(),
                            ui.ctx().pixels_per_point(),
                            theme::gutter_focus_color(&app.mode.tokens()),
                        );
                        DockArea::new(&mut dock_state)
                            .style(dock_style)
                            .tab_context_menus(false)
                            // A floating window's close button takes no hover text; each
                            // panel keeps its tab's close button, which has one.
                            .show_window_close_buttons(false)
                            .show_inside(ui, &mut GeometryDockViewer { app });
                        if let Some((panel, action)) = app.pending_panel_action.take() {
                            layouts::apply_panel_action(&mut dock_state, &panel, action);
                        }
                        layouts::note_floating(ui.ctx(), &dock_state, &mut app.floating_panels);
                        app.dock_state = dock_state;
                        return;
                    }
                    if active_tab == 5 {
                        // History & Trust owns its own single vertical scroll area
                        // (`HistoryTrust::scroll_area`, Epic KbcEj8T); wrapping it in a second
                        // vertical `ScrollArea` would nest two and break its layout.
                        app.lend_legacy_snapshots();
                        app.render_history_trust(ui);
                        app.take_back_legacy_snapshots();
                        return;
                    }
                    // Layout floor: every other tab's body scrolls instead of clipping at the
                    // 1024x768 minimum window size.
                    // F7 (full-app test): another tab, or another Case Setup step, starts at
                    // the top, not at the last page's scroll position.
                    let body_key = (active_tab, app.case_setup.step_index);
                    let mut body = egui::ScrollArea::vertical().auto_shrink([false, false]);
                    if app.body_scroll_key.replace(body_key) != Some(body_key) {
                        body = body.scroll_offset(egui::Vec2::ZERO);
                    }
                    body.show(ui, |ui| {
                        if active_tab == 1 {
                            app.render_mesh_workspace(ui, wgpu_render_state);
                        } else if active_tab == 2 {
                            app.render_case_setup_wizard(ui);
                        } else if active_tab == 3 {
                            app.render_run_monitoring(ui, wgpu_render_state);
                        } else if active_tab == 4 {
                            app.render_post_processing(ui, wgpu_render_state);
                        } else {
                            ui.label(ui_text::tr!("gui.this_workflow_area_is_built_by"));
                        }
                    });
                });
            });
            if active_tab == 1 {
                let (dir, name) = app.project_dir_and_name();
                app.mesh.render_override_dialog(ctx, &dir, &name);
            }
            app.run_monitoring.render_delete_confirm(ctx);
            app.run_monitoring.render_storage_confirm(ctx);
            if active_tab == 2 {
                let case_dir = app.mesh.case_dir.clone();
                app.case_setup.render_overwrite_confirm(ctx, &case_dir);
            }
            // RUN-09: "Clear and restart" starts the run once the user has confirmed.
            if app.run_monitoring.render_restart_confirm(ctx)
                && !app.run_monitoring.process_unconfirmed()
            {
                app.press_run();
            }
            if active_tab == 5 {
                app.lend_legacy_snapshots();
                app.history_trust
                    .render_dialogs(ctx, &mut app.case_setup, &app.mesh.case_dir);
                app.take_back_legacy_snapshots();
            }
            app.sync_project_core_count();
            // Issue #49 review: read after this frame's widgets ran, for the next edit's save.
            app.interaction_active = Self::interaction_in_progress(ctx);
        });
        self.flush_case_history();
        self.flush_settled_state_history(ctx);
        self.drive_history_requests(ctx);
        self.track_case_file_writes();

        if let Some(job) = &self.project_open {
            egui::Window::new(ui_text::tr!("gui.opening_title"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(ui_text::tr!("gui.opening_reading", name = job.name));
                    });
                });
        }

        // TOR-08-9pSr1Ek: the recovery prompt is drawn from here, over whichever tab is active.
        self.geometry.render_recover_modal(ctx);
        if let Some(choice) = self.geometry.recover_result.take() {
            self.handle_recover_result(choice);
        }

        // UIX-28: the command palette, over whichever tab is active.
        if self.palette.open {
            let mut palette = std::mem::take(&mut self.palette);
            let chosen = palette.ui(ctx, &|id| self.palette_unavailable(id), &|id| {
                self.keymap.display_of(crate::keymap::Bound::Command(id))
            });
            self.palette = palette;
            if let Some(id) = chosen {
                self.run_palette_command(id, ctx);
            }
        }

        self.render_example_picker(ctx);
        self.render_case_import_report(ctx);
        if self.show_about {
            // UX Baseline "Keyboard & focus": Escape closes the dialog (taken here, so a dialog
            // drawn after it does not close with it), and focus starts on its one button.
            let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            let first_frame = !self.about_focused;
            let mut check_updates = false;
            egui::Window::new(ui_text::tr!("gui.about_orion"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_max_width(ABOUT_DIALOG_WIDTH);
                    ui.label(about_dialog_version_text());
                    ui.label(ui_text::tr!(
                        "gui.theme",
                        label = self.general.saved.theme.label()
                    ));
                    ui.add(egui::Label::new(ABOUT_ORION_LICENCE).wrap());
                    // INT-20 / TOR-01-6mzIe5M: the OpenFOAM licence notice.
                    for line in ABOUT_OPENFOAM_NOTICE {
                        ui.add(egui::Label::new(line).wrap());
                    }
                    // GEO-02: the STEP reader's OpenCASCADE notice (LGPL-2.1).
                    ui.add(egui::Label::new(ABOUT_OPENCASCADE_NOTICE).wrap());
                    // INT-19: every library the build uses, with its licence.
                    let libraries = third_party_libraries();
                    egui::CollapsingHeader::new(format!(
                        "{ABOUT_LIBRARIES_HEADING} ({})",
                        libraries.len()
                    ))
                    .show_remembered(ui, "gui/about_libraries", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .show(ui, |ui| {
                                egui::Grid::new("about_libraries_grid").striped(true).show(
                                    ui,
                                    |ui| {
                                        for (name, version, licence) in &libraries {
                                            ui.label(format!("{name} {version}"));
                                            ui.label(*licence);
                                            ui.end_row();
                                        }
                                    },
                                );
                            });
                    });
                    // UIX-29: the fonts and pictures the build carries, with their licences.
                    let assets = bundled_assets();
                    egui::CollapsingHeader::new(format!(
                        "{ABOUT_ASSETS_HEADING} ({})",
                        assets.len()
                    ))
                    .id_source("about_assets")
                    .show_remembered(ui, "about/assets", |ui| {
                        egui::Grid::new("about_assets_grid")
                            .striped(true)
                            .show(ui, |ui| {
                                for (asset, source, licence) in &assets {
                                    ui.label(*asset)
                                        .on_hover_text(ui_text::tr!("gui.from", source = source));
                                    ui.label(*licence);
                                    ui.end_row();
                                }
                            });
                    });
                    if ui
                        .button(CHECK_UPDATES_LABEL)
                        .on_hover_text(ui_text::tr!("gui.look_for_a_newer_version_at"))
                        .clicked()
                    {
                        check_updates = true;
                    }
                    let close = ui
                        .button(ui_text::tr!("gui.close"))
                        .on_hover_text(ui_text::tr!("gui.close_the_about_window_escape"));
                    if first_frame {
                        close.request_focus();
                    }
                    if close.clicked() {
                        self.show_about = false;
                    }
                });
            self.about_focused = true;
            if check_updates {
                self.show_about = false;
                self.update.check(&self.settings, ctx, None);
            }
            if escape {
                self.show_about = false;
            }
        } else {
            self.about_focused = false;
        }

        // UIX-05: F1 opens the help; the help window closes with Escape.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.help_window.open();
        }
        self.help_window.show(ctx);
        // UIX-07: the first-start tour (Escape skips it).
        self.tour.show(ctx);

        // UIX-26: the Layouts window (Escape closes it).
        let layouts_action =
            self.layouts_window
                .show(ctx, &mut self.named_layouts, &self.dock_state);
        if let Some(layout) = layouts_action.apply {
            self.dock_state = layout;
        }
        if let Some((panel, action)) = layouts_action.panel {
            layouts::apply_panel_action(&mut self.dock_state, &panel, action);
        }

        // TOR-04-WPrADCJ: an "Open Settings" action on any banner this frame opens S-07, with
        // focus returning to that action when it closes.
        if let Some(invoker) = take_open_settings_request(ctx) {
            self.openfoam.open_screen(Some(invoker));
        }
        // S-07 is drawn over whichever tab is open. A changed choice is saved below.
        self.openfoam.project_name = self.open_project_name.clone();
        let settings_action = self.openfoam.render(ctx);
        if settings_action.choice_changed {
            self.save_project_installation();
        }
        // Settings pages: the tab strip on each page asks for another page; this page closes,
        // the other opens, and the control that opened Settings keeps the focus hand-over.
        let _general_action = self.general.render(ctx);
        let theme_action = self.theme_screen.render(ctx);
        self.handle_theme_action(theme_action, ctx);
        self.sync_general_into_settings();
        let all_settings_action = self.all_settings.render(ctx);
        if let Some(values) = all_settings_action.saved {
            self.save_settings(values);
        }
        if all_settings_action.reload {
            self.load_settings_file();
            self.all_settings
                .show_values(&self.settings, self.settings_problems.clone());
            self.all_settings.notice =
                Some(ui_text::tr!("gui.settings_reloaded_from_settings_txt").to_string());
        }
        // VER-23: any solver run counts; installing does not stop it.
        let run_active =
            self.run_monitoring.is_running() || self.history_trust.convergence.is_running();
        if self.update.render(ctx, run_active) {
            self.open_all_settings_screen(None);
        }
        if self.crash_prompt.render(ctx) {
            if let Some(dest) = rfd::FileDialog::new()
                .set_file_name("orion-crash-report.txt")
                .add_filter(ui_text::tr!("gui.text"), &["txt"])
                .save_file()
            {
                self.crash_prompt.save_to(&dest);
            }
        }
        let shortcuts_action = self.shortcuts.render(ctx);
        if let Some(keymap) = shortcuts_action.saved {
            self.apply_keymap(keymap);
        }
        if shortcuts_action.reload {
            self.reload_keymap();
            self.shortcuts
                .show_keymap(&self.keymap, self.keymap_problems.clone());
            self.shortcuts.notice =
                Some(ui_text::tr!("gui.shortcuts_reloaded_from_shortcuts_txt").to_string());
        }
        if let Some(page) = crate::widgets::settings_nav::take_request(ctx) {
            self.switch_settings_page(page);
        }
        // BAS-16: the first-start check's guide, once the startup detection has settled.
        self.setup_guide.update(
            &self.openfoam.detection,
            // A project on screen, being read, or waiting on the recovery prompt, which the
            // guide would cover.
            self.open_project_dir.is_some()
                || self.project_open.is_some()
                || self.geometry.recover_dialog_open,
        );
        let guide = self.setup_guide.render(ctx);
        if guide.check_again {
            self.openfoam.start_detection();
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if guide.open_settings {
            self.openfoam.open_screen(None);
        }

        // Last, so everything this frame changed (a project opened or recovered, the window
        // moved) is what gets saved.
        self.save_state_if_changed();
    }
}

/// TOR-01-3pa5mhK: the filter used on the native "Import Geometry…" file dialog. Pulled out
/// as a pure function so the filter configuration is testable without opening a real dialog
/// (which would block waiting on a human).
fn geometry_import_filter() -> (&'static str, &'static [&'static str]) {
    (
        ui_text::tr!("gui.geometry"),
        &["stl", "step", "stp", "igs", "iges", "obj", "ply", "scad"],
    )
}

/// Desktop conventions: the native "Open Project…" dialog's filter.
fn project_open_filter() -> (&'static str, &'static [&'static str]) {
    (ui_text::tr!("gui.orion_project"), &["json"])
}

/// TOR-04-5XAwmFI: `log_path` is read back from a persisted Run History JSON file on disk — a
/// hand-edited or otherwise tampered file could name a path outside the run's own case
/// directory. Returns the canonicalized log path only when it genuinely sits inside
/// `case_dir`'s canonical form; `None` otherwise (nothing is opened).
fn log_path_within_case_dir(
    log_path: &std::path::Path,
    case_dir: &std::path::Path,
) -> Option<PathBuf> {
    let canonical_log = log_path.canonicalize().ok()?;
    let canonical_case_dir = case_dir.canonicalize().ok()?;
    if canonical_log.starts_with(&canonical_case_dir) {
        Some(canonical_log)
    } else {
        None
    }
}

/// TOR-04-5XAwmFI: the solver log a Run History row opens — `record.log_path`, accepted only if
/// it is a `.log` file inside the record's own case directory (a headless run's case variant,
/// or an interactive run's case; `fallback_case_dir` only for records written before runs
/// recorded their case) and that directory really is an OpenFOAM case (has
/// `system/controlDict`). The history file is on disk and so tamperable; anything else is
/// refused with the problem and the next action.
fn resolve_run_log(
    record: &run_control::history::RunRecord,
    fallback_case_dir: &Path,
) -> Result<PathBuf, ErrorBanner> {
    let refuse = |problem: String| {
        Err(ErrorBanner::new(
            problem,
            ui_text::tr!("gui.run_the_case_again_to_write"),
            ui_text::tr!("gui.dismiss"),
        ))
    };
    let Some(log_path) = &record.log_path else {
        return Err(ErrorBanner::new(
            ui_text::tr!("gui.has_no_solver_log_yet", id = record.id),
            ui_text::tr!("gui.its_log_is_written_when_the"),
            ui_text::tr!("gui.dismiss"),
        ));
    };
    let case_dir = record.case_dir.as_deref().unwrap_or(fallback_case_dir);
    let is_log = log_path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("log"));
    if !is_log || !case_dir.join("system/controlDict").is_file() {
        return refuse(ui_text::tr!("gui.the_solver_log_of_is_not", id = record.id));
    }
    match log_path_within_case_dir(log_path, case_dir) {
        Some(path) => Ok(path),
        None => refuse(ui_text::tr!(
            "gui.the_solver_log_of_was_not",
            id = record.id
        )),
    }
}

/// Issue #151 review: the banner when a Run History log cannot be opened. It names the log by
/// its path relative to the case, which `resolve_run_log` has checked is inside the case folder.
fn run_log_open_banner(run_id: &str, cause: &str, log_path: &Path) -> ErrorBanner {
    ErrorBanner::new(
        ui_text::tr!(
            "gui.could_not_open_the_solver_log",
            run_id = run_id,
            cause = cause
        ),
        ui_text::tr!(
            "gui.open_in_the_case_folder_in",
            log_path = post_processing::foam_files::case_relative(log_path)
        ),
        ui_text::tr!("gui.dismiss"),
    )
}

/// Issue #151 review: the message when Notepad cannot start for the mesh log. It names the file
/// that was written (`mesh-run.log`), taken from the returned path.
#[cfg_attr(not(windows), allow(dead_code))]
fn mesh_log_open_problem(cause: &str, log_path: &Path) -> String {
    ui_text::tr!(
        "gui.could_not_open_the_log_in",
        cause = cause,
        log_path = post_processing::foam_files::case_relative(log_path)
    )
}

/// TOR-01-uC0G9EH: the text shown in the Help > About dialog, naming ORION's semantic
/// version. Pulled out as a pure function so it's testable with no window required.
fn about_dialog_version_text() -> String {
    ui_text::tr!("gui.orion_v", env = env!("CARGO_PKG_VERSION"))
}

/// INT-19: the About window's library list heading.
const ABOUT_LIBRARIES_HEADING: ui_text::Text = ui_text::text!("gui.about_libraries_heading");

/// INT-19: the libraries the shipped build uses (name, version, SPDX licence), generated from
/// the dependency graph and checked by `spec-check`'s `third_party_licences` test.
/// VER-15: the recorded licence of every third-party library; reviewer approval is separate.
const THIRD_PARTY_LICENCES: &str = include_str!("third_party_licences.txt");

/// VER-22: the About window's update button.
const CHECK_UPDATES_LABEL: ui_text::Text = ui_text::text!("gui.check_updates_label");
/// UIX-29: the About window's heading for fonts and pictures.
const ABOUT_ASSETS_HEADING: ui_text::Text = ui_text::text!("gui.about_assets_heading");

/// UIX-29 / INT-19: fonts, icon sets and pictures the build carries (asset, source, licence),
/// checked against what is shipped by `tests/brand_scan.rs`.
const BUNDLED_ASSETS: &str = include_str!("bundled_assets.txt");

fn bundled_assets() -> Vec<(&'static str, &'static str, &'static str)> {
    BUNDLED_ASSETS
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split('\t');
            Some((parts.next()?, parts.next()?, parts.next()?))
        })
        .collect()
}

fn third_party_libraries() -> Vec<(&'static str, &'static str, &'static str)> {
    THIRD_PARTY_LICENCES
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.splitn(3, '\t');
            Some((parts.next()?, parts.next()?, parts.next()?))
        })
        .collect()
}

/// The width the About dialog's text wraps at — inside the 1024 x 768 minimum window.
const ABOUT_DIALOG_WIDTH: f32 = 440.0;

/// The licence ORION itself is released under (the `LICENSE` file; `license` in Cargo.toml).
const ABOUT_ORION_LICENCE: ui_text::Text = ui_text::text!("gui.about_orion_licence");

/// INT-20 / TOR-01-6mzIe5M: what the About dialog says about OpenFOAM — its licence (version 3
/// or later), that it runs as a separate program, that ORION is not endorsed, and whose
/// trademark the name is (CLAUDE.md "Important Reminders").
const ABOUT_OPENFOAM_NOTICE: [ui_text::Text; 4] = [
    ui_text::text!("gui.orion_runs_openfoam_which_is_licensed"),
    ui_text::text!("gui.openfoam_runs_as_a_separate_program"),
    ui_text::text!("gui.orion_is_not_approved_or_endorsed"),
    ui_text::text!("gui.openfoam_is_a_registered_trademark_of"),
];

/// GEO-02: the STEP reader (`orion-step.exe`) links OpenCASCADE; its licence lets a user relink
/// that helper with a changed OpenCASCADE, which a separate executable makes possible.
const ABOUT_OPENCASCADE_NOTICE: ui_text::Text = ui_text::text!("gui.about_opencascade_notice");

/// TOR-01-x9cOO3y: the single page heading shown in the central panel for a given workflow-bar
/// tab — the window title (below) contains this same text, and exactly one `ui.heading` call
/// in `update()` renders it, so the title and the page's one H1 always agree.
fn page_heading_for_tab(tab: usize) -> &'static str {
    match tab {
        0 => ui_text::tr!("gui.geometry_workspace"),
        _ => WORKFLOW_TABS[tab.min(WORKFLOW_TABS.len() - 1)].get(),
    }
}

/// TOR-01-x9cOO3y: the window title for a given workflow-bar tab index.
fn window_title_for_tab(tab: usize) -> String {
    ui_text::tr!("gui.orion", tab = page_heading_for_tab(tab))
}

/// TOR-01-xluKxx4: when reduced motion is on, zero out `egui`'s animation time so no transition
/// plays longer than one frame — the exact mutation `update()` applies every frame, and what
/// this crate's test calls directly instead of duplicating.
/// The colours eframe's system theme names.
fn mode_from_theme(theme: eframe::Theme) -> Mode {
    match theme {
        eframe::Theme::Dark => Mode::Dark,
        eframe::Theme::Light => Mode::Light,
    }
}

/// Whether the visuals on `ctx` are the app's own for `mode` (`theme::egui_visuals`): eframe
/// resets them to plain egui's when Windows changes its theme, which this sees (the panel
/// colour is ours, or it is not).
fn visuals_are_ours(ctx: &egui::Context, mode: Mode) -> bool {
    let visuals = ctx.style().visuals.clone();
    let ours = crate::theme_file::visuals(mode);
    visuals.panel_fill == ours.panel_fill && visuals.error_fg_color == ours.error_fg_color
}

/// Issue #123: egui lets a press within `interact_radius` (5 points) of a small click-and-drag
/// widget go to that widget instead of the big drag background under the pointer. For the dock
/// separator that means a press up to 5 points inside a panel grabs the gutter beside it (and
/// starts no box selection or panel drag). The radius is therefore 0 only where it does harm: a
/// press inside a dock panel's body within `GUTTER_REACH` of a gutter. Everywhere else egui's
/// default stays, so small controls (checkboxes, sliders, tab close buttons) keep their snap.
const GUTTER_REACH: f32 = 5.0;

/// Whether `pos` is inside a panel's body (not its tab bar) and within `GUTTER_REACH` of a gutter,
/// by the rectangles egui_dock laid out last frame.
fn inside_a_panel_beside_a_gutter(dock: &DockState<String>, pos: egui::Pos2) -> bool {
    use egui_dock::Node;
    let mut in_a_body = false;
    let mut beside_a_gutter = false;
    for node in dock.main_surface().iter() {
        match node {
            Node::Leaf { viewport, .. } => in_a_body |= viewport.contains(pos),
            Node::Horizontal { rect, fraction } => {
                let x = rect.min.x + rect.width() * fraction;
                let band = egui::Rect::from_min_max(
                    egui::pos2(x - DOCK_SEPARATOR_WIDTH / 2.0, rect.min.y),
                    egui::pos2(x + DOCK_SEPARATOR_WIDTH / 2.0, rect.max.y),
                );
                beside_a_gutter |= band.distance_to_pos(pos) <= GUTTER_REACH;
            }
            Node::Vertical { rect, fraction } => {
                let y = rect.min.y + rect.height() * fraction;
                let band = egui::Rect::from_min_max(
                    egui::pos2(rect.min.x, y - DOCK_SEPARATOR_WIDTH / 2.0),
                    egui::pos2(rect.max.x, y + DOCK_SEPARATOR_WIDTH / 2.0),
                );
                beside_a_gutter |= band.distance_to_pos(pos) <= GUTTER_REACH;
            }
            Node::Empty => {}
        }
    }
    in_a_body && beside_a_gutter
}

/// Sets egui's snap radius for this frame's hit test (it reads the style as the frame begins, so
/// this runs from `raw_input_hook`): 0 inside a panel beside a gutter, egui's default elsewhere.
/// The position is the press origin while a button is down, else the pointer's latest position.
fn set_interact_radius(
    ctx: &egui::Context,
    dock: &DockState<String>,
    on_dock_tab: bool,
    raw: &egui::RawInput,
) {
    let pointer = raw
        .events
        .iter()
        .rev()
        .find_map(|e| match e {
            egui::Event::PointerMoved(pos) | egui::Event::PointerButton { pos, .. } => Some(*pos),
            _ => None,
        })
        .or_else(|| ctx.input(|i| i.pointer.latest_pos()));
    let position = ctx
        .input(|i| {
            i.pointer
                .any_down()
                .then(|| i.pointer.press_origin())
                .flatten()
        })
        .or(pointer);
    let wanted = if on_dock_tab && position.is_some_and(|p| inside_a_panel_beside_a_gutter(dock, p))
    {
        0.0
    } else {
        egui::Style::default().interaction.interact_radius
    };
    if ctx.style().interaction.interact_radius != wanted {
        ctx.style_mut(|style| style.interaction.interact_radius = wanted);
    }
}

/// UIX-32: tooltips show within 500 ms of the pointer resting on a control.
fn apply_tooltip_delay(ctx: &egui::Context) {
    let wanted = crate::widgets::tool_button::TOOLTIP_DELAY_SECONDS;
    if ctx.style().interaction.tooltip_delay != wanted {
        ctx.style_mut(|style| style.interaction.tooltip_delay = wanted);
    }
}

fn apply_reduced_motion(ctx: &egui::Context, reduced_motion: bool) {
    if reduced_motion {
        ctx.style_mut(|style| style.animation_time = 0.0);
    }
}

/// TOR-01-xluKxx4: honors the Windows "client area animation" setting. Non-Windows hosts (CI
/// build matrix, developer machines) default to motion enabled.
fn detect_reduced_motion() -> bool {
    #[cfg(windows)]
    {
        use std::os::raw::c_void;
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut enabled: i32 = 1;
        let ok = unsafe {
            windows_sys_user32_system_parameters_info(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut enabled as *mut i32 as *mut c_void,
                0,
            )
        };
        ok && enabled == 0
    }
    #[cfg(not(windows))]
    false
}

#[cfg(windows)]
extern "system" {
    #[link_name = "SystemParametersInfoW"]
    fn windows_sys_user32_system_parameters_info(
        ui_action: u32,
        ui_param: u32,
        pv_param: *mut std::os::raw::c_void,
        f_win_ini: u32,
    ) -> bool;
}

impl eframe::App for OrionApp {
    /// Keyboard & focus: while a modal dialog is open, Tab is handled by the dialog itself so
    /// focus can never leave it.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        set_interact_radius(ctx, &self.dock_state, self.active_tab == 0, raw_input);
        if self.unrecorded_confirm_open {
            self.unrecorded_confirm_focus.filter_input(raw_input);
        }
        if self.switch_confirm.is_some() {
            self.switch_confirm_focus.filter_input(raw_input);
        }
        if self.close_confirm_open {
            self.close_confirm_focus.filter_input(raw_input);
        }
        if self.unsaved_confirm.is_some() {
            self.unsaved_confirm_focus.filter_input(raw_input);
        }
        if let Some(picker) = &mut self.example_picker {
            picker.filter_input(raw_input);
        }
        self.mesh.filter_modal_input(raw_input);
        self.geometry.filter_recover_modal_input(raw_input);
        self.run_monitoring.filter_modal_input(raw_input);
        self.case_setup.filter_modal_input(raw_input);
        self.study_results.filter_modal_input(raw_input);
        self.history_trust.filter_modal_input(raw_input);
        self.history_trust.convergence.filter_modal_input(raw_input);
        self.openfoam.filter_modal_input(raw_input);
        self.general.filter_modal_input(raw_input);
        self.shortcuts.filter_modal_input(raw_input);
        self.all_settings.filter_modal_input(raw_input);
        self.update.filter_modal_input(raw_input);
        self.crash_prompt.filter_modal_input(raw_input);
        self.theme_screen.filter_modal_input(raw_input);
        self.setup_guide.filter_modal_input(raw_input);
    }

    /// TOR-08-9pSr1Ek: called only on a clean shutdown (never on a force-kill or power cut) —
    /// every queued save (project and app state) is finished first, then the lock file is
    /// removed: exactly what lets the *next* launch tell a clean exit apart from an unclean one.
    fn on_exit(&mut self, _gl: Option<&glow::Context>) {
        // Epic czhzI0d: a roll-back or suppression under way is let finish (all or nothing).
        if let Some(job) = self.history_job.take() {
            let _ = job.handle.join();
        }
        // A project still being read may be undoing an interrupted history action: let it finish.
        if let Some(job) = self.project_open.take() {
            let _ = job.handle.join();
        }
        self.flush_state_history();
        // INT-07: a link still unwritten, or being written, lands before the process ends.
        self.finish_cad_link_save();
        self.save_cad_link_if_unsaved();
        self.finish_cad_link_save();
        // BAS-02: the project file is not written here — the user already chose Save or Discard
        // for any unsaved changes when the window was asked to close.
        if let Some(job) = self.save_as_job.take() {
            job.cancel();
            let _ = job.wait();
        }
        self.writer.flush();
        self.save_state_if_changed();
        if let Some(saver) = &mut self.state_saver {
            saver.flush();
        }
        if let Some(lock) = self.project_lock.take() {
            lock.release();
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.attach_native_menu_if_needed(ctx, frame);
        self.note_system_theme(frame.info().system_theme);
        let wgpu_render_state = frame.wgpu_render_state().cloned();
        if let Some(seconds) = frame.info().cpu_usage {
            self.last_frame_cost = std::time::Duration::from_secs_f32(seconds.max(0.0));
        }
        self.ui_frame(ctx, wgpu_render_state.as_ref());
        // Issue #146: the first completed frame says so, with the window's state, so a system
        // check can tell a process that is drawing from one that is not.
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            tracing::info!("{FIRST_FRAME_DRAWN} ({})", window_note(ctx));
        }
    }
}

/// Issue #149 review: edits saved in a project whose change history could not take them and
/// whose marker file could not be written either. Kept in the app's own state file (another
/// folder), so the next launch can still say that the history is behind, and by what.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct UnrecordedHistory {
    project_dir: PathBuf,
    project_name: String,
    edits: Vec<String>,
    /// How many edits there were in all: `edits` holds only the first few descriptions. 0 in a
    /// state file written before this was kept, meaning `edits.len()`.
    #[serde(default)]
    total_edits: usize,
    /// Read from the state file at launch, not made by this run: such an entry stays until the
    /// user has seen it (the strip's button), however the project is opened or recovered.
    #[serde(default)]
    earlier_session: bool,
}

impl UnrecordedHistory {
    /// How many edits are missing from the project's history, whatever was listed.
    fn edit_count(&self) -> usize {
        self.total_edits.max(self.edits.len())
    }

    /// The edits named, with "and N more" when there were more than were kept.
    fn described(&self) -> String {
        let more = self.edit_count() - self.edits.len();
        if more == 0 {
            self.edits.join("; ")
        } else {
            ui_text::tr!("gui.and_more", edits = self.edits.join("; "), more = more)
        }
    }
}

/// Issue #149 review: the strip shown while the project save is held.
const HISTORY_HOLD_TITLE: ui_text::Text = ui_text::text!("gui.history_hold_title");
const SAVE_ANYWAY_LABEL: ui_text::Text = ui_text::text!("gui.save_anyway_label");
/// BAS-02: the title-bar marker of unsaved changes (the Windows convention, as in Notepad).
const UNSAVED_MARKER: &str = "*";
/// BAS-02: the prompt shown before unsaved changes would be lost, and its three choices.
const UNSAVED_CONFIRM_TITLE: ui_text::Text = ui_text::text!("gui.unsaved_confirm_title");
const UNSAVED_SAVE: ui_text::Text = ui_text::text!("gui.save_menu_text");
const UNSAVED_DISCARD: ui_text::Text = ui_text::text!("gui.unsaved_discard");
/// BAS-01: the Save As progress dialog.
const SAVE_AS_PROGRESS_TITLE: ui_text::Text = ui_text::text!("gui.save_as_progress_title");
/// BAS-02 / RUN-07: the confirmation shown when the window is closed during a solve.
const CLOSE_CONFIRM_TITLE: ui_text::Text = ui_text::text!("gui.close_confirm_title");
const CLOSE_CONFIRM_STOP: ui_text::Text = ui_text::text!("gui.close_confirm_stop");
const CLOSE_CONFIRM_KEEP: ui_text::Text = ui_text::text!("gui.close_confirm_keep");
const CLOSE_CONFIRM_STOP_NOW: ui_text::Text = ui_text::text!("gui.close_confirm_stop_now");
/// Issue #149 review: the strip for edits no history and no marker records.
const UNRECORDED_TITLE: ui_text::Text = ui_text::text!("gui.unrecorded_title");
const UNRECORDED_HIDE_LABEL: ui_text::Text = ui_text::text!("gui.unrecorded_hide_label");
const UNRECORDED_SHOW_LABEL: ui_text::Text = ui_text::text!("gui.unrecorded_show_label");
const UNRECORDED_DISCARD_LABEL: ui_text::Text = ui_text::text!("gui.unrecorded_discard_label");
const UNRECORDED_CONFIRM_TITLE: ui_text::Text = ui_text::text!("gui.unrecorded_confirm_title");
const UNRECORDED_CONFIRM_LABEL: ui_text::Text = ui_text::text!("gui.unrecorded_confirm_label");

/// What a project banner's one action does, when it is more than "Dismiss" (issue #149).
#[derive(Clone, Debug)]
enum BannerAction {
    /// A switch to another project was refused because the open project's change history could
    /// not be written: asks to save the open project as it is and switch.
    SaveAnywayAndSwitch(SwitchTarget),
    /// REL-10: the project file is damaged: set it aside and open the newest backup instead.
    OpenBackup {
        dir: PathBuf,
        name: String,
        backup: PathBuf,
    },
}

/// REL-10: the button that opens a damaged project's newest backup.
/// PHY-33: the study's warm-start switch.
pub const WARM_START_LABEL: ui_text::Text = ui_text::text!("gui.warm_start_label");
const WARM_START_NOTE: ui_text::Text = ui_text::text!("gui.warm_start_note");

pub const OPEN_BACKUP_LABEL: ui_text::Text = ui_text::text!("gui.open_backup_label");

/// The project a refused switch was going to (issue #149).
#[derive(Clone, Debug)]
enum SwitchTarget {
    Open { dir: PathBuf, name: String },
    New { project: crate::project::Project },
}

/// Issue #149: the project's lock file could not be examined, so the project is not opened on a
/// guess about whether another window has it.
fn lock_unreadable_banner(name: &str, error: &std::io::Error) -> ErrorBanner {
    ErrorBanner::new(
        ui_text::tr!(
            "gui.could_not_open_project_its_lock",
            name = name,
            error = error
        ),
        ui_text::tr!("gui.check_that_the_project_folder_is"),
        ui_text::tr!("gui.dismiss"),
    )
}

/// VER-18 / ARC-08: the banner for a project file saved by a newer ORION (a format version
/// above the one this build writes). The file is left as it is.
fn newer_format_banner(name: &str, error: &std::io::Error) -> ErrorBanner {
    ErrorBanner::new(
        ui_text::tr!("gui.could_not_open_project_2", name = name, error = error),
        ui_text::tr!(
            "gui.open_it_in_the_newer_orion",
            env = env!("CARGO_PKG_VERSION")
        ),
        ui_text::tr!("gui.dismiss"),
    )
}

impl OrionApp {
    fn open_import_dialog(&mut self) {
        let (name, extensions) = geometry_import_filter();
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(name, extensions)
            .pick_file()
        {
            self.geometry.begin_import(&path);
        }
    }

    /// INT-07: writes the CAD link beside the project file once there is a project to hold it.
    ///
    /// BAS-08: the write is flushed to the disk, which can wait for hundreds of milliseconds
    /// behind other writes (a large model has often just been read or written), so it runs on
    /// its own thread. One save runs at a time, so a later link never lands before an earlier one.
    fn save_cad_link_if_unsaved(&mut self) {
        if !self.geometry.cad_link_unsaved {
            return;
        }
        if self
            .cad_link_save
            .as_ref()
            .is_some_and(|save| !save.is_finished())
        {
            // Still unsaved: a later frame takes it.
            return;
        }
        let (Some(dir), Some(name), Some(link)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
            self.geometry.cad_link.clone(),
        ) else {
            return;
        };
        // A failed save is logged and not retried every frame.
        self.geometry.cad_link_unsaved = false;
        self.cad_link_save = Some(std::thread::spawn(move || {
            if let Err(e) = crate::cad_link::save(&dir, &name, &link) {
                tracing::warn!("the link to the CAD file could not be saved: {e}");
            }
        }));
    }

    /// Waits for the CAD link being written, if one is.
    fn finish_cad_link_save(&mut self) {
        if let Some(save) = self.cad_link_save.take() {
            let _ = save.join();
        }
    }

    #[cfg(test)]
    pub(crate) fn save_cad_link_if_unsaved_for_test(&mut self) {
        self.save_cad_link_if_unsaved();
        self.finish_cad_link_save();
    }

    fn render_geometry_workspace(&mut self, ui: &mut egui::Ui) {
        self.save_cad_link_if_unsaved();
        match self.geometry.state {
            ScreenState::Empty => {
                let (_label, button) = GeometryWorkspace::render_empty_state(ui);
                if button.clicked() {
                    self.open_import_dialog();
                }
                // F13: the examples are one click away from the first screen.
                let example_label = ui_text::tr!("example_library.empty_state_button");
                let example = match tool_button::action_icon(example_label) {
                    Some(icon) => {
                        tool_button::with_icon(ui, icon, example_label, None, |ui, t| ui.button(t))
                    }
                    None => ui.button(example_label),
                }
                .on_hover_text(ui_text::tr!("example_library.empty_state_hover"));
                if example.clicked() {
                    self.open_example_picker(Some(example.id));
                }
                self.geometry.render_import_unit(ui);
                self.geometry.render_step_tolerance(ui);
                match crate::recent_projects::render(ui, &self.recent_projects) {
                    Some(RecentAction::Open(entry)) => {
                        self.project_banner = self.open_project_at(&entry.dir, &entry.name).err();
                    }
                    Some(RecentAction::Remove(entry)) => {
                        self.recent_projects.remove(&entry.dir, &entry.name);
                    }
                    None => {}
                }
            }
            ScreenState::Loading => {
                if !self.geometry.poll_import() {
                    let elapsed = self
                        .geometry
                        .import_started_at
                        .map(|t| Instant::now().duration_since(t))
                        .unwrap_or_default();
                    let (cancel_clicked, _cancel_response) =
                        GeometryWorkspace::render_loading_state(ui, elapsed);
                    if cancel_clicked {
                        self.geometry.cancel_import();
                    }
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
            ScreenState::Error => {
                let banner = self
                    .geometry
                    .error
                    .clone()
                    // not-ui-text: WSL distribution name
                    .unwrap_or_else(|| ErrorBanner::wsl2_unreachable("Ubuntu"));
                if banner.ui(ui).clicked() && banner.action_label == RETRY_LABEL {
                    self.geometry.error = None;
                    self.geometry.state = ScreenState::Empty;
                    self.open_import_dialog();
                }
            }
            ScreenState::Populated => {
                // INT-07: the geometry's CAD file changed on disk (or went missing).
                if self.geometry.look_at_cad_file() {
                    ui.ctx().request_repaint();
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1));
                let linked_name = self
                    .geometry
                    .cad_link
                    .as_ref()
                    .map(|l| l.file_name())
                    .unwrap_or_default();
                match crate::widgets::cad_link_notice::show(
                    ui,
                    &self.geometry.cad_check,
                    &linked_name,
                ) {
                    Some(crate::widgets::cad_link_notice::Choice::Update) => {
                        self.geometry.update_from_cad_file();
                    }
                    Some(crate::widgets::cad_link_notice::Choice::Keep) => {
                        self.geometry.keep_geometry_over_cad_file();
                    }
                    None => {}
                }
                // The 3D view takes the panel; the tools stand in a column on its right. The
                // view is laid out first, so Tab visits it before the tools.
                let total = ui.available_rect_before_wrap().intersect(ui.clip_rect());
                let gap = 12.0;
                let tools_width = (total.width() * 0.34)
                    .clamp(280.0, 420.0)
                    .min(total.width() * 0.5);
                let view_rect = egui::Rect::from_min_max(
                    total.min,
                    egui::pos2(total.max.x - tools_width - gap, total.max.y),
                );
                let tools_rect = egui::Rect::from_min_max(
                    egui::pos2(total.max.x - tools_width, total.min.y),
                    total.max,
                );
                ui.allocate_ui_at_rect(view_rect, |ui| {
                    egui::ScrollArea::vertical()
                        .id_source("geometry_view_column")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // Nothing in the column may ask for more width than it has.
                            ui.set_max_width(view_rect.width() - 14.0);
                            self.geometry.render_populated(
                                ui,
                                crate::screens::geometry_workspace::PopulatedPart::Viewport,
                            );
                        });
                });
                ui.allocate_ui_at_rect(tools_rect, |ui| {
                    egui::ScrollArea::vertical()
                        .id_source("geometry_tools_column")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_max_width(tools_rect.width() - 14.0);
                            self.geometry.render_populated(
                                ui,
                                crate::screens::geometry_workspace::PopulatedPart::Tools,
                            );
                        });
                });
            }
        }
        let show_buttons = self.geometry.state != ScreenState::Populated;

        if cfg!(debug_assertions)
            && show_buttons
            && ui
                .button(ui_text::tr!("gui.simulate_wsl2_error"))
                .on_hover_text(ui_text::tr!("gui.debug_builds_only_shows_the_error"))
                .clicked()
        {
            self.simulate_wsl2_error_debug(ui);
        }

        self.render_project_buttons_and_new_project_dialog(ui, show_buttons);
    }

    /// UIX-36: the Mesh Workspace view picks from the geometry (its patches as parts) and,
    /// once there is a mesh, its cells. Rebuilt only when one of them changes.
    fn sync_mesh_pick_scene(&mut self) {
        let Some(mesh) = &self.geometry.imported_mesh else {
            self.viewport.set_pick_scene(None);
            self.mesh_pick_key = None;
            return;
        };
        let topology = self.mesh.pick_topology();
        let key = (
            self.geometry.mesh_revision,
            self.geometry
                .patches
                .patches
                .iter()
                .map(|p| p.face_indices.len() + 1)
                .sum(),
            topology
                .as_ref()
                .map_or(0, |t| std::sync::Arc::as_ptr(t) as usize),
        );
        if self.mesh_pick_key == Some(key) {
            return;
        }
        if let Some((building, job)) = self.mesh_pick_job.take() {
            if building == key {
                if job.is_finished() {
                    // A build that failed is not retried every frame.
                    self.show_mesh_pick_scene(key, job.join().ok());
                } else {
                    self.mesh_pick_job = Some((building, job));
                }
                return;
            }
        }
        let large = mesh.triangles.len() >= GeometryWorkspace::BACKGROUND_PICK_SCENE_TRIANGLES;
        let named: Vec<(String, Vec<u32>)> = self
            .geometry
            .patches
            .patches
            .iter()
            .map(|p| (p.name.clone(), p.face_indices.clone()))
            .collect();
        // BAS-08: building the scene of a large surface takes seconds, so it runs on its own
        // thread, and the view picks nothing until it arrives.
        if large {
            if let Some(shared) = self.geometry.shared_mesh() {
                self.viewport.set_pick_scene(None);
                let job = std::thread::spawn(move || {
                    let cells = topology.map(crate::picking::CellScene::new);
                    crate::picking::PickScene::new((*shared).clone(), &named, cells)
                });
                self.mesh_pick_job = Some((key, job));
            }
            return;
        }
        let cells = topology.map(crate::picking::CellScene::new);
        let scene = crate::picking::PickScene::new(mesh.clone(), &named, cells);
        self.show_mesh_pick_scene(key, Some(scene));
    }

    fn show_mesh_pick_scene(
        &mut self,
        key: (u64, usize, usize),
        scene: Option<crate::picking::PickScene>,
    ) {
        self.viewport.set_pick_scene(scene.map(std::sync::Arc::new));
        self.viewport.clear_selection();
        self.mesh_pick_key = Some(key);
    }

    /// UIX-35: the query panel's rows for a pick in the Mesh Workspace view: the mesh (in the
    /// project's unit), its patches, and the loaded results' values when they are for this mesh.
    pub(crate) fn query_rows(
        &mut self,
        selection: &crate::picking::Selection,
    ) -> Vec<(String, String)> {
        let topology = self.mesh.pick_topology();
        let patches = meshing::patch_faces::read_boundary(&self.mesh.case_dir).unwrap_or_default();
        let unit = self.mesh.length_unit.map_or("", |u| u.label());
        let fields = match (&selection.picked, &topology) {
            (crate::picking::Picked::Cell(cell), Some(t))
                if self.post_processing.case_dir == self.mesh.case_dir
                    && self.post_processing.cell_count() == t.n_cells() =>
            {
                self.post_processing.cell_field_values(*cell)
            }
            _ => None,
        };
        let scene = self.viewport.pick_scene().cloned();
        crate::cell_query::rows(
            selection,
            scene.as_deref(),
            topology.as_deref(),
            &patches,
            unit,
            fields,
        )
    }

    /// UIX-35: the query panel under the Mesh Workspace view, with Close.
    fn render_mesh_query(&mut self, ui: &mut egui::Ui) {
        let Some(rows) = &self.mesh_query else {
            return;
        };
        let mut close = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(crate::cell_query::QUERY_HEADING);
                if ui
                    .button(ui_text::tr!("gui.close"))
                    .on_hover_text(ui_text::tr!("gui.close_this_cell_and_point_query"))
                    .clicked()
                {
                    close = true;
                }
            });
            egui::Grid::new("mesh_query_grid")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for (label, value) in rows {
                        ui.label(label.as_str());
                        ui.label(value.as_str());
                        ui.end_row();
                    }
                });
        });
        if close {
            self.mesh_query = None;
        }
    }

    /// UIX-36: arms `target` in the Mesh Workspace view, or disarms it when already armed.
    fn arm_mesh_pick(&mut self, target: crate::picking::PickTarget) {
        if self.mesh_pick_armed == Some(target) {
            self.mesh_pick_armed = None;
            self.viewport.set_pick_mode(None);
        } else {
            self.mesh_pick_armed = Some(target);
            self.viewport.set_pick_mode(Some(target.modes()[0]));
            self.mesh_pick_note = None;
        }
    }

    /// UIX-36: fills the armed input from a new pick in the Mesh Workspace view.
    fn apply_mesh_pick(&mut self) {
        use crate::picking::{PickTarget, Picked};
        if self.viewport.pick_mode().is_none() {
            self.mesh_pick_armed = None;
        }
        let Some(selection) = self.viewport.take_new_selection() else {
            return;
        };
        let Some(target) = self.mesh_pick_armed.take() else {
            // UIX-35: a pick nothing is waiting for opens the query panel.
            self.mesh_query = Some(self.query_rows(&selection));
            return;
        };
        self.mesh_query = None;
        self.mesh_pick_note = Some(match (target, &selection.picked) {
            (PickTarget::CellSet, Picked::Cell(cell)) => match self.mesh.pick_cell_set(*cell) {
                Ok(name) => ui_text::tr!("gui.showing_cell_set", name = name),
                Err(problem) => problem,
            },
            (PickTarget::ZoneBox(_) | PickTarget::ZoneCoordinates { .. }, _) => {
                if self.mesh.resolution.apply_pick(target, &selection) {
                    ui_text::tr!("gui.set_from_the_pick", describe = target.describe())
                } else {
                    ui_text::tr!("gui.that_pick_does_not_fit", describe = target.describe())
                }
            }
            _ => ui_text::tr!("gui.that_pick_does_not_fit", describe = target.describe()),
        });
        self.viewport.set_pick_mode(None);
    }

    /// TOR-02-yyvFKQN / TOR-02-eWkXWt8 / TOR-02-8ZWRzWX / TOR-02-O3QQncJ / TOR-02-Yo3vqyT /
    /// TOR-02-tJ0k0k0 / TOR-02-JUj2d4X: the Mesh Workspace. The screen's own states are drawn
    /// by `MeshWorkspace::render_screen`; this adds the 3D viewport (with the selected check's
    /// failed cells highlighted) above the Populated table, and carries out the actions that
    /// need the geometry, the real backend, or the OS. Issue #55: the resolution fields follow
    /// the current geometry (TOR-02-uCWaKpo), and "Browse…" on a closed-surface zone opens the
    /// native STL dialog (TOR-02-MJCfHfs).
    fn render_mesh_workspace(
        &mut self,
        ui: &mut egui::Ui,
        render_state: Option<&egui_wgpu::RenderState>,
    ) {
        // Issue #55: the resolution fields show lengths in the project's unit (seen on screen:
        // before this, the unit reached the Mesh Workspace only when a run started).
        // Issue #101 review: a mesher that could not be confirmed stopped marks the case; the
        // way back is offered here too (the Run & Monitor tab may not be reachable).
        // Cards read best at a line length of about a screen, not across a 4K window.
        ui.set_max_width(ui.available_width().min(1200.0));
        if crate::widgets::unconfirmed_banner::show(ui, &self.mesh.case_dir) {
            self.run_monitoring.acknowledge_process_gone();
        }
        self.mesh.length_unit = self.geometry.length_units().map(Into::into);
        // Epic czhzI0d (TOR-06-7j3FtMm): the out-of-date-mesh text.
        crate::widgets::out_of_date_notice::show(ui, self.mesh.out_of_date.as_ref());
        if let Some(mesh) = &self.geometry.imported_mesh {
            self.mesh.resolution.sync_cached(
                mesh,
                self.geometry.mesh_revision,
                &self.geometry.domain,
                &self.geometry.patches,
                &self.geometry.refinement_boxes,
            );
        }
        // GEO-13: the typed refinement shapes are drawn over the geometry at their typed size,
        // before meshing too (the viewport shows then whenever there is a shape to draw).
        let outlines = self.mesh.outlines();
        let tokens = crate::theme::tokens_for(ui.visuals());
        let zone_color = crate::theme::color32(tokens.cut_plane);
        let shell_color = crate::theme::color32(tokens.mesh_highlight);
        self.viewport.set_outlines(
            outlines
                .iter()
                .flat_map(|(name, lines)| {
                    let color = if name.starts_with("Shell ") {
                        shell_color
                    } else {
                        zone_color
                    };
                    lines
                        .iter()
                        .map(move |l| (l.iter().map(|p| p.map(|v| v as f32)).collect(), color))
                })
                .collect(),
        );
        let populated = self.mesh.state == MeshScreenState::Populated;
        self.sync_mesh_pick_scene();
        let picking = self.viewport.pick_mode().is_some();
        // F19 (full-app test): a case imported from OpenFOAM, or a mesh imported from gmsh, has
        // no geometry surface, so the view draws the mesh's own boundary faces instead.
        let boundary = if populated && self.geometry.imported_mesh.is_none() {
            self.mesh.boundary_view()
        } else {
            None
        };
        if populated
            || (!outlines.is_empty() && self.geometry.imported_mesh.is_some())
            || (picking && self.geometry.imported_mesh.is_some())
        {
            self.viewport
                .pick_toolbar(ui, &crate::picking::PickMode::ALL);
            if let Some(target) = self.mesh_pick_armed {
                ui.label(ui_text::tr!(
                    "gui.picking",
                    describe = target.describe(),
                    hint = self.viewport.pick_mode().map_or("", |m| m.hint())
                ));
            }
            if let Some(mesh) = self.geometry.imported_mesh.as_ref().or(boundary.as_deref()) {
                let overlays = if populated {
                    self.mesh.highlight_overlays()
                } else {
                    Vec::new()
                };
                // F19: the surface and camera are set again only when the model or the
                // highlighted cells change; setting them every frame threw away the user's
                // zoom and pan and rebuilt every vertex each frame.
                let surface_key = (mesh.vertices.as_ptr() as usize, mesh.triangles.len());
                let key: Vec<usize> = [surface_key.0, surface_key.1]
                    .into_iter()
                    .chain(overlays.iter().flat_map(|(m, c)| {
                        [m.vertices.as_ptr() as usize, m.triangles.len()]
                            .into_iter()
                            .chain(c.iter().map(|v| v.to_bits() as usize))
                    }))
                    .collect();
                if self.mesh_view_key.as_ref().map(|k| (k[0], k[1])) != Some(surface_key) {
                    self.viewport.set_mesh(mesh);
                }
                if self.mesh_view_key.as_ref() != Some(&key) {
                    self.viewport.set_highlight_overlays(mesh, &overlays);
                    self.mesh_view_key = Some(key);
                }
            }
            self.viewport.ui(ui, render_state);
            self.apply_mesh_pick();
            self.viewport.pick_status_ui(ui);
            if let Some(note) = &self.mesh_pick_note {
                ui.label(note.as_str());
            }
            self.render_mesh_query(ui);
            // MSH-41: histograms and percentiles of the mesh's quality, on demand.
            let mesh_key = self
                .mesh
                .pick_topology()
                .map(|t| std::sync::Arc::as_ptr(&t) as usize);
            self.mesh_statistics.follow(mesh_key);
            let start_statistics = populated
                && crate::widgets::shell::card(ui, None, |ui| {
                    ui.visuals_mut().indent_has_left_vline = false;
                    self.mesh_statistics.render(ui)
                });
            if populated {
                ui.add_space(8.0);
            }
            if start_statistics {
                let topology = self
                    .mesh
                    .pick_topology()
                    .ok_or_else(|| ui_text::tr!("gui.no_mesh_is_loaded").to_string());
                let directions = self.mesh.geometric_directions();
                self.mesh_statistics.start_in(topology, directions);
            }
            if !outlines.is_empty() {
                let names: Vec<&str> = outlines.iter().map(|(n, _)| n.as_str()).collect();
                ui.label(ui_text::tr!(
                    "gui.drawn_in_the_viewport",
                    names = names.join(", ")
                ));
            }
            if populated {
                ui.label(ui_text::tr!("gui.click_a_failed_check_below_to"));
            }
        }
        let action = self.mesh.render_screen(ui, Instant::now());
        // UIX-36: a "Pick" button pressed on the screen arms the view above.
        if let Some(target) = self
            .mesh
            .pick_request
            .take()
            .or_else(|| self.mesh.resolution.pick_request.take())
        {
            self.arm_mesh_pick(target);
            ui.ctx().request_repaint();
        }
        self.mesh.pick_armed = self.mesh_pick_armed;
        self.mesh.resolution.pick_armed = self.mesh_pick_armed;
        if action.start_mesh {
            self.start_mesh_run();
        }
        if action.check_only {
            self.start_check_only();
        }
        if action.load_template {
            self.start_template_load();
        }
        if action.rerun_interrupted {
            self.start_interrupted_rerun();
        }
        if action.import_mesh {
            // MSH-05: Gmsh and Fluent both write `.msh`; the file's first bytes tell them apart.
            if let Some(path) = rfd::FileDialog::new()
                .set_title(ui_text::tr!("gui.import_a_gmsh_or_fluent_mesh"))
                .add_filter(ui_text::tr!("gui.gmsh_or_fluent_mesh"), &["msh", "MSH"])
                .pick_file()
            {
                self.start_mesh_import(path);
            }
        }
        if action.view_log {
            self.open_mesh_log();
        }
        if action.export_mesh {
            self.start_mesh_export();
        }
        if let Some(zone) = action.browse_zone {
            if let Some(path) = rfd::FileDialog::new()
                .set_title(ui_text::tr!("gui.choose_a_closed_surface_for_the"))
                .add_filter("STL", &["stl", "STL"])
                .pick_file()
            {
                self.mesh.resolution.set_zone_source(zone, path);
            }
        }
        // MSH-21: the guidance follows Case Setup's wall treatment.
        let treatment = match self.case_setup.wizard.wall_treatment {
            case_writer::wizard_state::WallTreatment::WallFunctions => {
                meshing::guidance::WallTreatment::WallFunctions
            }
            case_writer::wizard_state::WallTreatment::ResolveWall => {
                meshing::guidance::WallTreatment::ResolveWall
            }
        };
        self.mesh.set_wall_treatment(treatment);
        // MSH-19: and the physics type chosen there.
        self.mesh
            .set_physics(self.case_setup.wizard.physics.map(|p| p.physics));
        crate::widgets::shell::card(ui, None, |ui| {
            ui.visuals_mut().indent_has_left_vline = false;
            self.mesh.render_guidance(ui);
        });
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.mesh.render_yplus_calculator(ui));
    }

    /// TOR-03-gpGbgWg / TOR-03-tJKl1WO / TOR-03-IKDRVS2 / TOR-03-sQ3UyPe / TOR-03-2PuprqL /
    /// TOR-03-uvQrkP0: the Case Setup Wizard's Empty/Error/Populated states. The tab itself is
    /// already gated by `MeshWorkspace::case_setup_unlocked()` (Epic REIorbV's `tab_enabled`),
    /// so this is only ever reached once a mesh has passed the quality gate or been overridden.
    /// The screen owns its whole state machine (including writing the case and showing a
    /// failed write's problem and next action) so its tests drive the exact same code path.
    fn render_case_setup_wizard(&mut self, ui: &mut egui::Ui) {
        // Cards read best at a line length of about a screen, not across a 4K window.
        ui.set_max_width(ui.available_width().min(1100.0));
        // TOR-03-vR41Xtr / TOR-03-M4puXO2: lengths are entered in the project's unit.
        self.case_setup.length_unit = self.geometry.length_units().map(Into::into);
        // Destructive actions: Solve asks before overwriting files edited outside ORION.
        self.case_setup.files_as_written = self.case_files_as_written.clone();
        self.case_setup.render_screen(
            ui,
            &self.mesh.case_dir,
            &self.geometry.patches,
            self.geometry.chord_meters(),
        );
        // INT-06: the case setup as a text file, both ways.
        ui.add_space(4.0);
        self.case_setup.render_setup_file_row(ui);
        if std::mem::take(&mut self.case_setup.setup_export_request) {
            if let Some(path) = (self.setup_file_save_dialog)("case-setup.toml") {
                self.case_setup.export_setup_to(&path);
            }
        }
        if std::mem::take(&mut self.case_setup.setup_import_request) {
            if let Some(path) = (self.setup_file_open_dialog)("case-setup.toml") {
                self.case_setup.import_setup_from(&path);
            }
        }
        if let Some(request) = self.case_setup.chemistry_request.take() {
            self.handle_chemistry_request(request);
        }
        if std::mem::take(&mut self.case_setup.design_point_request) {
            if let Some(path) = (self.design_point_dialog)("model.design-point.json") {
                self.case_setup.import_design_point_from(&path);
            }
        }
        // PHY-17: Choose previous case… asks for the folder a mapped start maps from.
        if std::mem::take(&mut self.case_setup.map_source_request) {
            if let Some(dir) = (self.map_source_dialog)() {
                self.case_setup.set_map_source(dir);
            }
        }
        ui.add_space(8.0);
        // The four steps above are all one case needs. The study, droplet, pipe and advanced
        // template tools are optional, so they sit in one group that starts closed.
        egui::CollapsingHeader::new(ADDON_TOOLS_HEADING)
            .default_open(false)
            .show_remembered(ui, "case_setup/addon_tools", |ui| {
                ui.weak(ADDON_TOOLS_NOTE);
                self.render_case_setup_addons(ui);
            });
    }

    /// The optional tools of the Case Setup tab: the Study panel and its results, droplet
    /// tracking, pipe flow and the advanced physics templates.
    fn render_case_setup_addons(&mut self, ui: &mut egui::Ui) {
        self.case_setup.study.patches = self
            .geometry
            .patches
            .patches
            .iter()
            .map(|p| p.name.clone())
            .collect();
        self.case_setup.study.length_unit = self.geometry.length_units().map(Into::into);
        // UIX-37: the Study panel's search box and advanced toggle sit above its sections; the
        // sections read the same view.
        let mut options_view = std::mem::take(&mut self.case_setup.study.options_view);
        options_view.header(ui, crate::screens::study_parameters::PANEL);
        self.case_setup.study.matrix.options = options_view.clone();
        self.study_results.options = options_view.clone();
        self.case_setup.study.options_view = options_view;
        self.case_setup.study.render(ui);
        ui.add_space(8.0);
        let study = &mut self.case_setup.study;
        study.matrix.run_block = crate::study_run::case_blocker(&self.mesh.case_dir);
        study.matrix.run_progress = self.study_run.as_ref().map(|run| {
            let (copied, total) = run.job.bytes();
            (
                run.job.progress(),
                ui_text::tr!(
                    "gui.copying_study_cases_of_mb",
                    cases = run.cases.len(),
                    value = format!("{:.1}", copied as f64 / 1e6),
                    total = format!("{:.1}", total as f64 / 1e6)
                ),
            )
        });
        // PHY-33: the warm-start option applies to the cases Run study makes next.
        if study.matrix.options.section_shown(
            crate::screens::study_parameters::PANEL,
            crate::screens::study_matrix::HEADING,
        ) {
            ui.horizontal(|ui| {
                ui.checkbox(&mut study.set.warm_start, WARM_START_LABEL)
                    .on_hover_text(ui_text::tr!("gui.start_each_case_from_the_result"));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "study.warm_start");
            });
            if study.set.warm_start {
                ui.weak(WARM_START_NOTE);
            }
        }
        study.matrix.render(ui, &study.set);
        if self.study_run.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        if std::mem::take(&mut study.matrix.run_cancel) {
            if let Some(run) = &self.study_run {
                run.job.cancel();
            }
        }
        if std::mem::take(&mut self.case_setup.study.matrix.run_request) {
            self.start_study_run(Vec::new());
        }
        let study = &mut self.case_setup.study;
        // PHY-28: Export cases (CSV)… asks where to save, then writes the preview table.
        if std::mem::take(&mut study.matrix.export_request) {
            if let Some(path) = (self.study_csv_dialog)("study-cases.csv") {
                let stamp = self.study_export_stamp();
                let study = &mut self.case_setup.study;
                study.matrix.stamp = stamp;
                study.matrix.export_csv_to(&study.set, &path);
            }
        }
        // PHY-32: Study results (plot, table, CSV) from the study's case folders.
        ui.add_space(8.0);
        let (project_dir, name) = self.project_dir_and_name();
        let study_dir = crate::study_run::study_dir(&project_dir, &name);
        self.study_results.base_case = Some(self.mesh.case_dir.clone());
        self.study_results.project = Some((project_dir.clone(), name.clone()));
        // FAA-02: the validation ranges are saved beside the project file.
        self.study_results.validation_path =
            Some(project_dir.join(format!("{name}.validation.json")));
        if self.study_results.parameters != self.case_setup.study.set {
            self.study_results.parameters = self.case_setup.study.set.clone();
        }
        self.study_results
            .ensure_read(&study_dir, Some(ui.ctx().clone()));
        self.study_results.render(ui, &study_dir);
        self.study_results.render_dialog(ui.ctx());
        if let Some(folders) = self.study_results.remake_request.take() {
            self.start_study_run(folders);
        }
        if std::mem::take(&mut self.study_results.export_request) {
            if let Some(path) = (self.study_csv_dialog)("study-results.csv") {
                self.study_results.stamp = self.study_export_stamp();
                self.study_results.export_csv_to(&path);
            }
        }
        // MIL-08: Export derivatives (CSV)….
        if std::mem::take(&mut self.study_results.derivatives.export_request) {
            if let Some(path) = (self.study_csv_dialog)("stability-derivatives.csv") {
                self.study_results.stamp = self.study_export_stamp();
                self.study_results.export_derivatives_to(&path);
            }
        }
        // NUM-12: Load measured data… and Export differences (CSV)….
        if std::mem::take(&mut self.study_results.measured_request) {
            if let Some(path) =
                (self.study_csv_open_dialog)(ui_text::tr!("gui.choose_measured_data_csv"))
            {
                self.study_results.load_measured(&path);
            }
        }
        if std::mem::take(&mut self.study_results.differences_export_request) {
            if let Some(path) = (self.study_csv_dialog)("measured-differences.csv") {
                self.study_results.stamp = self.study_export_stamp();
                self.study_results.export_differences_to(&path);
            }
        }
        // INT-13: Merge another study… asks for the other table, then where to save.
        if std::mem::take(&mut self.study_results.merge_request) {
            if let Some(other) = (self.study_csv_open_dialog)(ui_text::tr!(
                "gui.choose_another_study_s_results_table"
            )) {
                if let Some(out) = (self.study_csv_dialog)("study-results-merged.csv") {
                    self.study_results.stamp = self.study_export_stamp();
                    self.study_results.merge_csv_to(&name, &other, &out);
                }
            }
        }
        // ADV-32 / FAA-11: Droplet tracking writes the cloud files into a copy of the solved case.
        ui.add_space(8.0);
        let options = self.study_results.options.clone();
        if self.droplets.render(ui, &self.mesh.case_dir, &options) {
            tracing::info!("droplet files written");
        }
        if std::mem::take(&mut self.droplets.choose_request) {
            if let Some(dir) = (self.map_source_dialog)() {
                self.droplets.target = dir.to_string_lossy().into_owned(); // path-ok: the target folder field holds the path the user picked, not a message
            }
        }
        // ADV-36 / ADV-37 / ADV-38: Pipe flow writes a pipe or bend case and reads its flow balance.
        ui.add_space(8.0);
        if self.pipe_flow.render(ui, &self.mesh.case_dir, &options) {
            tracing::info!("pipe case written");
        }
        if let Some(solved) = self.pipe_flow.choose_request.take() {
            if let Some(dir) = (self.map_source_dialog)() {
                let text = dir.to_string_lossy().into_owned(); // path-ok: the folder field holds the path the user picked, not a message
                if solved {
                    self.pipe_flow.balance_target = text;
                } else {
                    self.pipe_flow.target = text;
                }
            }
        }
        // ADV-03 / ADV-09 / ADV-17 / ADV-29 / ADV-30 / ADV-40: advanced physics templates.
        ui.add_space(8.0);
        if self.adv_templates.render(ui, &self.mesh.case_dir, &options) {
            tracing::info!("advanced template case written");
        }
        if std::mem::take(&mut self.adv_templates.choose_request) {
            if let Some(dir) = (self.map_source_dialog)() {
                self.adv_templates.target = dir.to_string_lossy().into_owned(); // path-ok: the folder field holds the path the user picked, not a message
            }
        }
        // NUM-11 / INT-12 / INT-14 / PRJ-03 / NUM-08: design, optimization, branch and comparison.
        ui.add_space(8.0);
        self.render_design_tools(ui);
    }

    /// The Study panel's "Study design and optimization" section and what it asks of the app:
    /// a place to save a table, a folder to branch into, the design as the study's cases, and
    /// comparison cases for the run queue.
    fn render_design_tools(&mut self, ui: &mut egui::Ui) {
        let parameter_names: Vec<String> = self
            .case_setup
            .study
            .set
            .parameters
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let results = match &self.study_results.state {
            crate::screens::study_results::ResultsState::Populated(r) => Some(r.clone()),
            _ => None,
        };
        let options = self.study_results.options.clone();
        let inputs = crate::screens::design_tools::Inputs {
            case_dir: &self.mesh.case_dir,
            results: results.as_ref(),
            parameter_names,
            wizard: &self.case_setup.wizard,
            unit: self.case_setup.length_unit,
            view: &options,
        };
        self.design_tools.render(ui, &inputs);
        if let Some(request) = self.design_tools.csv_request.take() {
            if let Some(path) = (self.study_csv_dialog)(request.default_name()) {
                let stamp = self.study_export_stamp();
                self.design_tools.save(request, &path, &stamp);
            }
        }
        if std::mem::take(&mut self.design_tools.branch_choose_request) {
            if let Some(dir) = (self.map_source_dialog)() {
                let text = dir.to_string_lossy().into_owned(); // path-ok: the folder field holds the path the user picked, not a message
                self.design_tools.branch_target = text;
            }
        }
        if let Some((cases, labels)) = self.design_tools.use_cases.take() {
            self.case_setup
                .study
                .matrix
                .set_envelope_cases(&cases, labels);
        }
        for (dir, label) in std::mem::take(&mut self.design_tools.queue_cases) {
            self.run_queue.queue.add_with_name(dir, label);
        }
    }

    /// PHY-29 / PHY-31: Run study. Copies the written case once per study case into
    /// `<project name>.study/case-NNN/` on a background thread (progress and Cancel on the
    /// section), applies each case's flow settings and records its values; `poll_study_run`
    /// then queues the cases. A study folder that already exists is never written into.
    ///
    /// `remake` (PHY-34) names out-of-date case folders the user confirmed to make again: those
    /// the matrix still has are deleted and made again from the current Case Setup.
    fn start_study_run(&mut self, remake: Vec<String>) {
        if self.study_run.is_some() {
            return;
        }
        let study = &mut self.case_setup.study;
        let set = study.set.clone();
        let note = |m: &mut crate::screens::study_matrix::StudyMatrixEditor, e: String| {
            tracing::warn!("run study refused: {e}");
            m.run_note = Some(Err(e));
        };
        let Some(Ok(cases)) = study.matrix.preview(&set).cloned() else {
            note(
                &mut study.matrix,
                ui_text::tr!("gui.the_study_matrix_has_no_valid").to_string(),
            );
            return;
        };
        let (project_dir, name) = self.project_dir_and_name();
        let dir = crate::study_run::study_dir(&project_dir, &name);
        let folder = format!("{name}.study");
        let study = &mut self.case_setup.study;
        if let Some(reason) = crate::study_run::case_blocker(&self.mesh.case_dir)
            .or_else(|| crate::study_run::parameter_blocker(&set, &cases))
        {
            note(&mut study.matrix, reason);
            return;
        }
        let planned = match crate::study_run::plan(&dir, &set, &cases) {
            Ok(p) => p,
            Err(e) => {
                note(&mut study.matrix, e);
                return;
            }
        };
        // A study whose copy never ended (ORION stopped during it) is ours to remake.
        if crate::study_run::is_incomplete(&dir) {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                note(
                    &mut study.matrix,
                    ui_text::tr!(
                        "gui.the_unfinished_study_in_could_not",
                        folder = folder,
                        e = e
                    ),
                );
                return;
            }
            tracing::info!("run study: removed an unfinished study folder");
        }
        // PHY-34: an existing study is updated: only the matrix's new cases are made.
        let existing = if dir.exists() {
            match crate::study_run::existing_study(&dir) {
                Some(e) => Some(e),
                None => {
                    note(
                        &mut study.matrix,
                        ui_text::tr!("gui.the_folder_already_exists_in_the", folder = folder),
                    );
                    return;
                }
            }
        } else {
            None
        };
        let digest = crate::study_run::case_setup_digest(&self.mesh.case_dir);
        let mut remade_folders: Vec<String> = Vec::new();
        let (planned, update) = match &existing {
            Some(existing) => {
                for f in &existing.unfinished {
                    if let Err(e) = std::fs::remove_dir_all(dir.join(f)) {
                        note(
                            &mut study.matrix,
                            ui_text::tr!("gui.the_unfinished_case_could_not_be", f = f, e = e),
                        );
                        return;
                    }
                }
                let up = match crate::study_run::plan_update(&dir, &set, &cases, existing, &remake)
                {
                    Ok(up) => up,
                    Err(e) => {
                        note(&mut study.matrix, e);
                        return;
                    }
                };
                let entries = self.run_queue.queue.entries();
                if let Some(f) = up.remade.iter().find(|f| {
                    entries.iter().any(|e| {
                        e.dir == dir.join(f) && e.state == run_control::queue::QueueState::Running
                    })
                }) {
                    note(
                        &mut study.matrix,
                        ui_text::tr!("gui.the_out_of_date_case_is", f = f),
                    );
                    return;
                }
                for f in &up.remade {
                    if let Err(e) = std::fs::remove_dir_all(dir.join(f)) {
                        note(
                            &mut study.matrix,
                            ui_text::tr!("gui.the_out_of_date_case_could", f = f, e = e),
                        );
                        return;
                    }
                }
                if !up.remade.is_empty() {
                    tracing::info!("run study: remaking {} out-of-date cases", up.remade.len());
                }
                let kept = if up.not_in_matrix > 0 {
                    ui_text::tr!(
                        "gui.no_longer_in_the_matrix_kept",
                        not_in_matrix = crate::screens::study_matrix::cases_text(up.not_in_matrix)
                    )
                } else {
                    String::new()
                };
                if up.new.is_empty() {
                    let stale = digest
                        .as_deref()
                        .map_or(0, |d| existing.out_of_date(d).len());
                    let stale = if stale > 0 {
                        ui_text::tr!(
                            "gui.made_from_an_earlier_case_setup",
                            stale = crate::screens::study_matrix::cases_text(stale),
                            else_value = if stale == 1 { "was" } else { "were" }
                        )
                    } else {
                        String::new()
                    };
                    study.matrix.run_note = Some(Ok(ui_text::tr!(
                        "gui.every_case_in_the_matrix_is",
                        folder = folder,
                        kept = kept,
                        stale = stale
                    )));
                    return;
                }
                let remade = if up.remade.is_empty() {
                    String::new()
                } else {
                    ui_text::tr!(
                        "gui.remade_from_the_current_case_setup",
                        remade = crate::screens::study_matrix::cases_text(up.remade.len())
                    )
                };
                let text = ui_text::tr!(
                    "gui.updated_added_unchanged",
                    folder = folder,
                    remade =
                        crate::screens::study_matrix::cases_text(up.new.len() - up.remade.len()),
                    remade2 = remade,
                    unchanged = crate::screens::study_matrix::cases_text(up.unchanged),
                    kept = kept
                );
                remade_folders = up.remade;
                (up.new, Some(text))
            }
            None => {
                if let Err(e) = std::fs::create_dir(&dir).and_then(|()| {
                    std::fs::write(dir.join(crate::study_run::INCOMPLETE_MARKER), b"")
                }) {
                    note(
                        &mut study.matrix,
                        ui_text::tr!(
                            "gui.could_not_create_the_folder_check",
                            folder = folder,
                            e = e
                        ),
                    );
                    return;
                }
                (planned, None)
            }
        };
        // PHY-34: each new case records the Case Setup it was made from; an update says how
        // many existing cases were made from an earlier one.
        let mut planned = planned;
        if let Some(d) = &digest {
            for p in &mut planned {
                p.record[crate::study_run::CASE_SETUP_KEY] = serde_json::json!(d);
            }
        }
        let update = match (update, &existing, &digest) {
            (Some(text), Some(existing), Some(d)) => {
                let stale = existing
                    .out_of_date(d)
                    .iter()
                    .filter(|f| !remade_folders.contains(f))
                    .count();
                Some(if stale > 0 {
                    ui_text::tr!(
                        "gui.made_from_an_earlier_case_setup_2",
                        text = text,
                        stale = crate::screens::study_matrix::cases_text(stale),
                        else_value = if stale == 1 { "was" } else { "were" }
                    )
                } else {
                    text
                })
            }
            (update, _, _) => update,
        };
        study.matrix.run_note = None;
        // PHY-30: when only the flow changes the cases share one mesh (an update reuses it).
        let shared = crate::study_run::shared_mesh(&self.mesh.case_dir, &dir, &planned);
        let copy_mesh = shared.clone().filter(|s| !s.exists());
        if let Err(e) = crate::study_run::make_case_dirs(&planned) {
            if update.is_some() {
                for p in &planned {
                    let _ = std::fs::remove_dir_all(&p.dir);
                }
            } else {
                let _ = std::fs::remove_dir_all(&dir);
            }
            note(
                &mut study.matrix,
                ui_text::tr!("gui.could_not_make_the_study_s", e = e),
            );
            return;
        }
        let items =
            crate::study_run::copy_items(&self.mesh.case_dir, &planned, copy_mesh.as_deref());
        let finish: Vec<_> = planned
            .iter()
            .map(|p| {
                (
                    p.dir.clone(),
                    p.combination.clone(),
                    p.record.clone(),
                    p.deflections.clone(),
                )
            })
            .collect();
        let queued = planned
            .iter()
            .map(|p| (p.dir.clone(), format!("{} ({})", p.folder, p.label)))
            .collect();
        let wake = self.wake_ctx.clone();
        tracing::info!("run study: copying {} cases", planned.len());
        self.study_run = Some(crate::study_run::StudyRun {
            job: crate::save_as::CopyJob::start_then(
                project_dir,
                name,
                items,
                Box::new(move || crate::study_run::finish_cases(&finish, shared.as_deref())),
                move || {
                    if let Some(ctx) = &wake {
                        ctx.request_repaint();
                    }
                },
            ),
            dir,
            cases: queued,
            update,
        });
    }

    /// PHY-31: when the study's copy has ended, queues every case under its label, or removes
    /// the study folder it made after a cancel or a failure.
    fn poll_study_run(&mut self) {
        let Some(outcome) = self.study_run.as_ref().and_then(|run| run.job.poll()) else {
            return;
        };
        let run = self.study_run.take().expect("polled above");
        let matrix = &mut self.case_setup.study.matrix;
        let folder = run
            .dir
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        matrix.run_note = Some(match outcome {
            crate::save_as::CopyOutcome::Done => {
                let _ = std::fs::remove_file(run.dir.join(crate::study_run::INCOMPLETE_MARKER));
                // A remade case still waiting in the queue keeps its one entry.
                let entries = self.run_queue.queue.entries();
                for (dir, label) in &run.cases {
                    let waiting = entries.iter().any(|e| {
                        e.dir == *dir && e.state == run_control::queue::QueueState::Queued
                    });
                    if !waiting {
                        self.run_queue
                            .queue
                            .add_with_name(dir.clone(), label.clone());
                    }
                }
                tracing::info!("run study: {} cases queued", run.cases.len());
                self.study_results.refresh(&run.dir, self.wake_ctx.clone());
                Ok(ui_text::tr!(
                    "gui.queued_from_open_run_monitoring_and",
                    u = run
                        .update
                        .as_ref()
                        .map_or(String::new(), |u| format!("{u} ")),
                    cases = crate::screens::study_matrix::cases_text(run.cases.len()),
                    folder = folder
                ))
            }
            crate::save_as::CopyOutcome::Cancelled if run.update.is_some() => {
                for (case, _) in &run.cases {
                    let _ = std::fs::remove_dir_all(case);
                }
                Err(ui_text::tr!(
                    "gui.the_study_update_was_cancelled_its",
                    folder = folder
                ))
            }
            crate::save_as::CopyOutcome::Cancelled => {
                let _ = std::fs::remove_dir_all(&run.dir);
                Err(ui_text::tr!(
                    "gui.the_study_was_cancelled_and_was",
                    folder = folder
                ))
            }
            crate::save_as::CopyOutcome::Failed(problem) if run.update.is_some() => {
                for (case, _) in &run.cases {
                    let _ = std::fs::remove_dir_all(case);
                }
                tracing::error!("run study update failed: {problem}");
                Err(ui_text::tr!(
                    "gui.the_study_could_not_be_updated",
                    problem = problem,
                    folder = folder
                ))
            }
            crate::save_as::CopyOutcome::Failed(problem) => {
                let _ = std::fs::remove_dir_all(&run.dir);
                tracing::error!("run study failed: {problem}");
                Err(ui_text::tr!(
                    "gui.the_study_could_not_be_made",
                    problem = problem,
                    folder = folder
                ))
            }
        });
    }

    /// MIL-05: what Case Setup and the mesh's patches say, for the assumptions register. The
    /// patches are the mesh's own (its boundary file) once it exists, else the ones meshing
    /// will create; a boundary that cannot be read lists no patches.
    pub(crate) fn setup_facts(&self) -> numerical_trust::assumptions::SetupFacts {
        use case_writer::wizard_state::{TurbulenceModel, WallTreatment};
        let wizard = &self.case_setup.wizard;
        let mut facts = numerical_trust::assumptions::SetupFacts::default();
        if let Some(family) = wizard.solver_family {
            // PHY-10: what the chosen family assumes.
            facts.steady = Some(!family.is_transient());
            facts.compressible = Some(family.is_compressible());
            facts.turbulence_model = Some(
                match wizard.schemes.turbulence_model {
                    TurbulenceModel::KEpsilon => "k-epsilon",
                    // not-ui-text: turbulence model name
                    TurbulenceModel::KOmegaSst => "k-omega SST",
                    TurbulenceModel::SpalartAllmaras => "Spalart-Allmaras",
                }
                .to_string(),
            );
            facts.wall_functions = Some(wizard.wall_treatment == WallTreatment::WallFunctions);
            // In SI whatever unit system the fields are typed in.
            if let Ok(inputs) = wizard.physical_inputs() {
                facts.kinematic_viscosity = Some(case_writer::wizard_state::default_text(
                    inputs.kinematic_viscosity_m2ps,
                ));
            }
        }
        let patches = crate::screens::case_setup_wizard::mesh_patches(
            &self.mesh.case_dir,
            &self.geometry.patches,
        )
        .unwrap_or_default();
        for patch in patches {
            match patch.patch_type.as_deref() {
                Some("symmetry" | "symmetryPlane") => facts.symmetry_patches.push(patch.name),
                Some("empty") => facts.empty_patches.push(patch.name),
                Some("wedge") => facts.wedge_patches.push(patch.name),
                _ => {}
            }
        }
        facts
    }

    /// TOR-04-alxx3vv / TOR-04-J9U9MFT / TOR-04-TOXhzlQ / TOR-04-g5MAzhl / TOR-04-62vW5Nx /
    /// TOR-04-5XAwmFI / TOR-08-HqCeiax: the Run & Monitoring screen's Empty/Loading/Error/
    /// Populated states, with the Run History (and its Lock/Re-run/Delete controls) on the
    /// Empty and Populated states. The tab itself is gated behind `self.case_setup.solved`.
    fn render_run_monitoring(
        &mut self,
        ui: &mut egui::Ui,
        render_state: Option<&egui_wgpu::RenderState>,
    ) {
        let mut history_action = None;
        // Cards read best at a line length of about a screen, not across a 4K window.
        ui.set_max_width(ui.available_width().min(1300.0));
        // REL-16: the stored times shown are those of the open project's case.
        self.run_monitoring.project_case_dir = Some(self.mesh.case_dir.clone());
        // Epic czhzI0d (TOR-06-7j3FtMm / TOR-06-CGM1u0g): the out-of-date-mesh text.
        self.drop_stale_out_of_date_refusal();
        crate::widgets::out_of_date_notice::show(ui, self.mesh.out_of_date.as_ref());
        // Issue #101 review: the way back from an unconfirmed process comes from the marker on
        // disk, so it is offered in every state and after a restart.
        if crate::widgets::unconfirmed_banner::show(ui, &self.mesh.case_dir) {
            self.run_monitoring.acknowledge_process_gone();
        }
        if self.run_monitoring.mark_failed()
            && crate::widgets::unconfirmed_banner::show_unmarked(ui)
        {
            self.run_monitoring.acknowledge_process_gone();
        }
        if let Some(notice) = self.run_monitoring.residual_notice() {
            ui.colored_label(ui.visuals().warn_fg_color, notice);
        }
        if let Some(note) = self.run_monitoring.archive_note() {
            ui.label(note);
        }
        match self.run_monitoring.state {
            RunScreenState::Empty if self.pipeline.is_some() => {
                // RUN-01: the one-button run is meshing; the solver starts by itself after.
                ui.label(crate::run_pipeline::MESHING_BEFORE_RUN_TEXT);
                ui.spinner();
                if ui.button(ui_text::tr!("gui.cancel")).clicked() {
                    self.cancel_pipeline();
                }
                if self.pipeline == Some(crate::run_pipeline::PipelineStage::Cancelling) {
                    ui.label(ui_text::tr!("gui.stopping_the_mesher"));
                }
            }
            RunScreenState::Empty => {
                let hint_is_fresh = self
                    .needs_mesh_hint
                    .is_some_and(|(at, _)| at.elapsed() < std::time::Duration::from_millis(500));
                if !hint_is_fresh {
                    let needs = crate::run_pipeline::needs_block_mesh(&self.mesh.case_dir);
                    self.needs_mesh_hint = Some((Instant::now(), needs));
                }
                if self.needs_mesh_hint.is_some_and(|(_, needs)| needs) {
                    ui.label(crate::run_pipeline::NEEDS_MESH_TEXT);
                }
                let last_run = self.run_monitoring.last_run_text();
                let run_button = RunMonitoring::render_empty_state(
                    ui,
                    !self.run_monitoring.process_unconfirmed(),
                    last_run.as_deref(),
                );
                self.run_monitoring.take_restored_focus(ui, &run_button);
                if run_button.clicked() {
                    self.press_run();
                }
                self.run_monitoring.case_folder = Some(self.mesh.case_dir.clone());
                let settings_action = self.run_monitoring.render_run_settings(ui);
                if settings_action.apply_convergence_clicked {
                    self.run_monitoring.submit_convergence_criterion();
                }
                if settings_action.preview_decomposition_clicked {
                    self.start_decomposition_preview();
                }
                history_action = Some(crate::widgets::shell::card(ui, None, |ui| {
                    self.run_monitoring.render_run_history(ui)
                }));
            }
            RunScreenState::Loading => {
                let elapsed = self
                    .run_monitoring
                    .run_started_at
                    .map(|t| self.now().saturating_duration_since(t))
                    .unwrap_or_default();
                if RunMonitoring::render_loading_state(ui, elapsed) {
                    self.run_monitoring.stop_now();
                }
            }
            RunScreenState::Error => {
                if let Some(banner) = self.run_monitoring.error.clone() {
                    // TOR-04-g5MAzhl: Retry really runs the case again.
                    // An "Open Settings" refusal action opens S-07 instead (TOR-04-WPrADCJ).
                    if banner.ui(ui).clicked() && !banner.opens_settings() {
                        self.run_monitoring.error = None;
                        if banner.action_label == currency::GO_TO_MESH_LABEL
                            || banner.action_label == crate::run_pipeline::OPEN_MESH_LABEL
                        {
                            self.leave_refused_run_for_mesh_workspace();
                        } else {
                            self.press_run();
                        }
                    }
                }
                // The settings a failed start may name as the fix (e.g. the core count).
                self.run_monitoring.case_folder = Some(self.mesh.case_dir.clone());
                let settings_action = self.run_monitoring.render_run_settings(ui);
                if settings_action.apply_convergence_clicked {
                    self.run_monitoring.submit_convergence_criterion();
                }
                if settings_action.preview_decomposition_clicked {
                    self.start_decomposition_preview();
                }
                history_action = Some(crate::widgets::shell::card(ui, None, |ui| {
                    self.run_monitoring.render_run_history(ui)
                }));
            }
            RunScreenState::Populated => {
                let action = self.run_monitoring.render_populated_state(ui);
                if action.stop_clicked {
                    self.run_monitoring.stop();
                }
                if action.kill_now_clicked {
                    self.run_monitoring.kill_now();
                }
                if action.pause_toggle_clicked {
                    self.run_monitoring.toggle_pause();
                }
                if action.run_clicked && !self.run_monitoring.process_unconfirmed() {
                    self.press_run();
                }
                // MON-12: Export residuals / force coefficients (CSV or PNG) ask where to save.
                if let Some((kind, format)) = self.run_monitoring.plot_export.request.take() {
                    let chosen = match format {
                        crate::screens::plot_export::PlotFormat::Csv => {
                            (self.line_csv_dialog)(&format!("{}.csv", kind.name()))
                        }
                        crate::screens::plot_export::PlotFormat::Image => {
                            (self.image_save_dialog)(&format!("{}.png", kind.name()))
                        }
                    };
                    if let Some(path) = chosen {
                        let case_dir = self.run_monitoring.case_dir.clone();
                        self.run_monitoring.plot_export.stamp = self.export_stamp(&case_dir);
                        self.run_monitoring.export_plot_to(
                            ui.ctx(),
                            kind,
                            format,
                            path,
                            std::time::Instant::now(),
                        );
                    }
                }
                self.run_monitoring
                    .plot_export
                    .poll_image(ui.ctx(), std::time::Instant::now());
                self.render_live_field_view(ui, render_state);
                history_action = Some(crate::widgets::shell::card(ui, None, |ui| {
                    self.run_monitoring.render_run_history(ui)
                }));
            }
        }
        ui.add_space(8.0);
        crate::widgets::shell::card(ui, None, |ui| self.render_run_queue(ui));
        if matches!(
            self.run_monitoring.state,
            RunScreenState::Empty | RunScreenState::Error
        ) {
            ui.add_space(8.0);
            crate::widgets::shell::card(ui, None, |ui| {
                if self
                    .run_monitoring
                    .render_remote_settings(ui)
                    .cluster_run_clicked
                {
                    self.start_cluster_run();
                }
            });
        }
        if let Some(action) = history_action {
            if let Some(index) = action.open_log {
                self.open_run_log(index);
            }
            if let Some(index) = action.rebuild_inputs {
                self.rebuild_run_inputs(index);
            }
            if action.rerun.is_some() {
                if self.run_monitoring.is_running() {
                    self.run_monitoring.history_refused_action = None;
                    self.run_monitoring.history_message = Some(ErrorBanner::new(
                        ui_text::tr!("gui.a_run_is_already_in_progress"),
                        ui_text::tr!("gui.stop_the_current_run_then_click"),
                        ui_text::tr!("gui.dismiss"),
                    ));
                } else {
                    self.press_run();
                }
            }
        }
    }

    /// MON-13: the folded "Live field view" under the run's plots: the fields of the latest time
    /// directory, following the solver while it runs and showing the final time after it ends.
    fn render_live_field_view(
        &mut self,
        ui: &mut egui::Ui,
        render_state: Option<&egui_wgpu::RenderState>,
    ) {
        let now = self.now();
        let running = self.run_monitoring.is_running();
        let case_dir = self.run_monitoring.case_dir.clone();
        let (_, case_name) = self.project_dir_and_name();
        let live = &mut self.live_view;
        egui::CollapsingHeader::new(ui_text::tr!("gui.live_field_view"))
            .default_open(false)
            .show_remembered(ui, "gui/live_field_view", |ui| {
                live.tick(&case_dir, &case_name, now);
                live.render(ui, render_state, now);
                if running || live.screen.loading_time().is_some() {
                    ui.ctx()
                        .request_repaint_after(crate::screens::post_processing::LIVE_POLL_INTERVAL);
                }
            });
    }

    /// PRJ-08: the project tree: the geometry (patches, refinement boxes), the mesh, the case
    /// setup, the runs and the results, each with its right-click menu.
    fn project_tree(&self) -> crate::screens::project_tree::TreeNode {
        use crate::screens::project_tree::{MenuEntry as E, TreeCommand as C, TreeNode as N};
        let open = |label: &str, tab: usize| E::new(label, C::OpenTab(tab), self.tab_enabled(tab));
        let g = &self.geometry;
        let (_, name) = self.project_dir_and_name();
        let geometry_label = match &g.imported_mesh {
            Some(mesh) => ui_text::tr!(
                "gui.geometry_2",
                imported_file_name = g.imported_file_name.as_deref().unwrap_or("geometry"),
                triangles = crate::screens::geometry_workspace::count_of(
                    mesh.triangles.len(),
                    "triangle",
                    "triangles"
                )
            ),
            None => ui_text::tr!("gui.geometry_none_imported").to_string(),
        };
        let imported = g.imported_mesh.is_some();
        let mut geometry_children: Vec<N> = g
            .patches
            .patches
            .iter()
            .map(|p| {
                N::new(
                    ui_text::tr!(
                        "gui.patch_faces",
                        p = p.name,
                        face_indices = p.face_indices.len()
                    ),
                    vec![E::new(
                        ui_text::tr!("gui.select_its_faces"),
                        C::SelectPatch(p.name.clone()),
                        true,
                    )],
                )
            })
            .collect();
        geometry_children.extend(g.refinement_boxes.iter().enumerate().map(|(i, _)| {
            N::new(
                ui_text::tr!("gui.refinement_box", i = i + 1),
                vec![open(ui_text::tr!("gui.open_geometry_workspace"), 0)],
            )
        }));
        let geometry = N::new(
            geometry_label,
            vec![
                open(ui_text::tr!("gui.open_geometry_workspace"), 0),
                E::new(
                    ui_text::tr!("gui.repair_open_edges"),
                    C::RepairGeometry,
                    imported && g.watertight_loop_count > 0 && g.pending_repair.is_none(),
                ),
                E::new(
                    ui_text::tr!("gui.add_refinement_box"),
                    C::AddRefinementBox,
                    imported,
                ),
            ],
        )
        .with_children(geometry_children);
        let mesh_label = match &self.mesh.last_outcome {
            Some(o) if o.stage_failed.is_none() && !o.checks.is_empty() => {
                ui_text::tr!("gui.mesh_generated")
            }
            Some(_) => ui_text::tr!("gui.mesh_last_attempt_failed"),
            None => ui_text::tr!("gui.mesh_not_generated"),
        };
        let mesh = N::new(
            mesh_label,
            vec![
                open(ui_text::tr!("gui.open_mesh_workspace"), 1),
                E::new(
                    ui_text::tr!("gui.open_mesh_log"),
                    C::OpenMeshLog,
                    self.mesh.last_outcome.is_some(),
                ),
            ],
        );
        let setup_label = match (self.case_setup.wizard.solver_family, self.case_setup.solved) {
            (Some(family), true) => ui_text::tr!("gui.setup_case_written", label = family.label()),
            (Some(family), false) => {
                ui_text::tr!("gui.setup_not_written_yet", label = family.label())
            }
            (None, _) => ui_text::tr!("gui.setup_not_started").to_string(),
        };
        let case_written = self.mesh.case_dir.join("system/controlDict").is_file();
        let setup = N::new(
            setup_label,
            vec![
                open(ui_text::tr!("gui.open_case_setup"), 2),
                E::new(
                    ui_text::tr!("gui.export_case_2"),
                    C::ExportCase,
                    case_written,
                ),
            ],
        );
        let records = &self.run_monitoring.history.records;
        let runs = N::new(
            ui_text::tr!(
                "gui.runs",
                records = crate::screens::geometry_workspace::format_count(records.len())
            ),
            vec![open(ui_text::tr!("gui.open_run_monitor"), 3)],
        )
        .with_children(
            records
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    N::new(
                        format!("{} · {:?}", r.id, r.status),
                        vec![
                            open(ui_text::tr!("gui.open_run_monitor"), 3),
                            E::new(
                                ui_text::tr!("gui.open_solver_log"),
                                C::OpenRunLog(i),
                                r.log_path.is_some(),
                            ),
                        ],
                    )
                })
                .collect(),
        );
        // UIX-34: the study, its cases, the run queue and its cases, and the probes are objects
        // with their own right-click menus too.
        let (project_dir, project_name) = self.project_dir_and_name();
        let study_dir = crate::study_run::study_dir(&project_dir, &project_name);
        let study = match &self.study_results.state {
            crate::screens::study_results::ResultsState::Populated(results) => {
                let cases = results
                    .cases
                    .iter()
                    .map(|c| {
                        let ready = study_dir
                            .join(&c.folder)
                            .join("system/controlDict")
                            .is_file();
                        N::new(
                            ui_text::tr!("gui.study_case", folder = c.folder, label = c.label),
                            vec![
                                E::new(
                                    ui_text::tr!("gui.add_to_run_queue"),
                                    C::QueueStudyCase(c.folder.clone()),
                                    ready,
                                ),
                                open(ui_text::tr!("gui.open_case_setup"), 2),
                            ],
                        )
                    })
                    .collect();
                Some(
                    N::new(
                        ui_text::tr!(
                            "gui.study",
                            cases = crate::screens::study_matrix::cases_text(results.cases.len())
                        ),
                        vec![
                            open(ui_text::tr!("gui.open_case_setup"), 2),
                            E::new(
                                ui_text::tr!("gui.export_study_results"),
                                C::ExportStudy,
                                !results.cases.is_empty(),
                            ),
                        ],
                    )
                    .with_children(cases),
                )
            }
            _ => None,
        };
        let queued = self.run_queue.queue.entries();
        let queue = (!queued.is_empty()).then(|| {
            N::new(
                ui_text::tr!(
                    "gui.run_queue",
                    queued = crate::screens::study_matrix::cases_text(queued.len())
                ),
                vec![open(ui_text::tr!("gui.open_run_monitor"), 3)],
            )
            .with_children(
                queued
                    .iter()
                    .map(|e| {
                        N::new(
                            ui_text::tr!("gui.queued_case", e = e.name, label = e.state.label()),
                            vec![
                                E::new(
                                    ui_text::tr!("gui.cancel_do_not_run"),
                                    C::CancelQueued(e.id),
                                    e.state == run_control::queue::QueueState::Queued,
                                ),
                                open(ui_text::tr!("gui.open_run_monitor"), 3),
                            ],
                        )
                    })
                    .collect(),
            )
        });
        let probe_points = run_control::live_probes::probe_points(&self.run_monitoring.case_dir);
        let probes = (!probe_points.is_empty()).then(|| {
            N::new(
                ui_text::tr!("gui.probes", probe_points = probe_points.len()),
                vec![open(ui_text::tr!("gui.open_run_monitor"), 3)],
            )
            .with_children(
                probe_points
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        N::new(
                            ui_text::tr!("gui.probe", i = i, p = p[0], p2 = p[1], p3 = p[2]),
                            vec![
                                E::new(ui_text::tr!("gui.remove_probe"), C::RemoveProbe(i), true),
                                open(ui_text::tr!("gui.open_run_monitor"), 3),
                            ],
                        )
                    })
                    .collect(),
            )
        });
        // Full-app test item 10: a freshly opened case shows its mesh and initial fields (time
        // 0) in Post-Processing; those are not results. Only a time after 0 is.
        let results_open = self.post_processing.state
            == crate::screens::post_processing::ScreenState::Populated
            && self
                .post_processing
                .times
                .iter()
                .any(|t| t.parse::<f64>().is_ok_and(|t| t > 0.0));
        let results = N::new(
            if results_open {
                ui_text::tr!("gui.results_open_in_post_processing")
            } else {
                ui_text::tr!("gui.results_none_open")
            },
            vec![
                open(ui_text::tr!("gui.open_post_processing"), 4),
                E::new(
                    ui_text::tr!("gui.export_report"),
                    C::ExportReport,
                    results_open,
                ),
            ],
        );
        N::new(
            ui_text::tr!("gui.project_2", name = name),
            vec![open(ui_text::tr!("gui.open_history_trust"), 5)],
        )
        .with_children(
            [
                Some(geometry),
                Some(mesh),
                Some(setup),
                study,
                Some(runs),
                queue,
                probes,
                Some(results),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }

    /// PRJ-08: carries out a project-tree menu entry.
    fn run_tree_command(&mut self, command: crate::screens::project_tree::TreeCommand) {
        use crate::screens::project_tree::TreeCommand as C;
        match command {
            C::OpenTab(tab) => {
                if self.tab_enabled(tab) {
                    self.active_tab = tab;
                }
            }
            C::RepairGeometry => {
                self.active_tab = 0;
                self.geometry.repair_confirm_open = true;
                self.geometry.repair_confirm_needs_initial_focus = true;
            }
            C::SelectPatch(name) => {
                self.active_tab = 0;
                if let Some(patch) = self
                    .geometry
                    .patches
                    .patches
                    .iter()
                    .find(|p| p.name == name)
                {
                    self.geometry.selected_faces = patch.face_indices.clone();
                }
            }
            C::AddRefinementBox => {
                self.active_tab = 0;
                self.with_undo_snapshot(|app| app.geometry.add_refinement_box());
            }
            C::OpenMeshLog => self.open_mesh_log(),
            C::ExportCase => self.export_case_command(),
            C::OpenRunLog(index) => self.open_run_log(index),
            C::ExportReport => self.export_report_command(),
            C::ExportStudy => {
                self.active_tab = 2;
                self.study_results.export_request = true;
            }
            C::QueueStudyCase(folder) => {
                let (project_dir, name) = self.project_dir_and_name();
                let dir = crate::study_run::study_dir(&project_dir, &name).join(&folder);
                self.run_queue.queue.add(dir);
                self.active_tab = 3;
            }
            C::CancelQueued(id) => {
                self.run_queue.queue.cancel(id);
            }
            C::RemoveProbe(index) => {
                self.active_tab = 3;
                self.run_monitoring.change_probes(None, Some(index));
            }
        }
    }

    /// RUN-10: the run queue panel and its two actions: queue a case folder, run the queue.
    fn render_run_queue(&mut self, ui: &mut egui::Ui) {
        let action = self.run_queue.ui(ui);
        self.run_queue.poll_refine();
        if let Some(fraction) = action.refine {
            let source = self.run_monitoring.case_dir.clone();
            match self.openfoam.usable() {
                Ok(installation) => {
                    let backend = (self.queue_backend)(&installation);
                    let ctx = ui.ctx().clone();
                    self.run_queue.start_refine(
                        source,
                        installation,
                        backend,
                        fraction,
                        std::sync::Arc::new(move || ctx.request_repaint()),
                    );
                }
                Err(refusal) => {
                    let banner = refusal.banner();
                    self.run_queue.refine_problem =
                        Some(format!("{} {}", banner.problem, banner.next_action));
                }
            }
        }
        if self.run_queue.refine_job.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        if action.add_case {
            if let Some(dir) = (self.queue_folder_dialog)() {
                if dir.join("system/controlDict").is_file() {
                    self.run_queue.problem = None;
                    self.run_queue.queue.add(dir);
                } else {
                    self.run_queue.problem =
                        Some(ui_text::tr!("gui.that_folder_is_not_an_openfoam").to_string());
                }
            }
        }
        if action.start {
            let installation = match self.openfoam.usable() {
                Ok(installation) => installation,
                Err(refusal) => {
                    let banner = refusal.banner();
                    self.run_queue.problem =
                        Some(format!("{} {}", banner.problem, banner.next_action));
                    return;
                }
            };
            self.run_queue.problem = None;
            let factory = std::sync::Arc::clone(&self.queue_backend);
            let backend_installation = installation.clone();
            let ctx = ui.ctx().clone();
            // Each queued case meshes on one core (several may run at once, PHY-31).
            let pre_solve: run_control::sweep::PreSolve =
                std::sync::Arc::new(|case_dir, installation, backend, stop| {
                    // PHY-33: a study case that asks for a warm start maps from the nearest
                    // completed case first.
                    if let Some(note) = run_control::warm_start::prepare(case_dir)? {
                        tracing::info!("{note}");
                    }
                    crate::cli::headless_mesh(case_dir, installation, backend, 1, stop)
                });
            // PHY-39 / RUN-13 / RUN-11: queued runs record their inputs in this project's store
            // and run under the guard, wall-time limit and memory cap set on Run & Monitoring.
            let (project_dir, project_name) = self.project_dir_and_name();
            let settings = run_control::sweep::SweepControl {
                inputs_store: Some((project_dir, project_name)),
                divergence_guard: self.run_monitoring.divergence_guard(),
                wall_time_limit: self.run_monitoring.wall_time_limit(),
                memory_limit: self.run_monitoring.memory_limit_bytes(),
                ..Default::default()
            };
            // PHY-31: up to the chosen number of cases run at once, one core each.
            self.run_queue.queue.start_parallel(
                installation,
                std::sync::Arc::new(move || factory(&backend_installation)),
                pre_solve,
                std::sync::Arc::new(move || ctx.request_repaint()),
                settings,
                action.cases_at_once.max(1),
            );
        }
    }

    /// F22 (full-app test): a case the Run queue finished (a study case, or a folder added to
    /// the queue) is recorded in the open project's Run History, marked Headless with "Run
    /// queue" as its source, like a headless sweep's cases. Before, study cases run from the
    /// queue left no record.
    fn record_finished_queue_cases(&mut self) {
        let finished: Vec<run_control::sweep::CaseOutcome> = self
            .run_queue
            .queue
            .entries()
            .into_iter()
            .filter_map(|e| {
                let outcome = e.outcome?;
                self.queue_recorded.insert(e.id).then_some(outcome)
            })
            .collect();
        if finished.is_empty() {
            return;
        }
        for case in &finished {
            let record = crate::cli::headless_run_record(
                case,
                "queue",
                ui_text::tr!("gui.run_queue_source"),
            );
            self.run_monitoring.record_headless_run(record);
        }
    }

    /// The clock every elapsed-time decision uses (`clock_offset` lets tests advance it).
    fn now(&self) -> Instant {
        Instant::now() + self.clock_offset
    }

    /// TOR-04-alxx3vv / TOR-04-TOXhzlQ: polls the in-flight run once (called every frame,
    /// whichever tab is showing) and keeps frames coming while it runs. On convergence,
    /// Post-Processing opens automatically.
    fn poll_active_run(&mut self, ctx: &egui::Context) {
        if !self.run_monitoring.is_running() {
            return;
        }
        let event = self.run_monitoring.poll();
        // RUN-16: one notification for each way a run can end.
        let notice = match event {
            RunMonitoringEvent::Converged => Some(RunNotice::Converged),
            RunMonitoringEvent::Finished => Some(RunNotice::Finished),
            RunMonitoringEvent::Failed => Some(RunNotice::Failed),
            RunMonitoringEvent::None => None,
        };
        if let Some(notice) = notice {
            let (_, project) = self.project_dir_and_name();
            self.notifier
                .notify(notice, &project, self.general.saved.notification_sound);
        }
        if event == RunMonitoringEvent::Converged {
            self.open_post_processing_after_convergence();
        }
        ctx.request_repaint_after(live_repaint_interval(self.last_frame_cost));
    }

    /// TOR-04-TOXhzlQ / TOR-05-QgkX7gX: "Post-Processing should open automatically" —
    /// switch the workflow-bar tab and load the fields of the case that just converged.
    fn open_post_processing_after_convergence(&mut self) {
        let case_dir = self.run_monitoring.case_dir.clone();
        let (_, case_name) = self.project_dir_and_name();
        let signal = RunSignal::from_history(&self.run_monitoring.history, &case_dir);
        let now = self.now();
        self.post_processing
            .open(&case_dir, &case_name, signal, now);
        self.active_tab = 4;
    }

    /// Desktop conventions: Run > Run / F5 — starts the solver on Run & Monitoring, if the case
    /// is ready to solve (the tab is enabled) and no run is already in flight.
    fn run_command(&mut self) {
        if !self.tab_enabled(3) || self.run_monitoring.is_running() {
            return;
        }
        self.active_tab = 3;
        self.press_run();
    }

    /// Help > Set Up OpenFOAM: the guide for what is missing, or Settings > OpenFOAM when the
    /// check found an installation or has not finished.
    fn setup_guide_command(&mut self) {
        match crate::screens::setup_guide::missing(&self.openfoam.detection) {
            Some(missing) => self.setup_guide.show(missing),
            None => self.openfoam.open_screen(None),
        }
    }

    /// Desktop conventions: Run > Stop / Shift+F5 — stops the in-flight run.
    fn stop_command(&mut self) {
        if self.run_monitoring.is_running() {
            self.run_monitoring.stop();
        }
    }

    /// TOR-06-euXu5ZG / TOR-06-4WlJ8AX / TOR-06-iTPXv3J / TOR-06-XJQfbcf / TOR-06-yOALijI /
    /// TOR-06-gIrS165: the History & Trust screen's Loading/Empty/Error/Populated states —
    /// re-read each time the tab is entered, then re-dispatched on its own state. A
    /// suppression/restoration applies its rebuilt values to the live Case Setup (and so to
    /// the project file and the case written next).
    /// PRJ-10 / PRJ-11: the notes, tags and search section (its own function
    /// so the History & Trust frame stays small).
    #[inline(never)]
    fn render_notes_panel(&mut self, ui: &mut egui::Ui) {
        if let (Some(dir), Some(name)) = (
            self.open_project_dir.clone(),
            self.open_project_name.clone(),
        ) {
            self.notes_panel.render(ui, &dir, &name);
            if self.comments_panel.render(ui, &dir, &name) {
                // The table above shows the new row.
                self.history_trust.open(&dir, &name);
            }
            self.compare_panel.render(ui, &dir, &name);
        }
    }

    fn render_history_trust(&mut self, ui: &mut egui::Ui) {
        // Epic czhzI0d (TOR-06-7j3FtMm): the credibility record follows the out-of-date mark.
        self.sync_out_of_date_flags();
        if !self.history_trust_opened {
            let (dir, name) = self.project_dir_and_name();
            self.history_trust.open(&dir, &name);
            // Epic KbcEj8T: the study meshes on as many cores as the Mesh Workspace is set to.
            self.history_trust.convergence.num_cores = self.mesh.cores.value;
            // The trust regions are re-read on tab entry too, but never under a study still
            // running in the background — its live progress is in memory, not yet on disk.
            if !self.history_trust.convergence.is_running()
                && !self.history_trust.convergence.preparing
            {
                let case_dir = self.mesh.case_dir.clone();
                self.history_trust.open_trust_regions(&case_dir);
            }
            self.history_trust_opened = true;
        }
        // Layout floor: the change log has no height limit and the trust regions sit below
        // it, so the screen body scrolls — every control stays reachable at 1024 × 768.
        // MIL-05: the register follows Case Setup and the mesh while the record is open.
        if self.history_trust.credibility.visible {
            let facts = self.setup_facts();
            self.history_trust.credibility.set_setup_facts(facts);
            // NUM-15: the mesh's checkMesh rows.
            let checks = (!self.mesh.checks().is_empty()).then(|| self.mesh.checks().to_vec());
            self.history_trust.credibility.set_mesh_checks(checks);
        }
        HistoryTrust::scroll_area().show(ui, |ui| {
            self.render_history_trust_change_log(ui);
            // The convergence-study and credibility-record regions do not depend on the change
            // log, so they show in every change-log state except a failed load.
            if self.history_trust.state != HistoryScreenState::Error {
                self.history_trust.render_trust_regions(ui);
            }
            // MIL-07: the project's handling marking, folded at the end.
            ui.separator();
            if let Some(marking) = self.marking.render(ui) {
                self.save_marking(marking);
            }
            // PRJ-10 / PRJ-11: notes, tags and search.
            self.render_notes_panel(ui);
            // REL-07: the kept autosaves and saves, each restorable.
            if let (Some(dir), Some(name)) = (
                self.open_project_dir.clone(),
                self.open_project_name.clone(),
            ) {
                if let Some(version) = self.versions.render(ui, &dir, &name) {
                    self.restore_version(&version);
                }
            }
        });
        // MIL-04: the measured data set loaded in Study Results goes into every report, with
        // its pedigree.
        let measured = match &self.study_results.measured {
            Some(Ok(table)) => Some(table.clone()),
            _ => None,
        };
        self.history_trust.credibility.set_measured_data(measured);
        // TOR-07-6iiNBJ9: "Attach to Report" puts the record into the Post-Processing
        // Report Preview and the exported report.
        if let Some(lines) = self.history_trust.credibility.attach_request.take() {
            self.post_processing.attached_credibility = Some(lines);
        }
        // MIL-06: "Export evidence package…" asks for a new folder, then writes the package.
        if std::mem::take(&mut self.history_trust.credibility.evidence_export_request) {
            let (_, name) = self.project_dir_and_name();
            if let Some(dest) = (self.case_export_dialog)(&format!("{name}-evidence")) {
                let base = self.mesh.case_dir.clone();
                let marking = self.marking.saved.clone();
                self.history_trust.credibility.export_evidence_to(
                    &dest,
                    &base,
                    &marking,
                    &change_history::now_rfc3339(),
                );
            }
        }
        // FAA-04: "Export FAA report…" asks where to save.
        if std::mem::take(&mut self.history_trust.credibility.faa_export_request) {
            if let Some(path) = (self.vv_report_dialog)("validation-and-analysis-report.md") {
                let base = self.mesh.case_dir.clone();
                self.history_trust.credibility.export_faa_report_to(
                    &path,
                    &base,
                    &change_history::now_rfc3339(),
                );
            }
        }
        // MIL-01: "Export V&V report…" asks where to save, then writes the report.
        if std::mem::take(&mut self.history_trust.credibility.vv_export_request) {
            if let Some(path) = (self.vv_report_dialog)("vv-report.md") {
                let base = self.mesh.case_dir.clone();
                self.history_trust.credibility.export_vv_report_to(
                    &path,
                    &base,
                    &change_history::now_rfc3339(),
                );
            }
        }
    }

    /// REL-10: the banner for a project file whose checksum does not match: names the damage
    /// and, when a backup reads whole, offers to open it (the action is set beside the banner).
    fn damaged_project_banner(&mut self, dir: &Path, name: &str) -> ErrorBanner {
        let problem = ui_text::tr!("gui.could_not_open_project_its_project", name = name);
        match project_store::autosave::newest_backup::<ProjectState>(dir, name) {
            Some((backup, stamp)) => {
                let banner = ErrorBanner::new(
                    problem,
                    ui_text::tr!(
                        "gui.open_the_newest_backup_saved_instead",
                        stamp = crate::screens::project_versions::stamp_text(stamp),
                        name = name
                    ),
                    OPEN_BACKUP_LABEL,
                );
                self.banner_action = Some((
                    banner.clone(),
                    BannerAction::OpenBackup {
                        dir: dir.to_path_buf(),
                        name: name.to_string(),
                        backup,
                    },
                ));
                banner
            }
            None => ErrorBanner::new(
                problem,
                ui_text::tr!("gui.no_backup_of_it_could_be"),
                ui_text::tr!("gui.dismiss"),
            ),
        }
    }

    /// REL-10: sets the damaged project file aside as `<name>.orion.json.damaged`, puts the
    /// backup in its place, and opens the project.
    fn open_backup(&mut self, dir: &Path, name: &str, backup: &Path) {
        let project = project_file_path(dir, name);
        let damaged = dir.join(format!("{name}.orion.json.damaged"));
        let swapped = std::fs::rename(&project, &damaged).and_then(|()| {
            let bytes = std::fs::read(backup)?;
            project_store::atomic_write::atomic_write(&project, &bytes)
        });
        if let Err(e) = swapped {
            tracing::error!("the backup could not be put in place: {e}");
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.could_not_open_the_backup_of", name = name, e = e),
                ui_text::tr!("gui.check_that_the_project_folder_can"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        tracing::info!("damaged project file set aside; opening its newest backup");
        self.project_banner = self.open_project_at(dir, name).err();
    }

    /// REL-07: puts a kept version on screen exactly as it was written. It is an undoable
    /// change like any edit, and the project file keeps it only once saved.
    pub(crate) fn restore_version(&mut self, version: &project_store::versions::Version) {
        let when = crate::screens::project_versions::stamp_text(version.saved_at_unix_ns);
        let kind = version.kind.label().to_lowercase();
        match project_store::autosave::load_stamped::<ProjectState>(&version.path) {
            Ok((state, _)) => {
                self.with_undo_snapshot(|app| app.apply_state(&state));
                tracing::info!("restored a kept project version");
                self.versions.status = Some(ui_text::tr!(
                    "gui.restored_the_version_from_save_to",
                    kind = kind,
                    when = when
                ));
            }
            Err(e) => {
                tracing::error!("a kept project version could not be read: {e}");
                self.versions.status = Some(ui_text::tr!(
                    "gui.the_version_from_could_not_be",
                    kind = kind,
                    when = when,
                    e = e
                ));
            }
        }
    }

    /// MIL-07: saves the handling marking beside the project file; a failed save keeps the
    /// marking already saved and says why and what to do.
    fn save_marking(&mut self, marking: project_store::marking::HandlingMarking) {
        let (dir, name) = self.project_dir_and_name();
        match marking.save(&dir, &name) {
            Ok(()) => {
                tracing::info!("handling marking saved");
                self.marking.saved_as(marking);
            }
            Err(e) => {
                tracing::error!("handling marking could not be saved: {e}");
                self.marking.status = Some(ui_text::tr!(
                    "gui.could_not_save_the_marking_check",
                    e = e,
                    handling_marking = crate::screens::handling_marking::SAVE_MARKING_LABEL
                ));
            }
        }
    }

    fn render_history_trust_change_log(&mut self, ui: &mut egui::Ui) {
        match self.history_trust.state {
            HistoryScreenState::Loading => HistoryTrust::render_loading_state(ui),
            HistoryScreenState::Empty => HistoryTrust::render_empty_state(ui),
            HistoryScreenState::Error => {
                if let Some(banner) = self.history_trust.error.clone() {
                    if banner.ui(ui).clicked() {
                        let (dir, name) = self.project_dir_and_name();
                        self.history_trust.open(&dir, &name);
                    }
                }
            }
            HistoryScreenState::Populated => {
                self.history_trust.render_populated_state(
                    ui,
                    &mut self.case_setup,
                    &self.mesh.case_dir,
                );
            }
        }
    }

    /// TOR-05-jOrfkkV / TOR-05-z7SkUGs / TOR-05-7Bqk6Wh / TOR-05-QgkX7gX / TOR-05-NdYX1ws: the
    /// Post-Processing screen's Empty/Loading/Error/Populated states. Whether there is a
    /// converged run to show comes from the project's Run History (the run line and the
    /// Empty state), or — for a case with no recorded run — from its results on disk.
    fn render_post_processing(
        &mut self,
        ui: &mut egui::Ui,
        render_state: Option<&egui_wgpu::RenderState>,
    ) {
        // Cards read best at a line length of about a screen, not across a 4K window.
        ui.set_max_width(ui.available_width().min(1600.0));
        let now = self.now();
        let case_dir = self.mesh.case_dir.clone();
        let (_, case_name) = self.project_dir_and_name();
        let signal = RunSignal::from_history(&self.run_monitoring.history, &case_dir);
        let entered = std::mem::take(&mut self.post_processing_entered);
        self.post_processing
            .sync(&case_dir, &case_name, signal, entered, now);
        self.post_processing.poll();
        self.post_processing.poll_reconstruct(now);
        if self.post_processing.is_reconstructing() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        // Epic czhzI0d (TOR-06-7j3FtMm): the out-of-date-results text, and the flag on a credibility
        // record already attached to the report.
        self.sync_out_of_date_flags();
        crate::widgets::out_of_date_notice::show(ui, self.mesh.out_of_date.as_ref());

        // PST-12: a study animation moves on past a case that did not load (its Populated
        // frames are ticked below, after the view is drawn).
        if self.post_processing.state != PostProcessingScreenState::Populated {
            self.post_processing.tick_animation(ui.ctx(), now);
        }
        match self.post_processing.state {
            PostProcessingScreenState::Empty => {
                if PostProcessing::render_empty_state(ui) {
                    self.active_tab = 3;
                }
            }
            PostProcessingScreenState::Loading => {
                // Progress feedback: keep frames coming so the result (or Cancel, at 10 s)
                // appears without waiting for input.
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
                if self.post_processing.render_loading_state(ui, now) {
                    self.post_processing.cancel_loading();
                }
            }
            PostProcessingScreenState::Error => {
                if self.post_processing.render_error_state(ui) {
                    if self.post_processing.wants_reconstruct() {
                        self.start_post_only_reconstruct(now);
                    } else {
                        self.post_processing.retry(now);
                    }
                }
            }
            PostProcessingScreenState::Populated => {
                // PST-02: Play steps on by the clock; keep frames coming while it plays or a
                // step loads.
                self.post_processing.tick_playback(now);
                if self.post_processing.playing || self.post_processing.loading_time().is_some() {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                self.post_processing.render_time_controls(ui, now);
                if let Some((mesh, colors)) = self.post_processing.take_mesh_update() {
                    self.post_viewport.set_colored_mesh(&mesh, &colors);
                    self.post_viewport
                        .set_outlines(self.post_processing.view_outlines());
                }
                let action = self.post_processing.render_populated(
                    ui,
                    &mut self.post_viewport,
                    render_state,
                );
                if action.export_report {
                    self.export_post_processing_report();
                }
                if action.reload {
                    self.post_processing.retry(now);
                }
                // PST-05: Export line (CSV)… asks where to save the sampled line.
                if std::mem::take(&mut self.post_processing.line_export_request) {
                    if let Some(path) = (self.line_csv_dialog)("line.csv") {
                        self.post_processing.stamp =
                            self.export_stamp(&self.post_processing.case_dir.clone());
                        self.post_processing.export_line_to(&path);
                    }
                }
                // PST-13: Export VTK… / Export cell values… ask where to save.
                if std::mem::take(&mut self.post_processing.vtk_export_request) {
                    let name = format!("{}.vtu", self.post_processing.case_name);
                    if let Some(path) = (self.vtk_save_dialog)(&name) {
                        self.post_processing.stamp =
                            self.export_stamp(&self.post_processing.case_dir.clone());
                        self.post_processing.export_vtk_to(&path);
                    }
                }
                // INT-10: Export CGNS… writes the mesh and the shown results, stamped.
                if std::mem::take(&mut self.post_processing.cgns_export_request) {
                    let name = format!("{}.cgns", self.post_processing.case_name);
                    if let Some(path) = (self.cgns_save_dialog)(&name) {
                        self.post_processing.stamp =
                            self.export_stamp(&self.post_processing.case_dir.clone());
                        self.post_processing.export_cgns_to(&path);
                    }
                }
                if std::mem::take(&mut self.post_processing.image_export_request) {
                    let name = format!("{}.png", self.post_processing.case_name);
                    if let Some(path) = (self.image_save_dialog)(&name) {
                        self.post_processing.stamp =
                            self.export_stamp(&self.post_processing.case_dir.clone());
                        self.post_processing.begin_image_export(ui.ctx(), path, now);
                    }
                }
                self.post_processing.poll_image_export(ui.ctx(), now);
                // PST-12: Export animation… asks for the folder the frames go to.
                if std::mem::take(&mut self.post_processing.animation_request) {
                    if let Some(folder) = (self.animation_dialog)("") {
                        self.post_processing.stamp =
                            self.export_stamp(&self.post_processing.case_dir.clone());
                        self.post_processing.begin_animation(ui.ctx(), folder, now);
                    }
                }
                // PST-12: Export study animation… shows each study case in turn.
                if std::mem::take(&mut self.post_processing.study_animation_request) {
                    let steps = self.study_animation_steps();
                    if steps.len() < 2 {
                        self.post_processing.data_export_note = Some(Err(
                            crate::screens::post_processing::STUDY_ANIMATION_NEEDS_CASES
                                .to_string(),
                        ));
                    } else if let Some(folder) = (self.animation_dialog)("") {
                        self.post_processing
                            .begin_study_animation(ui.ctx(), folder, steps, now);
                    }
                }
                self.post_processing.tick_animation(ui.ctx(), now);
                self.post_processing.poll_export(ui.ctx());
                if std::mem::take(&mut self.post_processing.compare_browse_request) {
                    if let Some(folder) = (self.compare_dialog)("") {
                        // path-ok: the chosen folder goes into the user's own path field
                        self.post_processing.compare_path_text = folder.display().to_string();
                    }
                }
                if std::mem::take(&mut self.post_processing.cell_csv_export_request) {
                    let name = format!("{}-cells.csv", self.post_processing.case_name);
                    if let Some(path) = (self.cell_csv_dialog)(&name) {
                        self.post_processing.stamp =
                            self.export_stamp(&self.post_processing.case_dir.clone());
                        self.post_processing.export_cell_values_to(&path);
                    }
                }
            }
        }
    }

    /// RUN-02 "post only": "Reconstruct results" on Post-Processing reconstructs the final time
    /// of a parallel run whose results are only in its processor folders, with no mesher and
    /// no solver, then loads the case. Refused while a run is going on in the same case, or with
    /// no usable OpenFOAM installation.
    fn start_post_only_reconstruct(&mut self, now: std::time::Instant) {
        let case_dir = self.post_processing.case_dir.clone();
        let started = if self.run_monitoring.is_running() {
            Err(ui_text::tr!("gui.a_run_is_still_going_on").to_string())
        } else {
            match self.openfoam.usable() {
                Err(refusal) => {
                    let banner = refusal.banner();
                    Err(format!("{} {}", banner.problem, banner.next_action))
                }
                Ok(installation) => {
                    let backend = (self.solver_backend)(&installation);
                    run_control::session::RunSession::reconstruct_only(
                        &installation,
                        &case_dir,
                        backend,
                    )
                    .map_err(|e| match e {
                        wsl2_bridge::BackendError::ProcessError(why) => why,
                        other => {
                            let banner =
                                crate::screens::run_monitoring::start_failure_banner(other);
                            format!("{} {}", banner.problem, banner.next_action)
                        }
                    })
                }
            }
        };
        self.post_processing.start_reconstruct(started, now);
    }

    /// PRJ-07: File > Export Case… — asks for a folder and writes a clean, portable copy of the
    /// project's case there (inputs and mesh, no run results, an Allrun); the outcome is shown
    /// above every tab.
    fn export_case_command(&mut self) {
        let case_dir = self.mesh.case_dir.clone();
        if !case_dir.join("system/controlDict").is_file() {
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.nothing_to_export_yet_this_project"),
                ui_text::tr!("gui.generate_the_mesh_on_the_mesh"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        let (_, name) = self.project_dir_and_name();
        let Some(dest) = (self.case_export_dialog)(&format!("{name}-case")) else {
            return;
        };
        let wsl = wsl2_bridge::windows_to_wsl_path(&case_dir).ok();
        let marking = self.marking.saved.clone();
        match crate::case_export::export_case(&case_dir, &dest, wsl.as_deref(), &marking) {
            Ok(report) => {
                let folder = dest
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                    .unwrap_or_default();
                tracing::info!("export case: exported {} files", report.files_copied);
                self.log_access("export-case");
                self.export_note = Some(report.summary(&folder));
            }
            Err(e) => {
                tracing::error!("export case: {e}");
                self.project_banner = Some(ErrorBanner::new(
                    e.problem,
                    e.next_action,
                    ui_text::tr!("gui.dismiss"),
                ));
            }
        }
    }

    /// MIL-03 / MIL-07: the identity of `case_dir`'s configuration and the project's marking,
    /// for a plot image or data table exported from that case.
    fn export_stamp(&self, case_dir: &std::path::Path) -> crate::export_stamp::ExportStamp {
        crate::export_stamp::ExportStamp::new(
            Some(crate::config_identity(
                case_dir,
                self.openfoam.usable().ok().as_ref(),
            )),
            self.marking.saved.clone(),
        )
    }

    /// MIL-03 / MIL-07: the same for a study's exports: the inputs hash covers every case
    /// folder of the study (the base case's alone when the study has no case folders yet).
    fn study_export_stamp(&self) -> crate::export_stamp::ExportStamp {
        let base = self.mesh.case_dir.clone();
        let (project_dir, name) = self.project_dir_and_name();
        let study_dir = crate::study_run::study_dir(&project_dir, &name);
        let folders: Vec<String> = match &self.study_results.state {
            crate::screens::study_results::ResultsState::Populated(r) => {
                r.cases.iter().map(|c| c.folder.clone()).collect()
            }
            _ => Vec::new(),
        };
        let mut identity = crate::config_identity(&base, self.openfoam.usable().ok().as_ref());
        if !folders.is_empty() {
            identity.inputs_sha256 = crate::export_stamp::study_inputs_sha256(&study_dir, &folders);
        }
        crate::export_stamp::ExportStamp::new(Some(identity), self.marking.saved.clone())
    }

    /// File > Export Report… / Ctrl+E: exports from Post-Processing when it shows a case, and
    /// otherwise says why nothing was exported and what to do.
    fn export_report_command(&mut self) {
        if self.post_processing.state == PostProcessingScreenState::Populated {
            self.active_tab = 4;
            self.export_post_processing_report();
        } else {
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.nothing_to_export_yet_post_processing"),
                ui_text::tr!("gui.open_post_processing_once_a_run"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
    }

    /// TOR-05-7Bqk6Wh: asks where to save (a native Save dialog — Desktop conventions) and
    /// writes the report there; the screen shows the outcome.
    fn export_post_processing_report(&mut self) {
        let default_name = format!("{}-report.pdf", self.post_processing.case_name);
        if let Some(path) = (self.report_save_dialog)(&default_name) {
            self.post_processing.chosen_installation = self.openfoam.usable().ok();
            // MIL-07: the report carries the project's handling marking.
            self.post_processing.marking = self.marking.saved.clone();
            // PST-14: the setup, mesh statistics, convergence history and the run's history
            // state, read from the case files and the run's record.
            let case_dir = self.post_processing.case_dir.clone();
            let record = self
                .run_monitoring
                .history
                .records
                .iter()
                .rev()
                .find(|r| r.case_dir.as_deref() == Some(case_dir.as_path()));
            let changes = match (&self.open_project_dir, &self.open_project_name) {
                (Some(dir), Some(name)) => {
                    change_history::history_line_count(dir, name).unwrap_or(0)
                }
                _ => 0,
            };
            self.post_processing.report_sections =
                run_control::report_sections::sections_text(&case_dir, record, changes);
            self.post_processing.report_charts =
                crate::report_charts::report_charts(&case_dir, record);
            // The outcome (success line or failure banner) is kept on the screen itself.
            let _ = self.post_processing.export_report_to(&path);
        }
    }

    /// Starts the solver (through `solver_backend` — the real WSL2 bridge in the app) in the
    /// case directory Case Setup already wrote, recording the run under the current project's
    /// own Run History file. Also how Retry and Resume run the case again: a stopped case's
    /// `controlDict` already says `startFrom latestTime;`.
    /// RUN-06: "Preview decomposition" — splits a scratch copy of the mesh in the background and
    /// shows the balance. A missing installation or mesh is shown in the preview area.
    /// RUN-14: sends the case to the cluster named in the Run settings and follows the job.
    fn start_cluster_run(&mut self) {
        let case = self.mesh.case_dir.clone();
        self.run_monitoring
            .cluster
            .start(case, crate::network_policy::Policy::default_dir());
    }

    fn start_decomposition_preview(&mut self) {
        use crate::screens::run_monitoring::DecompositionPreviewState;
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.run_monitoring.decomposition_preview =
                    DecompositionPreviewState::Failed(ui_text::tr!(
                        "gui.open_settings_openfoam_to_choose_an",
                        trim_end_matches = refusal.banner().problem.trim_end_matches('.')
                    ));
                return;
            }
        };
        let cores = self.run_monitoring.cores.value.unwrap_or(1);
        if cores < 2 {
            self.run_monitoring.decomposition_preview = DecompositionPreviewState::Failed(
                ui_text::tr!("gui.a_decomposition_needs_2_or_more").to_string(),
            );
            return;
        }
        let backend = (self.solver_backend)(&installation);
        self.run_monitoring.start_decomposition_preview(
            self.mesh.case_dir.clone(),
            installation.distribution.clone(),
            cores,
            backend,
        );
    }

    /// RUN-01: the Run button, F5 and every other "start the run" entry. A case that has no mesh
    /// but a blockMeshDict (the pitzDaily template) is meshed first (blockMesh, checkMesh, on a
    /// background thread with the Run screen showing progress and Cancel); when the mesh passes
    /// the quality gate the solver starts by itself, and the session decomposes, solves and
    /// reconstructs. Any other case starts the solver at once.
    fn press_run(&mut self) {
        if self.pipeline.is_some() {
            return;
        }
        if crate::run_pipeline::needs_block_mesh(&self.mesh.case_dir) {
            self.start_pipeline_mesh();
            return;
        }
        self.start_solver_run();
    }

    /// RUN-01: the meshing stage of a one-button run.
    fn start_pipeline_mesh(&mut self) {
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.run_monitoring.show_refusal(refusal.banner());
                self.setup_guide.show_deferred();
                return;
            }
        };
        let backend = (self.mesh_backend)(&installation);
        if self.mesh.begin_block_mesh(&installation, move || backend) {
            self.pipeline = Some(crate::run_pipeline::PipelineStage::Meshing);
        } else {
            self.run_monitoring.show_refusal(ErrorBanner::new(
                ui_text::tr!("gui.the_run_could_not_start_the"),
                ui_text::tr!("gui.wait_for_it_to_end_on"),
                ui_text::tr!("gui.dismiss"),
            ));
        }
    }

    /// RUN-01: every frame — moves a one-button run on from meshing to the solver, or stops it
    /// with the reason on the Run screen; takes the template copy's result.
    fn drive_pipeline(&mut self, ctx: &egui::Context) {
        self.poll_template_load(ctx);
        self.poll_chemkin_load(ctx);
        use crate::run_pipeline::PipelineStage;
        let Some(stage) = self.pipeline else {
            return;
        };
        if !self.mesh.poll_mesh() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        self.pipeline = None;
        if stage == PipelineStage::Cancelling {
            return;
        }
        if self.mesh.state == crate::screens::mesh_workspace::ScreenState::Error {
            let problem = self.mesh.error.as_ref().map_or_else(
                || ui_text::tr!("gui.the_mesh_could_not_be_made").to_string(),
                |banner| banner.problem.clone(),
            );
            self.run_monitoring.show_refusal(ErrorBanner::new(
                ui_text::tr!("gui.the_run_did_not_start", problem = problem),
                ui_text::tr!("gui.open_the_mesh_tab_to_read"),
                crate::run_pipeline::OPEN_MESH_LABEL,
            ));
            return;
        }
        self.start_solver_run();
    }

    /// RUN-01: the Cancel button of the meshing stage.
    fn cancel_pipeline(&mut self) {
        if self.pipeline.is_some() {
            self.pipeline = Some(crate::run_pipeline::PipelineStage::Cancelling);
            self.mesh.cancel_mesh();
        }
    }

    /// ADV-34: an Import chemistry button of Case Setup was pressed: asks for the files, then
    /// imports them (OpenFOAM files now; a CHEMKIN mechanism on a worker thread).
    fn handle_chemistry_request(
        &mut self,
        request: crate::screens::case_setup_wizard::ChemistryRequest,
    ) {
        use crate::screens::case_setup_wizard::ChemistryRequest;
        match request {
            ChemistryRequest::OpenFoamFiles => {
                let Some(reactions) = (self.chemistry_dialog)(ui_text::tr!(
                    "gui.chemistry_choose_the_reactions_file"
                )) else {
                    return;
                };
                let Some(thermo) = (self.chemistry_dialog)(ui_text::tr!(
                    "gui.chemistry_choose_the_thermo_file_thermo"
                )) else {
                    return;
                };
                self.case_setup.import_chemistry_from(&reactions, &thermo);
            }
            ChemistryRequest::Chemkin => {
                if self.chemkin_load.is_some() {
                    return;
                }
                let Some(mechanism) = (self.chemistry_dialog)(ui_text::tr!(
                    "gui.chemkin_choose_the_mechanism_file_chem"
                )) else {
                    return;
                };
                let Some(thermo) = (self.chemistry_dialog)(ui_text::tr!(
                    "gui.chemkin_choose_the_thermodynamics_file"
                )) else {
                    return;
                };
                let Some(transport) =
                    (self.chemistry_dialog)(ui_text::tr!("gui.chemkin_choose_the_transport_file"))
                else {
                    return;
                };
                let installation = match self.openfoam.usable() {
                    Ok(installation) => installation,
                    Err(refusal) => {
                        self.case_setup.chemistry_note = Some(Err(format!(
                            "{} {}",
                            refusal.banner().problem,
                            refusal.banner().next_action
                        )));
                        return;
                    }
                };
                let backend = (self.solver_backend)(&installation);
                let files = crate::chemkin_import::ChemkinFiles {
                    mechanism,
                    thermo,
                    transport,
                };
                let name = files
                    .mechanism
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let mut backend = backend;
                    let result = crate::chemkin_import::import_chemkin(
                        &mut *backend,
                        &installation,
                        &files,
                        &std::env::temp_dir(),
                        &std::sync::atomic::AtomicBool::new(false),
                    );
                    let _ = tx.send(result);
                });
                self.chemkin_load = Some(rx);
                self.case_setup.chemistry_note = Some(Ok(ui_text::tr!(
                    "gui.converting_with_chemkintofoam_this_takes",
                    name = name
                )));
            }
        }
    }

    /// ADV-34: takes the CHEMKIN conversion's result once the worker thread is done.
    fn poll_chemkin_load(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.chemkin_load else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(ui_text::tr!("gui.the_chemkin_conversion_stopped_without_a").to_string())
            }
        };
        self.chemkin_load = None;
        self.case_setup
            .apply_chemistry_import(result, ui_text::tr!("gui.the_chemkin_mechanism"));
    }

    /// RUN-01: "Copy pitzDaily template" — copies the chosen OpenFOAM's pitzDaily tutorial into
    /// the project's case folder on a worker thread, refusing a folder that holds a case.
    fn start_template_load(&mut self) {
        if self.template_load.is_some() {
            return;
        }
        if let Some(reason) = crate::run_pipeline::template_refusal(&self.mesh.case_dir) {
            self.mesh.error = Some(ErrorBanner::new(
                reason,
                ui_text::tr!("gui.choose_an_empty_case_folder"),
                ui_text::tr!("gui.dismiss"),
            ));
            self.mesh.state = crate::screens::mesh_workspace::ScreenState::Error;
            return;
        }
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.mesh.show_refusal(refusal.banner());
                self.setup_guide.show_deferred();
                return;
            }
        };
        let backend = (self.solver_backend)(&installation);
        let case_dir = self.mesh.case_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut backend = backend;
            let result = crate::run_pipeline::clone_template(
                &mut *backend,
                &installation,
                &case_dir,
                &std::sync::atomic::AtomicBool::new(false),
            );
            let _ = tx.send(result);
        });
        self.template_load = Some(rx);
    }

    fn poll_template_load(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.template_load else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(ui_text::tr!("gui.the_template_copy_stopped_without_a").to_string())
            }
        };
        self.template_load = None;
        match result {
            Ok(()) => {
                tracing::info!("the pitzDaily template was copied into the case");
                // A tutorial is a complete case, so the Run tab opens: Run meshes it, then solves.
                self.case_setup.solved = true;
                self.mesh.template_loaded();
            }
            Err(reason) => {
                tracing::warn!("the pitzDaily template could not be copied");
                self.mesh.error = Some(ErrorBanner::new(
                    reason,
                    ui_text::tr!("gui.load_the_template_again"),
                    ui_text::tr!("gui.dismiss"),
                ));
                self.mesh.state = crate::screens::mesh_workspace::ScreenState::Error;
            }
        }
    }

    fn start_solver_run(&mut self) {
        // TOR-06-CGM1u0g: no solver starts on a mesh a suppression or roll-back made out of
        // date; the message names the change and says to mesh again.
        if let Some(banner) = self.out_of_date_refusal() {
            self.run_monitoring.show_refusal(banner);
            return;
        }
        self.log_access("run-start");
        // Issue #101 review: every entry (Run, Resume, Re-run, F5) refuses while the case has an
        // unconfirmed process — the banner above the buttons has the way back.
        if let Some(reason) = wsl2_bridge::unconfirmed_refusal(&self.mesh.case_dir) {
            self.run_monitoring.show_refusal(ErrorBanner::new(
                reason,
                ui_text::tr!("gui.click_solver_is_gone_once_it"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        // MSH-36: the mesh-quality gate also holds at the solver start (not only on the Case
        // Setup tab), so a re-mesh that fails a mandatory check blocks Run, Resume and F5 until
        // the mesh is fixed or an override (recorded in the change history) is given.
        if let Some(reason) = self.mesh.solver_start_block() {
            self.run_monitoring.show_refusal(ErrorBanner::new(
                reason,
                ui_text::tr!("gui.open_the_mesh_tab_to_fix"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        // PHY-23: the case is checked before every start — each field has initial values,
        // every patch a condition in every field, and the schemes are complete. The first
        // problem is shown with the patch and field it concerns.
        let problems = case_writer::preflight::check_case(&self.mesh.case_dir);
        if let Some(first) = problems.first() {
            let more = match problems.len() {
                1 => String::new(),
                n => ui_text::tr!("gui.more_problem_s_after_this_one", n = n - 1),
            };
            tracing::warn!("pre-run check found {} problem(s)", problems.len());
            self.run_monitoring.show_refusal(ErrorBanner::new(
                ui_text::tr!(
                    "gui.the_case_cannot_run_yet",
                    message = first.message,
                    more = more
                ),
                ui_text::tr!("gui.fix_it_then_click_run_again"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        if self.mesh.override_recorded {
            tracing::warn!(
                "solver started on a mesh that failed the quality gate; override reason: {}",
                self.mesh.override_justification.trim()
            );
        }
        // TOR-04-Dlcn7iN / TOR-04-RwbAli4 / TOR-04-GAvLFt0: no solver starts without a usable
        // installation; the screen says why and offers "Open Settings".
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.run_monitoring.show_refusal(refusal.banner());
                self.setup_guide.show_deferred();
                return;
            }
        };
        let case_dir = self.mesh.case_dir.clone();
        let (dir, name) = self.project_dir_and_name();
        let history_path = dir.join(run_history_file_name(&name));
        let started_at = change_history::now_rfc3339();
        let backend = (self.solver_backend)(&installation);
        // PHY-39: the run is linked to its inputs and to the change the project is at.
        let entry = change_history::ChangeLog::load(&dir, &name)
            .ok()
            .map(|log| log.len() as u64)
            .filter(|n| *n > 0);
        self.run_monitoring.inputs_target = Some((dir.clone(), name.clone(), entry));
        self.run_monitoring.begin_run(
            &case_dir,
            history_path,
            started_at,
            &installation,
            move || backend,
        );
    }

    /// PHY-39: Run History > Inputs… — asks for a folder and writes the run's exact input case
    /// there from the project's store, checked against the SHA-256 recorded for the run. The
    /// outcome is shown above every tab.
    fn rebuild_run_inputs(&mut self, index: usize) {
        let Some(record) = self.run_monitoring.history.records.get(index).cloned() else {
            return;
        };
        let Some(inputs) = record.inputs else {
            return;
        };
        let Some(dest) = (self.case_export_dialog)(&format!("{}-inputs", record.id)) else {
            return;
        };
        let (dir, name) = self.project_dir_and_name();
        let rebuilt = project_store::snapshots::SnapshotStore::open(&dir, &name)
            .map_err(|e| ui_text::tr!("gui.the_project_s_store_could_not", e = e))
            .and_then(|store| run_control::run_inputs::rebuild(&store, &inputs, &dest));
        match rebuilt {
            Ok(files) => {
                let folder = dest
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                    .unwrap_or_default();
                tracing::info!("run inputs rebuilt: {files} files");
                self.export_note = Some(ui_text::tr!(
                    "gui.wrote_the_input_files_of_run",
                    files = files,
                    id = record.id,
                    folder = folder,
                    inputs_sha256 = &inputs.inputs_sha256[..12.min(inputs.inputs_sha256.len())]
                ));
            }
            Err(e) => {
                tracing::error!("run inputs could not be rebuilt: {e}");
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!("gui.could_not_rebuild_the_inputs_of", id = record.id, e = e),
                    ui_text::tr!("gui.choose_an_empty_folder_you_can"),
                    ui_text::tr!("gui.dismiss"),
                ));
            }
        }
    }

    /// TOR-04-5XAwmFI: opens a Run History row's actual solver log in the OS text viewer — the
    /// log path the record itself names, checked against that record's own case directory
    /// (`resolve_run_log`). A log that cannot be opened is reported with the next action.
    fn open_run_log(&mut self, index: usize) {
        let Some(record) = self.run_monitoring.history.records.get(index).cloned() else {
            return;
        };
        let result = resolve_run_log(&record, &self.run_monitoring.case_dir).and_then(|path| {
            (self.log_opener)(&path)
                .map_err(|e| run_log_open_banner(&record.id, &e.to_string(), &path))
        });
        if let Err(banner) = result {
            self.run_monitoring.show_history_problem(banner);
        }
    }

    // ---- Epic czhzI0d: mesh currency (TOR-06-7j3FtMm / TOR-06-EA4pCRv) -----------------------
    /// Marks the mesh out of date, naming change `change_id`, or clears the mark when a state
    /// comparison finds the case equal to the state the mesh was built from, without saying how
    /// the case changed. The history actions call `note_case_changed` with the wording.
    #[cfg(test)]
    pub(crate) fn note_case_changed_by_history(&mut self, change_id: u64, description: String) {
        self.note_case_changed(change_id, description, None);
    }

    /// Writes the case and starts a mesh run against the real WSL2 bridge, from the current
    /// project's imported geometry, domain, refinement boxes, and patches.
    /// RUN-02: checks the existing mesh alone (no re-mesh), in the usable installation.
    fn start_check_only(&mut self) {
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.mesh.show_refusal(refusal.banner());
                self.setup_guide.show_deferred();
                return;
            }
        };
        let named = match &self.geometry.imported_mesh {
            Some(mesh) => {
                meshing::case_writer::named_patches_with_faces(mesh, &self.geometry.patches)
            }
            None => Vec::new(),
        };
        let backend = (self.mesh_backend)(&installation);
        self.mesh
            .begin_check_only(named, &installation, move || backend);
    }

    /// REL-08: re-runs the meshing a shutdown cut off, on the case's own dictionaries.
    fn start_interrupted_rerun(&mut self) {
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.mesh.show_refusal(refusal.banner());
                self.setup_guide.show_deferred();
                return;
            }
        };
        let backend = (self.mesh_backend)(&installation);
        if self.mesh.begin_rerun(&installation, move || backend) {
            self.case_setup.solved = false;
            self.record_pending_mesh_basis();
        }
    }

    /// MSH-05: imports `mesh_file` as the case's mesh, in the usable installation.
    /// INT-09 / INT-10: asks where to save, then writes the mesh on its own thread. The banner
    /// says it is exporting at once and what came out when it ends.
    fn start_mesh_export(&mut self) {
        if self.mesh_export_rx.is_some() {
            return;
        }
        let case = self.mesh.case_dir.clone();
        let name = format!("{}.msh", self.mesh_export_name());
        let Some(path) = (self.mesh_export_dialog)(&name) else {
            return;
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.export_note = Some(ui_text::tr!("gui.exporting_the_mesh_to", file = file));
        let (tx, rx) = std::sync::mpsc::channel();
        self.mesh_export_rx = Some(rx);
        std::thread::spawn(move || {
            let note = match crate::mesh_export::export(&case, &path) {
                Ok(text) => text,
                Err(problem) => problem,
            };
            let _ = tx.send(note);
        });
    }

    fn mesh_export_name(&self) -> String {
        self.geometry
            .project
            .as_ref()
            .map_or_else(|| "mesh".to_string(), |p| p.name.clone())
    }

    /// Takes the note of a finished mesh export.
    fn poll_mesh_export(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.mesh_export_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(note) => {
                if note.starts_with("Exported") {
                    self.log_access("export-mesh");
                }
                self.export_note = Some(note);
                self.mesh_export_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.export_note =
                    Some(ui_text::tr!("gui.the_mesh_export_stopped_without_a").to_string());
                self.mesh_export_rx = None;
            }
        }
    }

    fn start_mesh_import(&mut self, mesh_file: std::path::PathBuf) {
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.mesh.show_refusal(refusal.banner());
                self.setup_guide.show_deferred();
                return;
            }
        };
        let backend = (self.mesh_backend)(&installation);
        self.mesh
            .begin_import(mesh_file, &installation, move || backend);
    }

    fn start_mesh_run(&mut self) {
        let Some(mesh) = self.geometry.imported_mesh.clone() else {
            // F18 (full-app test): Mesh with no geometry says why nothing happens.
            self.mesh.error = Some(crate::widgets::error_banner::ErrorBanner::new(
                ui_text::tr!("gui.cannot_mesh_there_is_no_geometry"),
                ui_text::tr!("gui.import_geometry_on_the_geometry_step"),
                ui_text::tr!("gui.ok"),
            ));
            self.mesh.state = MeshScreenState::Error;
            return;
        };
        // TOR-04-b66ezBU / TOR-04-oIYjuop / TOR-04-GAvLFt0: no mesher starts without a usable
        // installation; the screen says why and offers "Open Settings".
        let installation = match self.openfoam.usable() {
            Ok(installation) => installation,
            Err(refusal) => {
                self.mesh.show_refusal(refusal.banner());
                self.setup_guide.show_deferred();
                return;
            }
        };
        let domain = self.geometry.domain;
        let refinement_boxes = self.geometry.refinement_boxes.clone();
        let patches = self.geometry.patches.clone();
        // TOR-02-LHT4CV6: the material point set on the Geometry Workspace is what the
        // Mesh Workspace checks before meshing.
        self.mesh.material_point = self.geometry.material_point;
        // Issue #38: the unit those lengths are in, so the case is written in metres.
        self.mesh.length_unit = self.geometry.length_units().map(Into::into);
        // TOR-02-uCWaKpo: the run's resolution is recorded in the open project's history.
        let project = self
            .open_project_dir
            .as_deref()
            .zip(self.open_project_name.as_deref());
        // TOR-02-uCWaKpo: every run's resolution is recorded, so a project with no folder to
        // hold its change history is not meshed (the New Project dialog writes the folder; this
        // guards any path that leaves a project without one).
        if project.is_none() {
            self.mesh.error = Some(crate::widgets::error_banner::ErrorBanner::new(
                ui_text::tr!("gui.cannot_mesh_the_project_has_no"),
                ui_text::tr!("gui.create_the_project_with_new_project"),
                ui_text::tr!("gui.ok"),
            ));
            self.mesh.state = MeshScreenState::Error;
            return;
        }
        let backend = (self.mesh_backend)(&installation);
        let case_rewritten = self.mesh.begin_mesh(
            &mesh,
            &domain,
            &refinement_boxes,
            &patches,
            &installation,
            project,
            move || backend,
        );
        // Re-meshing replaces Case Setup's controlDict/fvSchemes/fvSolution with the meshing
        // versions, so the case is no longer solvable as written: Run & Monitor stays disabled
        // until the user runs Case Setup's "Write case" again (PR #56 review).
        if case_rewritten {
            self.case_setup.solved = false;
        }
        // Epic czhzI0d: the case this run meshes is the mesh's basis if the run succeeds.
        self.record_pending_mesh_basis();
        // Issue #83 review: Mesh was refused for an invalid S-01 domain or refinement-box
        // value. Go to the Geometry Workspace with that field focused, where its message is
        // shown next to it. The S-02 banner stays for when the user comes back.
        if let Some(field) = self.mesh.s01_focus.take() {
            self.geometry.focus_request = Some(field);
            self.active_tab = 0;
        }
    }

    /// TOR-02-beIdTso / TOR-04-RGQuJRC: one project core count — whichever screen's field the
    /// user changed this frame becomes the value both show.
    fn sync_project_core_count(&mut self) {
        let case_dir = self.mesh.case_dir.clone();
        self.run_monitoring.load_decomposition_for(&case_dir);
        if self.mesh.cores != self.project_cores {
            self.project_cores = self.mesh.cores.clone();
            self.run_monitoring.cores = self.mesh.cores.clone();
        } else if self.run_monitoring.cores != self.project_cores {
            self.project_cores = self.run_monitoring.cores.clone();
            self.mesh.cores = self.run_monitoring.cores.clone();
        }
    }

    /// TOR-04-RGQuJRC: applies a physical-core detection result as the project core count's
    /// default (physical − 1, or no value with the reason) — the same path the screens' own
    /// defaults take (`CoreCountField::from_detection`); tests inject a machine's count here.
    pub fn set_detected_physical_cores(&mut self, detected: Result<u32, String>) {
        let field = crate::widgets::core_count::CoreCountField::from_detection(detected);
        self.mesh.cores = field.clone();
        self.run_monitoring.cores = field.clone();
        self.project_cores = field;
    }

    /// The directory and name the project's own files (change history, run history) are
    /// written under — the open project's folder/name once one is open, or a temp fallback
    /// otherwise (so a headless run with no project still has somewhere to write).
    /// PST-12: the study's cases that have results, in case order, for a study animation. Reads
    /// the study folder now (the user just clicked), so it does not depend on the Case Setup
    /// results table having been opened.
    fn study_animation_steps(&self) -> Vec<crate::screens::post_processing::CaseStep> {
        let (project_dir, name) = self.project_dir_and_name();
        let study_dir = crate::study_run::study_dir(&project_dir, &name);
        let Ok(results) = crate::study_results::read_study(&study_dir) else {
            return Vec::new();
        };
        results
            .cases
            .iter()
            .map(|c| crate::screens::post_processing::CaseStep {
                dir: study_dir.join(&c.folder),
                name: c.folder.clone(),
                label: c.label.clone(),
            })
            .filter(|step| post_processing::case_loader::has_results_on_disk(&step.dir))
            .collect()
    }

    fn project_dir_and_name(&self) -> (std::path::PathBuf, String) {
        if let (Some(dir), Some(name)) = (&self.open_project_dir, &self.open_project_name) {
            return (dir.clone(), name.clone());
        }
        match &self.geometry.project {
            Some(project) => (self.geometry.project_dir.clone(), project.name.clone()),
            None => (std::env::temp_dir(), "untitled".to_string()),
        }
    }

    /// TOR-02-8ZWRzWX: opens the log "at the failing stage" — since there is no portable way to
    /// tell the OS's default text viewer to scroll to a line, `MeshWorkspace::view_log` writes
    /// out only the slice from the failing stage's own marker onward
    /// (`meshing::runner::log_from_stage`), so opening the file really does start the reader
    /// at that stage. A write or launch failure is shown on the Error state.
    fn open_mesh_log(&mut self) {
        let Some(log_path) = self.mesh.view_log() else {
            return;
        };
        #[cfg(windows)]
        if let Err(e) = std::process::Command::new("notepad").arg(&log_path).spawn() {
            self.mesh.log_problem = Some(mesh_log_open_problem(&e.to_string(), &log_path));
        }
        #[cfg(not(windows))]
        let _ = log_path;
    }

    fn simulate_wsl2_error_debug(&mut self, _ui: &mut egui::Ui) {
        // Demonstrates TOR-01-zunCHHB through the real `wsl2_bridge::Backend` trait: the
        // stub backend's forced-failure mode returns the same `BackendError::Unreachable`
        // the real WSL2 bridge would, so the error banner names a real backend error, not
        // a hand-written string.
        use wsl2_bridge::{Backend, BackendError};
        // not-ui-text: WSL distribution name
        let mut backend = stub_backend::StubBackend::forced_unreachable("Ubuntu");
        if let Err(BackendError::Unreachable { distribution }) =
            // not-ui-text: WSL distribution name
            backend.start("Ubuntu", "simpleFoam", &[])
        {
            self.geometry.error = Some(ErrorBanner::wsl2_unreachable(&distribution));
            self.geometry.state = ScreenState::Error;
        }
    }

    fn render_project_buttons_and_new_project_dialog(
        &mut self,
        ui: &mut egui::Ui,
        show_buttons: bool,
    ) {
        let mut new_project_button_id = ui.id().with(new_project_open_button_id());
        if show_buttons {
            new_project_button_id = self.render_project_buttons(ui);
        }
        self.render_project_notes_and_dialog(ui, new_project_button_id);
    }

    /// The New / Open / Save / Save as buttons of the start page; returns the New button's id.
    fn render_project_buttons(&mut self, ui: &mut egui::Ui) -> egui::Id {
        // TOR-01-21o2j3S: the "New Project" button carries the stable id focus returns to when
        // the dialog it opens is closed — captured once here, used by the dialog closure below
        // in the same frame.
        let new_project_button = ui
            .push_id(new_project_open_button_id(), |ui| {
                tool_button::action_button(ui, Icon::New, ui_text::tr!("gui.new_project_2"))
                    .on_hover_text(ui_text::tr!("gui.create_a_new_project_a_name"))
            })
            .inner;
        let new_project_button_id = new_project_button.id;
        if new_project_button.clicked() {
            self.new_project_command();
        }
        // TOR-08-YN7t1Kz: the same action as File > Open Project… (Ctrl+O).
        if tool_button::action_button(ui, Icon::Open, OPEN_PROJECT_MENU_TEXT.get())
            .on_hover_text(ui_text::tr!("gui.open_an_existing_project_file_ctrl"))
            .clicked()
        {
            self.open_existing_project();
        }
        // BAS-01: the same actions as File > Save (Ctrl+S) and File > Save As… (Ctrl+Shift+S).
        if tool_button::action_button(ui, Icon::Save, SAVE_PROJECT_BUTTON.get())
            .on_hover_text(ui_text::tr!("gui.save_the_project_ctrl_s"))
            .clicked()
        {
            self.save_project();
        }
        if tool_button::action_button(ui, Icon::Save, SAVE_PROJECT_AS_BUTTON.get())
            .on_hover_text(ui_text::tr!("gui.save_a_copy_of_the_project"))
            .clicked()
        {
            self.start_save_as();
        }
        new_project_button_id
    }

    fn render_project_notes_and_dialog(
        &mut self,
        ui: &mut egui::Ui,
        new_project_button_id: egui::Id,
    ) {
        if let Some(note) = &self.template_note {
            if crate::screens::template_picker::render_note(ui, note) {
                self.template_note = None;
            }
        }

        let project_before = self.geometry.project.clone();
        let had_project_before = project_before.is_some();
        if self.geometry.new_project_dialog_open {
            egui::Window::new(ui_text::tr!("gui.new_project_2"))
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    self.geometry
                        .render_new_project_dialog(ui, new_project_button_id);
                });
        }
        // The dialog calls `create_project_file` on itself; detecting the project's appearance
        // here (rather than threading a callback through the dialog) is this screen's own
        // generic "something changed" signal, the same one `with_undo_snapshot` uses.
        let created = self.geometry.take_project_created();
        if !had_project_before {
            if let Some(project) = self.geometry.project.clone() {
                let dir = self.geometry.project_dir.clone();
                self.open_project(dir, project.name.clone());
                self.write_pending_template();
                // `create_project_file` wrote a bare `project::Project` (name/units only);
                // overwrite it with the full `ProjectState` immediately so the file's schema is
                // `ProjectState` from the moment of creation onward.
                let state = self.current_project_state();
                self.save_project_file(state);
                self.mark_saved();
            }
        } else if created {
            // Issue #138: a project was already open — switch to the new one as Open does.
            if let Some(project) = self.geometry.project.clone() {
                self.switch_to_new_project(project, project_before);
            }
        }
    }

    /// PRJ-02: a project started from a template gets the template written into its case folder
    /// (the folder `open_project` has just chosen); what was written, or why not, is kept for the
    /// note under the project buttons. An empty project clears an older note.
    fn write_pending_template(&mut self) {
        if let Some(plugin) = self.geometry.take_pending_plugin_template() {
            self.template_note = Some(
                match crate::plugins::write_template(&self.mesh.case_dir, &plugin) {
                    Ok(written) => {
                        tracing::info!("plugin case template {} written", plugin.name());
                        crate::screens::template_picker::TemplateNote::written_plugin(written)
                    }
                    Err(problems) => {
                        tracing::warn!("plugin case template {} not written", plugin.name());
                        crate::screens::template_picker::TemplateNote::failed(
                            &plugin.title,
                            &problems,
                        )
                    }
                },
            );
            return;
        }
        self.template_note = self.geometry.take_pending_template().map(|template| {
            match crate::case_templates::write_template(&self.mesh.case_dir, template) {
                Ok(written) => {
                    tracing::info!("case template {} written", template.slug());
                    crate::screens::template_picker::TemplateNote::written(written)
                }
                Err(problems) => {
                    tracing::warn!("case template {} not written", template.slug());
                    crate::screens::template_picker::TemplateNote::failed(
                        template.label(),
                        &problems,
                    )
                }
            }
        });
    }

    /// Issue #138: the "New Project" dialog created `project` while another project was open.
    /// Switches to it the way opening a project does (`load_project`): the open project's pending
    /// field-edit history is written to its own log first, then its queued saves are finished
    /// and its lock released and the new project locked (`open_project`), the screens start from
    /// a fresh project state, and the undo stack starts over — so nothing more is ever saved to
    /// the old project's file, and undo cannot reach back into it.
    fn switch_to_new_project(
        &mut self,
        project: crate::project::Project,
        previous: Option<crate::project::Project>,
    ) {
        // Issue #149: written under the still-open project's name, before anything changes —
        // or the switch is refused, and the open project stays exactly as it was.
        if let Err(e) = self.settle_open_project_history() {
            let current = self.open_project_name.clone().unwrap_or_default();
            // The dialog already made the new project's file and named it on S-01: undo both.
            self.geometry.project = previous;
            // Issue #149 review: a file that cannot be taken back is named, not ignored.
            let leftover = project_file_path(&self.geometry.project_dir, &project.name);
            let removal_failed = std::fs::remove_file(&leftover).err();
            if let Some(remove_error) = &removal_failed {
                tracing::warn!(
                    "the new project's file could not be removed after the switch was refused: \
                     {remove_error}"
                );
            }
            tracing::error!(
                "new project refused: the open project's change history could not be written: {e}"
            );
            let banner = ErrorBanner::new(
                ui_text::tr!(
                    "gui.could_not_create_project_the_change",
                    project = project.name,
                    current = current,
                    e = e
                ),
                ui_text::tr!(
                    "gui.check_the_project_folder_is_writable_8",
                    current = current,
                    remove_error = match &removal_failed {
                        None => ui_text::tr!("gui.nothing_was_changed").to_string(),
                        Some(remove_error) => ui_text::tr!(
                            "gui.the_new_project_s_file_orion",
                            project = project.name,
                            remove_error = remove_error
                        ),
                    }
                ),
                ui_text::tr!("gui.save_anyway_and_switch"),
            );
            self.banner_action = Some((
                banner.clone(),
                BannerAction::SaveAnywayAndSwitch(SwitchTarget::New { project }),
            ));
            self.project_banner = Some(banner);
            return;
        }
        let name = project.name.clone();
        let fresh = ProjectState {
            project: Some(project),
            ..self.new_project_state.clone()
        };
        self.apply_state(&fresh);
        self.case_setup.rebaseline_history();
        let dir = self.geometry.project_dir.clone();
        self.open_project(dir, name);
        self.write_pending_template();
        self.undo = project_store::undo::UndoStack::new();
        self.resync_snapshot();
        // `create_project_file` wrote a bare `project::Project`; overwrite it with the full
        // `ProjectState` at once, as for a first project.
        let state = self.current_project_state();
        self.save_project_file(state);
        self.mark_saved();
        tracing::info!("switched to a new project");
    }

    /// Issue #149: carries out a project banner's action.
    fn run_banner_action(&mut self, action: BannerAction) {
        match action {
            BannerAction::SaveAnywayAndSwitch(target) => {
                self.switch_confirm = Some(target);
                self.switch_confirm_needs_focus = true;
            }
            BannerAction::OpenBackup { dir, name, backup } => {
                // Nothing to put back if the open fails: the banner it gives says why.
                self.switch_confirm_banner = None;
                self.open_backup(&dir, &name, &backup);
            }
        }
    }

    /// Issue #149 round 4: discarding the unrecorded-edits record is destructive — it is the only
    /// record there is — so it asks first: the dialog names each project and how many edits,
    /// Cancel is the default (it takes focus), Escape cancels, and only "Discard the record"
    /// clears the list.
    fn render_unrecorded_confirm(&mut self, ctx: &egui::Context) {
        if !self.unrecorded_confirm_open {
            return;
        }
        if self.unrecorded_history.is_empty() {
            self.unrecorded_confirm_open = false;
            return;
        }
        let mut order = Vec::new();
        let mut confirmed = false;
        let mut cancelled = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Window::new(UNRECORDED_CONFIRM_TITLE)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(ui_text::tr!("gui.this_is_the_only_record_of"));
                for u in &self.unrecorded_history {
                    ui.label(format!(
                        "  '{}': {}",
                        u.project_name,
                        if u.edit_count() == 1 {
                            ui_text::tr!("gui.n_1_edit").to_string()
                        } else {
                            ui_text::tr!("gui.edits", edit_count = u.edit_count())
                        }
                    ));
                }
                ui.horizontal(|ui| {
                    let cancel = ui
                        .button(ui_text::tr!("gui.cancel"))
                        .on_hover_text(ui_text::tr!("gui.keep_the_record_of_these_edits"));
                    if self.unrecorded_confirm_needs_focus {
                        cancel.request_focus();
                        self.unrecorded_confirm_needs_focus = false;
                    }
                    if cancel.clicked() {
                        cancelled = true;
                    }
                    let discard = ui
                        .button(UNRECORDED_CONFIRM_LABEL)
                        .on_hover_text(ui_text::tr!("gui.delete_the_record_of_these_edits"));
                    order = vec![cancel.id, discard.id];
                    if discard.clicked() {
                        confirmed = true;
                    }
                });
            });
        self.unrecorded_confirm_focus.cycle(ctx, &order);
        if confirmed {
            tracing::warn!("the unrecorded-edits record was discarded by the user");
            self.unrecorded_history.clear();
            self.unrecorded_confirm_open = false;
            self.unrecorded_confirm_return = None;
            self.focus_active_tab = true;
        } else if cancelled {
            self.unrecorded_confirm_open = false;
            if let Some(id) = self.unrecorded_confirm_return.take() {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    /// BAS-02 / RUN-07: the window was asked to close. Returns `true` when the close must be
    /// held: a solve is running, so the "Stop the solve and close?" confirmation opens (or is
    /// already open, or the chosen stop is still finishing); or the project has unsaved
    /// changes, so "Save changes?" opens (Save / Discard / Cancel). Once the solve has stopped,
    /// the window asks to close again, and unsaved changes are asked about then.
    fn close_requested(&mut self) -> bool {
        if self.close_after_stop {
            return self.run_monitoring.is_running();
        }
        // REL-17: the user chose to leave the solver running; only the project's unsaved
        // changes are left to ask about.
        let leave_running = self.close_leave_running && self.run_monitoring.can_leave_running();
        if self.save_as_job.is_some() {
            return true;
        }
        // A study copy cut off by the process ending would leave a partial study folder.
        if let Some(run) = &self.study_run {
            run.job.cancel();
            self.close_after_study_cancel = true;
            return true;
        }
        if leave_running || !self.run_monitoring.is_running() {
            if self.close_unsaved_resolved || !self.has_unsaved_changes() {
                return false;
            }
            self.ask_about_unsaved(LeaveAction::Close);
            return true;
        }
        if !self.close_confirm_open {
            self.close_confirm_open = true;
            self.close_confirm_needs_focus = true;
        }
        true
    }

    /// BAS-02 / RUN-07: "Stop the solve and close?" — Cancel (the default, and Escape) keeps
    /// the window and the solve; "Stop and close" stops the solver with a final write, so the
    /// case resumes from where it was, and closes the window once it has stopped.
    fn render_close_confirm(&mut self, ctx: &egui::Context) {
        if !self.close_confirm_open {
            return;
        }
        let mut order = Vec::new();
        let mut confirmed = false;
        let mut cancelled = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        crate::widgets::modal::backdrop(ctx, "close_confirm_backdrop");
        let can_leave = self.run_monitoring.can_leave_running();
        let (mut keep, mut stop_now) = (false, false);
        crate::widgets::modal::dialog_window(CLOSE_CONFIRM_TITLE.get()).show(ctx, |ui| {
            ui.label(ui_text::tr!("gui.choose_what_happens_to_the_solver"));
            ui.horizontal_wrapped(|ui| {
                let cancel = ui
                    .button(ui_text::tr!("gui.cancel"))
                    .on_hover_text(ui_text::tr!("gui.keep_orion_open_and_the_solve"));
                if self.close_confirm_needs_focus {
                    cancel.request_focus();
                    self.close_confirm_needs_focus = false;
                }
                if cancel.clicked() {
                    cancelled = true;
                }
                order = vec![cancel.id];
                if can_leave {
                    let leave = ui
                        .button(CLOSE_CONFIRM_KEEP)
                        .on_hover_text(ui_text::tr!("gui.close_orion_and_let_the_solver"));
                    order.push(leave.id);
                    keep = leave.clicked();
                }
                let stop = tool_button::action_button(ui, Icon::Stop, CLOSE_CONFIRM_STOP.get())
                    .on_hover_text(ui_text::tr!("gui.ask_the_solver_to_stop_then"));
                order.push(stop.id);
                if stop.clicked() {
                    confirmed = true;
                }
                let now = tool_button::action_button(ui, Icon::Stop, CLOSE_CONFIRM_STOP_NOW.get())
                    .on_hover_text(ui_text::tr!("gui.end_the_solver_at_once_and"));
                order.push(now.id);
                stop_now = now.clicked();
            });
        });
        self.close_confirm_focus.cycle(ctx, &order);
        if keep {
            // REL-17: the detached solver stays; the window closes (after the unsaved-changes
            // question, if any).
            self.close_confirm_open = false;
            self.close_leave_running = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if stop_now {
            self.close_confirm_open = false;
            self.close_after_stop = true;
            self.run_monitoring.stop_now();
            self.active_tab = 3;
        } else if confirmed {
            self.close_confirm_open = false;
            self.close_after_stop = true;
            self.run_monitoring.stop();
            self.active_tab = 3;
        } else if cancelled {
            self.close_confirm_open = false;
        }
    }

    /// Issue #149: the "Save anyway and switch?" confirmation. The safe choice, Cancel, is the
    /// default (it takes focus) and Escape cancels.
    fn render_switch_confirm(&mut self, ctx: &egui::Context) {
        let Some(target) = self.switch_confirm.clone() else {
            return;
        };
        let current = self.open_project_name.clone().unwrap_or_default();
        let mut order = Vec::new();
        let mut confirmed = false;
        let mut cancelled = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Window::new(ui_text::tr!("gui.save_anyway_and_switch_2"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(ui_text::tr!(
                    "gui.the_change_history_of_cannot_be",
                    current = current
                ));
                ui.horizontal(|ui| {
                    let cancel = ui
                        .button(ui_text::tr!("gui.cancel"))
                        .on_hover_text(ui_text::tr!("gui.keep_this_project_open_and_change"));
                    if self.switch_confirm_needs_focus {
                        cancel.request_focus();
                        self.switch_confirm_needs_focus = false;
                    }
                    if cancel.clicked() {
                        cancelled = true;
                    }
                    let save = tool_button::action_button(
                        ui,
                        Icon::Save,
                        ui_text::tr!("gui.save_anyway_and_switch_3"),
                    )
                    .on_hover_text(ui_text::tr!("gui.save_without_the_missing_history_and"));
                    order = vec![cancel.id, save.id];
                    if save.clicked() {
                        confirmed = true;
                    }
                });
            });
        self.switch_confirm_focus.cycle(ctx, &order);
        if confirmed {
            self.switch_confirm = None;
            self.switch_confirm_banner = None;
            self.switch_anyway(target);
        } else if cancelled {
            // Cancel changes nothing: the refusal banner and its "Save anyway and switch…"
            // action (the invoker, used up by the click) come back as they were.
            self.switch_confirm = None;
            if let Some((banner, action)) = self.switch_confirm_banner.take() {
                self.project_banner = Some(banner.clone());
                self.banner_action = Some((banner, action));
                self.refocus_project_banner = true;
            }
        }
    }

    /// Issue #149: the switch the user confirmed, with the open project saved as it is.
    fn switch_anyway(&mut self, target: SwitchTarget) {
        self.force_switch = true;
        match target {
            SwitchTarget::Open { dir, name } => {
                // Only a failure is shown: the "saved, N edits not in the history" notice the
                // switch itself raised stays.
                if let Err(banner) = self.open_project_at(&dir, &name) {
                    self.project_banner = Some(banner);
                }
            }
            SwitchTarget::New { project } => {
                let dir = self.geometry.project_dir.clone();
                match crate::project::create(&dir, &project.name, project.units) {
                    Ok(_) => {
                        let previous = self.geometry.project.clone();
                        self.geometry.project = Some(project.clone());
                        self.switch_to_new_project(project, previous);
                    }
                    Err(e) => {
                        self.project_banner = Some(ErrorBanner::new(
                            ui_text::tr!(
                                "gui.could_not_create_project",
                                project = project.name,
                                e = e
                            ),
                            ui_text::tr!("gui.choose_new_project_again_with_another"),
                            ui_text::tr!("gui.dismiss"),
                        ));
                    }
                }
            }
        }
        self.force_switch = false;
    }

    /// Issue #149: removes the stale lock a recovery decision leaves behind; a failure is logged
    /// and named on the project banner, not ignored.
    fn clear_stale_lock_or_report(&mut self, project_path: &Path, name: &str) {
        if let Err(e) = project_store::lock::clear_stale_lock(project_path) {
            tracing::warn!("stale lock of '{name}' could not be removed: {e}");
            self.project_banner = Some(lock_unreadable_banner(name, &e));
        }
    }

    /// REL-05: the prompt's Compare choice — lists, inside the still-open prompt, every setting
    /// the state Recover would restore differs in from the project file's last save. Reads
    /// only; nothing is written or restored until the user picks Recover or Discard.
    fn compare_recovery(&mut self) {
        let Some((dir, name)) = self.pending_recovery.clone() else {
            return;
        };
        let project_path = project_file_path(&dir, &name);
        let recovered =
            project_store::autosave::recover::<ProjectState>(&dir, &name, &project_path).state;
        let saved = project_store::autosave::load_stamped::<ProjectState>(&project_path);
        let as_json = |s: &ProjectState| serde_json::to_value(s).unwrap_or_default();
        self.geometry.recover_comparison = Some(match (saved, recovered) {
            (_, None) => Err(ui_text::tr!("gui.nothing_could_be_recovered_so_there").to_string()),
            (Err(e), Some(_)) => Err(ui_text::tr!(
                "gui.the_last_save_could_not_be",
                kind = e.kind()
            )),
            (Ok((saved, _)), Some(recovered)) => Ok(crate::recover_compare::differences(
                &as_json(&saved),
                &as_json(&recovered),
            )),
        });
        tracing::info!("recovery compared with the last save");
    }

    /// TOR-08-9pSr1Ek / TOR-08-jXiRL4l / TOR-08-LkkHBWw: carries out the "Recover Project?"
    /// choice. Recover restores the newest readable save (either autosave segment, or the
    /// project file as last saved), reopens the project, and names on a banner
    /// anything that could not be recovered. Discard leaves the project closed and its files
    /// untouched (File > Open Project… still opens its last save).
    fn handle_recover_result(&mut self, choice: RecoverChoice) {
        if choice == RecoverChoice::Compared {
            self.compare_recovery();
            return;
        }
        self.geometry.recover_comparison = None;
        let Some((dir, name)) = self.pending_recovery.take() else {
            return;
        };
        let project_path = project_file_path(&dir, &name);
        match choice {
            // Handled above: Compare never closes the prompt.
            RecoverChoice::Compared => {}
            RecoverChoice::Discarded => {
                tracing::info!("recovery discarded");
                self.clear_stale_lock_or_report(&project_path, &name);
            }
            RecoverChoice::Recovered => {
                // Epic czhzI0d: an unfinished roll-back or suppression is undone first.
                let interrupted = match crate::history_actions::recover_interrupted(&dir, &name) {
                    Ok(interrupted) => interrupted,
                    Err(banner) => {
                        self.recovery_banner = Some(banner);
                        return;
                    }
                };
                let outcome =
                    project_store::autosave::recover::<ProjectState>(&dir, &name, &project_path);
                let recovered_at = outcome.recovered_at_unix_ns;
                let mut unrecoverable = outcome.unrecoverable;
                // A recovered save is still untrusted disk content (damaged, or hand-edited) —
                // validated the same way a loaded project file is, before `apply` indexes it.
                let recovered = match outcome.state.map(|s| s.validate().map(|()| s)) {
                    Some(Ok(state)) => Some(state),
                    Some(Err(problem)) => {
                        unrecoverable = Some(ui_text::tr!(
                            "gui.nothing_could_be_recovered_the_newest",
                            problem = problem
                        ));
                        None
                    }
                    None => None,
                };
                match recovered {
                    Some(state) => {
                        tracing::info!("project recovered");
                        self.apply_state(&state);
                        self.case_setup.rebaseline_history();
                        // Issue #149: edits the history got but the recovered copy never did.
                        if let Some(saved_at) = recovered_at {
                            self.note_unsaved_history(&dir, &name, saved_at);
                        }
                        self.open_project(dir, name);
                        self.undo = project_store::undo::UndoStack::new();
                        self.resync_snapshot();
                        // REL-02: the recovered state is not written over the saved project: it
                        // is unsaved (the title bar shows the marker) until the user saves it,
                        // and the recovery copies it came from stay until then.
                        self.saved_fingerprint = None;
                        if let Some(problem) = unrecoverable {
                            tracing::warn!("recovery incomplete: {problem}");
                            self.recovery_banner = Some(ErrorBanner::new(
                                problem,
                                ui_text::tr!("gui.review_the_recovered_project_and_redo"),
                                ui_text::tr!("gui.dismiss"),
                            ));
                        }
                        if let (Some(dir), Some(name)) = (
                            self.open_project_dir.clone(),
                            self.open_project_name.clone(),
                        ) {
                            self.reconcile_history_marker(&dir, &name);
                        }
                        // REL-11: a solve the crash left running is reconnected too.
                        self.reattach_running_solver();
                        if interrupted {
                            self.show_interrupted_history_action();
                        }
                    }
                    None => {
                        let problem = unrecoverable.unwrap_or_else(|| {
                            ui_text::tr!("gui.nothing_could_be_recovered").to_string()
                        });
                        tracing::error!("recovery failed: {problem}");
                        self.clear_stale_lock_or_report(&project_path, &name);
                        self.recovery_banner = Some(ErrorBanner::new(
                            problem,
                            ui_text::tr!("gui.use_file_open_project_to_open"),
                            ui_text::tr!("gui.dismiss"),
                        ));
                    }
                }
            }
        }
    }

    /// TOR-08-YN7t1Kz: File > Open Project… (Ctrl+O) — picks a saved project file in a native
    /// dialog and opens it.
    fn open_existing_project(&mut self) {
        // BAS-05 test: stands in for the native file dialog's choice (the file is still read).
        #[cfg(test)]
        if let Some(path) = TEST_OPEN_PICK.with(|p| p.borrow_mut().take()) {
            self.open_picked_project(path);
            return;
        }
        let (filter_name, extensions) = project_open_filter();
        let Some(path) = rfd::FileDialog::new()
            .add_filter(filter_name, extensions)
            .pick_file()
        else {
            return;
        };
        self.open_picked_project(path);
    }

    /// BAS-02: opens a picked project file — after "Save changes?" when the open project has
    /// unsaved changes (Save or Discard goes on to open it; Cancel keeps the open project).
    fn open_picked_project(&mut self, path: PathBuf) {
        if self.has_unsaved_changes() {
            self.ask_about_unsaved(LeaveAction::Open(path));
        } else {
            self.open_project_file(&path);
        }
    }

    /// PRJ-06: File > Import OpenFOAM Case… — asks for the folders, then imports on its own
    /// thread; the new project is opened (after "Save changes?" if needed) when it is done.
    fn import_case_command(&mut self) {
        if self.case_import_rx.is_some() {
            return;
        }
        if self.has_unsaved_changes() {
            self.ask_about_unsaved(LeaveAction::ImportCase);
        } else {
            self.import_case_after_asking();
        }
    }

    /// PRJ-06: the import itself, once the open project's unsaved changes were dealt with.
    fn import_case_after_asking(&mut self) {
        if self.case_import_rx.is_some() {
            return;
        }
        let Some((case, into)) = (self.case_import_dialog)() else {
            return;
        };
        let base = self.new_project_state.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.case_import_rx = Some(rx);
        self.export_note = Some(ui_text::tr!("gui.importing_the_openfoam_case").to_string());
        std::thread::spawn(move || {
            let name =
                crate::case_import::free_name(&into, &crate::case_import::default_name(&case));
            let _ = tx.send(crate::case_import::import_case(&case, &into, &name, base));
        });
    }

    /// F13: File > Open Example… — lists the installed examples.
    fn open_example_picker(&mut self, invoker: Option<egui::Id>) {
        if self.case_import_rx.is_some() {
            return;
        }
        let examples = crate::example_library::list(&crate::example_library::folder());
        self.example_picker = Some(crate::example_library::Picker::new(examples, invoker));
    }

    /// F13: the picker, and what the user chose in it.
    fn render_example_picker(&mut self, ctx: &egui::Context) {
        let Some(picker) = &mut self.example_picker else {
            return;
        };
        match picker.ui(ctx) {
            Some(crate::example_library::PickerAction::Open(example)) => {
                self.example_picker = None;
                if self.has_unsaved_changes() {
                    self.ask_about_unsaved(LeaveAction::OpenExample(example));
                } else {
                    self.open_example_after_asking(example);
                }
            }
            Some(crate::example_library::PickerAction::Close) => self.example_picker = None,
            None => {}
        }
    }

    /// F13: copies the example's case into `Documents/ORION/Examples` as a new project (the
    /// import File > Import OpenFOAM Case… makes) and opens it when it is done.
    fn open_example_after_asking(&mut self, example: crate::example_library::Example) {
        if self.case_import_rx.is_some() {
            return;
        }
        let into = crate::example_library::copies_folder();
        let base = self.new_project_state.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.case_import_rx = Some(rx);
        self.opening_example = true;
        self.export_note = Some(ui_text::tr!("example_library.copying").to_string());
        std::thread::spawn(move || {
            let result = std::fs::create_dir_all(&into)
                .map_err(|e| {
                    ui_text::tr!("gui.could_not_make_the_examples_folder", error = e).to_string()
                })
                .and_then(|()| {
                    let name = crate::case_import::free_name(&into, &example.id);
                    crate::case_import::import_case(&example.case_dir, &into, &name, base)
                });
            let _ = tx.send(result);
        });
    }

    /// PRJ-06: takes the import's result: opens the project and shows the report.
    fn poll_case_import(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.case_import_rx else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(ui_text::tr!("gui.the_import_stopped_unexpectedly_import").to_string())
            }
        };
        self.case_import_rx = None;
        self.export_note = None;
        let example = std::mem::take(&mut self.opening_example);
        match result {
            Ok(report) => {
                // F13: an example's import report only repeats what its Run screen says.
                if !example {
                    self.case_import_report = Some(report.lines());
                    self.case_import_report_needs_focus = true;
                }
                // The user already chose Save or Discard before the import started; asking
                // again would only repeat the question (an edit since then asks again).
                if self.discard_on_leave {
                    self.open_project_file(&report.project_file);
                } else {
                    self.open_picked_project(report.project_file);
                }
                // F13: an example is ready to run, so it opens on Run & Monitor.
                if example && self.tab_enabled(3) {
                    self.active_tab = 3;
                }
            }
            Err(problem) => {
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!("gui.the_openfoam_case_was_not_imported"),
                    problem,
                    ui_text::tr!("gui.dismiss"),
                ));
            }
        }
    }

    /// PRJ-06: what the import recognised and kept. Close (focused) or Escape closes it.
    fn render_case_import_report(&mut self, ctx: &egui::Context) {
        if self.unsaved_confirm.is_some() {
            return;
        }
        let Some(lines) = self.case_import_report.clone() else {
            return;
        };
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Window::new(ui_text::tr!("gui.imported_openfoam_case"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(640.0);
                egui::ScrollArea::vertical()
                    .max_height(480.0)
                    .show(ui, |ui| {
                        for line in &lines {
                            ui.label(line);
                        }
                    });
                let button = ui
                    .button(ui_text::tr!("gui.close"))
                    .on_hover_text(ui_text::tr!("gui.close_this_report"));
                if std::mem::take(&mut self.case_import_report_needs_focus) {
                    button.request_focus();
                }
                close |= button.clicked();
            });
        if close {
            self.case_import_report = None;
        }
    }

    /// BAS-02: New Project — after "Save changes?" when the open project has unsaved changes.
    fn new_project_command(&mut self) {
        if self.has_unsaved_changes() {
            self.ask_about_unsaved(LeaveAction::NewProject);
        } else {
            self.open_new_project_dialog();
        }
    }

    /// BAS-02: opens the "Save changes?" prompt for `action`.
    fn ask_about_unsaved(&mut self, action: LeaveAction) {
        if self.unsaved_confirm.is_none() {
            self.unsaved_confirm = Some(action);
            self.unsaved_confirm_needs_focus = true;
        }
    }

    /// BAS-02: carries out what the "Save changes?" prompt held back, once the user chose Save
    /// (and it saved) or Discard.
    fn continue_after_unsaved(&mut self, ctx: &egui::Context, action: LeaveAction) {
        match action {
            LeaveAction::Close => {
                self.close_unsaved_resolved = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            LeaveAction::Open(path) => self.open_project_file(&path),
            LeaveAction::NewProject => self.open_new_project_dialog(),
            LeaveAction::ImportCase => self.import_case_after_asking(),
            LeaveAction::OpenExample(example) => self.open_example_after_asking(example),
        }
    }

    /// BAS-02: "Save changes?" — Save, Discard, or Cancel. Cancel is the default (it takes
    /// focus) and Escape cancels; Save that fails keeps the project open with its banner shown.
    fn render_unsaved_confirm(&mut self, ctx: &egui::Context) {
        let Some(action) = self.unsaved_confirm.clone() else {
            return;
        };
        let name = self.open_project_name.clone().unwrap_or_default();
        let leaving = match &action {
            LeaveAction::Close => ui_text::tr!("gui.closing_orion"),
            LeaveAction::Open(_) => ui_text::tr!("gui.opening_another_project"),
            LeaveAction::NewProject => ui_text::tr!("gui.starting_a_new_project"),
            LeaveAction::ImportCase => ui_text::tr!("gui.importing_an_openfoam_case"),
            LeaveAction::OpenExample(_) => ui_text::tr!("gui.opening_an_example"),
        };
        let mut order = Vec::new();
        let mut choice = None;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(UnsavedChoice::Cancel);
        }
        crate::widgets::modal::backdrop(ctx, "unsaved_confirm_backdrop");
        crate::widgets::modal::dialog_window(UNSAVED_CONFIRM_TITLE.get()).show(ctx, |ui| {
            ui.label(ui_text::tr!(
                "gui.has_unsaved_changes_loses_them_unless",
                name = name,
                leaving = leaving
            ));
            ui.horizontal(|ui| {
                let cancel = ui
                    .button(ui_text::tr!("gui.cancel"))
                    .on_hover_text(ui_text::tr!("gui.stay_here_and_keep_the_changes"));
                if self.unsaved_confirm_needs_focus {
                    cancel.request_focus();
                    self.unsaved_confirm_needs_focus = false;
                }
                if cancel.clicked() {
                    choice = Some(UnsavedChoice::Cancel);
                }
                let save = tool_button::action_button(ui, Icon::Save, UNSAVED_SAVE.get())
                    .on_hover_text(ui_text::tr!("gui.save_the_changes_then_carry_on"));
                if save.clicked() {
                    choice = Some(UnsavedChoice::Save);
                }
                let discard = ui
                    .button(UNSAVED_DISCARD)
                    .on_hover_text(ui_text::tr!("gui.carry_on_and_lose_the_unsaved"));
                if discard.clicked() {
                    choice = Some(UnsavedChoice::Discard);
                }
                order = vec![cancel.id, save.id, discard.id];
            });
        });
        self.unsaved_confirm_focus.cycle(ctx, &order);
        match choice {
            None => {}
            Some(UnsavedChoice::Cancel) => {
                self.unsaved_confirm = None;
                // REL-17: cancelling the close forgets the choice to leave the solver running.
                self.close_leave_running = false;
            }
            Some(UnsavedChoice::Save) => {
                self.unsaved_confirm = None;
                if self.save_project() {
                    self.continue_after_unsaved(ctx, action);
                }
            }
            Some(UnsavedChoice::Discard) => {
                self.unsaved_confirm = None;
                tracing::info!("unsaved changes discarded");
                self.discard_on_leave = true;
                self.continue_after_unsaved(ctx, action);
            }
        }
    }

    /// BAS-01: File > Save As… (Ctrl+Shift+S). Asks for a new project name in a native Save
    /// dialog, refuses a name already used there, and copies the project — its records and its
    /// case folder — to it in the background (progress shown, Cancel available); once the copy
    /// is done the state on screen is saved as the new project, which is then the open one.
    /// The project it was copied from keeps its last saved state.
    fn start_save_as(&mut self) {
        if self.save_as_job.is_some() || self.pending_recovery.is_some() {
            return;
        }
        if self.run_monitoring.is_running() || self.mesh.state == MeshScreenState::Loading {
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.could_not_save_a_copy_of"),
                ui_text::tr!("gui.wait_for_the_run_to_finish"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        let current = self
            .open_project_name
            .clone()
            .unwrap_or_else(|| ui_text::tr!("gui.untitled").to_string());
        let Some(path) = (self.save_as_dialog)(&crate::save_as::suggested_file_name(&current))
        else {
            return;
        };
        let Some((dir, name)) = crate::save_as::name_from_picked_path(&path) else {
            return;
        };
        if let Some(problem) = crate::save_as::destination_problem(&dir, &name) {
            tracing::warn!("save as refused: {problem}");
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.could_not_save_the_project_as", value = name.trim()),
                problem,
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        // The copy carries the change history: what is still queued for it goes in first.
        if let Err(e) = self.settle_queued_history() {
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.could_not_save_a_copy_of_2", e = e),
                ui_text::tr!("gui.check_the_project_folder_is_writable_9"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        let name = name.trim().to_string();
        let mut items = vec![crate::save_as::CopyItem {
            from: self.mesh.case_dir.clone(),
            to: crate::project::case_dir(&dir, &name),
        }];
        if let (Some(from_dir), Some(from_name)) = (&self.open_project_dir, &self.open_project_name)
        {
            let from = crate::project::record_files(from_dir, from_name);
            let to = crate::project::record_files(&dir, &name);
            // The run history is written from memory once the copy is done (its paths follow
            // the case folder); the other records are copied as they are.
            let run_history = run_control::history::history_file_for_project(from_dir, from_name);
            items.extend(
                from.into_iter()
                    .zip(to)
                    .filter(|(from, _)| *from != run_history)
                    .map(|(from, to)| crate::save_as::CopyItem { from, to }),
            );
            // The copied change history and run records point into the snapshot store by
            // hash, so the copy needs its own store or its rollbacks and "Inputs…" rebuilds
            // fail. Earlier versions (REL-07) are not carried over: they are versions of the
            // original under its own name, and the copy starts its own.
            items.push(crate::save_as::CopyItem {
                from: project_store::snapshots::store_root(from_dir, from_name),
                to: project_store::snapshots::store_root(&dir, &name),
            });
        }
        let wake = self.wake_ctx.clone();
        tracing::info!("save as: copying the project");
        self.save_as_job = Some(crate::save_as::CopyJob::start(
            dir,
            name,
            items,
            move || {
                if let Some(ctx) = &wake {
                    ctx.request_repaint();
                }
            },
        ));
    }

    /// BAS-01: finishes a Save As whose copy has ended: saves the state on screen as the new
    /// project and opens it. A failed or cancelled copy has removed what it made.
    fn poll_save_as(&mut self) {
        let Some(outcome) = self.save_as_job.as_ref().and_then(|job| job.poll()) else {
            return;
        };
        let job = self.save_as_job.take().expect("polled above");
        let (dir, name) = (job.dir.clone(), job.name.clone());
        match outcome {
            crate::save_as::CopyOutcome::Cancelled => {
                tracing::info!("save as cancelled");
            }
            crate::save_as::CopyOutcome::Failed(problem) => {
                tracing::error!("save as failed: {problem}");
                self.project_banner = Some(ErrorBanner::new(
                    ui_text::tr!(
                        "gui.could_not_save_the_project_as_2",
                        name = name,
                        problem = problem
                    ),
                    ui_text::tr!("gui.check_the_folder_is_writable_and"),
                    ui_text::tr!("gui.dismiss"),
                ));
            }
            crate::save_as::CopyOutcome::Done => self.finish_save_as(dir, name),
        }
    }

    fn finish_save_as(&mut self, dir: PathBuf, name: String) {
        let new_case = crate::project::case_dir(&dir, &name);
        let mut history = self.run_monitoring.history.clone();
        crate::save_as::rebase_run_history(&mut history, &self.mesh.case_dir, &new_case);
        let history_path = run_control::history::history_file_for_project(&dir, &name);
        let units = self
            .geometry
            .project
            .as_ref()
            .map(|p| p.units)
            .unwrap_or(self.general.saved.default_unit);
        let project = crate::project::Project {
            name: name.clone(),
            units,
        };
        self.sync_project_core_count();
        let mut state = self.current_project_state();
        state.project = Some(project.clone());
        let project_path = project_file_path(&dir, &name);
        let written = history.save(&history_path).and_then(|()| {
            project_store::autosave::save_stamped(&project_path, &state, unix_now_ns())
        });
        if let Err(e) = written {
            tracing::error!("save as: the new project could not be written: {e}");
            for made in crate::project::record_files(&dir, &name)
                .into_iter()
                .chain([project_path.clone()])
            {
                let _ = std::fs::remove_file(made);
            }
            for made in crate::project::record_folders(&dir, &name)
                .into_iter()
                .chain([new_case.clone()])
            {
                let _ = std::fs::remove_dir_all(made);
            }
            self.project_banner = Some(ErrorBanner::new(
                ui_text::tr!("gui.could_not_save_the_project_as_3", name = name, e = e),
                ui_text::tr!("gui.check_the_folder_is_writable_and"),
                ui_text::tr!("gui.dismiss"),
            ));
            return;
        }
        // The copy is the open project from here on: its lock, its case folder, its records.
        self.geometry.project = Some(project);
        self.geometry.project_dir = dir.clone();
        self.open_project(dir, name);
        self.undo = project_store::undo::UndoStack::new();
        self.resync_snapshot();
        self.mark_saved();
        tracing::info!("project saved under a new name");
    }

    /// BAS-01 / progress feedback: the Save As copy's progress, with Cancel (the default, and
    /// Escape), shown while the copy runs.
    fn render_save_as_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.save_as_job else {
            return;
        };
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let (copied, total) = job.bytes();
        let progress = job.progress();
        let name = job.name.clone();
        crate::widgets::modal::backdrop(ctx, "save_as_backdrop");
        crate::widgets::modal::dialog_window(SAVE_AS_PROGRESS_TITLE.get()).show(ctx, |ui| {
            ui.label(ui_text::tr!(
                "gui.copying_the_project_and_its_case",
                name = name
            ));
            ui.add(
                egui::ProgressBar::new(progress)
                    .show_percentage()
                    .text(ui_text::tr!(
                        "gui.of_mb",
                        value = format!("{:.1}", copied as f64 / 1e6),
                        total = format!("{:.1}", total as f64 / 1e6)
                    )),
            );
            let button = ui
                .button(ui_text::tr!("gui.cancel"))
                .on_hover_text(ui_text::tr!("gui.stop_copying_and_keep_the_project"));
            button.request_focus();
            if button.clicked() {
                cancel = true;
            }
        });
        if cancel {
            job.cancel();
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// UIX-28: why a palette command cannot run now, or `None` when it can.
    fn palette_unavailable(&self, id: crate::command_palette::CommandId) -> Option<&'static str> {
        use crate::command_palette::CommandId as C;
        let imported = self.geometry.imported_mesh.is_some();
        match id {
            C::GoToTab(tab) if !self.tab_enabled(tab) => Some(Self::locked_step_reason(tab)),
            C::Run if !self.tab_enabled(3) => Some(ui_text::tr!("gui.set_up_the_case_first")),
            C::Run if self.run_monitoring.is_running() => {
                Some(ui_text::tr!("gui.a_solver_is_already_running"))
            }
            C::Stop if !self.run_monitoring.is_running() => {
                Some(ui_text::tr!("gui.no_solver_is_running"))
            }
            C::ZoomToFit
            | C::ZoomToSelection
            | C::ResetView
            | C::ClearSelection
            | C::CopyCoordinates
                if !matches!(self.active_tab, 0 | 1 | 4) =>
            {
                Some(ui_text::tr!("gui.open_geometry_mesh_or_post_processing"))
            }
            C::Mesh if self.geometry.imported_mesh.is_none() => {
                Some(ui_text::tr!("gui.import_geometry_first"))
            }
            C::RerunMesh if self.mesh.interrupted.is_none() => {
                Some(ui_text::tr!("gui.no_mesh_run_was_cut_off"))
            }
            C::CancelMesh
                if self.mesh.state != crate::screens::mesh_workspace::ScreenState::Loading =>
            {
                Some(ui_text::tr!("gui.no_mesh_run_is_in_progress"))
            }
            C::ExportStudy
                if !matches!(
                    &self.study_results.state,
                    crate::screens::study_results::ResultsState::Populated(r)
                        if !r.cases.is_empty()
                ) =>
            {
                Some(ui_text::tr!("gui.run_a_study_first"))
            }
            C::OpenLatestRunLog if self.run_monitoring.history.records.is_empty() => {
                Some(ui_text::tr!("gui.no_run_has_been_made_yet"))
            }
            C::ToggleAdvanced if self.active_tab > 4 => {
                Some(ui_text::tr!("gui.this_tab_has_no_advanced_options"))
            }
            C::AddRefinementBox if !imported => Some(ui_text::tr!("gui.import_a_geometry_first")),
            C::RepairOpenEdges
                if !(imported
                    && self.geometry.watertight_loop_count > 0
                    && self.geometry.pending_repair.is_none()) =>
            {
                Some(ui_text::tr!("gui.the_geometry_has_no_open_edges"))
            }
            C::OpenMeshLog if self.mesh.last_outcome.is_none() => {
                Some(ui_text::tr!("gui.no_mesh_has_been_made_yet"))
            }
            C::ExportCase if !self.mesh.case_dir.join("system/controlDict").is_file() => {
                Some(ui_text::tr!("gui.write_the_case_first"))
            }
            C::ExportReport
                if self.post_processing.state
                    != crate::screens::post_processing::ScreenState::Populated =>
            {
                Some(ui_text::tr!("gui.open_a_result_in_post_processing"))
            }
            _ => None,
        }
    }

    /// UIX-27: runs the command whose shortcut was pressed. Run, Stop, Export Report, Undo, and
    /// Redo say themselves why they cannot run; a workflow tab that is not open yet is skipped
    /// as before; every other command is held to the same availability as the palette.
    fn run_bound_command(&mut self, bound: crate::keymap::Bound, ctx: &egui::Context) {
        use crate::command_palette::CommandId as C;
        #[cfg(test)]
        FIRED_BOUND.with(|f| f.borrow_mut().push(bound));
        match bound {
            crate::keymap::Bound::Palette => self.palette.open(ctx),
            crate::keymap::Bound::Command(id) => {
                let self_reporting = matches!(id, C::Run | C::Stop | C::ExportReport);
                if self_reporting || self.palette_unavailable(id).is_none() {
                    self.run_palette_command(id, ctx);
                }
            }
        }
    }

    /// UIX-27: reads `shortcuts.txt` (missing: the defaults). Unusable lines are kept for
    /// Settings > Shortcuts and logged without the file's path.
    fn reload_keymap(&mut self) {
        self.keymap = crate::keymap::Keymap::default();
        self.keymap_problems.clear();
        let Some(path) = self.keymap_path.clone() else {
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let (map, problems) = crate::keymap::Keymap::from_text(&text);
                for p in &problems {
                    tracing::warn!("shortcuts.txt: {p} The line was ignored.");
                }
                self.keymap = map;
                self.keymap_problems = problems;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("shortcuts.txt could not be read ({e}); using the defaults"),
        }
    }

    /// UIX-27: Settings > Shortcuts saved a keymap — use it now and write `shortcuts.txt`.
    fn apply_keymap(&mut self, keymap: crate::keymap::Keymap) {
        self.keymap = keymap;
        self.keymap_problems.clear();
        self.shortcuts.file_problems.clear();
        self.native_menu.set_accelerators(&self.keymap);
        if let Some(path) = &self.keymap_path {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) =
                project_store::atomic_write::atomic_write(path, self.keymap.to_text().as_bytes())
            {
                tracing::warn!("shortcuts.txt could not be written ({e})");
                self.shortcuts.notice =
                    Some(ui_text::tr!("gui.the_shortcuts_apply_now_but_shortcuts").to_string());
            }
        }
    }

    /// Closes whichever Settings page is open and opens `page`, handing it the control that
    /// opened Settings so that closing it returns focus there.
    fn switch_settings_page(&mut self, page: crate::widgets::settings_nav::SettingsPage) {
        use crate::widgets::settings_nav::SettingsPage as P;
        let invoker = self
            .openfoam
            .hand_over()
            .or_else(|| self.general.hand_over())
            .or_else(|| self.shortcuts.hand_over())
            .or_else(|| self.all_settings.hand_over())
            .or_else(|| self.theme_screen.hand_over());
        match page {
            P::OpenFoam => self.openfoam.open_screen(invoker),
            P::General => self.general.open_screen(invoker),
            P::Shortcuts => self.open_shortcuts_screen(invoker),
            P::AllSettings => self.open_all_settings_screen(invoker),
            P::Theme => self.open_theme_screen(invoker),
        }
    }

    /// UIX-27: opens Settings > Shortcuts on what `shortcuts.txt` holds now.
    fn open_shortcuts_screen(&mut self, invoker: Option<egui::Id>) {
        self.reload_keymap();
        self.shortcuts
            .open_screen(&self.keymap, self.keymap_problems.clone(), invoker);
    }

    /// UIX-27: reads `settings.txt` (missing: the settings now in force are written to it) and
    /// uses what it holds. Unusable lines are kept for Settings > All settings and logged
    /// without the file's path.
    fn load_settings_file(&mut self) {
        self.settings_problems.clear();
        let Some(path) = self.settings_path.clone() else {
            self.sync_general_into_settings();
            return;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let (values, problems) = crate::app_settings::Values::from_text(&text);
                for p in &problems {
                    tracing::warn!("settings.txt: {p} The line was ignored.");
                }
                self.settings_problems = problems;
                self.settings = values;
                self.apply_settings();
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // The first start: the file shows what is in force (General settings from the
                // state file, the other settings' defaults).
                self.sync_general_into_settings();
                self.write_settings_file();
            }
            Err(e) => tracing::warn!("settings.txt could not be read ({e}); using the settings"),
        }
    }

    /// UIX-27: writes the settings in force to `settings.txt`. A failure is shown in the
    /// settings screen, which says what to do.
    fn write_settings_file(&mut self) {
        let Some(path) = &self.settings_path else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) =
            project_store::atomic_write::atomic_write(path, self.settings.to_text().as_bytes())
        {
            tracing::warn!("settings.txt could not be written ({e})");
            self.all_settings.notice =
                Some(ui_text::tr!("gui.the_settings_apply_now_but_settings").to_string());
        }
    }

    /// UIX-27: Settings > All settings saved — use the values now and write the file.
    fn save_settings(&mut self, values: crate::app_settings::Values) {
        self.settings = values;
        self.settings_problems.clear();
        self.all_settings.file_problems.clear();
        self.apply_settings();
        self.write_settings_file();
    }

    /// UIX-27: Settings > General (or the toolbar menu) changed a general setting: the settings
    /// list and the file follow, so the screen, the dialog and the file always agree.
    fn sync_general_into_settings(&mut self) {
        use crate::app_settings as s;
        let g = self.general.saved;
        let mut changed = false;
        let mut put = |settings: &mut crate::app_settings::Values, name: &str, text: String| {
            if settings.get(name) != text {
                let _ = settings.set(name, &text);
                changed = true;
            }
        };
        put(&mut self.settings, s::THEME, g.theme.label().to_string());
        put(
            &mut self.settings,
            s::DEFAULT_UNIT,
            g.default_unit.to_string(),
        );
        put(
            &mut self.settings,
            s::AUTOSAVE,
            g.autosave_seconds.to_string(),
        );
        put(
            &mut self.settings,
            s::SOUND,
            if g.notification_sound { "on" } else { "off" }.to_string(),
        );
        put(
            &mut self.settings,
            s::COMPACT_TOOLBAR,
            if self.compact_toolbar { "on" } else { "off" }.to_string(),
        );
        if changed {
            self.write_settings_file();
        }
    }

    /// UIX-27: carries the settings in force into the app: the general ones and the values Run &
    /// Monitor and Post-Processing start with.
    fn apply_settings(&mut self) {
        use crate::app_settings as s;
        let v = self.settings.clone();
        let theme = crate::screens::general_settings::ThemeChoice::ALL
            .into_iter()
            .find(|t| t.label() == v.get(s::THEME))
            .unwrap_or_default();
        let unit = crate::project::Units::ALL
            .into_iter()
            .find(|u| u.to_string() == v.get(s::DEFAULT_UNIT))
            .unwrap_or(crate::project::Units::Millimeters);
        let general = GeneralSettings {
            theme,
            default_unit: unit,
            autosave_seconds: v.get(s::AUTOSAVE).parse().unwrap_or(60),
            notification_sound: v.on(s::SOUND),
        };
        self.general = GeneralSettingsScreen::new(general);
        self.compact_toolbar = v.on(s::COMPACT_TOOLBAR);
        let run = &mut self.run_monitoring;
        run.divergence_guard_enabled = v.on(s::DIVERGENCE_GUARD);
        run.divergence_limit_text = v.get(s::DIVERGENCE_LIMIT).to_string();
        run.courant_warning_text = v.get(s::COURANT).to_string();
        let optional = |name: &str| match v.get(name) {
            "none" => String::new(),
            text => text.to_string(),
        };
        run.wall_time_text = optional(s::WALL_TIME);
        run.memory_cap_text = optional(s::MEMORY_CAP);
        run.storage_limit_text = optional(s::STORAGE_LIMIT);
        run.convergence_enabled = v.on(s::STOP_ON_QUANTITY);
        run.convergence_quantity = match v.get(s::QUANTITY) {
            "Cl" => run_control::force_coeffs::MonitoredQuantity::Cl,
            "Cm" => run_control::force_coeffs::MonitoredQuantity::Cm,
            _ => run_control::force_coeffs::MonitoredQuantity::Cd,
        };
        run.convergence_tolerance_percent = v.get(s::TOLERANCE).to_string();
        run.convergence_window = v.get(s::WINDOW).to_string();
        run.residual_kind = if v.get(s::RESIDUAL_KIND) == "Final" {
            crate::screens::plot_series::ResidualKind::Final
        } else {
            crate::screens::plot_series::ResidualKind::Initial
        };
        run.set_probe_field_name(v.get(s::PROBE_FIELD));
        let map = match v.get(s::COLOUR_MAP) {
            "Rainbow" => crate::theme::ColourMap::Rainbow,
            "Cool to warm" => crate::theme::ColourMap::CoolToWarm,
            "Grey" => crate::theme::ColourMap::Grey,
            "Heat" => crate::theme::ColourMap::Heat,
            _ => crate::theme::ColourMap::Viridis,
        };
        let mode = if v.get(s::COLOUR_RANGE) == "Automatic" {
            crate::screens::post_processing::ColourRangeMode::Automatic
        } else {
            crate::screens::post_processing::ColourRangeMode::Latest
        };
        self.post_processing
            .apply_view_settings(map, mode, v.get(s::CONTOUR_LEVELS));
    }

    /// UIX-25: reads `theme.txt` (missing: the built-in colours stay) and uses it. A file with a
    /// problem is not used; its problems are kept for Settings > Theme and logged by line.
    fn load_theme_file(&mut self) {
        self.theme_problems.clear();
        let Some(path) = self.theme_path.clone() else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => match crate::theme_file::parse(&bytes) {
                Ok(file) => crate::theme_file::activate(Some(file)),
                Err(problems) => {
                    for p in &problems {
                        tracing::warn!("theme.txt: {p} The built-in colours are used.");
                    }
                    self.theme_problems = problems;
                    crate::theme_file::activate(None);
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                crate::theme_file::activate(None);
            }
            Err(e) => {
                tracing::warn!("theme.txt could not be read ({e}); using the built-in colours")
            }
        }
        // The colours are set again on the next frame.
        self.applied_mode = None;
    }

    /// UIX-25: the theme text the screen opens on: the file's tokens in force.
    fn theme_text(&self) -> String {
        crate::theme_file::active_file()
            .unwrap_or_default()
            .to_text()
    }

    /// UIX-25: opens Settings > Theme on the theme in force.
    fn open_theme_screen(&mut self, invoker: Option<egui::Id>) {
        let text = self.theme_text();
        self.theme_screen.open_screen(text, invoker);
        if !self.theme_problems.is_empty() {
            let problems = self.theme_problems.clone();
            self.theme_screen.refuse(problems);
            self.theme_screen.notice =
                Some(ui_text::tr!("gui.theme_txt_could_not_be_used").to_string());
        }
    }

    /// UIX-25: uses `file` now: the colours change on the next frame with no restart, and
    /// `theme.txt` keeps the theme for the next start (none for the built-in colours).
    fn use_theme(&mut self, file: Option<crate::theme_file::ThemeFile>, ctx: &egui::Context) {
        crate::theme_file::activate(file.clone());
        self.theme_problems.clear();
        ctx.set_visuals(crate::theme_file::visuals(self.mode));
        self.applied_mode = Some(self.mode);
        ctx.request_repaint();
        let Some(path) = self.theme_path.clone() else {
            return;
        };
        let result = match &file {
            Some(f) => {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                project_store::atomic_write::atomic_write(&path, f.to_text().as_bytes())
                    .map_err(|e| e.to_string())
            }
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            },
        };
        if let Err(e) = result {
            tracing::warn!("theme.txt could not be written ({e})");
            self.theme_screen.notice =
                Some(ui_text::tr!("gui.the_theme_applies_now_but_theme").to_string());
        }
    }

    fn handle_theme_action(
        &mut self,
        action: crate::screens::theme_settings::ThemeAction,
        ctx: &egui::Context,
    ) {
        if let Some(text) = action.apply {
            match crate::theme_file::parse(text.as_bytes()) {
                Ok(file) => {
                    self.use_theme(Some(file), ctx);
                    if self.theme_screen.notice.is_none() {
                        self.theme_screen.notice =
                            Some(ui_text::tr!("gui.theme_applied").to_string());
                    }
                }
                Err(problems) => self.theme_screen.refuse(problems),
            }
        }
        if action.import {
            if let Some(path) = (self.theme_import_dialog)("orion-theme.txt") {
                self.import_theme(&path, ctx);
            }
        }
        if action.export {
            if let Some(path) = (self.theme_export_dialog)("orion-theme.txt") {
                self.export_theme(&path);
            }
        }
        if action.reset {
            self.use_theme(None, ctx);
            let text = self.theme_text();
            self.theme_screen
                .show(text, ui_text::tr!("gui.the_built_in_colours_are_in"));
        }
    }

    /// UIX-25: imports the theme file at `path` and uses it. A file with a problem changes
    /// nothing; its problems (with line numbers) show on the screen.
    fn import_theme(&mut self, path: &Path, ctx: &egui::Context) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ui_text::tr!("gui.the_file").into());
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.theme_screen.notice = Some(ui_text::tr!(
                    "gui.could_not_read_check_that_the",
                    name = name,
                    kind = e.kind()
                ));
                return;
            }
        };
        match crate::theme_file::parse(&bytes) {
            Ok(file) => {
                self.use_theme(Some(file), ctx);
                let text = self.theme_text();
                self.theme_screen.show(
                    text,
                    &ui_text::tr!("gui.imported_the_theme_in", name = name),
                );
            }
            Err(problems) => {
                self.theme_screen.refuse(problems);
                self.theme_screen.notice = Some(ui_text::tr!(
                    "gui.was_not_imported_nothing_was_changed",
                    name = name
                ));
            }
        }
    }

    /// UIX-25: writes the theme in force (every token) to `path`.
    fn export_theme(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ui_text::tr!("gui.the_file").into());
        let text = self.theme_text();
        self.theme_screen.notice = Some(
            match project_store::atomic_write::atomic_write(path, text.as_bytes()) {
                Ok(()) => ui_text::tr!("gui.exported_the_theme_to", name = name),
                Err(e) => {
                    tracing::warn!("the theme could not be exported ({e})");
                    ui_text::tr!("gui.could_not_write_choose_a_folder", name = name)
                }
            },
        );
    }

    /// UIX-27: opens Settings > All settings on what `settings.txt` holds now.
    fn open_all_settings_screen(&mut self, invoker: Option<egui::Id>) {
        if self.settings_path.is_some() {
            self.load_settings_file();
        }
        self.all_settings
            .open_screen(&self.settings, self.settings_problems.clone(), invoker);
    }

    /// UIX-28: carries out a palette command (`palette_unavailable` said it can run).
    fn run_palette_command(&mut self, id: crate::command_palette::CommandId, ctx: &egui::Context) {
        use crate::command_palette::CommandId as C;
        use crate::screens::project_tree::TreeCommand;
        match id {
            C::OpenProject => self.open_existing_project(),
            C::ImportCase => self.import_case_command(),
            C::OpenExample => self.open_example_picker(None),
            C::Save => {
                self.save_project();
            }
            C::SaveAs => self.start_save_as(),
            C::Undo => self.do_undo(),
            C::Redo => self.do_redo(),
            C::Shortcuts => self.open_shortcuts_screen(None),
            C::AllSettings => self.open_all_settings_screen(None),
            C::Theme => self.open_theme_screen(None),
            C::ExportCase => self.export_case_command(),
            C::ExportReport => self.export_report_command(),
            C::Settings => self.openfoam.open_screen(None),
            C::Quit | C::CloseWindow => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            C::GoToTab(tab) => self.run_tree_command(TreeCommand::OpenTab(tab)),
            C::AddRefinementBox => self.run_tree_command(TreeCommand::AddRefinementBox),
            C::RepairOpenEdges => self.run_tree_command(TreeCommand::RepairGeometry),
            C::Mesh => {
                self.active_tab = 1;
                self.start_mesh_run();
            }
            C::CheckMeshOnly => {
                self.active_tab = 1;
                self.start_check_only();
            }
            C::OpenMeshLog => self.open_mesh_log(),
            C::Run => self.run_command(),
            C::Stop => self.stop_command(),
            C::ResetLayout => self.dock_state = default_dock_layout(),
            C::Layouts => self.layouts_window.open(),
            C::CompactToolbar => self.compact_toolbar = !self.compact_toolbar,
            C::About => self.show_about = true,
            C::Help => self.help_window.open(),
            C::SetupGuide => self.setup_guide_command(),
            C::Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            C::NewProject => self.new_project_command(),
            C::ImportGeometry => {
                self.active_tab = 0;
                self.open_import_dialog();
            }
            C::ZoomToFit => self.run_active_view_command(ViewCommand::ZoomToFit, ctx),
            C::ZoomToSelection => self.run_active_view_command(ViewCommand::ZoomToSelection, ctx),
            C::ResetView => self.run_active_view_command(ViewCommand::ResetView, ctx),
            C::ClearSelection => self.run_active_view_command(ViewCommand::ClearSelection, ctx),
            C::CopyCoordinates => self.run_active_view_command(ViewCommand::CopyCoordinates, ctx),
            C::GeneralSettings => self.general.open_screen(None),
            C::RerunMesh => {
                self.active_tab = 1;
                self.start_interrupted_rerun();
            }
            C::CancelMesh => self.mesh.cancel_mesh(),
            C::ExportStudy => self.run_tree_command(TreeCommand::ExportStudy),
            C::OpenLatestRunLog => {
                let last = self.run_monitoring.history.records.len().saturating_sub(1);
                self.open_run_log(last);
            }
            C::ToggleSound => {
                self.general.saved.notification_sound = !self.general.saved.notification_sound;
                self.sync_general_into_settings();
            }
            C::ToggleAdvanced => {
                if let Some(view) = self.active_options_view() {
                    view.show_advanced = !view.show_advanced;
                }
            }
            C::NextTab | C::PreviousTab => {
                let step = if id == C::NextTab { 1 } else { 5 };
                let mut tab = self.active_tab;
                for _ in 0..6 {
                    tab = (tab + step) % 6;
                    if self.tab_enabled(tab) {
                        break;
                    }
                }
                self.run_tree_command(TreeCommand::OpenTab(tab));
            }
            C::ReloadSettings => self.load_settings_file(),
            C::ReloadTheme => self.load_theme_file(),
        }
    }

    /// UIX-28: the 3D view of the open tab (Geometry, Mesh or Post-Processing), if it has one.
    fn active_viewport(&mut self) -> Option<&mut MeshViewport> {
        match self.active_tab {
            0 => Some(&mut self.geometry.view),
            1 => Some(&mut self.viewport),
            4 => Some(&mut self.post_viewport),
            _ => None,
        }
    }

    /// UIX-28: carries out a 3D view menu command on the open tab's view; "Copy coordinates"
    /// puts its text on the clipboard.
    fn run_active_view_command(
        &mut self,
        command: crate::view_menu::ViewCommand,
        ctx: &egui::Context,
    ) {
        if let Some(text) = self
            .active_viewport()
            .and_then(|view| view.run_view_command(command))
        {
            ctx.copy_text(text);
        }
    }

    /// UIX-28: the open tab's search box and advanced toggle, if the tab has them.
    fn active_options_view(&mut self) -> Option<&mut crate::option_panel::PanelView> {
        match self.active_tab {
            0 => Some(&mut self.geometry.options_view),
            1 => Some(&mut self.mesh.options_view),
            2 => Some(&mut self.case_setup.options_view),
            3 => Some(&mut self.run_monitoring.options_view),
            4 => Some(&mut self.post_processing.options_view),
            _ => None,
        }
    }

    /// Handles one click on a custom native-menu item that `MenuRouter` queued (Quit never is:
    /// the router closes the window itself). While a modal dialog is open, only About acts.
    fn handle_menu_event(&mut self, id: &muda::MenuId, modal_open: bool) {
        if *id == self.native_menu.help_id {
            self.help_window.open();
        } else if *id == self.native_menu.about_id {
            self.show_about = true;
        } else if *id == self.native_menu.setup_id && !modal_open {
            self.setup_guide_command();
        } else if *id == self.native_menu.new_project_id && !modal_open {
            self.new_project_command();
        } else if *id == self.native_menu.import_case_id && !modal_open {
            self.import_case_command();
        } else if *id == self.native_menu.open_example_id && !modal_open {
            self.open_example_picker(None);
        } else if *id == self.native_menu.open_project_id && !modal_open {
            self.open_existing_project();
        } else if *id == self.native_menu.save_id && !modal_open {
            self.save_project();
        } else if *id == self.native_menu.save_as_id && !modal_open {
            self.start_save_as();
        } else if *id == self.native_menu.export_report_id && !modal_open {
            self.export_report_command();
        } else if *id == self.native_menu.export_case_id && !modal_open {
            self.export_case_command();
        } else if *id == self.native_menu.settings_id && !modal_open {
            // TOR-04-tELvvgt: File > Settings… opens Settings > OpenFOAM.
            self.openfoam.open_screen(None);
        } else if *id == self.native_menu.run_id && !modal_open {
            self.run_command();
        } else if *id == self.native_menu.stop_id && !modal_open {
            self.stop_command();
        } else if *id == self.native_menu.reset_layout_id && !modal_open {
            self.dock_state = default_dock_layout();
        } else if *id == self.native_menu.layouts_id && !modal_open {
            self.layouts_window.open();
        } else if *id == self.native_menu.compact_toolbar_id {
            self.compact_toolbar = !self.compact_toolbar;
        }
    }
}

/// The ORION mark (`assets/brand/icons/orion-256.png`), embedded so the window and taskbar
/// show it without any file next to the executable. The `.exe` file icon comes from
/// `assets/brand/icons/orion.ico` through the app crate's `build.rs`.
const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/brand/icons/orion-256.png");

/// The window and taskbar icon. A decode failure (only possible if the embedded file were
/// corrupt) falls back to eframe's default icon rather than stopping the launch.
fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(APP_ICON_PNG).unwrap_or_default()
}

/// The main window's options. TOR-01-vMMxqON: the window state is restored by
/// `sync_window_placement` from `PersistedState` alone (with off-screen clamping); eframe is
/// built without its `persistence` feature, so it never saves or restores anything itself.
fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_min_inner_size([MIN_WINDOW_SIZE.0, MIN_WINDOW_SIZE.1])
            .with_title("ORION")
            .with_icon(std::sync::Arc::new(app_icon())),
        // Issue #73: eframe reports the Windows dark/light setting (and its changes) to the app
        // (`OrionApp::note_system_theme`); the app draws its own colours over eframe's
        // plain reset (`OrionApp::apply_theme`).
        follow_system_theme: true,
        // ARC-04: room for the 3D view's vertex buffer on a large model.
        wgpu_options: crate::viewport::wgpu_configuration(),
        ..Default::default()
    }
}

/// Issue #53: what a launch says (problem, next action) when another ORION holds the
/// single-instance lock but never answers — instead of exiting silently.
/// INT-24: the second launch in locked mode.
const LOCKED_INSTANCE_MESSAGE: (ui_text::Text, ui_text::Text) = (
    ui_text::text!("gui.orion_is_already_running_and_network"),
    ui_text::text!("gui.switch_to_the_running_orion_window"),
);

const UNRESPONSIVE_INSTANCE_MESSAGE: (ui_text::Text, ui_text::Text) = (
    ui_text::text!("gui.orion_is_already_running_but_its"),
    ui_text::text!("gui.close_orion_end_it_in_task"),
);

/// Issue #146: the log line written after the first frame the window draws; the system check
/// requires it, so a process that is up but not drawing cannot pass for one that is.
// not-ui-text: log line the system check reads
pub const FIRST_FRAME_DRAWN: &str = "first frame drawn";

/// Issue #146: what the window looks like to the system as a frame is drawn: whether it is
/// minimized and how big it is. A prompt "painted" into a minimized or zero-size window is not
/// visible, so the system check reads this off the log line too.
pub fn window_note(ctx: &egui::Context) -> String {
    ctx.input(|i| {
        let viewport = i.viewport();
        let size = viewport.inner_rect.map_or_else(
            // not-ui-text: log line the system check reads
            || "unknown size".to_string(),
            |r| format!("{}x{}", r.width(), r.height()),
        );
        let minimized = match viewport.minimized {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        };
        // not-ui-text: log line the system check reads
        format!("window minimized: {minimized}, {size}")
    })
}

/// Launches the GUI. Issue #146: `app_data` (the `--app-data` flag, listed in `--help` under
/// "Advanced/testing") puts the saved state in that folder and the single-instance lock under a
/// name of its own (one per folder, however the folder is spelled); `None` is a normal launch.
pub fn run(app_data: Option<std::path::PathBuf>, backend: ExecutionBackend) {
    let lock_name = match &app_data {
        Some(dir) => single_instance::lock_name_for(dir).unwrap_or_else(|message| {
            eprintln!("{message}");
            std::process::exit(1);
        }),
        None => single_instance::DEFAULT_LOCK_NAME.to_string(),
    };
    let state_file = match &app_data {
        Some(dir) => Some(StateFile::at(dir.join(crate::state_file::STATE_FILE_NAME))),
        None => StateFile::in_app_data(),
    };
    // TOR-01-mT5p854: acquire the single-instance lock before anything else. A second launch
    // signals the first instance and exits here — it never creates a window. Issue #53: a lock
    // still held by an instance that was just killed is waited out, not taken as a running one.
    // INT-24: in locked mode (Network access = No network) no socket is opened.
    let policy_dir = app_data
        .clone()
        .or_else(crate::network_policy::Policy::default_dir);
    let policy = policy_dir.as_deref().map_or_else(
        crate::network_policy::Policy::open,
        crate::network_policy::Policy::load,
    );
    if let Some(dir) = policy_dir.as_deref() {
        crate::access_log::record(
            dir,
            "started",
            "gui",
            &format!("network-access={}", policy.mode.label()),
        );
    }
    // VER-14: a panic leaves a report on this computer; the next start asks what to do with it.
    if let (Some(dir), Some(state)) = (policy_dir.as_deref(), state_file.as_ref()) {
        crate::crash_report::install_hook(dir.to_path_buf(), state.path().to_path_buf());
    }
    let mut instance_guard = match single_instance::acquire_or_focus_with(
        &lock_name,
        single_instance::FOCUS_WAIT,
        policy.allows_listener(),
    ) {
        single_instance::Launch::First(guard) => guard,
        single_instance::Launch::Focused => return,
        single_instance::Launch::RunningLocked => {
            let (problem, next) = LOCKED_INSTANCE_MESSAGE;
            tracing::error!("{problem} {next}");
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Info)
                .set_title("ORION")
                .set_description(format!("{problem}\n\n{next}"))
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
            return;
        }
        single_instance::Launch::Unresponsive => {
            let (problem, next) = UNRESPONSIVE_INSTANCE_MESSAGE;
            tracing::error!("{problem} {next}");
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("ORION")
                .set_description(format!("{problem}\n\n{next}"))
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
            std::process::exit(1);
        }
    };

    let started = eframe::run_native(
        APP_ID,
        native_options(),
        Box::new(move |cc| {
            let egui_ctx = cc.egui_ctx.clone();
            single_instance::spawn_focus_listener(&mut instance_guard, move || {
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                egui_ctx.request_repaint();
            });
            let mut app = OrionApp::new(cc, instance_guard, state_file);
            app.access_dir = policy_dir.clone();
            // The last project was opened while the app was made, before the log was known.
            if app.open_project_dir.is_some() {
                app.log_access("project-open");
            }
            app.use_execution_backend(backend);
            Ok(Box::new(app))
        }),
    );
    if let Err(error) = started {
        tracing::error!(
            "Could not open the ORION window: {error}. Update the graphics driver, or set WGPU_BACKEND to vulkan and start ORION again."
        );
        // ARC-03: a computer without Direct3D 12 gets the other interfaces.
        let graphics = matches!(error, eframe::Error::Wgpu(_));
        if graphics
            && cfg!(windows)
            && std::env::var_os(crate::viewport::BACKEND_VARIABLE).is_none()
        {
            restart_with_other_graphics();
        }
    }
}

/// Starts ORION again, with the same arguments, asking for Vulkan or OpenGL.
fn restart_with_other_graphics() {
    let restarted = std::env::current_exe().and_then(|program| {
        std::process::Command::new(program)
            .args(std::env::args_os().skip(1))
            .env(crate::viewport::BACKEND_VARIABLE, "vulkan,gl")
            .spawn()
    });
    if let Err(error) = restarted {
        tracing::error!("Could not start ORION again: {error}. Start it yourself.");
    }
}

mod layouts;

mod currency;

#[cfg(test)]
mod tests;

/// The schema guard (`project_state::schema_guard_tests`) reads the populated app state from here.
#[cfg(test)]
pub(crate) fn populated_persisted_state_json() -> serde_json::Value {
    tests::populated_persisted_state_json()
}
