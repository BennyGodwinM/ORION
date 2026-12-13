# Epic notBBDU: Change History & Rollback

**Phase:** 3 — Reliability & Trust
**Status:** Complete — 2026-11-18
**Dependencies:** Epic OD4mavv (Case Setup Wizard — needs field-level edits worth recording)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the History & Trust screen (S-06): the Change History table and the dependency-conflict dialog. This epic builds the S-06 shell; Epic KbcEj8T (Numerical Trust) later adds its convergence-study and credibility-record regions to this same screen.

---

## Description

This epic records every edit to a case and lets any single one be suppressed and replayed without
redoing unrelated work (ConOps Scenario 5) — including detecting and surfacing a dependency
between changes rather than silently breaking one. It introduces the History & Trust screen
(S-06), whose base layout (the Change History table) this epic owns; Epic KbcEj8T extends the
same screen with the mesh-convergence and credibility-record regions.

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-06-euXu5ZG | `docs/requirements/06-change-history.feature.md` |
| TOR-06-4WlJ8AX | `docs/requirements/06-change-history.feature.md` |
| TOR-06-iTPXv3J | `docs/requirements/06-change-history.feature.md` |
| TOR-06-XJQfbcf | `docs/requirements/06-change-history.feature.md` |
| TOR-06-yOALijI | `docs/requirements/06-change-history.feature.md` |
| TOR-06-gIrS165 | `docs/requirements/06-change-history.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-06 History & Trust | `docs/product-vision-planning/ux/wireframes/S-06-history-trust.html` | loading / empty / error / populated (Change History region only — the convergence-study and credibility-record regions are Epic KbcEj8T) |

## Key Components

### Core (Rust)
- `crates/change-history/` — ordered change log (field, old value, new value, timestamp), suppress-and-replay engine, dependency-graph detection between changes

### Frontend
- `app/screens/history_trust.rs` (or equivalent) — History & Trust (S-06): Change History table, "Suppress this change" action, dependency-conflict AlertDialog
