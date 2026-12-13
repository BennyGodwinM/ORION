# Epic REIorbV: Mesh Generation & Quality Gate — Implemented

## What Was Built

The Mesh Workspace (S-02) writes a minimal OpenFOAM case and runs `blockMesh` then
`snappyHexMesh` then `checkMesh` on a background thread, with a progress indicator always
visible and a Cancel control after 10 seconds. On success it shows a Mesh Check table (one row
per quality check, value/limit, pass/fail), highlights the exact cells that failed a clicked
check in a new minimal real 3D viewport, and offers a documented "Suggested Fix" with
"Apply and Re-mesh" for a known failure pattern. On failure it names the failing stage with a
"View log" action. The Case Setup workflow-bar tab stays disabled until every check passes or a
justified override is recorded (written to a new minimal change-history log).

## Deferrals

Count: 0

None.

## Key Files

| File | Purpose |
|------|---------|
| `crates/wsl2-bridge/src/lib.rs` | `Backend` trait extended with `poll_output`/`try_wait`/`cancel`; `Wsl2Bridge` pipes stdout/stderr and keeps its `Child` |
| `crates/stub-backend/src/lib.rs` | `StubBackend` canned-output/exit-code/delay builders and cancellation, for deterministic fast tests |
| `crates/meshing/src/case_writer.rs` | Minimal OpenFOAM case generation (`blockMeshDict`/`snappyHexMeshDict`/`controlDict` + geometry STL) |
| `crates/meshing/src/runner.rs` | `run_mesh_sequence` (blockMesh → snappyHexMesh → checkMesh, with cancellation), `log_from_stage` |
| `crates/meshing/src/quality_parser.rs` | `QualityCheck`, `parse_checkmesh_output` |
| `crates/meshing/src/suggested_fix.rs` | `suggest_fix`'s documented failure-pattern rule table |
| `crates/geometry/src/stl.rs` | Added `write` (the inverse of `parse`) — needed to serialize the imported mesh into the case |
| `crates/app/src/screens/mesh_workspace.rs` | `MeshWorkspace` — Loading/Empty/Error/Populated state, background mesh run, quality-check/override/highlight logic, render functions |
| `crates/app/src/viewport.rs` | `MeshViewport` — the minimal real `egui-wgpu` 3D mesh view (orbit camera, per-cell highlight) |
| `crates/app/src/change_log.rs` | `ChangeLogEntry`, `append_entry` — the minimal JSONL change-history log |
| `crates/app/src/gui.rs` | `tab_enabled` (Case Setup gate), the Mesh Workspace dispatch arm, `start_mesh_run`/`open_mesh_log` |
| `crates/app/Cargo.toml` | Added `meshing`, `egui-wgpu`, `wgpu`, `bytemuck`, `glam`; enabled `eframe`'s `wgpu` feature |

## Spec Deviations

None.

## Key Decisions

- `Backend` trait extended here (not deferred) — `docs/architecture.md` already named Mesh
  Generation as one of the two epics expected to add `poll_output`/cancel/exit-status.
- A minimal real 3D viewport was built here (not a 2D stand-in) — raised via the Deferral gate
  during planning (no epic owns building a 3D viewport; Defer was not eligible); decided Fix now,
  scoped to exactly what TOR-02-Yo3vqyT needs.
- Found and fixed a latent bug while wiring the viewport: `eframe`'s default Cargo features
  include `glow`, not `wgpu` — `Renderer::default()` was resolving to `Glow` the whole time
  despite `CLAUDE.md` naming `wgpu` as the GPU viewport technology. Fixed by enabling `eframe`'s
  `wgpu` feature explicitly.
- Change-history override entries go to a minimal JSONL log now (`crates/app/src/change_log.rs`),
  not the rich `crates/change-history` store — that store is explicitly Epic notBBDU's and would
  create a backwards dependency if built here. Also raised via the Deferral gate; decided Fix now.
