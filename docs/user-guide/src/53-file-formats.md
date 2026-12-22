---
title: "File formats"
---

# File formats {#sec:formats}

This chapter documents every file ORION reads or writes. Field names come from the 0.1.0 source (`crates/`). JSON is UTF-8. Files that matter for recovery are written atomically: the program writes a temporary file, flushes it to disk, then renames it over the target, so a crash leaves the old or the new file whole.

::: note
The formats are internal. They can change between versions. Do not edit them by hand while the program has the project open.
:::

## Where files live

| Location | Content |
|---|---|
| `%APPDATA%\ORION\` | `app-state.json` and its backup, the plain-text `settings.txt`, `theme.txt` and `shortcuts.txt`, and `logs\orion.log`. |
| The project folder (default: your Documents folder) | One set of files per project, all starting with the project name (@tbl:projects-files). |
| `<project>.case\` beside the project file | The OpenFOAM case, logs and the unconfirmed-process marker. |
| `%TEMP%\orion-case-<process id>\` | The same case before the project is first saved. |
| `convergence-study-<id>\` beside the case | Case copies of a convergence study. |
| `%TEMP%\orion-single-instance.port` | Used so a second launch can find the running window (a loopback port only). |

: File locations. {#tbl:file-locations}

## Application state: app-state.json

`%APPDATA%\ORION\app-state.json` holds the window, the OpenFOAM choice and the settings. Each save writes `app-state.json.bak` first and then the main file, so both are whole. If the main file is unreadable the backup is read. The `--app-data <DIR>` option moves the folder (GUI only).

| Key | Content |
|---|---|
| `window` | `normal` (left, top, right, bottom in physical pixels), `maximized`, `dpi` (96 = 100 %; 0 = unknown). |
| `active_tab` | Index of the workflow tab that was open. |
| `last_project_dir`, `last_project_name` | The project open at last exit, reopened at the next start or offered for recovery. |
| `openfoam` | `chosen` (the installation) and `added` (the installations added with **Browse…**). An installation has `distribution`, `path` (a Linux path to the folder that contains `etc/bashrc`) and `version`. |
| `layout` | The dock layout as the docking library saves it. |
| `general` | `theme` (`Dark`, `Light`, `FollowSystem`), `default_unit` (`Millimeters`, `Centimeters`, `Meters`, `Inches`, `Feet`), `autosave_seconds` (1 to 60, default 60), `notification_sound`. |
| `recent_projects` | Up to 10 recently opened projects. |
| `named_layouts`, `collapsed_tree_groups`, `compact_toolbar` | Your saved Geometry layouts, the collapsed Model Tree groups and the toolbar choice. |
| `hidden_residuals`, `monitor_layouts` | Which residual curves are hidden and the Run & Monitor layouts. |
| `tour_done` | `true` once the first-start tour has been seen. |
| `unrecorded_history` | Edits that were saved in a project but not yet in its history file: `project_dir`, `project_name`, `edits`, `total_edits`, `earlier_session`. |

: Keys of app-state.json. {#tbl:app-state-keys}

*Source: `PersistedState` in `crates/app/src/gui.rs` and `GeneralSettings` in `crates/app/src/screens/general_settings.rs`.*

## Project file: <name>.orion.json

When you create a project the file holds only `name` and `units`. After that, each save overwrites it with a stamped document:

```json
{ "saved_at_unix_ns": 1700000000000000000,
  "state": { "project": {...}, "geometry": {...}, "mesh": {...},
             "case_setup": {...}, "run": {...}, "history_files": {...} } }
