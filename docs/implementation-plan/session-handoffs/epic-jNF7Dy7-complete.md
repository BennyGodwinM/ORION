# Epic jNF7Dy7: Post-Processing — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic jNF7Dy7` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 4 (undisclosed: 4, waived: 0, fixed at wrapup: 4, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-05-jOrfkkV | test asserted only Populated and a cell count; no field value was displayed; the post viewport never received the mesh | **no** | — | FIXED DURING WRAPUP — `case_loader` loads mesh, fields, `nu` and solver; the boundary surface is coloured by the chosen field in the viewport; per-field min/max/mean summary with units from each file's `dimensions`; test asserts the rendered values | — |
| TOR-05-z7SkUGs | test used a hand-made ray, never the "Add Cut Plane" button or the viewport; plane drawn as a fixed 2D strip; value was the nearest cell rounded to 1 decimal | **no** | — | FIXED DURING WRAPUP — plane drawn where it projects through the real camera; a viewport click casts a ray through that camera; value reconstructed at the point (nearest-centre cell + gradient × offset) with units; keyboard pick at the plane centre | — |
| TOR-05-7Bqk6Wh | no test wrote a report file; write errors discarded; solver hard-coded "simpleFoam"; no pick silently meant Point (0,0,0) | **no** | — | FIXED DURING WRAPUP — `export_report_to(path)` writes the file and banners/logs failures; solver read from `controlDict` `application`; "no point picked" stated explicitly; File > Export Report… (Ctrl+E) | — |
| TOR-05-QgkX7gX | test asserted only `state == Empty`; any time folder > 0 counted as a finished run; the case folder was read every frame while Empty | **no** | — | FIXED DURING WRAPUP — Empty decided from the latest Run History record (Running/Failed/Stopped stay Empty); re-evaluated only on change or tab entry; test asserts the exact text and that the link switches to Run & Monitor | — |

## What Was Built

The Post-Processing screen (S-05) loads a converged run's mesh and fields — including runs
ORION did not start — on a background thread with progress and Cancel, colours the boundary
surface by the selected field, and lists each field's min/max/mean with units. "Add Cut Plane"
draws a plane through the real 3D camera and a click (or keyboard pick) reports the field value
at that point. "Export Report…" writes a report with the case name, solver, cell count, field
values and convergence status, and incomplete or damaged results get a named error with Retry.

## Key Files

| File | Purpose |
|------|---------|
| `crates/post-processing/src/case_loader.rs` | Background case load: mesh, fields, `nu`, solver |
| `crates/post-processing/src/field_reader.rs` | Field parsing with units; required-field and length checks |
| `crates/post-processing/src/poly_mesh.rs` | polyMesh with points and boundary faces; bounds and finiteness checks |
| `crates/post-processing/src/cut_plane.rs`, `derived_fields.rs` | Ray/plane picking, point reconstruction |
| `crates/app/src/screens/post_processing.rs` | S-05 states, field summary, colour-by selector, overlay, export |
| `crates/app/src/viewport.rs` | `set_colored_mesh`, `world_to_screen`, per-viewport GPU buffers |
| `crates/app/src/theme.rs` | Viewport / cut-plane / colour-map tokens with contrast tests |

## Key Decisions

- The point readout is the nearest-centred cell's value plus its gradient times the offset — exact for linear fields; the method is stated on screen.
- Post-Processing's Empty state comes from the latest Run History record for the case; with no record (an externally built case) it falls back to what is on disk.
- `RunRecord` gained `final_iteration` (older history files still load) for the "Run N · Converged at iteration N" line.
- Disabled workflow-bar tabs are drawn as labels: in egui 0.28 a disabled control briefly took Tab focus and dropped it, sending Tab back to the first tab.
- Each viewport owns its GPU buffer, so the Mesh and Post-Processing viewports cannot show each other's mesh.
- Design skills used: `frontend-design:frontend-design`.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-05-jOrfkkV | Post-Processing shall open and read the results of a run the application did not start | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:2794 |
| TOR-05-z7SkUGs | Post-Processing shall add a cut plane and report the field value at a user-picked point | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:2844 |
| TOR-05-7Bqk6Wh | Post-Processing shall export a report containing the case values and metadata | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:2925 |
| TOR-05-QgkX7gX | Post-Processing shall render an empty state linking back to Run & Monitoring before any converged run exists | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:3063 |
| TOR-05-NdYX1ws | Post-Processing shall show a named error and a retry control when the result time directory is incomplete | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:3102 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 5/5 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 4 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 425 passed, 0 skipped, 0 failed

### Highlights
- 🔧 TOR-05-jOrfkkV — fixed during wrapup: no field value was ever displayed and the viewport had no mesh; the surface is now coloured by field with a per-field summary.
- 🔧 TOR-05-z7SkUGs — fixed during wrapup: the cut plane was a fixed 2D strip; it now projects through the real camera and picking uses that camera's ray.
- 🔧 TOR-05-7Bqk6Wh — fixed during wrapup: export now writes and verifies a real file, reports write failures, and reads the solver from controlDict.
- 🔧 UX Baseline on S-05 fixed during wrapup: background loading with progress and Cancel, theme tokens replace ad-hoc colours, keyboard picking, and a workflow-bar Tab-focus bug that made S-05 unreachable by keyboard.
- ✅ TOR-05-NdYX1ws passed as built; a missing U or p is now also treated as incomplete, and mesh/processor-only problems get their own messages.
- ❌ The implementer handoff reported 0 deferrals; all 4 gaps were undisclosed.

### Conclusion
Every anchor has an app-level test that drives S-05 (button clicks, viewport pointer events, Ctrl+E, tab links) and asserts exact rendered text or the written report file; source inspection confirms the GUI uses those paths. All quality gates pass, including release clippy.

### Manual verification performed: No

## Known Issues / Follow-ups

- The point value uses the nearest-centred cell rather than a true point-in-cell test (exact for the hex meshes ORION produces).
- The report preview has no credibility-record line — nothing stores credibility data yet (Epic KbcEj8T's surface).
- The coloured mesh's GPU output is checked by triangle count and colours in tests; the rendered image needs a manual `cargo run` look.
