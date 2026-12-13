# ORION — Screen Inventory

**Document Version:** 1.0
**Date:** 2026-11-13
**Companion:** `concept-of-operations.md` v1.1

---

## App Shell

**Chosen shell: Site header, with the header's inline nav acting as the workflow bar.**
CLAUDE.md's UX Baseline **Navigation** line requires "a primary navigation (workflow bar,
UIX-02) whose current state is marked" — a horizontal workflow bar, not a sidebar — so the
site-header shell is used even though it carries 6 destinations (Geometry, Mesh, Case Setup,
Run & Monitor, Post-Processing, History & Trust). This is a native Rust desktop app, not a
shadcn/web app; the "4+ destinations → sidebar" guidance is a web-UI default, overridden here by
the project's own explicit workflow-bar requirement.

The account/sign-out control the template's site header assumes has no analog here (no
accounts, no sign-in) — it is replaced by the project name/version indicator, which doubles as
the entry point to Help > About.

Overlays follow `WIREFRAME_TEMPLATE.md`: `Dialog` for focused forms (New Project, case-setup
fields, mesh-convergence study setup), `Sheet` for the collapsed workflow bar below the layout
floor, `AlertDialog` for destructive confirmations (mesh-solve override, change suppression,
delete run).

---

## Screens

| Screen ID | Name | Wireframe | Purpose | Entry points | Primary actions | Data shown | States | Serves |
|---|---|---|---|---|---|---|---|---|
| S-01 | Geometry Workspace | wireframes/S-01-geometry-workspace.html | Import, repair, and prepare geometry: patches, domain, refinement shapes | App launch / Workflow bar "Geometry" tab; "New Project" (Dialog) | "New Project" button (Dialog); "Import Geometry…" button; "Repair" button; face/box pick in viewport; "Recover" button (crash-relaunch AlertDialog) | Project name/units, imported geometry tree, watertight-check result, named patches list, domain/refinement parameters | loading, empty, error, populated | S1.1, S1.2, S1.3, S1.4, S1.5, S2.3, S2.4, S2.5, S2.6 |
| S-02 | Mesh Workspace | wireframes/S-02-mesh-workspace.html | Generate a mesh with blockMesh/snappyHexMesh and pass the automated quality gate before solving | Workflow bar "Mesh" tab | "Mesh" button; "View Check" button; failed-check list click (highlights cells); "Override…" button (AlertDialog); "Base cell size" field; per-patch "Min level" / "Max level" fields; "Add Zone" button (Box, Sphere, Cylinder, Closed surface) with a "Level" field per zone | Mesh progress, per-check pass/fail with values, failing-cell highlight count, achieved background cell size per axis, Refinement Zones list | loading, empty, error, populated | S1.6, S1.7, S3.1, S3.2, S3.3, S3.4, S3.5 |
| S-03 | Case Setup Wizard | wireframes/S-03-case-setup-wizard.html | Configure the solver family, boundary/initial conditions, and numerics through a validated wizard, not a raw file edit | Workflow bar "Case Setup" tab (enabled once S-02 passes) | "Next" / "Back" buttons; "Solve" button; field inputs per step | Solver-family selection, boundary-condition fields, turbulence/scheme settings, inline validation errors | loading, empty, error, populated | S1.8, S2.1 |
| S-04 | Run & Monitoring | wireframes/S-04-run-monitoring.html | Start, watch, and control a solver run as a process independent of the GUI; review past and headless runs | Workflow bar "Run & Monitor" tab; "Solve" button on S-03 | "Run" button; "Stop" button; core-count select; Run History table row click | Live residual plot, run status, Run History table (incl. headless runs) | loading, empty, error, populated | S1.9, S1.10, S6.5 |
| S-05 | Post-Processing | wireframes/S-05-post-processing.html | Inspect a finished run's fields and export a short report | Workflow bar "Post-Processing" tab; auto-opens when a run converges | "Add Cut Plane" button; point-pick in viewport; "Export Report…" button | Field value readout at a point, cut-plane view, report preview | loading, empty, error, populated | S1.11, S1.12 |
| S-06 | History & Trust | wireframes/S-06-history-trust.html | Audit and roll back the change history, run a mesh-convergence/GCI study, and view a run's credibility record | Workflow bar "History & Trust" tab | "Suppress this change" button (per row); "New Convergence Study…" button; "View Credibility Record" button; "Attach to Report" button | Change-history table (old/new value, timestamp), dependency-conflict notice, GCI study results, credibility-record checklist | loading, empty, error, populated | S4.1, S4.2, S4.3, S4.4, S4.5, S4.6, S5.1, S5.2, S5.3, S5.4, S5.5 |
| S-07 | Settings > OpenFOAM | — (no wireframe yet) | Choose the WSL2 distribution and the OpenFOAM installation (OpenFOAM v2406 or OpenFOAM 11) that meshing, runs, convergence studies and headless runs use | File > Settings…; "Open Settings" action on any error that names Settings > OpenFOAM | Installation choice (radio per installation); "Browse…" button (native folder dialog); "Refresh" button; "Save" button | WSL2 distributions, each with its detected OpenFOAM installations (version and Linux path), the chosen installation | loading, empty, error, populated | S1.6, S1.9, S6.1 |
| S-08 | Settings > General | — (no wireframe yet) | Choose the theme (Dark, Light, or Follow system), the default length unit for new projects, and the autosave interval (BAS-12, UIX-23) | "General" page beside "OpenFOAM" in Settings (File > Settings…) | Theme choice (Dark / Light / Follow system); "Default unit for new projects" (mm / m / in); "Autosave interval (seconds)" field (1 to 60, REL-01 and the 60-second loss limit); "Save" button | The current theme, default unit, and autosave interval | n/a — not data-bearing | BAS-12 (no ConOps step) |
| S-APP | Application menu | — | Standard Windows application menu bar | Always visible | File, Edit, View, Help menus, each with standard roles and Windows accelerators; Help > About | — | n/a — not data-bearing | (all scenarios) |
| S-WIN | Window | — | Main window chrome: size, position, docking layout, title | App launch / relaunch | Window resize, dock-panel drag | Remembered size/position/maximized state, docking layout, title with unsaved marker | n/a — not data-bearing | (all scenarios) |

