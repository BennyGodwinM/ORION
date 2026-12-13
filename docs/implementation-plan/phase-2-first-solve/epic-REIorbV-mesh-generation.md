# Epic REIorbV: Mesh Generation & Quality Gate

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-18
**Dependencies:** Epic 5SBgt9C (Geometry Import & Preparation — needs named patches and a defined domain)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the Mesh Workspace screen (S-02): the mesh-check table, cell-highlight interaction, and the override confirmation.

---

## Description

This epic generates a mesh via blockMesh and snappyHexMesh and gates solving behind an automated
mesh-quality check — the plan's stated principle that no solve ever runs on a mesh whose quality
problems were not seen and consciously accepted (ConOps Scenario 3). It introduces the Mesh
Workspace (S-02).

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-02-yyvFKQN | `docs/requirements/02-meshing.feature.md` |
| TOR-02-eWkXWt8 | `docs/requirements/02-meshing.feature.md` |
| TOR-02-8ZWRzWX | `docs/requirements/02-meshing.feature.md` |
| TOR-02-O3QQncJ | `docs/requirements/02-meshing.feature.md` |
| TOR-02-Yo3vqyT | `docs/requirements/02-meshing.feature.md` |
| TOR-02-tJ0k0k0 | `docs/requirements/02-meshing.feature.md` |
| TOR-02-hE7TqDN | `docs/requirements/02-meshing.feature.md` |
| TOR-02-U0wFzhR | `docs/requirements/02-meshing.feature.md` |

> **Note (2026-11-22):** TOR-02-U0wFzhR was superseded by TOR-02-JUj2d4X in CR-v5kztRF
> (`docs/requirements/changes/2026-11-22-v5kztRF.toml`): a failed "Named patches" check cannot
> be overridden. This epic was verified against U0wFzhR and keeps it as its historical anchor;
> JUj2d4X is delivered by Epic wrFr73e (mesh resolution).

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-02 Mesh Workspace | `docs/product-vision-planning/ux/wireframes/S-02-mesh-workspace.html` | loading / empty / error / populated |

## Key Components

### Core (Rust)
- `crates/meshing/` — blockMesh/snappyHexMesh wrappers (driven through the WSL2 bridge / stub backend from the skeleton), mesh-quality check parsing, documented suggested-fix rule set, override recording into the change-history store

### Frontend
- `app/screens/mesh_workspace.rs` (or equivalent) — Mesh Workspace (S-02): progress indicator with cancel, Mesh Check table, viewport cell-highlighting on a failed-check click, "Suggested Fix" card, "Override…" AlertDialog
