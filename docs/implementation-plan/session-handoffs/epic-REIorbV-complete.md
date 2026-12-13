# Epic REIorbV: Mesh Generation & Quality Gate — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic REIorbV` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 6 (undisclosed: 6, waived: 0, fixed at wrapup: 6, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-02-yyvFKQN | test asserted only the `Loading` flag; nothing rendered the progress indicator; the populated table came from an invented checkMesh line format | **no** | — | FIXED DURING WRAPUP — Loading renders "Generating mesh…", a spinner and the running stage; egui test clicks "Mesh" and sees progress then a table parsed from real checkMesh output | — |
| TOR-02-eWkXWt8 | no test of Cancel appearing at 10 s or of stopping a run already in progress; one shared cancel flag across runs | **no** | — | FIXED DURING WRAPUP — injectable clock; Cancel absent at 9.9 s, shown at 10 s, run thread exits within 3 s of the click; fresh cancel flag per run | — |
| TOR-02-8ZWRzWX | stub backend could not fail snappyHexMesh specifically, so the test drove a blockMesh failure; start failures lost their cause; Error state was a dead end | **no** | — | FIXED DURING WRAPUP — per-program exit codes/output in `StubBackend`; snappyHexMesh failure shows the exact Then text and "View log" opens at `=== snappyHexMesh ===`; start failures name the cause and next action; "Re-mesh" added | — |
| TOR-02-O3QQncJ | table rounded values to one decimal (`{:.1}`: 0.03 → "0.0"); limits not asserted | **no** | — | FIXED DURING WRAPUP — table shows the value exactly as checkMesh printed it; test asserts every value, limit and Pass/Fail cell | — |
| TOR-02-Yo3vqyT | checkMesh volume-cell IDs were used as STL triangle indices | **no** | — | FIXED DURING WRAPUP — `meshing::poly_topology` reads `constant/polyMesh` and checkMesh `-writeSets` sets; the viewport draws an overlay of exactly the failed cells' faces; test clicks "Skewness" with 3 failed checks | — |
| TOR-02-tJ0k0k0 | "Apply and Re-mesh" re-ran with unchanged settings; rule ignored "near a sharp feature" | **no** | — | FIXED DURING WRAPUP — `SuggestedFix` carries a feature-refinement-level change applied before the re-mesh; rule requires the non-orthogonal cells to lie at a sharp (>30°) edge; test asserts the next snappyHexMeshDict has `level (0 1);` | — |

## What Was Built

The Mesh Workspace (S-02) writes a minimal OpenFOAM case and runs `blockMesh`, `snappyHexMesh`
and `checkMesh` (through the OpenFOAM environment under WSL2) on a background thread, with a
visible stage-by-stage progress indicator and a Cancel control after 10 seconds. It parses real
checkMesh output into a Mesh Check table (exact value, limit, pass/fail), highlights exactly the
cells a clicked failed check names in the 3D viewport, offers a documented "Suggested Fix" that
"Apply and Re-mesh" actually applies, and names the failing stage with a "View log" action. The
Case Setup tab stays disabled until a non-empty check table passes or a justified override is
recorded.

## Key Files

| File | Purpose |
|------|---------|
| `crates/meshing/src/runner.rs` | Mesh stage sequence, progress reporting, cancel, `FailureCause` |
| `crates/meshing/src/quality_parser.rs` | Real checkMesh output parser with documented OpenFOAM limits |
| `crates/meshing/src/poly_topology.rs` | polyMesh + checkMesh set reader mapping failed sets to cells/faces |
| `crates/meshing/src/suggested_fix.rs` | Documented failure-pattern rule carrying a concrete settings change |
| `crates/meshing/src/case_writer.rs` | blockMesh/snappyHexMesh/controlDict writer |
| `crates/wsl2-bridge/src/lib.rs` | `windows_to_wsl_path`, `openfoam_exec_argv`, shared metacharacter check |
| `crates/stub-backend/src/lib.rs`, `fixtures/` | Per-program exit codes/output/files; golden checkMesh logs |
| `crates/app/src/screens/mesh_workspace.rs` | S-02 states, table, modal Override dialog, suggested-fix card |
| `crates/app/src/viewport.rs` | 3D viewport with highlighted-cell overlay |
| `crates/app/src/theme.rs` | `error` colour token (≥4.5:1 in dark and light) |

