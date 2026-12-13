# Epic wrFr73e: Mesh Resolution — Base Cell Size, Surface Levels & Refinement Zones

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-23
**Dependencies:** Epic REIorbV (Mesh Generation & Quality Gate — the mesh pipeline, Mesh Check table, and override this epic changes), Epic 5SBgt9C (Geometry Import & Preparation — named patches, domain, and refinement boxes), Epic cWg5k62 (Geometry, Mesh & Run Depth — layer settings and the Layer Coverage report the validation reads)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-22
**Plan branch:** docs/add-mesh-resolution
**Source:** Issue #55

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the Mesh Workspace (S-02) mesh-resolution controls: the "Base cell size" field with the achieved per-axis size, the per-patch "Min level" / "Max level" table with its "derived from the geometry" labels, the Refinement Zones list with "Add Zone" (Box / Sphere / Cylinder / Closed surface) and a "Level" field per zone, and the "Named patches" failure in the Mesh Check table.

---

## Description

Default meshing never resolves the body (issue #55, P0). `case_writer.rs` builds the background
block from a fixed `BACKGROUND_CELLS_PER_AXIS = 20` across the whole domain (cells of about
1550 × 1005 × 1005 mm for a 1000 mm wing in a 31-chord domain). It also writes
`level (0 0)` for every surface and refinement box. The wing never intersects a cell, and the
mesh keeps only the `domain` patch. The quality gate still passes, so Case Setup unlocks with
no wall patch to assign. This blocks every downstream on-screen requirement: patch roles, run,
post-processing, and GCI.

This epic makes mesh resolution a user input with visible, validated defaults:
- **Base cell size (MSH-09):** the user sets a global base cell size. Each domain axis is
  divided into ceil(length / base) cells, and the achieved size is shown per axis.
- **Surface levels (MSH-09):** each named patch has its own min/max surface refinement level.
- **Refinement zones (MSH-10):** box, sphere, cylinder, and closed-surface zones, each with its
  own level. The Geometry Workspace's existing refinement boxes appear as box zones.
- **Defaults derived from the geometry:** shown as editable values, labelled as derived, and
  chosen so that every named patch is resolved. They are recorded in the change history when a
  run uses them. They are never applied silently.
- **Named patches gate:** a new mesh check fails when any patch named on the Geometry Workspace
  ends with 0 faces. It names the patch, the cause, and the next action, and it cannot be
  overridden. The existing override (superseded by TOR-02-JUj2d4X, CR-v5kztRF) is narrowed to
  match.
- **Domain pre-mesh check:** meshing is blocked up front when the domain does not strictly
  enclose every named patch (an upstream or downstream distance of 0 or less).

**Out of scope:** MSH-12 distance shells are deferred to issue #76 (PM decision on PR #75).
MSH-11 per-zone growth ratio and layer settings stay in Phase 5. The CLI has no meshing path,
so headless mode is not affected.

**Reference case:** every anchor uses the wing box in `docs/requirements/fixtures/wing-box.md`:
box (0,0,0)–(1000,100,200) mm, domain (-10000,-10000,-10000)–(21000,10100,10200) mm,
`nCellsBetweenLevels 3`. With a 250 mm base, the background is 124 × 81 × 81 cells
(achieved 250.000 / 248.148 / 249.383 mm). Cell size at a surface is measured on the
castellated mesh, before snapping, from the `cellLevel` field that `snappyHexMesh -writeLevel`
writes.

**Validation runs against the real solvers, not the stub backend.** The wing box is meshed on
OpenFOAM v2406 (`/usr/lib/openfoam/openfoam2406/etc/bashrc`) and OpenFOAM 11
(`/opt/openfoam11/etc/bashrc`) in WSL `Ubuntu`, in a scratch folder (never
`%TEMP%\orion-case`). On each version, all three of these must hold:
- `constant/polyMesh/boundary` has `wing` with more than 0 faces.
- The castellated `cellLevel` at the wing equals the target (level 5 gives 7.8125 / 7.7546 /
  7.7932 mm within 1%).
- The snappyHexMesh layer-addition report is populated for `wing`.

If Epic 5VCJdAl (Settings > OpenFOAM, issue #48) has merged by then, the validation runs use its
installation selection.

**Defaults rule (a starting point, to be confirmed by the validation run).** These are inputs to
the implementation, not requirement text:
- Base cell size: the geometry's largest bounding-box extent ÷ 2.
- Each named patch: the smallest Max level for which base ÷ 2^level ≤ that patch's smallest
  bounding-box extent ÷ 10. Min level = Max level. (As built: the planned Min = Max − 1 would
  leave flat faces at Min, since snappyHexMesh applies Max only at sharp features. For the wing
  box that is 500 ÷ 32 = 15.6 mm, over the 10 mm limit, so Min equals Max.)

For the wing box that gives a 500 mm base and level 6 (about 7.8 mm), which meets
TOR-02-uCWaKpo's ≤ 10 mm. The default box-zone level is 2 (TOR-02-5mrbAla). `maxGlobalCells` /
`maxLocalCells` must be raised above the current 2 000 000 / 1 000 000 if the reference meshes
need it, and the change stated in the handoff.

**Near-surface refinement (as built; part of TOR-02-uCWaKpo and TOR-02-lPT1Yub).** The surface
levels are reached through snappyHexMesh's surface refinement. On real v2406 that alone lost the
100 mm wing at the 500 mm default base: it found the wing at level 1, then marked 0 cells at
level 2, because the children's centre-to-centre segments missed the thin body. So, with the
surface levels, ORION also writes a graded `mode distance` refinement on the geometry
surface: level k within one parent-cell size (base ÷ 2^(k−1)), for k up to the lowest surface Min
level (`case_writer::near_surface_refinement`).

This is how the surface levels the user sets are reached. It is what makes TOR-02-uCWaKpo's
"defaults that resolve every named patch" and TOR-02-lPT1Yub's "surface cells at level L" hold
on a real mesh. It is not MSH-12's user-configurable distance shells, which stay deferred to
#76. It is never applied unseen:
- S-02 lists it under the surface levels as "Near-surface refinement (added automatically so the
  surface levels are reached): level 6 within 15.625 mm, …", recomputed as the fields change;
- each run's change-history entry records it with the base cell size and levels.

With every surface at level 0, nothing is added.

**Security:** zone names, STL paths, and patch names reach `snappyHexMeshDict` only through the
existing `is_valid_openfoam_word` check, or as validated numbers. A closed-surface zone's STL is
copied into `constant/triSurface/` under a generated, validated file name, never the user's
path. Every new numeric field is checked for finite values and range before a dict is written,
both on screen and again in `write_case` (hand-edited project files are untrusted input).

**Coordination:** Epic 5VCJdAl also edits `screens/mesh_workspace.rs` (error banners). Merge
whichever epic lands second on top of the first and re-run its tests. `block_mesh_dict_text`'s
scale handling was changed by #38/#39 (the `LengthUnit` work); keep that behavior and only
replace the fixed cell count.

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-02-92ZLqEt | `docs/requirements/02-meshing.feature.md` |
| TOR-02-uCWaKpo | `docs/requirements/02-meshing.feature.md` |
| TOR-02-YcWdTQp | `docs/requirements/02-meshing.feature.md` |
| TOR-02-lPT1Yub | `docs/requirements/02-meshing.feature.md` |
| TOR-02-MJCfHfs | `docs/requirements/02-meshing.feature.md` |
| TOR-02-5mrbAla | `docs/requirements/02-meshing.feature.md` |
| TOR-02-vxorSeC | `docs/requirements/02-meshing.feature.md` |
| TOR-02-EioUsOx | `docs/requirements/02-meshing.feature.md` |
| TOR-02-nR3Jm1M | `docs/requirements/02-meshing.feature.md` |
| TOR-02-JUj2d4X | `docs/requirements/02-meshing.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-02 Mesh Workspace | `docs/product-vision-planning/ux/wireframes/S-02-mesh-workspace.html` | extends — mesh-resolution controls (base cell size, per-patch levels, refinement zones), the achieved per-axis size, field and zone validation errors, the domain pre-mesh block, and the "Named patches" failure with no override |

## Key Components

### Meshing crate (`crates/meshing/`)
- `src/case_writer.rs`:
  - Remove `BACKGROUND_CELLS_PER_AXIS`. `MeshSettings` gains `base_cell_size`, a per-patch
    `surface_levels: Vec<PatchLevels { patch, min, max, derived }>`, and
    `zones: Vec<RefinementZone>`, all serde-defaulted for old project files.
  - `block_mesh_dict_text` writes `ceil(L / base)` cells per axis.
  - `snappy_hex_mesh_dict_text` writes per-region levels, `searchableBox`,
    `searchableSphere`, `searchableCylinder`, and `triSurfaceMesh` zone geometry with
    `refinementRegions { <zone> { mode inside; levels ((1e15 <level>)); } }`.
  - `validate()` covers base > 0 and finite, levels 0–`MAX_SURFACE_LEVEL`, min ≤ max, and zone
    geometry.
  - Add a pure `achieved_cell_size(domain, base) -> [f64; 3]` for S-02.
  - Keep the `LengthUnit` scale handling as it is.
- New `src/resolution_defaults.rs`: geometry-derived defaults (base cell size, per-patch levels)
  as a pure, unit-tested function.
- New `src/refinement_zone.rs`: the `RefinementZone` enum (Box, Sphere, Cylinder,
  ClosedSurface) with validation that names the problem and the fix (TOR-02-vxorSeC), plus a
  point-in-zone test that the measurement helpers use.
- `src/runner.rs`: run `snappyHexMesh` with `-writeLevel` so `cellLevel` exists for measurement
  and post-mesh checks.
- New `src/patch_faces.rs`: read `constant/polyMesh/boundary` and return each patch's `nFaces`.
  It feeds the "Named patches" check (TOR-02-EioUsOx).
- `src/quality_parser.rs` / `QualityCheck`: add the "Named patches" check, with a
  non-overridable flag and the per-patch message.
- `src/suggested_fix.rs`: update it for per-patch levels; a level fix now targets the failing
  patch.

### App (`crates/app/`)
- `src/screens/mesh_workspace.rs`:
  - "Base cell size" field with the achieved X/Y/Z size.
  - Per-patch "Min level" / "Max level" table with "derived from the geometry" labels.
  - Refinement Zones list with "Add Zone" and a "Level" per zone ("Default: 2" until edited).
  - Inline field errors with focus on the first invalid field, and no mesh process on invalid
    input.
  - The domain-encloses-patches pre-mesh block (TOR-02-nR3Jm1M).
  - The "Named patches" failure, with "Override…" hidden while it fails (TOR-02-EioUsOx,
    TOR-02-JUj2d4X).
- `src/screens/geometry_workspace.rs`: refinement boxes flow into the zone list as box zones
  (TOR-02-5mrbAla). The domain upstream/downstream values are checked by the pre-mesh block.
- `src/project_state.rs`: persist the new `MeshSettings` fields, validate them on load, and keep
  old project files loading.
- `src/gui.rs`: pass zones to `begin_mesh`. A mesh run writes a change-history entry recording
  the base cell size, the levels, and whether each value was a geometry-derived default
  (TOR-02-uCWaKpo).
- **Retarget the superseded ID:** TOR-02-JUj2d4X succeeds TOR-02-U0wFzhR (CR-v5kztRF).
  `tor-lifecycle sweep TOR-02-U0wFzhR` lists 8 citations to retarget: `gui.rs:1542`, and
  `mesh_workspace.rs` lines 110, 618, 884, 1009, 2257, and 2286 (including the override tests).
  Add a test for the case the old ID never covered: the Named patches failure offers no
  override.

### Tests
- Unit tests in `crates/meshing` for:
  - the ceil rounding and achieved size (124/81/81 for the wing box);
  - the defaults rule;
  - zone validation messages;
  - dict text for each zone shape;
  - boundary `nFaces` parsing, including a patch missing from the file.
- `egui::Context` tests in `mesh_workspace.rs` for field errors and focus (TOR-02-YcWdTQp,
  TOR-02-vxorSeC), the default labels, the hidden override, and the pre-mesh block.
- The stub backend's integration path writes a `boundary` with `wing` at 0 faces, to exercise
  the gate end to end.
- **Real-solver validation (v2406 and 11):** meshes the wing box fixture and asserts:
  - `wing` faces > 0;
  - castellated `cellLevel` = target with edge sizes within 1% (TOR-02-lPT1Yub, TOR-02-uCWaKpo);
  - zone cell sizes and the base-size region (TOR-02-MJCfHfs, TOR-02-5mrbAla);
  - the Named patches failure with a 20000 mm base (TOR-02-EioUsOx);
  - a populated layer report.

  The results and logs go in `docs/verification/`.
