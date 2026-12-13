# Epic jNF7Dy7: Post-Processing

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-18
**Dependencies:** Epic YptOlU9 (Run Control & Monitoring — needs a run that can converge)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the Post-Processing screen (S-05): the cut-plane viewport interaction and the report preview.

---

## Description

This epic closes out ConOps Scenario 1: reading a converged run's fields, adding a cut plane,
reading off a point value, and exporting a short report. It also independently supports reading
a case the application did not run (e.g. from a plain WSL terminal), so results are never locked
to having used the GUI to solve.

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-05-jOrfkkV | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-z7SkUGs | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-7Bqk6Wh | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-QgkX7gX | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-NdYX1ws | `docs/requirements/05-post-processing.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-05 Post-Processing | `docs/product-vision-planning/ux/wireframes/S-05-post-processing.html` | loading / empty / error / populated |

## Key Components

### Core (Rust)
- `crates/post-processing/` — time-directory field reader (works on externally-run cases), cut-plane extraction, report generation (values + case metadata)

### Frontend
- `app/screens/post_processing.rs` (or equivalent) — Post-Processing (S-05): cut-plane viewport, point-pick readout, "Export Report…" action
