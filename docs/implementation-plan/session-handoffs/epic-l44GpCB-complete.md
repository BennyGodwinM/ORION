# Epic l44GpCB: Reliability: Autosave, Crash Recovery, Project Integrity — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic l44GpCB` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 7 (undisclosed: 7, waived: 0, fixed at wrapup: 7, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-08-EV9wIAO | only the pure 30 s predicate was tested; autosave was a synchronous full-state write on the UI thread | **no** | — | FIXED DURING WRAPUP — `BackgroundWriter` (one ordered worker) does every project and segment write; app test with an injected clock proves the frame returns before the write lands, the segment equals the state, and no modal opens | — |
| TOR-08-9pSr1Ek | "Recover Project?" only rendered inside the Geometry tab's viewport panel; prompt never asserted | **no** | — | FIXED DURING WRAPUP — modal `render_recover_modal` drawn from every frame on every tab (focus trapped, Recover focused, Escape recovers); test covers all 6 tabs within 3 s | — |
| TOR-08-jXiRL4l | test used a library `DemoState`; autosave kept writing the empty state while the prompt was open, so Recover restored nothing | **no** | — | FIXED DURING WRAPUP — autosave suspended while recovery is pending; recovery takes the newest readable of segment A, segment B and the project file; app test clicks Recover after 100 real edits | — |
| TOR-08-LkkHBWw | banner not asserted; text named a file segment rather than what was lost | **no** | — | FIXED DURING WRAPUP — banner reads "Changes after HH:MM:SS UTC could not be recovered: the last autosave was damaged." with a next-action line; app test corrupts the newest segment and clicks Recover | — |
| TOR-08-YN7t1Kz | `ProjectState` held only geometry and mesh; test was a serde round trip; a clean relaunch never loaded the project and the first edit overwrote it | **no** | — | FIXED DURING WRAPUP — project state includes case setup, mesh settings, material point, core counts and both histories; relaunch loads the project and re-takes the lock; save → drop app → relaunch → open finds zero differences | — |
| TOR-08-4IgNFBl | only ~334 of 1,000 trials cut power, always after the temp file was complete; no `sync_all`; project file written with plain `fs::write` | **no** | — | FIXED DURING WRAPUP — fault injection at five points with varied offsets in every trial; `sync_all` before rename; `project.rs` writes through `atomic_write` | — |
| TOR-08-HqCeiax | `Run`/`RunLockedError` were never used by the app | **no** | — | FIXED DURING WRAPUP — Run History rows get Lock/Unlock, Re-run, Delete (confirmed, safe default); a locked run's Re-run/Delete are refused showing "this run is locked"; lock persisted | — |

## What Was Built

ORION autosaves every ~30 seconds on a background writer without interrupting the user,
detects an unclean shutdown and shows a modal "Recover Project?" prompt on any tab, recovers to
the newest readable autosave or project file, and names on a banner what a damaged autosave
lost. Saving and reopening a project restores case setup, mesh settings and both histories
exactly; project files are written atomically (fsync before rename) so a power cut never leaves a
half-written file; undo/redo returns to exact states; and locked runs refuse Re-run and Delete.

## Key Files

| File | Purpose |
|------|---------|
| `crates/project-store/src/autosave.rs` | `BackgroundWriter`, segment A/B rotation, recovery ordering |
| `crates/project-store/src/atomic_write.rs` | Temp-write + `sync_all` + rename with fault injection |
| `crates/project-store/src/lock.rs` | Unclean-shutdown lock |
| `crates/run-control/src/history.rs` | Run history with persisted `locked` flag, `set_locked`, `delete` |
| `crates/app/src/project_state.rs` | Full project state (`ProjectState`, `FullProjectState`) |
| `crates/app/src/gui.rs`, `crates/app/src/gui/tests.rs` | Autosave/recovery wiring, relaunch loading, File > Open Project…; app-level TOR tests |
| `crates/app/src/widgets/modal.rs` | Shared modal backdrop + Tab trap |
| `crates/app/src/screens/run_monitoring.rs` | Run History Lock/Re-run/Delete controls |

