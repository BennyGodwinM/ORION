# Epic 5SBgt9C: Geometry Import & Preparation — Complete

**Completed:** 2026-11-13
**Verified by:** Independent review via `/peak-workflow:wrapup-epic 5SBgt9C` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 5 (undisclosed: 5, waived: 0, fixed at wrapup: 5, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-01-SSU1p1F | subsequently entered lengths not interpreted in the project unit; project name concatenated unescaped into the file path | **no** | — | FIXED DURING WRAPUP — `length_units()` / `domain_dimensions_meters()` interpret lengths in the project unit; `project::name_problem` rejects path/reserved characters; create errors shown on the name field | — |
| TOR-01-YJ2wc3w | geometry tree showed "1000000 triangles", not "1,000,000 triangles"; no 1M-triangle binary test | **no** | — | FIXED DURING WRAPUP — `format_count` thousands separators; integration test imports a 1,000,000-triangle binary STL | — |
| TOR-01-C1IHBpC | message read "Choose an STL file."; banner showed "Open Settings > OpenFOAM" instead of "Retry" | **no** | — | FIXED DURING WRAPUP — exact message text; `ErrorBanner` carries its action label; Retry reopens the import dialog | — |
| TOR-01-HVR247g | "box-select" was shift-click over a contiguous index range, not a spatial region | **no** | — (handoff Key Decisions: "click (replace) / shift-click (extend range) stands in for box-select") | FIXED DURING WRAPUP — rectangle drag on a top-down mesh preview selects faces by projected centroid (`geometry::patch::faces_in_box`) | — |
| TOR-01-uyJdbzz | refinement box not shown in the geometry tree (only under Domain & Refinement) | **no** | — | FIXED DURING WRAPUP — Model Tree renders `geometry_tree_lines()`, which includes the refinement-box labels | — |

## What Was Built

The Geometry Workspace (S-01) imports ASCII and binary STL files on a background thread (with
progress and Cancel), reports the triangle count and the watertight check's open-edge-loop count,
repairs open loops while reporting loops fixed and volume change, and names patches from a
clicked face or a box-selected region of a top-down mesh preview. It sizes a domain box in chord
multiples interpreted in the project's length unit, and adds refinement boxes that appear in the
geometry tree. The New Project dialog writes a validated `<name>.orion.json` with the chosen
unit.

## Key Files

| File | Purpose |
|------|---------|
| `crates/geometry/src/stl.rs` | ASCII/binary STL parser with vertex welding and bounded allocation |
| `crates/geometry/src/watertight.rs` | Open-edge-loop detection (O(E) ordered boundary walk) |
| `crates/geometry/src/repair.rs` | Fan-triangulation hole closing and `RepairReport` |
| `crates/geometry/src/patch.rs` | `PatchSet`, `faces_in_box` spatial box-select |
| `crates/geometry/src/domain.rs` | `DomainBox` (chord multiples), `RefinementBox` |
| `crates/geometry/src/mesh.rs` | `TriangleMesh`, bounding box, centroid, signed volume |
| `crates/app/src/project.rs` | `Units` (with `to_meters`), name validation, project file creation |
| `crates/app/src/screens/geometry_workspace.rs` | Background import, selection/box-select preview, geometry tree, domain/refinement UI |
| `crates/app/src/widgets/error_banner.rs` | Banner with a per-error action label |
| `crates/app/src/gui.rs` | Import dialog (STL+STEP filter), Loading polling, Retry wiring, Model Tree |

## Key Decisions

- STL import, watertight check, and repair are native Rust; OpenCASCADE/STEP import stays Phase 8a.
- The import dialog keeps the STL+STEP filter (TOR-01-3pa5mhK); a `.step` file is rejected with the TOR-01-C1IHBpC message.
- Import runs on a background thread through `begin_import`/`poll_import`, so the Loading state (TOR-01-1Dpr8YH) is real; `import_from_path` is the blocking wrapper for headless use and tests.
- "Chord" is the mesh's bounding-box X-extent; geometry coordinates are interpreted in the project's unit, and no unit is assumed before a project exists.
- Box-select runs on a 2D top-down (XY) preview until a 3D mesh viewport exists; the selection logic is spatial and will carry over.
- Design skills used: `frontend-design:frontend-design` (from the implementer handoff).

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-01-SSU1p1F | The application shall create a new project with the chosen name and unit system from the New Project dialog | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/screens/geometry_workspace.rs `test_lengths_interpreted_in_project_units` |
| TOR-01-YJ2wc3w | The Geometry Workspace shall import a binary STL file and display its triangle count and a watertight-check result | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/geometry_workspace.rs `test_import_one_million_triangle_binary_stl` |
| TOR-01-aTvQGp0 | The Geometry Workspace shall report the exact count of open-edge loops found by the watertight check | `docs/requirements/01-geometry.feature.md` | PASS | crates/geometry/src/watertight.rs:145 |
| TOR-01-Qok6h54 | The Geometry Workspace shall repair open-edge loops and report the count fixed and the resulting volume change | `docs/requirements/01-geometry.feature.md` | PASS | crates/geometry/src/repair.rs:103 |
| TOR-01-C1IHBpC | The Geometry Workspace shall reject an unsupported file format with a named problem and a retry action | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/geometry_workspace.rs `test_unsupported_format_shows_message_and_retry` |
| TOR-01-38BVSPM | The Geometry Workspace shall name a selected face group as a patch via the right-click context menu | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/screens/geometry_workspace.rs `test_right_click_name_as_patch_via_ui` |
| TOR-01-HVR247g | The Geometry Workspace shall support box-select to name multiple faces as one patch in a single action | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/screens/geometry_workspace.rs `test_box_select_drag_names_one_patch` |
| TOR-01-Mni3Uff | The Geometry Workspace shall define a domain box using chord multiples upstream and downstream of the geometry | `docs/requirements/01-geometry.feature.md` | PASS | crates/geometry/src/domain.rs:46 |
| TOR-01-uyJdbzz | The Geometry Workspace shall add a refinement box around the geometry via the "Add Refinement Box" button | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/screens/geometry_workspace.rs `test_add_refinement_box_after_import` |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 9/9 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 5 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs — fixed at wrapup, UX Baseline — fixed at wrapup)
- Tests: 72 passed, 0 skipped, 0 failed