## States

### S-01 Geometry Workspace
- **loading:** "Importing geometry…" progress indicator
- **empty:** "No geometry imported yet." / "Import Geometry…" button
- **error:** "Could not import this file: unsupported format. Choose an STL or STEP file." / "Retry" button
- **populated:** Geometry tree, 3D viewport with the imported mesh, patch list, watertight-check and repair status; a crash-relaunch shows the "Recover Project?" AlertDialog over this screen

### S-02 Mesh Workspace
- **loading:** "Generating mesh…" progress indicator, cancel control (shown once the operation exceeds 10 s)
- **empty:** "No mesh generated yet." / "Mesh" button
- **error:** "Mesh generation failed: snappyHexMesh exited with an error. See the log for the failing stage." / "View log" button
- **populated:** Per-check pass/fail list; on failure, "Solve" is disabled, failing cells are highlighted in the viewport, and "Override…" is available (opens the AlertDialog requiring a one-line justification)

### S-03 Case Setup Wizard
- **loading:** n/a (local, synchronous form — skip to populated)
- **empty:** "Choose a solver family to begin." / solver-family selector
- **error:** Inline field errors — "Inlet velocity is required. Enter a value in m/s." next to the field; focus moves to it
- **populated:** Current wizard step with validated fields; "Solve" enabled once all required fields on all steps pass

### S-04 Run & Monitoring
- **loading:** "Starting solver…" indicator
- **empty:** "No run started yet." / "Run" button
- **error:** "The solver process stopped unexpectedly: WSL2 distribution became unreachable. Open Settings > OpenFOAM to check the distribution." / "Retry" button
- **populated:** Live residual plot and run status while running; Run History table (interactive and headless runs alike) once any run exists

### S-05 Post-Processing
- **loading:** "Loading fields…" progress indicator
- **empty:** "No converged run to inspect yet." / link back to S-04
- **error:** "Could not read the result fields: the time directory is incomplete. Wait for the run to finish writing, then retry." / "Retry" button
- **populated:** Cut-plane view, picked-point field value, report preview with "Export Report…"

### S-06 History & Trust
- **loading:** "Loading change history…" progress indicator
- **empty:** "No changes recorded yet for this case." / informational text only
- **error:** "Could not load the change history: the history log could not be read. Open the project folder to check for a lock file." / "Retry" button
- **populated:** Change-history table with "Suppress this change" per row (dependency conflicts shown inline before confirming); GCI study setup/results; credibility-record checklist with any missing item marked "Not Done"