## Key Decisions

- One background writer serializes every project and autosave write in order; each file records its write time and recovery orders by that, not file mtime.
- Autosave is suspended while a recovery decision is pending.
- Recover is the default and Escape triggers it on the recover prompt, because Discard is the destructive choice; Discard leaves the project closed and its files untouched.
- Undo and redo save the project file.
- A cheap per-frame fingerprint replaces the full-state clone/compare; the mesh is shared between snapshots.
- Ctrl+O and Ctrl+Z are handled through egui input; the muda menu displays the accelerator (winit's loop does not dispatch menu accelerators).
- On Windows directory fsync is a documented no-op.
- Design skills used: `frontend-design:frontend-design`.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-08-EV9wIAO | The application shall autosave the project silently roughly every 30 seconds with no interruption to the user | `docs/requirements/08-reliability.feature.md` | PASS | crates/app/src/gui/tests.rs:370 |
| TOR-08-9pSr1Ek | The application shall detect an unclean shutdown and show a Recover Project? prompt within 3 seconds of relaunch | `docs/requirements/08-reliability.feature.md` | PASS | crates/app/src/gui/tests.rs:483 |
| TOR-08-jXiRL4l | The application shall recover a project to within 60 seconds of its state before a crash | `docs/requirements/08-reliability.feature.md` | PASS | crates/app/src/gui/tests.rs:626 |
| TOR-08-LkkHBWw | The application shall name on a banner what, if anything, could not be recovered | `docs/requirements/08-reliability.feature.md` | PASS | crates/app/src/gui/tests.rs:711 |
| TOR-08-YN7t1Kz | The application shall save and reopen a project with zero differences in state | `docs/requirements/08-reliability.feature.md` | PASS | crates/app/src/gui/tests.rs:771 |
| TOR-08-DCa18VD | The application shall return to the exact matching state after undoing and redoing a sequence of edits | `docs/requirements/08-reliability.feature.md` | PASS | crates/app/src/gui/tests.rs:1080 |
| TOR-08-4IgNFBl | The application shall leave no half-written project file after a simulated power cut during a save | `docs/requirements/08-reliability.feature.md` | PASS | crates/project-store/src/atomic_write.rs:146 |
| TOR-08-HqCeiax | The application shall refuse to re-run or delete a locked run | `docs/requirements/08-reliability.feature.md` | PASS | crates/app/src/gui/tests.rs:926 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 8/8 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 7 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 358 passed, 0 skipped, 0 failed

### Highlights
- 🔧 TOR-08-jXiRL4l — fixed during wrapup: autosave overwrote the newest segment with the empty state while the recover prompt waited, so Recover lost the work.
- 🔧 TOR-08-YN7t1Kz — fixed during wrapup: a clean relaunch never loaded the project, so the first edit overwrote the saved file; the saved state now covers case setup and both histories.
- 🔧 TOR-08-4IgNFBl — fixed during wrapup: every one of 1,000 trials now cuts power during the save; `sync_all` precedes the rename.
- 🔧 TOR-08-HqCeiax — fixed during wrapup: run locking was dead code; Run History now refuses Re-run/Delete on a locked run.
- ✅ TOR-08-DCa18VD — passed as built; now also covered by an app-level 100-edit undo/redo test.
- ❌ The implementer handoff reported 0 deferrals; all 7 gaps were undisclosed.

### Conclusion
Every anchor now has an app-level test that drives `OrionApp` (frames, clicks, relaunch construction) or the real atomic writer with fault injection, and asserts the Then's outcome and texts. Source inspection confirms the GUI uses those paths. All quality gates pass.

### Manual verification performed: No

## Known Issues / Follow-ups

- Recovery times on the banner are shown in UTC (no time-zone library in the project).
- Re-run on an unlocked run starts a new solver run in the current case folder, not the run's own case folder.
