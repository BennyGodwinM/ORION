# Epic notBBDU: Change History & Rollback — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic notBBDU` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 1 (undisclosed: 1, waived: 0, fixed at wrapup: 1, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-06-iTPXv3J | `apply_suppress` discarded the outcome, so no diff was shown; the rebuild existed only as an in-memory map never applied to the case | **no** | — | FIXED DURING WRAPUP — suppress replays every change except the suppressed one, applies the result to the live case setup and project (rewriting dictionaries if already written), and renders a diff region listing exactly the changed fields; tested at 1024×768 through the screen | — |

## What Was Built

The History & Trust screen's Change History region lists every committed Case Setup edit in
order (field, old value, new value, timestamp), recorded automatically from the wizard and
persisted in one atomic append. "Suppress this change" rebuilds the case as if that change had
never been made and shows exactly what changed; a change another depends on opens a modal
naming the dependency, which "Resolve and Suppress" settles consistently; every suppression,
resolution and "Restore this change" is itself a new history entry that survives reopening.

## Key Files

| File | Purpose |
|------|---------|
| `crates/change-history/src/lib.rs` | Change log, replay (`rebuild_full`), suppress/resolve/restore, atomic `append_entries` |
| `crates/case-writer/src/wizard_state.rs` | `history_field_values` / `apply_history_field` — wizard fields as history fields |
| `crates/app/src/screens/case_setup_wizard.rs` | `commit_edits()` records completed edits with dependency references |
| `crates/app/src/screens/history_trust.rs` | S-06 Change History table, modal dialogs, diff region, `finish_rebuild` |
| `crates/app/src/gui.rs` | `flush_case_history`, reload on tab entry |

## Key Decisions

- An edit is recorded when it completes (focus loss / Enter, selection change, Reset, step navigation, leaving the tab), never per keystroke; undo/redo record their edits; project load and recovery only re-baseline.
- Replay starts each field from its first `old_value` and applies live edits last-write-wins.
- A rebuild is all-or-nothing: rebuilt values are checked, appended to disk, then applied to the live wizard so the project saves.
- Dependencies are matched by patch: a role edit creates a patch, BC value edits reference the inflow patch.
- Mesh-quality override rows do not offer Suppress.
- Rows stay oldest-first so a row's position matches its "#"; times show "YYYY-MM-DD HH:MM:SS" UTC with the full timestamp on hover.
- Design skills used: `frontend-design:frontend-design` (visual-design judgment on the Change History region).

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-06-euXu5ZG | The History & Trust screen shall record every edit in order with its old value, new value, and timestamp | `docs/requirements/06-change-history.feature.md` | PASS | crates/app/src/gui/tests.rs:1375 |
| TOR-06-4WlJ8AX | The History & Trust screen shall render an empty state when no changes have been recorded yet | `docs/requirements/06-change-history.feature.md` | PASS | crates/app/src/gui/tests.rs:1352 |
| TOR-06-iTPXv3J | The History & Trust screen shall rebuild the case by replaying every change except the suppressed one, and show the resulting diff | `docs/requirements/06-change-history.feature.md` | PASS | crates/app/src/gui/tests.rs:1496 |
| TOR-06-XJQfbcf | The History & Trust screen shall detect and name a dependency before suppressing a change it is depended on | `docs/requirements/06-change-history.feature.md` | PASS | crates/app/src/gui/tests.rs:1692 |
| TOR-06-yOALijI | The History & Trust screen shall apply a suppression once the user resolves a named dependency conflict | `docs/requirements/06-change-history.feature.md` | PASS | crates/app/src/gui/tests.rs:1771 |
| TOR-06-gIrS165 | The History & Trust screen shall record the suppression itself as a new entry in the change history | `docs/requirements/06-change-history.feature.md` | PASS | crates/app/src/gui/tests.rs:1575 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 6/6 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 1 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 371 passed, 0 skipped, 0 failed

### Highlights
- 🔧 TOR-06-iTPXv3J — fixed during wrapup: suppress now rebuilds and applies the case and shows exactly the changed fields.
- 🔧 No production code recorded case edits, so TOR-06-euXu5ZG's Given could not arise in the real app; Case Setup now records every completed edit with its dependency reference.
- 🔧 UX Baseline on S-06 fixed during wrapup: both dialogs are modal (Tab trapped, Cancel default, Escape, focus return), the table is reachable at 1024×768, history reloads on tab entry, and "Restore this change" makes the "can be undone" promise true.
- ✅ TOR-06-euXu5ZG, 4WlJ8AX, XJQfbcf, yOALijI, gIrS165 passed as built; their tests now assert rendered text rather than state the test assigned itself.
- ❌ The implementer handoff reported 0 deferrals; the TOR-06-iTPXv3J gap was undisclosed.

### Conclusion
Every anchor has an app-level test that drives the History & Trust screen (and, for euXu5ZG, 50 real wizard edits) through egui input and asserts the exact rendered text, the rebuilt case and the persisted log. Source inspection confirms the GUI records and replays through those paths. All quality gates pass.

### Manual verification performed: No

## Known Issues / Follow-ups

- The wireframe's "last edit … ago" header meta is not implemented; the table is oldest-first where the wireframe is newest-first.
- Dependencies are matched by patch name, so an older role edit for the same patch also counts as depended on — this can over-block a suppression but never misses a dependency.
