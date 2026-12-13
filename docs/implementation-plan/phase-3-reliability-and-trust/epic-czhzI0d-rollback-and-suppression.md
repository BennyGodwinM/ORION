# Epic czhzI0d: Roll Back & Suppress Every Kind of Change

**Phase:** 3 — Reliability & Trust
**Status:** Not Started
**Dependencies:** Epic notBBDU (Change History & Rollback — the change log, suppression engine and S-06 table this extends), Epic 5SBgt9C (Geometry Import & Preparation), Epic REIorbV (Mesh Generation & Quality Gate), Epic YptOlU9 (Run Control & Monitoring), Epic l44GpCB (Reliability — atomic writes, crash recovery), Epic KbcEj8T (Numerical Trust — credibility record)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-23
**Plan branch:** docs/epic-156-suppress-rollback
**Source:** Issue #156

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the new History & Trust controls (rollback, undo rollback, suppressibility text, snapshot-store size), and for the out-of-date-mesh text on the Mesh Workspace, Run & Monitoring and Post-Processing.

---

## Description

Since #49 the change history records geometry, patch, domain, box, material-point and mesh-setting
edits, but suppression only rebuilds Case Setup values, and there is no roll-back at all
(PHY-36 to PHY-38, UIX-11). This epic makes every recorded kind suppressible, adds roll-back to any
point with undo, and does it the only way that can be exact: a **snapshot of the case after every
recorded change**, stored in the project (plain text, large files such as geometry stored once by
content hash), replayed from — never reconstructed from the human-readable history labels, which
by design (#49) hold no paths or JSON. A suppression or roll-back that changes what an existing
mesh was built from marks the mesh and every result built on it as out of date (numerical trust),
Run is refused until the user meshes again, and a roll-back is refused while a job runs and is
all-or-nothing across a crash.

The four existing suppression requirements (TOR-06-iTPXv3J, TOR-06-XJQfbcf, TOR-06-yOALijI,
TOR-06-gIrS165) are owned by Epic notBBDU, which is Complete and keeps them (a Complete epic's
anchors are never edited). This epic extends the same behaviour to every other recorded kind, and
the requirements below are the acceptance criteria for that extension; their code is the same
suppress-and-replay engine in `crates/change-history`.

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-06-emazp5M | `docs/requirements/06-change-history.feature.md` |
| TOR-06-9hxOvqI | `docs/requirements/06-change-history.feature.md` |
| TOR-06-nwapp4B | `docs/requirements/06-change-history.feature.md` |
| TOR-06-q2GCtyK | `docs/requirements/06-change-history.feature.md` |
| TOR-06-sbcGu8z | `docs/requirements/06-change-history.feature.md` |
| TOR-06-tMERj3f | `docs/requirements/06-change-history.feature.md` |
| TOR-06-iTokSQT | `docs/requirements/06-change-history.feature.md` |
| TOR-06-feyOd4Z | `docs/requirements/06-change-history.feature.md` |
| TOR-06-kfpL0JN | `docs/requirements/06-change-history.feature.md` |
| TOR-06-saEGFwr | `docs/requirements/06-change-history.feature.md` |
| TOR-06-cBTXGNl | `docs/requirements/06-change-history.feature.md` |
| TOR-06-xNpQNiR | `docs/requirements/06-change-history.feature.md` |
| TOR-06-rQSTdKm | `docs/requirements/06-change-history.feature.md` |
| TOR-06-0qWIpUu | `docs/requirements/06-change-history.feature.md` |
| TOR-06-qWNiC3n | `docs/requirements/06-change-history.feature.md` |
| TOR-06-7j3FtMm | `docs/requirements/06-change-history.feature.md` |
| TOR-06-CGM1u0g | `docs/requirements/06-change-history.feature.md` |
| TOR-06-EA4pCRv | `docs/requirements/06-change-history.feature.md` |
| TOR-06-xudsVCW | `docs/requirements/06-change-history.feature.md` |
| TOR-06-1nZkFiD | `docs/requirements/06-change-history.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-06 History & Trust | `docs/product-vision-planning/ux/wireframes/S-06-history-trust.html` | extends — Change History table: per-row "Roll back to here" and "Undo rollback", "Rolled back" marking, "Can be suppressed" / "Cannot be suppressed: <reason>" text on every row, dependency dialogs for every kind, snapshot count and store size; loading / empty / error / populated |
| S-02 Mesh Workspace | `docs/product-vision-planning/ux/wireframes/S-02-mesh-workspace.html` | extends — out-of-date-mesh text naming the change, with "Mesh" as the next action; populated |
| S-04 Run & Monitoring | `docs/product-vision-planning/ux/wireframes/S-04-run-monitoring.html` | extends — out-of-date-mesh text and the refused-Run message; error / populated |
| S-05 Post-Processing | `docs/product-vision-planning/ux/wireframes/S-05-post-processing.html` | extends — out-of-date-results text; populated |

`docs/product-vision-planning/ux/screens.md` is updated by this epic with the new S-06 controls
(rows and Primary actions, Data shown) and the out-of-date text on S-02, S-04 and S-05; the S-06
wireframe is extended to match.

## Key Components

### Core (Rust)
- `crates/project-store/` — the snapshot store: a snapshot file per recorded change (plain text, no absolute paths) under the project folder, large files (geometry STL/STEP) stored once by content hash and referenced from snapshots; written with `atomic_write`; the store's size and count. Roll-back and suppression apply a snapshot as one all-or-nothing step (stage, then atomic swap, with a journal so a crash mid-way recovers to the state before it).
- `crates/change-history/src/lib.rs` — entry kinds beyond `field_edit` become suppressible (`is_suppressible`, `META_KINDS`): geometry import/replace, patch create/rename/delete, domain, refinement box, material point, mesh setting; new meta kinds `rollback` and `rollback_undo` (never replayed, never themselves rolled back); rolled-back entries marked and audit-only; cross-kind dependency detection (`dependents_of`: a patch or boundary condition on a geometry import, a mesh setting on a box); the suppressibility text and reason per row.
- `crates/app/src/state_history.rs` and `crates/app/src/project_state.rs` — `changes()` classifies each edit by kind and takes a snapshot after it; `ProjectState` capture/apply and `fingerprint` give the **state comparison** (0 differences) used by roll-back, undo and the out-of-date mark.
- `crates/numerical-trust/` — the credibility record carries the "built on an out-of-date mesh" flag.

### Frontend
- `crates/app/src/screens/history_trust.rs` — S-06: "Roll back to here", "Undo rollback", "Rolled back" rows, "Can be suppressed" / "Cannot be suppressed: <reason>", dependency dialogs for every kind, snapshot count and store size in MB, refusals while a job runs.
- `crates/app/src/gui.rs` — the Run refusal on an out-of-date mesh (the message names the change and says: click "Mesh" on the Mesh Workspace (S-02)); refusal of roll-back and suppression while the mesher or solver runs (names the job and how to stop it); keyboard and focus behaviour of the new dialogs (modal Tab containment, focus return).
- `crates/app/src/screens/mesh_workspace.rs`, `run_monitoring.rs`, `post_processing.rs`, `credibility_record.rs` — the out-of-date text on S-02, S-04, S-05 and the credibility record.
- `docs/product-vision-planning/ux/screens.md` and `wireframes/S-06-history-trust.html` — updated for the new controls.

### Tests
- Keys-only and `egui::Context` tests for every Then clause; state-comparison tests (roll back to k, undo, suppress 3 of 10 equals a case built by hand); a force-stop test of a rollback in progress (relaunch recovers the earlier state); a size test for the content-addressed store; a real-file project round trip. No mocking of the project's own formats.