### Highlights
- 🔧 Regressions in verified requirements fixed: TOR-01-3pa5mhK (the import filter had dropped STEP and its test was edited to match) and TOR-01-1Dpr8YH (import blocked the UI thread with no progress indicator).
- 🔧 TOR-01-HVR247g — fixed during wrapup: the index-range "box-select" stand-in was replaced by a spatial rectangle box-select, verified by an egui drag test.
- 🔧 TOR-01-SSU1p1F — fixed during wrapup: lengths are interpreted in the project unit, and project-name path traversal (Security Baseline) is rejected.
- ✅ TOR-01-aTvQGp0, TOR-01-Qok6h54, TOR-01-Mni3Uff passed as built; TOR-01-38BVSPM gained a test that drives the right-click menu.
- ❌ The implementer handoff claimed 0 deferrals and no spec deviations; 5 requirements were unmet and undisclosed.

### Conclusion
Every anchor now has a test that mirrors its Given/When/Then and passes on the real import path, with source inspection confirming the behavior. The two regressed verified requirements are restored, and every quality gate passes. A hands-on visual review of the native window was not performed; UI checks are egui-context tests with synthetic input.

### Manual verification performed: No

## Known Issues / Follow-ups

- TOR-01-C1IHBpC's mandated text tells users to "Choose an STL or STEP file", but STEP import is Phase 8a, so a `.step` file passes the dialog filter and is rejected with that same message. Settle it with `/peak-workflow:capture-requirements TOR-01-C1IHBpC`.
- Fan-triangulation repair does not orient the new triangles' winding and assumes planar or convex holes.
- Box-select uses a 2D top-down preview; it moves to the 3D viewport once mesh rendering exists there.
- The epic spec has no "Context" section, though the original code comments cited one.
