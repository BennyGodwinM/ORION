---
title: "Projects, files and headless runs"
---

# Projects, files and headless runs {#sec:projects}

A ORION project is a set of files that share one name and live in one folder, normally in your Documents folder. This chapter lists the files, explains recovery and locks, and documents the command line.

## Project files

For a project named `wing`, the project folder holds the files in @tbl:projects-files. Every file name starts with the project name.

| File | Purpose |
|---|---|
| `wing.orion.json` | The project file. Created with the project and overwritten by each save (Ctrl+S) with the full project state. |
| `wing.orion.json.lock` | The lock. Present while the project is open. |
| `recovery/wing.recovery-a.json`, `recovery/wing.recovery-b.json` | Two autosave copies, written alternately. Autosave never writes the project file. |
| `wing.history.jsonl` | The change history, one JSON object per line (Chapter 53). |
| `wing.history-behind.json` | A marker, present only when the history lacks edits the project holds. |
| `wing.runs.json` | The Run History table of Run & Monitor. |
| `wing.convergence.json` | Mesh-convergence study results. |
| `wing.credibility.json` | The credibility bases chosen per run. |
| `wing.marking.json`, `wing.validation.json` | The handling marking and the validation records of the project. |
| `wing.snapshots/` | A snapshot of the case after each recorded change, for roll-back and suppression (Chapter 53). |
| `wing.versions/` | Earlier versions: the last 10 autosaves and the last 5 saves, listed in the **Earlier versions** panel. |
| `wing.study/` | The results of parameter studies. |
| `wing.rollback-journal.json` | Present only during a roll-back or suppression that has not finished. |
| `wing.case/` | The OpenFOAM case (see below). |