### S-07 Settings > OpenFOAM
- **loading:** "Looking for WSL2 distributions and OpenFOAM installations…" progress indicator
- **empty:** "No WSL2 distribution was found. Install a WSL2 distribution such as Ubuntu and OpenFOAM in it, then choose Refresh." — or, per distribution, "No OpenFOAM installation was found in WSL2 distribution 'Ubuntu'. Install OpenFOAM v2406 or OpenFOAM 11 in it, then choose Refresh." / "Refresh" button
- **error:** "The chosen OpenFOAM installation 'Ubuntu:11' at /opt/openfoam11 is missing. Choose another installation." (the saved choice no longer exists; nothing is chosen in its place) — or, after "Browse…", "That folder is not an OpenFOAM installation: it has no etc/bashrc. Choose the folder that contains etc/bashrc." / "That folder is not inside a WSL2 distribution. Choose a folder under \\wsl.localhost\<distribution>\." / installation choice and "Browse…" button
- **populated:** Each WSL2 distribution with its OpenFOAM installations (version and Linux path), the chosen one marked; "Browse…", "Refresh" and "Save" buttons

### S-08 Settings > General
- Not data-bearing: one form with the three settings and "Save"; an invalid autosave interval is named next to its field (UX Baseline Forms).

## Flows

### Scenario 1: First Solve
```mermaid
flowchart LR
  S01["S-01 Geometry Workspace"] -->|"Click New Project button (Dialog)"| S01
  S01 -->|"Click Import Geometry… button"| S01
  S01 -->|"Import fails — error state"| S01err["S-01 error state"]
  S01err -->|"Click Retry button"| S01
  S01 -->|"Click Repair button, name patches, set domain"| S01
  S01 -->|"Click workflow-bar Mesh tab"| S02["S-02 Mesh Workspace"]
  S02 -->|"Click Mesh button"| S02
  S02 -->|"Mesh check passes"| S03["S-03 Case Setup Wizard"]
  S03 -->|"Invalid field — error state"| S03err["S-03 error state"]
  S03err -->|"Correct field, Next"| S03
  S03 -->|"Click Solve button"| S04["S-04 Run & Monitoring"]
  S04 -->|"Residuals converge"| S05["S-05 Post-Processing"]
  S05 -->|"Click Export Report… button"| S05done["S-05 populated — report exported"]
```

### Scenario 2: Recovering From a Crash
```mermaid
flowchart LR
  Launch(["App relaunch after crash"]) -->|"Autosave found"| S01["S-01 Geometry Workspace — Recover AlertDialog"]
  S01 -->|"Click Recover button"| S01ok["S-01 populated — reconnected, history intact"]
  S01 -->|"Recovery fails — error state"| S01err["S-01 error state"]
```

### Scenario 3: Mesh Quality Gate
```mermaid
flowchart LR
  S02["S-02 Mesh Workspace"] -->|"Click Mesh button"| S02
  S02 -->|"Quality gate fails"| S02blocked["S-02 populated — Solve disabled, failing cells highlighted"]
  S02blocked -->|"Click a failed check — cells highlighted"| S02blocked
  S02blocked -->|"Refine mesh near feature, re-check"| S02
  S02blocked -->|"Click Override… button (AlertDialog)"| S02override["S-02 populated — override recorded"]
  S02override -->|"Confirm with justification"| S03["S-03 Case Setup Wizard"]
```

### Scenario 4: Trusting the Result
```mermaid
flowchart LR
  S06["S-06 History & Trust"] -->|"Click New Convergence Study… button"| S06
  S06 -->|"3 meshes queued and solved"| S06gci["S-06 populated — GCI result shown"]
  S06gci -->|"Study run fails — error state"| S06err["S-06 error state"]
  S06gci -->|"Click View Credibility Record button"| S06cred["S-06 populated — credibility checklist"]
  S06cred -->|"Click Attach to Report button"| S05["S-05 Post-Processing — report updated"]
```

### Scenario 5: Undoing a Mistake
```mermaid
flowchart LR
  S06["S-06 History & Trust"] -->|"Click Suppress this change button on row #37"| S06
  S06 -->|"No dependency conflict"| S06ok["S-06 populated — case rebuilt, diff shown"]
  S06 -->|"Dependent change found"| S06conflict["S-06 populated — dependency notice"]
  S06conflict -->|"Resolve and confirm"| S06ok
```

### Scenario 6: Headless Overnight Run
```mermaid
flowchart LR
  CLI(["Terminal: orion run-script sweep.toml --headless"]) -->|"20 cases run unattended, no screen"| CLIdone(["Process exits 0"])
  CLIdone -->|"Open project in GUI next morning"| S04["S-04 Run & Monitoring — Run History"]
```
