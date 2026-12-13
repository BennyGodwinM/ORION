# Epic 5SBgt9C: Geometry Import & Preparation

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-13
**Dependencies:** Epic mVeMcNZ (walking skeleton — app shell, Geometry Workspace reference screen)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the geometry-tree, patch-list, and domain/refinement form regions added to the existing Geometry Workspace (S-01) shell.

---

## Description

This epic adds the actual geometry capability on top of the Geometry Workspace shell the
walking skeleton shipped: importing an STL, running the watertight check and repair, naming
patches by selection, and defining the domain and refinement shapes. This is the first step of
Scenario 1 ("First Solve") in the ConOps, and the entry point for every later capability in
Phase 2 — nothing downstream can mesh or solve without a prepared geometry.

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-01-SSU1p1F | `docs/requirements/01-geometry.feature.md` |
| TOR-01-YJ2wc3w | `docs/requirements/01-geometry.feature.md` |
| TOR-01-aTvQGp0 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-Qok6h54 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-fYqRRO5 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-38BVSPM | `docs/requirements/01-geometry.feature.md` |
| TOR-01-HVR247g | `docs/requirements/01-geometry.feature.md` |
| TOR-01-Mni3Uff | `docs/requirements/01-geometry.feature.md` |
| TOR-01-uyJdbzz | `docs/requirements/01-geometry.feature.md` |

## Key Components

### Core (Rust)
- `crates/geometry/` — STL import, watertight check, repair (reduces open-edge loops, reports volume change), patch model, domain/refinement-shape model
- Project creation (name, unit system) wired to the project file format

### C++ interop
- STL/STEP reading and repair routed through `cpp/geometry-interop/` (OpenCASCADE)

### Frontend (on the skeleton's S-01 shell)
- Geometry tree view, watertight-check result display, "Repair" action
- Face/box picking in the 3D viewport, right-click "Name as patch" context menu
- Domain-box and "Add Refinement Box" form controls
