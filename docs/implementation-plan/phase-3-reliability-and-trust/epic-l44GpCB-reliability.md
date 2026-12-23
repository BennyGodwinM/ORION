# Epic l44GpCB: Reliability — Autosave, Crash Recovery, Project Integrity

**Phase:** 3 — Reliability & Trust
**Status:** Complete — 2026-11-18
**Dependencies:** Epic mVeMcNZ (walking skeleton — project file format, Geometry Workspace to edit and crash-test against)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the "Recover Project?" AlertDialog and its banner on the Geometry Workspace (S-01).

---

## Description

This epic makes the application safe for real use, independent of which capability the user is
in: autosave, crash detection and recovery, atomic writes, undo/redo state integrity, and run
locking. It implements ConOps Scenario 2 ("Recovering From a Crash") and the plan's stated
principle that autosave and atomic writes must exist before the many setup panels do. It only
depends on the walking skeleton, so it can be worked in parallel with the Phase 2 capability
chain.

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-08-EV9wIAO | `docs/requirements/08-reliability.feature.md` |
| TOR-08-9pSr1Ek | `docs/requirements/08-reliability.feature.md` |
| TOR-08-jXiRL4l | `docs/requirements/08-reliability.feature.md` |
| TOR-08-LkkHBWw | `docs/requirements/08-reliability.feature.md` |
| TOR-08-YN7t1Kz | `docs/requirements/08-reliability.feature.md` |
| TOR-08-DCa18VD | `docs/requirements/08-reliability.feature.md` |
| TOR-08-4IgNFBl | `docs/requirements/08-reliability.feature.md` |
| TOR-08-HqCeiax | `docs/requirements/08-reliability.feature.md` |

## Key Components

### Core (Rust)
- `crates/project-store/` — atomic project-file writes, autosave scheduler (60 s by default per REL-01, no UI interruption), crash/unclean-shutdown detection, recovery-segment application, run locking
- Fault-injection harness for the 1,000-simulated-power-cut and force-stop test batches (stub backend / test-only build)

### Frontend
- "Recover Project?" AlertDialog and recovery-banner wiring on the Geometry Workspace (S-01), reusing the skeleton's destructive-action pattern
