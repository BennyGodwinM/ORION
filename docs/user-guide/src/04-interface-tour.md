---
title: Interface tour
---

# Interface tour {#sec:tour}

This chapter describes the parts of the ORION window that are the same on every screen: the menus, the workflow bar, the command palette, the docking panels of the Geometry tab, the 3D view, help, option search and the advanced toggle, banners and dialogs, themes, units, undo and redo, and saving.

![The main window on the Geometry tab, with the workflow bar at the top and the four docking panels below it.](img/screens/main-window-dark.png){#fig:main-window-tour width=90%}

## Anatomy of the window

From top to bottom, an ORION window has these regions.

1. **Title bar.** It reads `ORION — <page heading>`, where the page heading follows the active tab (@tbl:tabs). A leading `*` marks unsaved changes, as in Notepad.
2. **Menu bar.** The native Windows menu bar: **File**, **Edit**, **View**, **Run**, **Window**, **Help**.
3. **Handling marking banner.** Only when the project carries a handling marking (a distribution statement, an export-control warning or CUI). It stays above every tab.
4. **Workflow bar.** The brand mark `ORION`, the six workflow tabs with an icon each, then **Layouts**, **Help** and the version button `ORION v0.1.0`. Under them one line states each step in words, for example `Workflow steps  ·  Geometry: complete  ·  Mesh: in progress  ·  Case Setup: not started  ·  ...`. The four states are `not started`, `in progress`, `complete` and `has errors`.
5. **Strips and banners.** Appear only when there is something to tell you: a held save, a history that is behind the project, a failed open, a recovery notice. They sit above the page and stay visible on every tab until you dismiss them or fix the cause.
6. **Page.** The page heading, then the active screen. On Geometry it is a set of docking panels; on the other tabs it is the screen alone.
7. **Status bar.** Four items, each a short text: the solver (`Solver: not started`, `Solver: running, iteration 120`, `Solver: converged`, `Solver: finished (end time reached)`, `Solver: failed`, `Solver: stopped`), the mesh (`Mesh: not generated`, `Mesh: 12,225 cells`, `Mesh: last attempt failed`), the units (`Units: SI (geometry in mm)`) and the autosave state (`Autosave: no project open`, `Autosave: nothing to save`, `Autosave: unsaved changes, copy every 60 s`, `Autosave: recovery copy is current; project not saved`).

The minimum window size is 1024 by 768 pixels. If you try to make the window smaller, it stops at that size. When the workflow bar does not fit, it wraps onto a second line instead of clipping.

ORION remembers the window position, size and maximised state, the active tab, the Geometry panel layout and your saved layouts. The next time it starts, it restores them (clamped to a visible display) and reopens the last project. A second launch brings the running window to the front instead of opening another.

## The menu bar

| Menu | Item | Shortcut | What it does |
|---|---|---|---|
| **File** | **New Project…** | Ctrl+N | Opens the New Project dialog (name and length unit). |
| **File** | **Open Project…** | Ctrl+O | Opens a project file (`*.orion.json`). |
| **File** | **Save** | Ctrl+S | Writes the project file. |
| **File** | **Save As…** | Ctrl+Shift+S | Copies the project, its records and its case folder to a new name. |
| **File** | **Export Report…** | Ctrl+E | Switches to Post-Processing and writes a report of the open run (PDF or text). With no run to report, a banner says so. |
| **File** | **Export Case…** | none | Writes a clean, portable copy of the case with an `Allrun` script. |
| **File** | **Settings…** | none | Opens **Settings > OpenFOAM** (Chapter 27). |
| **File** | **Close**, **Quit** | none | Close the window. |
| **Edit** | **Undo**, **Redo**, **Cut**, **Copy**, **Paste**, **Select All** | system | The standard Windows items. Cut, Copy, Paste and Select All act in text fields. Undo and redo of project edits are Ctrl+Z and Ctrl+Y (@sec:tour-undo). |
| **View** | **Reset Layout** | none | Puts the Geometry panels back in their default places. |
| **View** | **Layouts…** | none | Opens the **Layouts** window (@sec:tour-layouts). |
| **View** | **Compact Toolbar** | none | Switches the workflow bar to icons only. |
| **Run** | **Run** | F5 | Starts the solver for the case on **Run & Monitor**. |
| **Run** | **Stop** | Shift+F5 | Stops the running solver. |
| **Window** | **Minimize** | none | Minimises the window. |
| **Help** | **ORION Help** | F1 | Opens the searchable help window. |
| **Help** | **Set Up OpenFOAM…** | none | Opens the OpenFOAM setup dialog (Chapter 2), or **Settings > OpenFOAM** once an installation is found. |
| **Help** | **About ORION** | none | Opens the About dialog. |

: The menu bar. {#tbl:04-1-the-menu-bar}

Every shortcut is rebindable (Chapter 28). Menu items show the shortcut now in force. While a dialog is open, the menu items and shortcuts are ignored. Close the dialog first.

### The Run menu

**Run** (F5) starts the solver, as the **Run** button on **Run & Monitor** does. It does nothing while the **Run & Monitor** tab is still greyed out (**Write case** has not written the case yet) or while a run is already in progress. If no OpenFOAM installation is chosen, you get the same refusal banner as from the button. **Stop** (Shift+F5) stops the running solver and does nothing when no run is in progress.

## The workflow bar

The workflow bar holds six tabs. Ctrl+1 to Ctrl+6 open them, and **Next Workflow Tab** and **Previous Workflow Tab** in the command palette step through them.

| Position | Tab | Page heading | When it is available |
|---|---|---|---|
| 1 | **Geometry** | `Geometry Workspace` | Always |
| 2 | **Mesh** | `Mesh` | Always |
| 3 | **Case Setup** | `Case Setup` | After the mesh passes its quality gate, or after a recorded override. Never while a named patch has 0 faces in the mesh. |
| 4 | **Run & Monitor** | `Run & Monitor` | After **Write case** has written the case on Case Setup. |
| 5 | **Post-Processing** | `Post-Processing` | Always |
| 6 | **History & Trust** | `History & Trust` | Always |

: The workflow tabs and the title shown for each. {#tbl:tabs}

A tab that is not yet available is drawn greyed out and cannot be clicked or reached with the Tab key. The reason is always on the earlier screen: for **Case Setup**, the Mesh screen says `Case Setup is unlocked.` or `Case Setup stays locked until every named patch has faces in the mesh.` The palette says the same in a hover text.

If you re-mesh after finishing Case Setup, **Run & Monitor** is locked again until you click **Write case** a second time, because the mesh changed.

Entering some tabs refreshes them. **History & Trust** re-reads the history log every time you open it. **Run & Monitor** re-reads the Run History so that runs recorded by a headless script appear. **Post-Processing** checks the case folder for results.

**Layouts** opens the Layouts window and **Help** opens the help window. The version button `ORION v0.1.0` opens **About ORION**, which shows the version, the active theme, the OpenFOAM and OpenCASCADE notices and the open-source libraries with their licences. Press Escape or click **Close**. With **View > Compact Toolbar** on, the tabs show their icons only and their hover text names them and their shortcut.

## The command palette {#sec:tour-palette}

Press **Ctrl+Shift+P** to open the command palette. It runs every menu command and many more, by name.

1. Type part of a command's name in the field (`Type a command name`). Each word you type may begin a word of the name, or the letters may appear in order: `run sol` finds **Run Solver**, `gmesh` finds **Generate Mesh**, `exp rep` finds **Export Report…**.
2. Move the selection with the Up and Down arrows.
3. Press Enter, or click a row, to run it.

Escape closes the palette. Focus then returns to the control that had it. When nothing matches, the palette says `No command is named like '<text>'.` Each row shows the command, its group and its shortcut. A command that cannot run now is marked `not available now`, and its hover text says why, for example `No solver is running.` Cut, Copy, Paste and Select All are not in the palette: they act on the focused text field, and the palette would take the focus.

The palette lists these commands.

| Group | Commands |
|---|---|
| Project | **New Project…**, **Open Project…**, **Save Project**, **Save Project As…**, **Undo**, **Redo**, **Export Case…**, **Settings…**, **General Settings…**, **Keyboard Shortcuts…**, **All Settings…**, **Theme File…**, **Reload Settings File**, **Reload Theme File**, **Go to History & Trust**, **ORION Help**, **Minimize Window**, **Close Window**, **Quit** |
| Geometry | **Go to Geometry**, **Import Geometry…**, **Add Refinement Box**, **Repair Open Edges…** |
| Mesh | **Go to Mesh**, **Generate Mesh**, **Check Mesh Only**, **Open Mesh Log**, **Cancel Mesh Run**, **Re-run Interrupted Mesh** |
| Physics | **Go to Case Setup** |
| Run | **Go to Run & Monitor**, **Run Solver**, **Stop Solver**, **Open Latest Run Log**, **Toggle Notification Sound** |
| Results | **Go to Post-Processing**, **Export Report…**, **Export Study Results…** |
| View | **Next Workflow Tab**, **Previous Workflow Tab**, **Reset Layout**, **Layouts…**, **Compact Toolbar**, **Toggle Advanced Options**, **Zoom to Fit**, **Zoom to Selection**, **Reset View**, **Clear Selection**, **Copy Coordinates**, **Use Dark Theme**, **Use Light Theme**, **Follow System Theme** |
| Help | **About ORION**, **Set Up OpenFOAM…** |

: Commands in the palette. {#tbl:palette}

## The Geometry panels {#sec:tour-workspace}

The Geometry tab is a dock of four panels. The other tabs are a single screen.

| Panel | Contents |
|---|---|
| **3D Viewport** | The project buttons, the import controls, the 3D view and every Geometry control (Chapter 20). |
| **Model Tree** | The whole project as a tree: geometry and its patches and refinement boxes, mesh, case setup, runs, run queue, studies, probes, results, history. Right-click an item for the commands that apply to it, for example **Open Mesh Workspace**, **Open solver log**, **Add to run queue**, **Remove probe** or **Export case…**. Press Delete on a focused probe or queued case to remove it. A group can be collapsed, and the state is kept. |
| **Properties** | `No selection.` in this version. |
| **Log** | The application's own log lines, newest at the bottom. `ORION log output appears here.` until a line exists. It keeps the last 500 lines. |

: The Geometry panels. {#tbl:04-2-the-geometry-screen-s-docking-}

Drag a panel's tab to move it, and drag a separator to resize. **View > Reset Layout** puts every panel back. The default layout puts the Model Tree at the left, Properties at the right and the Log below the 3D Viewport, with the 3D Viewport taking over half the window at 1920 by 1080.

### Layouts {#sec:tour-layouts}

**View > Layouts…** (or the **Layouts** button on the workflow bar) opens the **Layouts** window:

- **Built-in:** three buttons, **Setup** (the default arrangement), **Meshing** (the 3D Viewport as large as possible, Properties and Model Tree tabbed at the right) and **Monitoring** (the Log and the tree get more room).
- **Saved:** one row per saved layout with **Apply**. With none: `No saved layouts. Name the current layout below and click Save.`
- **Layout name** and **Save:** saves the current arrangement under that name. Saving a name that exists replaces it.

At most 20 layouts are kept. A name must not be empty and must be at most 40 characters: `Enter a layout name.` and `Layout names are at most 40 characters. Enter a shorter name.` are the messages. Escape closes the window. Layouts are kept in `app-state.json` and survive a restart.

## The 3D view {#sec:tour-viewer}

The same 3D view appears on Geometry, Mesh and Post-Processing.

| Input | Action |
|---|---|
| Drag | Rotate |
| Wheel | Zoom |
| Click | Pick, while a pick mode is on |
| Right-click | Open the context menu for what is under the pointer |
| Escape | Leave the pick mode |

: 3D view mouse controls. {#tbl:viewer-navigation}

Above the view, the **Pick:** row chooses what a click selects: **Off** (a click only moves the camera), **Point**, **Edge**, **Face**, **Cell**, **Part** or **Box region**. Under it a line says what to do next, for example `Click a face to pick it.`, and then what is selected, `Selected: ...`. In **Box region** mode, drag a rectangle to select everything inside it, and drag with the right button to turn the view.

Right-click the view for a menu that lists only the commands valid for what is under the pointer: **Zoom to selection**, **Copy coordinates**, **Clear selection**, **Zoom to fit** and **Reset view**. The same commands are in the palette.

### Saving an image {#sec:tour-viewer-image}

The 3D view has no image button of its own. On **Post-Processing**, **Export image (PNG)…** writes the view as a PNG file (Chapter 24).

Without a GPU renderer the view shows `3D viewport (no GPU render state)`.

There are no keyboard shortcuts inside the view. Everything it does is also a palette command or a button, so it can be driven by keyboard (Chapter 28).

## Help {#sec:tour-help}

ORION has three kinds of built-in help.

**The help window.** Press **F1**, choose **Help > ORION Help**, or click **Help** on the workflow bar. A window with a **Search help** field opens, a list of topics (`Geometry: ...`, `Meshing: ...`, `Run Control: ...`) and the text of the chosen topic. Type a word such as `residual`, `wrap` or `undo` to filter the list. With no match it says `No topic matches "<text>". Try one word, or a name of a screen such as Mesh.` Escape or **Close** closes it. The help is part of the program and works offline.

**The ? buttons.** Beside each hard option there is a small **?** button. It opens a note with four parts: what the option is, what it does, the values that are normal, and the risk of a wrong value. Click elsewhere to close it.

**Hover text.** Every control has a tooltip, including the reason when it is disabled.

### Searching and the advanced toggle {#sec:tour-advanced}

The long screens (Geometry, Mesh, Case Setup including its Study panel, Run & Monitor, Post-Processing) group their options in collapsible sections. Each has:

- a **Search <screen> options** box. Type part of an option's name, and only the matching options and their sections stay visible. A line says `Found: ...`, or `No option is named like '<text>'.` **Clear search** shows everything again;
- a **Show advanced options** check box, where the screen has less common options. While it is off, the advanced options are hidden but keep their values. When a search matches a hidden advanced option, the line says so: `<n> advanced option(s) also match. Turn on Show advanced options to see them.`

**Toggle Advanced Options** in the command palette flips the check box of the open tab. **Settings > All settings** searches the settings that are kept in `settings.txt` (@sec:settings-all).

### The first-start tour

The first time ORION starts, a five-card tour opens (**Tour: step 1 of 5**): welcome, the six steps, starting a project, finding any command, and keeping your work safe. **Next** and **Back** move through it; **Skip tour**, Escape or **Done** ends it, and it does not come back.

## Banners, strips and dialogs

ORION reports problems in a few consistent ways.

**Inline messages.** A field that is wrong shows its message directly beside it, in the error colour. The message says what is wrong and what to do, for example `Base cell size must be greater than 0. Enter a positive size.`

**Banners.** A banner has a problem line, a fix line and an action button. Typical buttons are **Retry**, **Dismiss** and **Open Settings**. Banners above the page (failed saves, recovery notices) apply to the whole project.

**Strips.** Two red strips can appear under the workflow bar:

- `The change history cannot be written` with the button **Save project anyway**. The history file could not be written, so ORION holds the project file back to keep it from getting ahead of the history. Edits stay in memory, and recovery copies are still written.
- `Change history is behind the saved project`, with **Hide for now**, **Show details** and **Discard the record…**. It lists edits that the project file has but the history does not. Chapter 26 explains both strips.

**Dialogs.** A dialog opens in the middle of the main window. While one is open, everything behind it is disabled, including the tab bar and the keyboard shortcuts. Keyboard focus moves to the dialog and Tab stays inside it. Escape cancels a dialog. When a dialog asks you to confirm something that cannot be undone, the safe button (**Cancel** or **Close**) has focus.

## Themes and units

The **Theme** setting in **Settings > General** takes **Dark**, **Light** or **Follow system** (the default, which follows the Windows app-mode setting and changes with it). The three also have palette commands (**Use Dark Theme**, **Use Light Theme**, **Follow System Theme**). A theme file can change every colour (Chapter 27).

Lengths in the geometry follow the project's length unit: **mm**, **cm**, **m**, **in** or **ft**, chosen when you create the project. On Case Setup the **Unit system** switch shows velocity, length, viscosity, density and pressure in SI (`m/s, m, m^2/s, kg/m^3, Pa`) or Imperial (`ft/s, ft, ft^2/s, lb/ft^3, psi`). OpenFOAM files are always written in SI.

## Undo and redo {#sec:tour-undo}

**Ctrl+Z** undoes the last project edit and **Ctrl+Y** (or Ctrl+Shift+Z) redoes it. The undo stack holds one snapshot per edit, and starting a new edit clears the redo stack. Undo is refused, with a banner that names the reason and the shortcut, in cases where it would make the project disagree with the disk: while meshing or the solver is running, when the mesh on disk comes from a different run, or when the case files were edited outside the program.

Undo covers the current session. For a permanent, timestamped record of every change, and for taking back a change from earlier in the project, use History & Trust (Chapter 25): it can suppress a recorded edit or roll the whole case back to it.

## Saving {#sec:tour-saving}

Edits stay unsaved until you press **Ctrl+S** (**File > Save**). The window title shows a leading `*` and the status bar shows `Autosave: unsaved changes, copy every 60 s`. Autosave writes recovery copies, never the project file, and the next start offers to recover them after an unclean exit. **File > Save As…** copies the project and its case. Closing the window with unsaved changes asks `Save changes?` with **Save**, **Discard** and **Cancel**. Closing it while a solve runs asks whether to stop the solver (**Stop and close**), leave it running (**Keep running and close**) or kill it (**Stop now and close**). Chapter 26 describes projects, recovery and earlier versions.
