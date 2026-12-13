# Epic hjPfSiw: Distance Refinement Shells — Graded Cell Size Outward from the Surface

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-23
**Dependencies:** Epic wrFr73e (Mesh Resolution — the Mesh Workspace resolution panel, the automatic near-surface refinement, `MeshSettings`, and the surface levels this epic builds on)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-23
**Plan branch:** docs/add-distance-refinement-shells
**Source:** Issue #76

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the Mesh Workspace (S-02) refinement shells section: the "Use refinement shells" checkbox, the three labelled shell fields with their error text, the shells list, and the read-only automatic near-surface row.

---

## Description

MSH-12 (P0): the application builds distance-based refinement shells, each growing outward from
a surface at a ratio the user sets, so cell size grades from fine at the body to coarse far away
without the user hand-writing snappyHexMesh dictionaries. It was deferred from the mesh
resolution epic (issue #55) by PM decision and is planned here from issue #76 and the eight
requirements the owner-delegated PM approved.

The user sets, on the Mesh Workspace (S-02), a **Shell inner distance**, a **Growth ratio**, and
a **Shell count** (at most 5). Shell k reaches distance d0·r^(k−1) at level (surface Max level −
k). For the wing box with Max level 5, d0 = 100 mm, ratio 5 and 3 shells, that is 100 mm (0.1
chord) at level 4, 500 mm (0.5 chord) at level 3, and 2500 mm (2.5 chords) at level 2. The
decisions that shape the work:
- **Per surface.** One `refinementRegions … mode distance` entry for the geometry. Per-patch
  shells are out of scope.
- **Union with the automatic block.** The mesh already carries an automatic near-surface
  `mode distance` entry under the same key (`case_writer::near_surface_refinement`, added so the
  surface levels are reached). The written entry has, at each distance, the higher of the two
  levels. The automatic levels stay visible on S-02 as a separate read-only row.
- **Off by default.** A "Use refinement shells" checkbox, fields empty when turned on (no
  invented defaults), and a project saved before this epic opens with shells off, so existing
  meshes do not change.
- **Cell-count guard.** Shells multiply cells quickly. Before any process starts, the cell
  count is estimated; above the case's `maxGlobalCells` (50000000) meshing is refused with the
  estimate, the limit and the fix.
- **Chord** is the geometry's X extent (the definition the domain box uses), shown on S-02.
- **Recorded.** Each mesh run's change-history entry records the shells it used, or that they
  were off.

**Out of scope:** per-patch shells; MSH-11 per-zone growth ratio and layer settings (Phase 5);
the Case Setup flow direction (the shells, like the domain, assume +X is the chord axis).

**Reference case:** every anchor uses the wing box in `docs/requirements/fixtures/wing-box.md`
(chord 1000 mm, base 250 mm, `nCellsBetweenLevels 3`). MSH-12.1 is measured on the castellated
mesh, before snapping, from the `cellLevel` field, **on OpenFOAM v2406 and on OpenFOAM 11**.

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-02-ejYjM26 | `docs/requirements/02-meshing.feature.md` |
| TOR-02-YpaSDLh | `docs/requirements/02-meshing.feature.md` |
| TOR-02-UBV5rQX | `docs/requirements/02-meshing.feature.md` |
| TOR-02-xKYbvAw | `docs/requirements/02-meshing.feature.md` |
| TOR-02-K2a4FJF | `docs/requirements/02-meshing.feature.md` |
| TOR-02-EOJS2ka | `docs/requirements/02-meshing.feature.md` |
| TOR-02-nzsfaB6 | `docs/requirements/02-meshing.feature.md` |
| TOR-02-WZVw1wj | `docs/requirements/02-meshing.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-02 Mesh Workspace | `docs/product-vision-planning/ux/wireframes/S-02-mesh-workspace.html` | extends — the "Refinement shells" section (off, on with empty fields, populated with the shells list, error next to a field), and the read-only automatic near-surface row |

## Key Components

### Meshing crate (`crates/meshing`)
- `src/refinement_shells.rs` (new): `ShellSettings` (inner distance, growth ratio, count), the
  shell levels (distance d0·r^(k−1) at level Max level − k), validation with the exact
  messages of TOR-02-K2a4FJF (empty, distance ≤ 0, ratio ≤ 1, count outside 1–5, a level below
  0), the union of the shell levels with the automatic block (the higher level at each
  distance), and the cell-count estimate against `maxGlobalCells` (TOR-02-EOJS2ka).
- `src/case_writer.rs`: `MeshSettings` gets `shells` (`#[serde(default)]`, so older projects
  load with none); the `refinementRegions` writer (now `near_surface_refinement` only) writes
  the merged single `mode distance` entry for the geometry (TOR-02-UBV5rQX); `validate()` and
  `write_case` refuse invalid shells; the literal `maxGlobalCells 50000000` becomes one named
  constant the estimate shares.
- `tests/real_solver_wing_box.rs`: the real check of TOR-02-xKYbvAw on v2406 and OpenFOAM 11
  (`cellLevel` bands at 0.1, 0.5 and 1.0 chord within one level, using the helpers already
  there), plus the written-dict check of TOR-02-UBV5rQX.

### Application (`crates/app`)
- `src/screens/mesh_resolution.rs`: `ResolutionPanel` gets the checkbox, the three drafts, the
  shells list (mm and chords) and the chord line (TOR-02-ejYjM26, TOR-02-YpaSDLh); the
  read-only automatic row already shown stays; `parse_for_mesh` validates shells, shows the
  message next to the field and moves focus (TOR-02-K2a4FJF); `history_description` records the
  shells or "Refinement shells: off" (TOR-02-WZVw1wj).
- `src/screens/mesh_workspace.rs`: `begin_mesh` refuses with the named cell-count message and
  starts no process (TOR-02-EOJS2ka).
- `src/project_state.rs`: the shells ride in the saved `mesh_settings`; a project saved without
  them opens with shells off (TOR-02-nzsfaB6).
- `src/screens/mesh_workspace_resolution_tests.rs`, `src/gui/tests.rs`: the on-screen tests for
  each anchor (fields, list, validation text and focus, refusal, save and reopen, history).

### Docs
- `docs/design-notes.md`: a decision for the merge rule (union, highest level wins) and why the
  automatic block stays visible.
