# Epic QS1WSmb: Results Depth — Derived Fields & Force Breakdown — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic QS1WSmb` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 1 (undisclosed: 1, waived: 0, fixed at wrapup: 1, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-05-2qbyXRx | screen test asserted only the Total row's pressure and viscous force — no per-patch rows, no total column, no moments; the moment centre was neither read from the case nor shown | **no** | — | FIXED DURING WRAPUP — the Force Breakdown (opened through its caption) is checked cell by cell — wing, fuselage, Total × force/moment × pressure/viscous/total × xyz — within 1e-4 of the forces output for both OpenFOAM 11 and v2406 layouts; CofR and rhoInf read back from each forces block in controlDict and shown in the header; the same project constant feeds forces and forceCoeffs | — |

## What Was Built

Post-Processing (S-05) offers total pressure, vorticity, Q-criterion, wall shear stress and y⁺
as displayable fields, computed once on the background case loader and matching analytic
references, with units taken from the case. A collapsible Force Breakdown lists every wall patch
and the model total, split into pressure, viscous and total force and moment about the project
moment centre, read once per load from the case's forces output, with explicit empty and error
states and a Reload Results action.

## Key Files

| File | Purpose |
|------|---------|
| `crates/post-processing/src/derived_fields.rs` | Derived fields computed once per load; explicit gradient errors; resolved axes |
| `crates/post-processing/src/forces_reader.rs` | `read_force_breakdown`, `read_forces_settings` (CofR, rhoInf), `ForceUnits` |
| `crates/post-processing/src/case_loader.rs` | Background load including derived fields |
| `crates/app/src/screens/post_processing.rs` | Field selector, cached view (`refresh_view`), Force Breakdown section |
| `crates/case-writer/src/dict_writer.rs` | `MOMENT_CENTRE` shared by forces and forceCoeffs blocks |

## Key Decisions

- The Force Breakdown is a long table (Patch / Quantity / Part / x / y / z) in a horizontal ScrollArea so it fits 1024×768.
- Units come from p's dimensions and `rhoInf`: a kinematic case is labelled "per unit density" (m⁴/s², m⁵/s²); a Pa case shows N and N·m. Total pressure on a p in Pa is refused rather than mixing units.
- A zero gradient is kept only along an axis the mesh does not resolve (a 2D case's one-cell direction); elsewhere a missing neighbour is an error.
- The wall-face readout uses the wall face nearest the picked point and names its patch, index and centre.
- Design skills used: none — the new UI composes the existing selector and grid patterns (from the implementer handoff).

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-05-qfryvEN | Post-Processing shall compute total pressure, vorticity, Q-criterion, wall shear stress, and y-plus as fields the user can display | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:4578 |
| TOR-05-2qbyXRx | Post-Processing shall report force and moment totals for each named patch and for the whole model, split into pressure and viscous parts | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:4250 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 2/2 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 1 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 514 passed, 0 skipped, 0 failed

### Highlights
- 🔧 TOR-05-2qbyXRx — fixed during wrapup: every Force Breakdown cell (3 rows × force/moment × pressure/viscous/total × xyz) is now checked against the forces output for both file layouts, with the moment centre read from the case.
- 🔧 Derived fields were recomputed every frame on the UI thread with O(N²) work and forces re-read from disk each frame; both now happen once per load, and a test proves later frames do no file I/O.
- 🔧 UX Baseline on S-05 extensions fixed during wrapup: heading, explicit empty/error states with Reload Results, 1024×768 layout, units.
- ✅ TOR-05-qfryvEN passed as built; its labels are now asserted from the rendered selector and the wall readout follows the picked point.
- ❌ The implementer handoff reported 0 deferrals; the TOR-05-2qbyXRx gap was undisclosed.

### Conclusion
Both anchors have app-level tests that drive S-05 through egui input on fixture cases with analytic or file-defined reference values and assert every rendered value within the Then's tolerance; source inspection confirms the GUI uses those paths. All gates pass, including release clippy, and Epic KbcEj8T's credibility-in-report tests still pass.

### Manual verification performed: No

## Known Issues / Follow-ups

- The project moment centre is a declared constant (0, 0, 0), shown in the Review step and the Force Breakdown header; there is no control to set it.
