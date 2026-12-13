# Epic hjPfSiw: Distance Refinement Shells — Complete

**Completed:** 2026-11-23
**Verified by:** Independent review via `/peak-workflow:wrapup-epic hjPfSiw` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 0 (undisclosed: 0, waived: 0, fixed at wrapup: 0, amended: 0, pending: 0)

None

## What Was Built

The Mesh Workspace (S-02) gained a "Use refinement shells" section (off by default) with a shell inner distance, growth ratio and shell count, the chord shown, a per-shell list in mm and chords, and the read-only automatic near-surface row. The shells are merged with the automatic near-surface refinement into one `mode distance` refinementRegions entry, validated with field errors, refused above the case cell limit, kept in the project and recorded in the change history.

## Key Files

| File | Purpose |
|------|---------|
| `crates/meshing/src/refinement_shells.rs` | ShellSettings, parse/validate, merged levels, cell estimate and refusal text |
| `crates/meshing/src/case_writer.rs` | MeshSettings::shells, validation, merged distance entry |
| `crates/app/src/screens/mesh_resolution.rs` | Shell fields, list, chord, history text, field errors |
| `crates/app/src/screens/mesh_workspace.rs` | begin_mesh cell-limit refusal |
| `crates/app/src/screens/mesh_workspace_shells_tests.rs` | egui-frame tests for six anchors |
| `crates/meshing/tests/real_solver_wing_box.rs` | Real v2406 and OpenFOAM 11 cell-level check |

## Key Decisions

- The cell estimate is an upper bound from the geometry's bounding box; the message says "about".
- A shell count above the surface Max level is refused; a Max level above the count is allowed.
- Wrapup decisions (made by the verifier, no user available, on the side of rigour): no manual-verification claim; the on-screen S-02 section was not seen in a running window (egui-frame tests only); Step 4 doc refresh skipped because the implementer already recorded design-notes Decision 111 and nothing contradicted it; Step 5 ship not performed (no push, no merge, per the caller); the level-0 outer shell real test was not re-run (the xKYbvAw real test was).

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-02-ejYjM26 | Shells offered, off by default, chord shown | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace_shells_tests.rs:34 |
| TOR-02-YpaSDLh | Shell list in mm and chords, automatic row stays | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace_shells_tests.rs:76 |
| TOR-02-UBV5rQX | One merged distance refinement entry | `docs/requirements/02-meshing.feature.md` | PASS | crates/meshing/src/case_writer.rs:1930, crates/meshing/tests/real_solver_wing_box.rs:870 |
| TOR-02-xKYbvAw | Cell levels at 0.1, 0.5, 1.0 chord follow the shells | `docs/requirements/02-meshing.feature.md` | PASS | crates/meshing/tests/real_solver_wing_box.rs:870 |
| TOR-02-K2a4FJF | Invalid shell settings rejected next to the field | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace_shells_tests.rs:100 |
| TOR-02-EOJS2ka | Refuse when estimated cells exceed the limit | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace_shells_tests.rs:151 |
| TOR-02-nzsfaB6 | Shell settings kept with the project | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace_shells_tests.rs:187 |
| TOR-02-WZVw1wj | Shells recorded in the change history | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace_shells_tests.rs:228 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 8/8 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 0 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 5/5 PASS (fmt, clippy -D warnings, cargo test --workspace, release build, --version)
- Tests: 953 passed, 42 ignored (real-solver, run separately), 0 failed (two of three workspace runs; see Conclusion)

### Highlights
- ✅ TOR-02-xKYbvAw — re-run on real v2406 and OpenFOAM 11: 0.1 chord levels {3: 552, 4: 4264}, 0.5 chord {2: 1632, 3: 12232}, 1.0 chord {2: 17936}, identical 1323898 cells on both (real_solver_wing_box.rs:870)
- ✅ TOR-02-UBV5rQX — exactly one `mode distance` entry, `(0.1 4) (0.5 3) (2.5 2)` (case_writer.rs:1930, refinement_shells.rs:220)
- ✅ TOR-02-K2a4FJF, TOR-02-EOJS2ka — exact messages next to the field and the cell-limit banner, no mesher started (mesh_workspace_shells_tests.rs:100, 151)
- ✅ TOR-02-nzsfaB6, TOR-02-WZVw1wj, TOR-02-ejYjM26, TOR-02-YpaSDLh — egui-frame tests mirror the Given/When/Then

### Conclusion
Every anchor has a test that names it and mirrors its Gherkin, source inspection confirms the behaviour, and the real-solver requirement was reproduced on both OpenFOAM versions. One of three full workspace runs failed two timing/port-sensitive tests from develop (`test_mesh_stamp_of_a_large_mesh_is_quick`, 59 ms vs 50 ms; `test_issue_155_a_stranger_on_the_recorded_port_is_not_the_instance`) while other sessions loaded the machine; both pass alone and in the other two runs.

### Manual verification performed: No

## Known Issues / Follow-ups

- Two develop tests are load-sensitive (see Conclusion); not part of this epic.
- `docs/verification/gui-pass-2026-11-18.md:25` cites replaced TOR-01-gjbVCHn (pre-existing check finding E, not on this branch).
