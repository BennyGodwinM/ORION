---
title: "Settings"
---

# Settings {#sec:settings}

Settings are modal pages. Open the first with **File > Settings…** (or the **Open Settings** action on a banner); it opens on **Settings > OpenFOAM**. A tab strip under each page's heading (OpenFOAM, General, Shortcuts, All settings, Theme) switches to the others, marking the page you are on, and the command palette opens any of them by name:

| Page | Opened by | What it holds |
|---|---|---|
| **Settings > OpenFOAM** | **File > Settings…** | The OpenFOAM installation to drive. |
| **Settings > General** | The **General** tab, or **General Settings…** in the palette | Theme, default unit, autosave interval, notification sound. |
| **Settings > Shortcuts** | The **Shortcuts** tab | Every keyboard shortcut, rebindable (@sec:settings-shortcuts). |
| **Settings > All settings** | The **All settings** tab | Every application setting in one searchable list (@sec:settings-all). |
| **Settings > Theme** | The **Theme** tab | The colours of the interface (@sec:settings-theme). |

: Settings pages. {#tbl:settings-pages}

Escape closes a page, Tab stays inside it, and focus returns to the control that opened it. Choices are kept in plain files in `%APPDATA%\ORION` (see "What is stored where" at the end of this chapter).

The application also provides **Help > About ORION**, described at the end of this chapter.

## Settings > OpenFOAM {#sec:settings-openfoam}

This page chooses the OpenFOAM installation that meshing, solver runs, convergence studies and headless runs use. The choice is kept between sessions. While a project is open, the choice you save is also kept with that project (in `<project>.openfoam.json` beside the project file), and the page says so: `The installation you save here is kept with project '<name>'. Other projects keep their own.` Opening a project switches to the installation saved with it, so two projects can use v2406 and OpenFOAM 11 side by side. A project made before this was kept takes the current choice the first time it is opened.

![Settings > OpenFOAM.](img/screens/settings-openfoam-dark.png){#fig:settings-openfoam width=90%}

### States

| State | What you see |
|---|---|
| **Loading** | `Looking for WSL2 distributions and OpenFOAM installations…` |
| **Empty (no distribution)** | `No WSL2 distribution was found. Install a WSL2 distribution such as Ubuntu and OpenFOAM in it, then choose Refresh.` |
| **Empty (no installation)** | `No OpenFOAM installation was found in WSL2 distribution '<name>'. Install OpenFOAM v2406 or OpenFOAM 11 in it, then choose Refresh.` |
| **Populated** | Each distribution with its installations, and the chosen one marked. |
| **Folder check** | `Checking the folder…` while **Browse…** is verified. |

: States of Settings > OpenFOAM. {#tbl:settings-of-states}

### Detection

On start the app looks inside each WSL2 distribution under `/usr/lib/openfoam/openfoam*` and `/opt/openfoam*`. For each `etc/bashrc` it reads the OpenFOAM version. Each installation is identified by `<distribution>:<version>`, for example `Ubuntu:v2406` or `Ubuntu:11`. Supported versions: OpenFOAM v2406, which runs `simpleFoam`, and OpenFOAM 11, which runs `foamRun -solver incompressibleFluid`.

### Procedure: choose an installation

1. Choose **File > Settings…**. The page **Settings > OpenFOAM** opens.
2. Select an installation from the list. Click **Refresh** to search again.
3. Click **Save**.

**Expected result.** The choice is stored. The next mesh, run or study uses it.

### Procedure: add an installation in a non-standard folder

1. Click **Browse…** and choose the folder that contains `etc/bashrc`. Use a path under `\\wsl.localhost\<distribution>\`.
2. Wait for `Checking the folder…` to finish.
3. Click **Save**.

**Expected result.** The installation appears in the list and is chosen. It is kept in the list of added installations.

### Messages

| Message | What to do |
|---|---|
| `That folder is not an OpenFOAM installation: it has no etc/bashrc. Choose the folder that contains etc/bashrc.` | Choose the folder that holds `etc/bashrc`. |
| `That folder is not inside a WSL2 distribution. Choose a folder under \\wsl.localhost\<distribution>\.` | Browse through the `\\wsl.localhost` path. |
| `That folder holds <version>, which ORION does not drive. Choose an OpenFOAM v2406 or OpenFOAM 11 installation.` | Pick a supported version. |
| `That folder could not be checked in WSL2 distribution '<name>' (<detail>). Make sure the distribution starts with 'wsl -d <name>', then choose Browse… again.` | Start the distribution from a terminal and retry. |
| `The chosen OpenFOAM installation '<key>' at <path> is missing. Choose another installation.` | The installation was removed; pick another. |
| `No OpenFOAM installation is chosen.` / `No OpenFOAM installation was found in WSL2.` | Open **Settings > OpenFOAM** from the banner action **Open Settings**. |
| `ORION is still looking for OpenFOAM installations in WSL2.` | Wait, then try again. |

: Messages on Settings > OpenFOAM. {#tbl:msg-openfoam}

::: note
On the first start without an installation, the **Set up OpenFOAM** dialog opens instead (Chapter 2). Banners that need an installation carry an **Open Settings** action that opens this page.
:::

## Settings > General {#sec:settings-general}

This page holds the settings most people change. Changes take effect when you click **Save**. **Close** (or Escape) discards unsaved edits.

| Setting | Values | Default | Effect |
|---|---|---|---|
| **Theme** | Dark, Light, Follow system | Follow system | Colour theme of the window. |
| **Default unit for new projects** | mm, cm, m, in, ft | mm | Length unit offered when you create a project. Existing projects keep their unit. |
| **Autosave interval (seconds)** | Whole number from 1 to 60 | 60 | How often a recovery copy is written while the project has unsaved changes. |
| **Play a sound with run notifications** | On, off | Off | A short sound when a run finishes or fails. |

: General settings. {#tbl:general-settings}

### Procedure: change the theme

1. Open **File > Settings…**, then the **General** tab.
2. Under **Theme**, choose Dark, Light or Follow system.
3. Click **Save**.

**Expected result.** The window switches theme at once. **Follow system** takes the Windows app-mode setting. The theme is stored and restored at the next start. The palette commands **Use Dark Theme**, **Use Light Theme** and **Follow System Theme** do the same in one step.

### Procedure: change the autosave interval

1. Open **Settings > General**.
2. Enter a whole number of seconds from 1 to 60 in **Autosave interval (seconds)**.
3. Click **Save**.

**Expected result.** The new interval applies to later autosaves. An invalid value shows `The autosave interval must be a whole number of seconds from 1 to 60. Enter a number from 1 to 60.` next to the field and focus moves to the field.

The interval bounds the work a crash can lose. A crash costs at most that many seconds of edits, plus the time since the last edit.

### Messages

| Message | Cause | What to do |
|---|---|---|
| `The autosave interval must be a whole number of seconds from 1 to 60. Enter a number from 1 to 60.` | The field is empty, not a whole number, or out of range. | Enter 1 to 60. |
| `The autosave could not be written` | The recovery file cannot be written. | Make the project folder writable and free disk space. |
| `The project could not be saved` | The project file cannot be written. | Same. |

: Messages on Settings > General. {#tbl:msg-general}

## Settings > All settings {#sec:settings-all}

This page lists all 24 application settings, grouped as **General**, **Run & Monitor**, **Post-Processing** and **Updates**, with the same values as the other pages. Use it to reach a setting by name.

1. Open the **All settings** tab of any Settings page, or run **All Settings…** from the command palette.
2. Type part of a name or a group in **Search settings**. With no match the page says `No setting matches that search. Clear the search box to see all.`
3. Edit the value. Each row shows `Accepts: …` under the field, and a **Reset** button that returns that one setting to its default.
4. Click **Save**.

**Expected result.** `Settings saved to settings.txt.` appears. Save stores every setting or none: if any value is wrong, the row shows `'<text>' is not a value for <Name>. Enter <what it accepts>.`, focus moves to the first wrong field, and nothing is written. **Reset all** restores every default in the form (click **Save** to keep them) and **Reload from file** re-reads `settings.txt`.

| Group | Setting | Accepts | Default |
|---|---|---|---|
| General | **Theme** | Dark, Light, Follow system | Follow system |
| General | **Default unit for new projects** | mm, cm, m, in, ft | mm |
| General | **Autosave interval (seconds)** | 1 to 60 | 60 |
| General | **Play a sound with run notifications** | on, off | off |
| General | **Compact toolbar** | on, off | off |
| Run & Monitor | **Stop if the run diverges** | on, off | on |
| Run & Monitor | **Residual limit** | a number above 0 | 10 |
| Run & Monitor | **Warn above Courant number** | a number above 0 | 1 |
| Run & Monitor | **Wall-time limit (minutes)** | a number above 0, or none | none |
| Run & Monitor | **Memory cap (GB)** | a number above 0, or none | none |
| Run & Monitor | **Results storage limit (GB)** | a number above 0, or none | none |
| Run & Monitor | **Stop on monitored quantity** | on, off | off |
| Run & Monitor | **Monitored quantity** | Cl, Cd, Cm | Cd |
| Run & Monitor | **Convergence tolerance (%)** | a number above 0 | 0.1 |
| Run & Monitor | **Convergence window (iterations)** | 1 to 1,000,000 | 100 |
| Run & Monitor | **Residual plot shows** | Initial, Final | Initial |
| Run & Monitor | **Probe field** | p, U | p |
| Post-Processing | **Colour map** | Viridis, Rainbow, Cool to warm, Grey, Heat | Viridis |
| Post-Processing | **Colour range** | Latest, Automatic | Latest |
| Post-Processing | **Contour levels** | 1 to 50 | 10 |
| General | **Network access** | Open, Approved hosts only, No network | Open |
| Updates | **Update source** | None, Local folder, URL | None |
| Updates | **Update location** | a folder, a network share or an http:// address | empty |
| Updates | **Update channel** | Stable, Preview | Stable |

: Application settings. {#tbl:settings-all}

The settings are stored in `settings.txt` (@sec:settings-file). A line the program cannot use is ignored and reported on the page as `settings.txt, line N: … That line was ignored.` The palette command **Reload Settings File** applies edits made in a text editor while ORION is running.

### The settings file {#sec:settings-file}

`%APPDATA%\ORION\settings.txt` holds one setting per line as `Name = value`. Lines that start with `#` are comments. If a name appears twice, the last line wins. A setting at its default need not appear.

```
Theme = Dark
Autosave interval (seconds) = 30
Wall-time limit (minutes) = 720
```

## Settings > Shortcuts {#sec:settings-shortcuts}

This page lists every command with its shortcut so you can change it. Chapter 28 has the default keys.

1. Open the **Shortcuts** tab of any Settings page.
2. Type part of a command name in **Search commands** to narrow the list.
3. Click the shortcut field of a command and type the new shortcut, for example `Ctrl+Shift+K` or `F7`. Type `none` to remove a shortcut.
4. Click **Save**.

**Expected result.** The new keys work at once, and the menus show them. **Reset** on a row restores its default, **Reset all** restores every default, and **Reload from file** re-reads `shortcuts.txt`.

Shortcuts are built from Ctrl, Alt and Shift plus a letter, a digit or F1 to F12. A letter or digit alone, with no Ctrl or Alt, is refused, so that typing is never taken as a command. If you type something else, the row says `Type a shortcut such as Ctrl+Shift+K or F7, or 'none' for no shortcut.` If two commands share a shortcut, the page says `<shortcut> is also used by <command>. Change one of them; only the first one in the list will run.`

The file `%APPDATA%\ORION\shortcuts.txt` stores only your differences from the defaults, one `Command name = Ctrl+Shift+K` per line (`= none` removes a shortcut). The command palette is stored as `Command Palette`. While **Redo** has its default, Ctrl+Shift+Z also redoes.

## Settings > Theme {#sec:settings-theme}

This page edits the interface colours as text. Every colour is one line of `theme.txt`, in the form `token = #RRGGBB`, for example `dark.paper = #0C0E12` or `light.accent = #1F5FBF`. Tokens exist for the dark and light themes (`dark.…`, `light.…`), for the six series colours of failed metrics (`failed_metric.1` to `failed_metric.6`) and for each colour map (`map.<name>.<n>`). Lines that start with `#` are comments, and a token you leave out keeps its built-in colour. The page lists every token name under **Token names**.

1. Open the **Theme** tab of any Settings page.
2. Edit the text in **Theme file text**.
3. Click **Apply**.

**Expected result.** The colours change at once, with no restart. If a line is wrong, the page lists each problem by line and says how to fix it, followed by `N problem(s). Nothing was applied…`. **Import theme…** loads a theme file, **Export theme…** saves the current one, and **Use built-in colours** drops every override. The palette command **Reload Theme File** re-reads `theme.txt` after you edit it elsewhere. The text of the interface stays readable only if you keep a contrast ratio of at least 4.5:1 between text and background.

### Option panels and the advanced toggle {#sec:settings-advanced}

Settings that belong to one screen sit on that screen, not on the pages above. Each long screen has a **Show advanced options** check box that reveals less common options, and a **Search <screen> options** box (@sec:tour-advanced). The choice is per tab. **Toggle Advanced Options** in the command palette flips it for the open tab.

## Updates {#sec:settings-updates}

ORION looks for an update only when you ask. It never checks on its own.

1. In **Settings > All settings**, under **Updates**, set **Update source**: **None** (the default), **Local folder** (a folder or network share) or **URL**.
2. Set **Update location** to the folder, or to the `http://` address of the update feed. `https://` addresses are not supported.
3. Leave **Update channel** at **Stable**, or choose **Preview** to be offered preview releases as well.
4. Click **Save**, then open **Help > About ORION** and click **Check for Updates**.

**Expected result.** A newer release signed with ORION's key is offered with its release notes. **Not now** (the default, or Escape) changes nothing. **Install update** installs it; close and reopen ORION to use it. If a solver run is active, the dialog warns you; installing does not stop the run.

With **None**, and with a local folder, ORION makes no network request. With a URL, one check is one request that carries only the address: no version, project data or personal data. The package is downloaded after you choose **Install update**. **Network access** (@sec:settings-all) also applies to it.

A local folder holds an unzipped update package (`manifest.json`, `manifest.sig` and the files), or one subfolder per release. For a URL, write the feed with `orion-release feed <feed.json> <package-folder>...` and serve the feed beside those folders.

## Crash reports {#sec:settings-crash}

If ORION crashes, it writes a report (the error, the recent log lines and the application state, which names your projects and folders) to `%APPDATA%\ORION\crash-pending\` on your computer. At the next start it asks: **Save report…** copies it to a file you choose, **Delete report** removes it, **Ask me later** (the default) keeps it. ORION never sends it. A crash inside a graphics driver or other native code may leave no report.

## About

**Help > About ORION**, or the version button `ORION v0.1.0` on the workflow bar, opens the **About ORION** dialog. It shows `ORION v0.1.0`, the current theme, the OpenFOAM notice, the OpenCASCADE notice and a collapsible list of the open-source libraries ORION contains, with their licences. The OpenFOAM notice states that OpenFOAM is licensed under GPL-3.0-or-later, that it runs as a separate program and is not linked into ORION, that ORION is not approved or endorsed by OpenCFD Ltd or the OpenFOAM Foundation, and that OpenFOAM is a registered trademark of OpenCFD Ltd. The OpenCASCADE notice states that STEP import uses OpenCASCADE, licensed under the LGPL 2.1. Click **Close** or press Escape.

![The About dialog.](img/screens/about-dark.png){#fig:about width=60%}

## What is stored where {#sec:settings-stored}

All files are in `%APPDATA%\ORION\`.

| Item | Stored in |
|---|---|
| Theme, default unit, autosave interval, notification sound | `app-state.json`, key `general` |
| OpenFOAM choice and added installations | `app-state.json`, key `openfoam` |
| Window position, size, maximised state | `app-state.json`, key `window` |
| Dock layout of the Geometry tab and your named layouts | `app-state.json`, keys `layout` and `named_layouts` |
| Collapsed groups of the Model Tree | `app-state.json`, key `collapsed_tree_groups` |
| Last tab shown | `app-state.json`, key `active_tab` |
| Compact toolbar | `app-state.json`, key `compact_toolbar` |
| Whether the first-start tour has been seen | `app-state.json`, key `tour_done` |
| Recent projects | `app-state.json`, key `recent_projects` |
| Last project | `app-state.json`, keys `last_project_dir` and `last_project_name` |
| Hidden residual curves and monitor layouts | `app-state.json`, keys `hidden_residuals` and `monitor_layouts` |
| Edits that could not be written to a project's history | `app-state.json`, key `unrecorded_history` |
| The settings of **Settings > All settings** | `settings.txt` |
| Interface colours | `theme.txt` |
| Keyboard shortcuts | `shortcuts.txt` |
| The application log | `logs\orion.log`, rotated, at most 100 MB in all |
| A crash report you have not answered | `crash-pending\crash-report.txt` |

: Application state. {#tbl:app-state}

`app-state.json` has a backup copy `app-state.json.bak` (Chapter 53). To start from defaults, close the application and rename `app-state.json` and `app-state.json.bak`. The next start uses defaults. If the folder `%APPDATA%\StokesFOAM` of an earlier build exists and no `app-state.json` does, its state is read once.

::: warning
Renaming the state file also forgets the OpenFOAM choice and the last project. The projects themselves are not touched. `settings.txt`, `theme.txt` and `shortcuts.txt` are separate files and keep your choices.
:::