```

`saved_at_unix_ns` is strictly increasing per writer. Recovery orders candidates by it, not by file time. A file written before stamps existed (a bare state) is still read; its time is then the file modification time.

| Section | Fields |
|---|---|
| `project` | `name`, `units` (`Millimeters`, `Centimeters`, `Meters`, `Inches`, `Feet`). |
| `geometry` | `imported_mesh` (vertices and triangles), `imported_file_name`, `watertight_loop_count`, `repair_report`, `wrap_report` (with its unit), `patches`, `domain`, `refinement_boxes`, `material_point` (three numbers). |
| `mesh` | `last_outcome` (the last mesh run), `override_recorded`, `mesh_settings`, `material_point`, `num_cores`, `disk_stamp`. |
| `case_setup` | `wizard` (all Case Setup values), `step_index`, `solved`, `chord_m`, `written_stamp`. |
| `run` | `num_cores`. |
| `history_files` | `change_history` and `run_history` file names. |
| `parameters`, `study_matrix` | The study parameters and the study matrix (Case Setup, Study). Absent in older files. |

: Sections of the project state. {#tbl:project-sections}

A loaded project is validated before use. For example, `num_cores` must be from 1 to 256 or absent, mesh indices must be in range and coordinates must be finite. An invalid file is refused with `Could not open project '<name>': the file is invalid — <problem>.`

`disk_stamp` and `written_stamp` identify the mesh files and Case Setup files on disk. Undo and redo compare them to the disk before restoring a state.

## Recovery copies

`recovery/<name>.recovery-a.json` and `recovery/<name>.recovery-b.json` hold the same stamped document as the project file. The autosave writes them alternately, and never writes the project file itself. Recovery reads the three files (and any copy a legacy build left beside the project) and applies the newest readable one. A checksum, `sha256`, in each file detects damage.

## Lock file: <name>.orion.json.lock

An exclusive operating-system lock is held on the file while the project is open. The file contains the process id of the holder. A clean exit removes the file. A file nobody holds is a stale lock.

## Change history: <name>.history.jsonl

One JSON object per line, appended in order. Entries are never rewritten. The row number shown in History & Trust is the 1-based line number.

| Field | Meaning |
|---|---|
| `timestamp` | UTC time. |
| `kind` | The entry kind (@tbl:hist-kinds). |
| `description` | Human-readable summary. |
| `justification` | Reason, for example for a gate override. |
| `field` | The field edited, such as `Inlet velocity (m/s)`, `Patch role (inlet)`, `Turbulence model`. |
| `old_value`, `new_value` | Text of the values. |
| `patch_created` | Set when the edit gives a patch its role. |
| `patch_referenced` | Set when the edit's validity depends on a patch that an earlier entry created. |
| `suppresses` | On a `suppression` entry: ordinal of the change it suppresses. |
| `resolves` | On a `dependency_resolution` entry: ordinal of the dependent change whose reference it clears. |
| `restores` | On a `restoration` entry: ordinal of the change it brings back. |
| `snapshot` | Id of the snapshot of the case right after the change. Absent on older entries. |
| `before_snapshot` | On a `rollback` entry: the snapshot just before the rollback. |
| `category` | On a `project_edit`: `geometry`, `patch`, `domain`, `refinement_box`, `material_point`, `mesh_setting` or `core_count`. |
| `touches` | Dotted names of the parts of the case the edit wrote, for example `domain.upstream_chords`. Never file paths. |
| `rolls_back_to` | On a `rollback` entry: ordinal the case went back to. |
| `undoes_rollback` | On a `rollback_undo` entry: ordinal of the rollback it undoes. |

: History entry fields. {#tbl:hist-fields}

Optional fields are omitted when empty (`snapshot`, `before_snapshot`, `category`, `touches`, `rolls_back_to`, `undoes_rollback`) or read as absent.

| `kind` | Written when | Suppressible in S-06 |
|---|---|---|
| `field_edit` | A Case Setup field changes. | Yes, when it has a `field` and a `new_value` |
| `case_setup` | Legacy entry of older projects. | No |
| `project_edit` | A project edit; `category` names the part. | Yes, when it has a `category` and a `snapshot` |
| `mesh_quality_override` | The mesh gate is overridden. | No |
| `recovery_note` | A recovery action. | No |
| `suppression`, `dependency_resolution`, `restoration` | The matching S-06 action. | No |
| `rollback`, `rollback_undo` | **Roll back to here** and **Undo rollback** on S-06. | No |

: Entry kinds. {#tbl:hist-kinds}

A hypothetical line (wrapped here for reading; the file holds one line per entry):

```json
{"timestamp":"2026-12-01T10:15:00Z","kind":"field_edit",
 "description":"Inlet velocity (m/s): 20 -> 30","field":"Inlet velocity (m/s)",
 "old_value":"20","new_value":"30","patch_referenced":"inlet"}
