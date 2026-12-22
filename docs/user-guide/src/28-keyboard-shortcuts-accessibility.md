---
title: "Keyboard shortcuts and accessibility"
---

# Keyboard shortcuts and accessibility {#sec:keys}

This chapter lists the default shortcuts, explains how to change them, describes how dialogs treat the keyboard, and states which accessibility behaviour is built in and which has not been tested.

## Shortcuts

| Action | Shortcut | Menu item |
|---|---|---|
| New project | Ctrl+N | File > New Project… |
| Open a project | Ctrl+O | File > Open Project… |
| Save | Ctrl+S | File > Save |
| Save under a new name | Ctrl+Shift+S | File > Save As… |
| Export the report | Ctrl+E | File > Export Report… |
| Undo | Ctrl+Z | Edit > Undo |
| Redo | Ctrl+Y or Ctrl+Shift+Z | Edit > Redo |
| Open the command palette | Ctrl+Shift+P | |
| Open the help window | F1 | Help > ORION Help |
| Go to Geometry, Mesh, Case Setup, Run & Monitor, Post-Processing, History & Trust | Ctrl+1 to Ctrl+6 | |
| Run the solver | F5 | Run > Run |
| Stop the solver | Shift+F5 | Run > Stop |
| Close a dialog, the palette or the help window without acting | Escape | |

: Application shortcuts. {#tbl:shortcuts}

Every other command has no default shortcut. You can give it one (see below). While a modal dialog is open, the shortcuts are ignored, F1 included.

### Change a shortcut

1. Open **File > Settings…**, then **Keyboard shortcuts…** (or run **Keyboard Shortcuts…** from the palette).
2. Find the command with **Search commands**.
3. Type the new shortcut in its field, for example `Ctrl+Shift+K` or `F7`, or `none` to remove it.
4. Click **Save**.

Shortcuts use Ctrl, Alt and Shift with a letter, a digit or F1 to F12. A plain letter or digit is refused. When two commands share a shortcut, the page warns you, and only the first of them runs. Menus and the palette show the shortcuts now in force. Chapter 27 describes the page and the `shortcuts.txt` file.

### The command palette {#sec:keys-palette}

**Ctrl+Shift+P** opens the command palette. Type part of a command's name, move with the Up and Down arrows, and press Enter. Escape closes it. Tab stays inside the palette, and focus returns to the control that had it. The palette lists **Go to <tab>** for each workflow tab, **Next Workflow Tab** and **Previous Workflow Tab**. Chapter 4 lists every command (@tbl:palette). A command that cannot run now says why, for example `Set up the case first.`, `A solver is already running.` or `No solver is running.`

### The 3D view {#sec:keys-viewer}

The 3D view has no keys of its own. It takes the mouse and these palette commands, each of which can have a shortcut:

| Command | Effect |
|---|---|
| **Zoom to Fit**, **Zoom to Selection**, **Reset View** | Move the camera. |
| **Clear Selection** | Empties the selection. |
| **Copy Coordinates** | Copies the coordinates of the picked point. |

: 3D view commands. {#tbl:viewer-keys}

Escape leaves a pick mode (@sec:tour-viewer). Picking by clicking, or by dragging a box, needs a pointer. **Select all** actions in lists and the Model Tree are reachable by keyboard. Delete removes the focused probe or queued case in the Model Tree, and asks before deleting the focused run in Run History.

## Undo and redo

Ctrl+Z steps back through the edit stack, one snapshot per edit. Undo is refused, with a message that names the reason, when meshing or the solver is running, when the mesh on disk comes from a different run, or when the case files were edited outside the program. Ctrl+Y or Ctrl+Shift+Z steps forward again. Starting a new edit clears the redo stack.

## Keyboard-only use

| Task | How |
|---|---|
| Move between controls | Tab and Shift+Tab. A visible focus indicator marks the focused control. |
| Press a button | Space or Enter. |
| Close a dialog | Escape. The safe button has focus when the dialog opens. |
| Switch tabs | Ctrl+1 to Ctrl+6, or the palette. |
| Run any command | Ctrl+Shift+P, then its name. |
| Get help on an option | Tab to its **?** button (named `Help on <option>`) and press Enter. |
| Find an option | Tab to **Search <screen> options** and type. |
| Leave a text field | Tab. |

: Keyboard operation. {#tbl:keyboard-ops}

### Dialogs

Modal dialogs follow the same rules:

1. Focus moves into the dialog when it opens.
2. Tab and Shift+Tab stay inside it.
3. Escape closes it without acting. The button that is safe has focus: **Cancel** for `Suppress change #N?`, `Roll back to change #N?` and the dependency dialogs, **Close** on the settings pages, **Not now** on **Set up OpenFOAM**.
4. When the dialog closes, focus returns to the control that opened it.

The command palette, the **Layouts** window and the help window follow the same rules.

## Forms and errors

- Fields are associated with their label, for example **Autosave interval (seconds)**.
- A validation message appears next to the field and names the problem and the fix.
- After a failed **Save** on a settings page, focus moves to the first invalid field.
- Errors with a next action appear as banners with a button, for example **Retry**, **OK** or **Dismiss**. Every banner button is reachable with Tab.
- A disabled control is skipped by Tab, and its hover text says why it is disabled.

## Themes and contrast

Choose Dark, Light or Follow system in Settings > General (@sec:settings). Follow system reads the Windows app-mode setting. A theme file lets you change every colour (@sec:settings-theme).

The built-in colours are checked by automated tests against the WCAG 2.2 contrast ratios: at least 4.5:1 for body text and warning and error text, and at least 3:1 for control boundaries and focus indicators. These tests run on the colour values, not on the rendered window. If you edit the theme file, you are responsible for the contrast of your colours.

Failures and gates also appear as text banners and strip labels, so colour is not the only carrier of status.

## Reduced motion {#sec:keys-motion}

ORION animates a few things, such as the transitions of panels and hover feedback. When Windows has animations off (**Animation effects** under Settings > Accessibility > Visual effects on Windows 11; **Show animations in Windows** on Windows 10), ORION makes those animations instant. The setting is read once when ORION starts, so restart ORION after you change it. There is no separate setting inside ORION. Animation never delays input: a click acts on the frame it arrives.

## Window size and scaling

The window cannot be made smaller than 1024 by 768 pixels. The default layout is designed for 1920 by 1080 and for 200 % display scaling on a 4K monitor. Text and controls follow the Windows display scaling of the monitor the window is on. The window size, position and maximised state, and the Geometry panel layout are restored at the next start, with a saved position clamped to a visible display.

## Screen readers

The interface is drawn by the egui toolkit. Controls carry accessible names, and an automated check confirms that every control of the main screens has one. No screen reader, Narrator included, has been tried against ORION. Do not assume that every control is announced. Chapter 54 lists this as open.

## Tips

- Use F5 and Shift+F5 to run and stop from any tab.
- Press Ctrl+Shift+P and type two or three letters instead of hunting through menus.
- Press Escape to leave a dialog you opened by mistake.
- Press Ctrl+E from any tab to jump to the report. If no run is open, a banner says so.

## Common mistakes

- Pressing a shortcut while a dialog is open. It is ignored.
- Expecting Ctrl+Z to undo a mesh run while it is still running. The program refuses and says why.
- Giving a command a plain letter as its shortcut. Add Ctrl or Alt.