- `crates/meshing/src/case_writer.rs` writes only what the meshing utilities need
  (`controlDict`/`blockMeshDict`/`snappyHexMeshDict`) — no `fvSchemes`/`fvSolution` (Case Setup
  Wizard's job).
- `checkMesh` output parsing and the suggested-fix rule are documented and fixture-tested, not
  confirmed against a real run — that confirmation is the project's own nightly/weekly validation
  gate, not a fast unit test (see Known Issues in `docs/design-notes.md`).
- OpenFOAM distribution name is hardcoded to `"Ubuntu"` — no Settings > OpenFOAM picker exists
  yet; the same gap the pre-existing debug button already had.
- Mesh Workspace is its own `ScreenState` enum, not a shared `Screen` trait — `gui.rs`'s screen
  dispatch is still a plain `if`/`else if` chain; a trait abstraction for two screens was judged
  scope creep this epic's TORs don't need.
- Design skills used: `frontend-design:frontend-design`.

## TOR Coverage (self-assessment)

| TOR ID | Title | Verdict | Evidence |
|--------|-------|---------|----------|
| TOR-02-yyvFKQN | Generate a mesh by running blockMesh then snappyHexMesh, with a live progress indicator | PASS | `crates/app/src/screens/mesh_workspace.rs::test_mesh_run_shows_progress_until_populated`; impl `begin_mesh`/`poll_mesh`, `render_loading_state` |
| TOR-02-eWkXWt8 | Offer a cancel control once mesh generation exceeds 10 seconds | PASS | `mesh_workspace.rs::test_cancel_stops_run_and_returns_to_empty`; `meshing/src/runner.rs::test_cancelled_flag_stops_the_run`; impl `render_loading_state`'s 10s gate, `cancel_mesh` |
| TOR-02-8ZWRzWX | Report the failing stage when mesh generation fails, with a link to the log | PASS | `mesh_workspace.rs::test_failed_stage_shows_named_error_with_view_log_action`; `meshing/src/runner.rs::test_log_from_stage_drops_earlier_stages`; impl `failure_banner`, `gui.rs::open_mesh_log` |
| TOR-02-O3QQncJ | Show pass/fail per quality check with the exact measured value and limit | PASS | `meshing/src/quality_parser.rs::test_parse_checkmesh_output_matches_wireframe_example`; impl `render_populated_state`'s Mesh Check `egui::Grid` |
| TOR-02-Yo3vqyT | Highlight exactly the cells that failed a selected check when the user clicks it | PASS | `mesh_workspace.rs::test_clicking_failed_row_sets_exact_highlighted_cells`; `viewport.rs::test_build_vertex_data_flags_exactly_the_highlighted_triangles`; impl `toggle_highlighted_check`, `MeshViewport::set_highlighted_cells` |
| TOR-02-tJ0k0k0 | Offer a documented suggested fix for a known failure pattern | PASS | `meshing/src/suggested_fix.rs::test_known_failure_pattern_names_documented_remedy`; impl `render_populated_state`'s Suggested Fix card, `action.apply_fix` → `start_mesh_run` |
| TOR-02-hE7TqDN | Keep the Case Setup workflow-bar tab disabled until the mesh passes every check or an override is recorded | PASS | `mesh_workspace.rs::test_case_setup_tab_gate`; impl `case_setup_unlocked`, `gui.rs::tab_enabled` |
| TOR-02-U0wFzhR | Require a one-line justification to override a failed quality gate, and record the override in the change history | PASS | `mesh_workspace.rs::test_override_enables_case_setup_and_writes_change_log_entry`, `test_empty_justification_rejected`; impl `submit_override`, `change_log::append_entry` |

## Verification Results (self-assessment)

- **Build:** PASS (`cargo build --workspace`)
- **Clippy:** PASS (`cargo clippy --workspace --all-targets -- -D warnings`)
- **Fmt:** PASS (`cargo fmt --all --check`)
- **Tests:** PASS — 108 tests across the workspace (app lib 55, geometry 25, meshing 9, two
  app integration-test binaries 9+4, stub-backend 4, wsl2-bridge 2, remaining targets 0), 0 failed
- **Run tool:** PASS (`cargo run -- --version` → `orion v0.1.0`)
- **Mechanical checks:** every TOR ID greps a hit under `crates/`; the stub/placeholder/todo scan
  over changed/new files found only the designed `stub-backend` crate/module name and one
  pre-existing documented simplification (`case_writer.rs`'s fixed background-cell count,
  non-incomplete-behavior); `tor-lifecycle sweep` found nothing newly introduced by this epic
  (one pre-existing, unrelated historical mention in `docs/design-notes.md` from before this
  epic)

## Known Issues / Follow-ups

- `checkMesh` output parsing and the suggested-fix rule need confirming against a real
  `checkMesh` run — the project's own nightly/weekly validation gate's job.
- The 3D viewport has no depth testing (shares `egui`'s color-only render pass) and no
  picking-by-click — a concave/self-occluding mesh may render triangles out of true visibility
  order; pixel-level correctness was not visually confirmed this session (no tool to screenshot
  the native window) and needs the user's own manual `cargo run` review.
- OpenFOAM distribution name is hardcoded to `"Ubuntu"`.
- Box-select patch naming (Geometry Workspace) still runs on its 2D top-down preview — a real 3D
  viewport now exists (built by this epic for the Mesh Workspace) but box-select hasn't been
  moved onto it.