```

### The history-behind marker

`<name>.history-behind.json` exists when the history lacks edits that the project holds, for example because the history file was not writable. It lists the missing edits so they can be added later. The screen offers **Hide for now** and **Discard the record…**.

## Run history: <name>.runs.json

`{ "records": [ ... ] }`. Each record:

| Field | Meaning |
|---|---|
| `id` | `run-<n>-<pid>`. |
| `started_at` | RFC 3339 time. |
| `status` | `Running`, `Converged`, `Finished`, `Failed` or `Stopped`. Screen text for `Finished` is `Finished (not converged)`. |
| `source` | `Interactive`, or `{"Headless": "<script name>"}`. |
| `log_path` | Where the full solver log was written; empty while running. |
| `locked` | `true` makes the run refuse Re-run and Delete. Default false. |
| `case_dir` | The case the run solved. The log is only opened from inside this folder. |
| `final_iteration` | The iteration the run ended at. |

: Run record fields. {#tbl:run-fields}

The GUI and a headless sweep that name the same project share this file.

## Convergence studies: <name>.convergence.json

`{ "studies": [ ... ] }`. Each study has `id`, `base_case`, `ratio`, `quantities`, `tolerance_percent`, `dimension` (2 or 3), `cases`, `results`, `failure` and `run_id`. A case has `name`, `dir`, `status` (`Queued`, `Meshing`, `Solving`, `Done`, `Failed(<reason>)`), `cell_count` and `final_values` (`cd`, `cl`, `cm`). Cases are ordered coarse to fine. A result has `quantity`, `gci`, `verdict` and `asymptotic`. `run_id` ties the study to the run it covers.

## Credibility bases: <name>.credibility.json

`{ "runs": { "<run-id>": { "code_verification": "<reference key or null>", "validation": "<text or null>" } } }`. The credibility record itself is computed from this file, the studies and the run history.

## Snapshot store: <name>.snapshots/

Written after every recorded change; used by roll-back and by the suppression of project edits.

```text
<name>.snapshots/
  objects/<sha256>        content-addressed blobs; the name is the SHA-256 of the bytes
  entries/<n>.json        the case after change n (large parts refer to objects)
  deltas/<n>.json         the typed change that entry n made, for replay