## Key Decisions

- checkMesh limits are named constants citing OpenFOAM's checkMesh source (non-orthogonality 70, skewness 4, aspect ratio 1000, volume ratio 0.01); zero parsed checks or an unreadable value is an error, never a pass.
- OpenFOAM programs run as `wsl.exe -d <dist> --exec bash -c <fixed script> … <bashrc> <program> <args…>` — user data is positional only.
- snappyHexMesh runs with `-overwrite`, reconstructParMesh with `-constant`, checkMesh with `-allGeometry -writeSets` so the mesh and failed sets land in `constant/polyMesh`.
- Every tab except Geometry renders inside a vertical `ScrollArea` (layout floor 1024×768).
- Modal dialogs disable the background and filter Tab through `raw_input_hook` so focus cannot leave; focus returns to the invoking control.
- Design skills used: `frontend-design:frontend-design`.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-02-yyvFKQN | The Mesh Workspace shall generate a mesh by running blockMesh then snappyHexMesh, with a live progress indicator | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1193 |
| TOR-02-eWkXWt8 | The Mesh Workspace shall offer a cancel control once mesh generation exceeds 10 seconds | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1264 |
| TOR-02-8ZWRzWX | The Mesh Workspace shall report the failing stage when mesh generation fails, with a link to the log | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1351 |
| TOR-02-O3QQncJ | The Mesh Workspace shall show pass/fail per quality check with the exact measured value and limit | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1430 |
| TOR-02-Yo3vqyT | The Mesh Workspace shall highlight exactly the cells that failed a selected check when the user clicks it | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1522 |
| TOR-02-tJ0k0k0 | The Mesh Workspace shall offer a documented suggested fix for a known failure pattern | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1610 |
| TOR-02-hE7TqDN | The Mesh Workspace shall keep the Case Setup workflow-bar tab disabled until the mesh passes every check or an override is recorded | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1848 |
| TOR-02-U0wFzhR | The Mesh Workspace shall require a one-line justification to override a failed quality gate, and record the override in the change history | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:1866 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 8/8 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 6 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 324 passed, 0 skipped, 0 failed

### Highlights
- 🔧 checkMesh parsing read an invented line format, so real output gave zero rows and `all()` on an empty list unlocked Case Setup; the parser now reads real checkMesh output and an empty/unreadable table is an error.
- 🔧 Meshing could not run on the real backend (raw Windows `-case` path, OpenFOAM environment never loaded); both fixed with argument-list-only WSL execution.
- 🔧 TOR-02-Yo3vqyT — fixed during wrapup: volume-cell IDs were drawn as STL triangles; failed cells now come from polyMesh + checkMesh sets.
- 🔧 TOR-02-tJ0k0k0 — fixed during wrapup: "Apply and Re-mesh" now applies the documented remedy.
- 🔧 UX Baseline on S-02 (contrast token, scrolling, modal Override dialog with focus return, labelled Justification field) fixed during wrapup.
- ❌ The implementer handoff reported 0 deferrals; all 6 gaps were undisclosed.

### Conclusion
Every anchor now has an egui-level test that drives the Mesh Workspace through the real stage runner (stub backend) and asserts the Then's exact texts, values and cell sets, and source inspection confirms the app wires each behaviour. All quality gates pass. Behaviour against a real WSL2 OpenFOAM run (checkMesh line formats, set names, command-line flags) is for the nightly validation gate.

### Manual verification performed: No

## Known Issues / Follow-ups

- checkMesh line formats, `-writeSets` set names and the `-overwrite` / `-constant` / `-allGeometry` flags were taken from OpenFOAM source, not a live run — confirm in the nightly WSL2 validation (v2406 and OpenFOAM 11). The "Face volume ratio" line is the least certain, so Volume ratio is optional in the parser.
- The OpenFOAM bashrc path defaults to `/usr/lib/openfoam/openfoam2406/etc/bashrc` and the distribution to "Ubuntu" until a Settings > OpenFOAM picker exists.
- `mesh_settings` (refinement level) is not saved in the project file.
- run-control still passes the solver a raw Windows case path (Epic YptOlU9's surface).