: Files of a project. {#tbl:projects-files}

The exact contents of each file are in Chapter 53.

A project created by an earlier build with the name `wing.stokesfoam.json` is renamed to `wing.orion.json` (with its lock file) the first time you open it. Nothing else changes.

### The OpenFOAM case folder

The OpenFOAM case sits beside the project file, in `wing.case`. Meshing, Case Setup and runs use it, so each project keeps its own mesh, setup and results, and a zip of the project folder carries the case with it. The mesh log is `mesh-run.log` and each run writes `<run-id>.log` (for example `run-3-4120.log`). Convergence studies write `convergence-study-<id>` folders beside it.

Before any project is saved, ORION works in a temporary case, `%TEMP%\orion-case-<process id>`, one per window. It is moved into place when you first save. **File > Save As…** copies the case with the project and shows a progress dialog.

::: note
**File > Export Case…** writes a clean copy of the case for use outside ORION: `system`, `constant`, `0`, an `Allrun` script and a `README.txt`. Absolute paths in it are replaced by `$FOAM_CASE`, so the copy runs from any folder.
:::

## Creating, opening and closing

### Procedure: create a project

1. On the Geometry screen, click **New Project**.
2. In the dialog, enter a **Project name** and choose **Units** (mm, cm, m, in or ft; the default comes from Settings > General).
3. Click **Create**.

**Expected result.** The project file `<name>.orion.json` is written to your Documents folder, with `<name>.case` beside it. The dialog does not ask for a folder; use **File > Save As…** to move the project.

A name may not contain `\ / : * ? " < > |` and may not end with a period. An empty name gives `Enter a project name.` A name already used in the folder is refused and the existing file is left untouched. If files of an earlier project of that name remain, Create stops, lists them, and the button **Clear leftovers…** removes them. A lock held by a live window is never removed.

### Procedure: open a project

1. Choose **File > Open Project…** (Ctrl+O).
2. Pick a `.orion.json` file (a `.stokesfoam.json` file from an earlier build also opens).

The **Geometry** screen also lists your recent projects (up to 10). Click a name to open it. A project whose file has gone is marked `(missing)` and can be removed from the list.

**Expected result.** The project loads and the window shows it. A file that is not a project gives `Could not open this file: it is not a ORION project file.` An invalid project gives `Could not open project '<name>': the file is invalid — <problem>.` An unreadable one gives `Could not open project '<name>': its project file could not be read (<detail>).`

**File > Save** (Ctrl+S) writes the project. Edits stay unsaved until you do, the title bar shows a leading `*` and the status bar says `Autosave: unsaved changes, copy every 60 s`. Closing the window with unsaved changes asks `Save changes?`. **File > Close** closes the window and **File > Quit** exits. On the next start the app reopens the last project.

## Locks and single instances

While a project is open, the app holds an operating-system lock on `<name>.orion.json.lock`. The lock is released when the process ends, however it ends. A lock file that nobody holds is therefore a sign that the last session did not exit cleanly.

| Situation | What you see |
|---|---|
| Another window has the project | `Could not open project '<name>': it is open in another ORION window …` / `Close it in that window, or open a different project. Nothing was …` |
| Opened while another window holds it | `This project is open in another ORION window: <detail>. Changes made in both windows would overwrite each other.` / `Close the project in one of the windows.` |
| The lock file cannot be written | `Crash protection is off for this project: its lock file could not be written (<detail>).` / `Check the project folder is writable, then reopen the project.` |

: Lock messages. {#tbl:projects-locks}

A second launch of the application focuses the existing window instead of opening a second one.

## Recovery

While the project has unsaved changes, the app writes a recovery copy every autosave interval (60 seconds by default, Chapter 27). It alternates between two files in the project's `recovery` folder, so one is intact if a crash interrupts a write. If the last session ended without a clean exit, the next start shows the dialog **Recover Project?** (`An unclean shutdown was detected. Recovering restores the project to its state just before the crash.`) with the buttons **Recover**, **Discard** and **Compare**. **Compare** lists the settings that recovering would change and leaves the dialog open. Autosave stays paused until you answer.

| Choice | Result |
|---|---|
| **Recover** | The newest readable copy among the two recovery files and the project file is applied. A banner names what could not be recovered, and says `Review the recovered project and redo any changes made after that time.` |
| **Compare** | Lists what differs between the recovery copy and the saved project. Nothing changes. |
| **Discard** | The recovery copies are ignored and the stale lock is cleared. |

: Recovery. {#tbl:26-1-recovery}

If a project file fails its checksum, ORION sets it aside and offers **Open the newest backup**. If nothing can be read, the banner says `Nothing could be recovered.` (or `Nothing could be recovered: the newest save was rejected — <problem>.`) and offers **File > Open Project…** or a new project.

### History held back

The history and the project are saved together. If the history file cannot be written, the app shows `Project saves are held (change history unwritable)` and holds saves, so the two cannot drift apart. Fix the folder permissions or free disk space, or click **Save project anyway**. If the project holds edits the history lacks, `Change history is behind the saved project` appears, with **Hide for now**, **Show details** and **Discard the record…**. The second asks `Discard this record?` and confirms with **Discard the record**.

Switching projects while the history cannot be written asks `Save anyway and switch?` with the button **Save anyway and switch**.

## Export

**File > Export Report…** (Ctrl+E) writes a report from the Post-Processing screen (Chapter 24). In the file dialog choose **PDF report** or **Text report**; the default file name is `<project>-report` with the matching extension. If there is nothing to export you see a banner starting `Nothing to export yet…`.

## Headless and command-line runs {#sec:headless}

`orion` also runs without a window. Print usage with `orion --help` and the version with `orion --version` (`orion v0.1.0`). Standard output carries parseable results; progress and diagnostics go to standard error.

| Invocation | Meaning |
|---|---|
| `orion` | Start the window. |
| `orion --headless <SCRIPT>` | Run the sweep in `SCRIPT` without a window. |
| `orion run-script <FILE> [--headless] [--openfoam D:V]` | Same, with the script as a positional argument. |
| `--openfoam <D:V>` | Choose the installation, for example `Ubuntu:11` (`<distribution>:<version>`). Needs `--headless`. |
| `--app-data <DIR>` | GUI only: use `DIR` instead of `%APPDATA%\ORION`. |
| `orion <command> …` | One of the batch commands below. `orion <command> --help` lists its options. |

: Command-line options. {#tbl:cli-options}

The batch commands work on files and need no window. The ones you will use most:

| Command | What it does |
|---|---|
| `export-case` | Writes a portable copy of a case, as **File > Export Case…** does. |
| `branch-case --out <DIR> --set name=value` | Copies a case and changes named settings in the copy. |
| `compare [--out]` | Compares two runs field by field and writes a VTK file holding `<field>_diff`. |
| `export-polar --out <FILE>` | Writes a polar of lift, drag and moment from a set of runs. |
| `time-step-study`, `compare-study`, `merge-studies` | Time-step and study comparisons. |
| `import-evidence`, `version-description --out` | Evidence package and version description for the credibility record. |
| `average`, `spectrum`, `export-loads`, `export-alder` | Time averaging, spectra and load exports. |
| `check-references`, `shock-check`, `flow-balance`, `scalar-balance`, `study-derivatives` | Checks and derived quantities on results. |
| `o-grid`, `airfoil-grid`, `wedge-pipe`, `pipe-case`, `venturi-case`, `bend-case`, `droplet-case`, `ice-shape`, `pulse-case`, `porous-case`, `abl-case`, `heated-plate`, `gas-properties` | Case and mesh generators for standard configurations. |

: Batch commands. {#tbl:cli-commands}

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. |
| 1 | An operational failure, for example no OpenFOAM installation was found. |
| 2 | An invalid invocation or an invalid script. |

: Exit codes. {#tbl:exit-codes}

### Sweep script format

The script is TOML. Unknown keys are rejected. Relative paths resolve against the folder that holds the script.

```toml
project = "wing.orion.json"
base_case = "wing.case"
concurrency = 2
case_timeout_minutes = 120

[[combinations]]
end_time = 500
delta_t = 1
write_interval = 50
kinematic_viscosity = 1.5e-5

[[combinations]]
alpha_deg = 4
inlet_speed = 60
```

| Key | Required | Meaning |
|---|---|---|
| `project` | yes | The `.orion.json` project to record runs in. Its folder must exist. |
| `base_case` | yes | The case to copy for each combination. |
| `concurrency` | yes | Cases run at once; at least 1. |
| `case_timeout_minutes` | no | Time limit for the whole case, meshing included. |
| `cores_per_case` | no | Cores for each case, from 1 to 1024. |
| `memory_cap_gb` | no | Memory cap for each case. |
| `[[combinations]]` | yes | One table per case. |

: Sweep script keys. {#tbl:sweep-keys}

Each combination may set only these parameters: `end_time`, `delta_t`, `write_interval`, `kinematic_viscosity` (all greater than 0), `alpha_deg` and `beta_deg` (magnitude below 90) and `inlet_speed` (greater than 0). The last three turn the inflow and the force axes together.

If the base case has no mesh but has a `blockMeshDict`, each variant is meshed first (with snappyHexMesh if a `snappyHexMeshDict` exists). The mesh must pass checkMesh, or the case fails. Meshing replaces `constant/polyMesh` and any `processor` folders of the variant.

Variants are written to `<sweep-stem>-variants/case-NNNN/` with `sweep_params.json`, `mesh.log` and `run.log`. Each run is recorded in `<project>.runs.json` with a source of `Headless(<script>)`. Standard output has one line per case, `<case>: completed` or `<case>: failed`.

Press Ctrl+C once to stop gracefully. A second Ctrl+C quits at once. Chapter 37 walks through a complete sweep.

### Errors

| Message | Exit |
|---|---|
| `Error: unknown option '--bogus'.` and `Try 'orion --help' for usage.` | 2 |
| `Error: sweep file not found. Check the path and try again.` | 2 |
| `Error: sweep file is invalid: concurrency must be at least 1. Set concurrency to 1 or more and try again.` | 2 |
| `…combination 1 sets unknown parameter 'mach'. Use only <the seven parameter names>, then try again.` | 2 |
| `Error: missing required argument <FILE>.` | 2 |
| `Error: WSL is not installed on this computer, so no OpenFOAM installation can be found. Install WSL2 with OpenFOAM v2406 or OpenFOAM 11 in a distribution, then run again.` | 1 |

: Command-line errors. {#tbl:cli-errors}

::: note
Run from a Windows terminal, not from inside WSL. The application is a Windows program and starts OpenFOAM through WSL itself.
:::