```

Every write is atomic. A read of an object verifies the hash.

### Rollback journal: <name>.rollback-journal.json

Written before an all-or-nothing roll-back or suppression and removed last. It holds `prior_project_object` (the object with the project file's earlier bytes), `history_lines` (the history length before) and `entries_before` (the highest snapshot entry before). If it exists at open, the program restores all three. The five steps are: journal written, snapshot entry and delta written, history entry appended, project file replaced, journal removed.

## Undo

Undo and redo hold in-memory snapshots of the whole project state. They write no file.

## The OpenFOAM case tree

The case in `<project>.case` is a normal OpenFOAM case.

| Path | Written by | Notes |
|---|---|---|
| `constant/triSurface/geometry.stl` | Mesh | The imported surface. |
| `constant/triSurface/zone<i>.stl` | Mesh | Closed-surface refinement zones. |
| `system/blockMeshDict` | Mesh | Background mesh. |
| `system/snappyHexMeshDict` | Mesh | Surface refinement and layers. |
| `system/decomposeParDict` | Mesh | Written for the chosen core count. |
| `constant/polyMesh/` | OpenFOAM | `points`, `faces`, `owner`, `neighbour`, `boundary`, `cellLevel` and others. |
| `system/controlDict` | Mesh, Case Setup | `startFrom latestTime`, `endTime`, `deltaT`, `writeInterval`; force function objects. |
| `system/fvSchemes`, `system/fvSolution` | Case Setup | Schemes and solvers (Chapter 22). |
| `constant/transportProperties`, `constant/physicalProperties` | Case Setup | Kinematic viscosity (v2406 / OpenFOAM 11 names). |
| `constant/turbulenceProperties`, `constant/momentumTransport` | Case Setup | Turbulence model. |
| `0/U`, `0/p`, `0/k`, `0/nut`, `0/epsilon` or `0/omega` | Case Setup | Initial and boundary conditions. |
| `<time>/...` | OpenFOAM | Results, including reconstructed times. |
| `postProcessing/<name>/<time>/` | OpenFOAM | Force output (`forces.dat` on OpenFOAM 11; `force.dat` and related files on v2406). |
| `mesh-run.log` | Mesh | Output of the five mesh stages. |
| `<run-id>.log` | Run | Full solver log. |
| `.orion-unconfirmed-process` | Run, Mesh | Marker (@sec:marker). |

: The case tree. {#tbl:case-tree}

### The unconfirmed-process marker {#sec:marker}

When a stopped mesher or solver cannot be confirmed ended, the program writes `.orion-unconfirmed-process` in the case folder with the text `a stopped process could not be confirmed ended`. While it exists nothing may start in, copy or mesh the case. Run `wsl --shutdown` in a terminal, then click **Solver is gone** on Run & Monitor or Mesh, or delete the file.

## Headless sweep files

The TOML script is documented in @sec:headless. A sweep writes, for each combination, `<sweep-stem>-variants/case-NNNN/` as a copy of the base case with `sweep_params.json` (the combination as JSON), `mesh.log` and `run.log`. Valid parameters are `end_time` (`endTime`), `delta_t` (`deltaT`), `write_interval`, `kinematic_viscosity` (set in `transportProperties` or `physicalProperties`, whichever the base case has), `alpha_deg`, `beta_deg` and `inlet_speed`. Values must be numbers, positive except the two angles, which must be below 90 degrees in size.

## Other files ORION writes

| File | Written by |
|---|---|
| `<name>.marking.json`, `<name>.validation.json` | The handling marking and the validation records of the project. |
| `<name>.versions/` | Earlier versions of the project: the last 10 autosaves and the last 5 saves. |
| `<name>.study/` | Study results. |
| `settings.txt`, `shortcuts.txt`, `theme.txt` | One `Name = value` or `token = #RRGGBB` per line; `#` starts a comment (Chapter 27). |
| `<stem>.design-point.json` | A design point saved beside an STL (`orion-design-point/1`). |
| `branch_case.json`, `study_case.json` | Which settings a branched or study case changed. |
| Case setup export (TOML) | **ORION case setup (TOML)**, from the Case Setup export and import. |
| `.vtu` and `VTK/case_0.vtm` | VTK exports (Chapter 29). |
| CSV files | Cell values, lines and study results. |
| Evidence package | A folder with `manifest.json`, `README.txt` and one SHA-256 per file. |
| `MARKING.txt` | The handling marking, in exported packages. |
| Validation and verification report | Markdown. |
| Export case | `system`, `constant`, `0`, `Allrun`, `README.txt` (Chapter 26). |

: Other files. {#tbl:other-files}

## Report file

A report is a PDF or a plain text file, chosen in the file dialog (**PDF report** or **Text report**). The text version, `<project>-report.txt`, is plain text: the case line (case name, solver, cell count), the run line, the final time, the cut plane, the field summary, the point readout and, when attached, the credibility record (`Credibility record — run <run-id>` and one line per item).
