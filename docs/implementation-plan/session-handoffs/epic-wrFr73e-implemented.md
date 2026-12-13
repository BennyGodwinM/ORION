# Epic wrFr73e (mesh-resolution) — Implemented

## What Was Built

Mesh resolution is now a set of user inputs on the Mesh Workspace (S-02), with geometry-derived
defaults that are shown, labelled, and recorded in the change history:
- a global base cell size (the background block is ceil(L / base) cells per axis, and the
  achieved size is shown per axis);
- per-surface Min/Max refinement levels;
- box, sphere, cylinder, and closed-surface refinement zones, with the S-01 refinement boxes as
  zones whose level is shown as "Default: 2".

Meshing is blocked up front when the domain does not enclose every named patch. A new
"Named patches" check fails, with no override, when a named patch ends up with 0 faces. That is
issue #55's failure mode: it is now caught, and the defaults no longer produce it. All of this is
validated on real OpenFOAM v2406 and OpenFOAM 11
(`docs/verification/wrFr73e-real-solver-2026-11.md`).

## Deferrals

Count: 0

None

## Key Files

| File | Change |
|---|---|
| `crates/meshing/src/case_writer.rs` | `MeshSettings` holds the base cell size, per-surface `PatchLevels`, zones, and S-01 box levels; a pre-#55 file's global levels are read as `legacy_level_*`. `domain_bounds`, `background_cells` (ceil rounding), `surface_regions`, `named_patches_with_faces`, `patch_outside_domain`. The dict writes per-region levels, zone geometry under generated keys, the graded near-surface distance shell, `nCellsBetweenLevels 3`, and raised cell limits. `validate` and `validate_stored` give the TOR texts. |
| `crates/meshing/src/refinement_zone.rs` (new) | `RefinementZone`/`ZoneShape`, validation with the TOR texts, `contains`, `display_name` |
| `crates/meshing/src/resolution_defaults.rs` (new) | The geometry-derived defaults: base = largest extent ÷ 2; level = smallest L with base / 2^L ≤ smallest extent ÷ 10; Min = Max |
| `crates/meshing/src/patch_faces.rs` (new) | `constant/polyMesh/boundary` reader and the "Named patches" check |
| `crates/meshing/src/cell_level.rs` (new) | `cellLevel` reader for the real-solver measurement |
| `crates/meshing/src/quality_parser.rs` | `QualityCheck.overridable_blocked`, `.problem`; `NAMED_PATCHES` |
| `crates/meshing/src/runner.rs` | `decomposePar -force`; `clear_previous_mesh` before blockMesh; the reconstruct program chosen by the installation's version (`reconstruct_program`); takes the `OpenFoamInstallation` |
| `crates/meshing/src/layer_coverage.rs` | Parses v2406's `target mesh` layer table |
| `crates/meshing/src/suggested_fix.rs` | The level bump now applies per surface |
| `crates/meshing/tests/real_solver_wing_box.rs` (new) | Five `#[ignore]` real-solver tests, each run on v2406 and on 11 |
| `crates/meshing/tests/golden/issue-38/*` | Re-blessed: computed cell counts, levels 6/6, the S-01 box zone, the distance shell, the raised cell limits |
| `crates/app/src/screens/mesh_resolution.rs` (new) | The "Mesh resolution" panel: fields, derived labels, sync with the geometry, parsing with field errors and focus, change-history text |
| `crates/app/src/screens/mesh_workspace.rs` | Panel wiring. `begin_mesh` adds the parse, domain block, history entry, and Named patches check. Override is blocked on a non-overridable failure. Re-mesh in the Populated state. Retargeted TOR-02-U0wFzhR → TOR-02-JUj2d4X. |
| `crates/app/src/screens/mesh_workspace_resolution_tests.rs` (new) | egui-frame tests for each TOR |
| `crates/app/src/gui.rs` | Syncs the panel with the geometry and unit each frame; passes the project to `begin_mesh`; handles "Browse…" for a closed-surface zone |
| `crates/app/src/project_state.rs` | Saves and restores the resolution fields; `validate_stored` |
| `docs/verification/wrFr73e-real-solver-2026-11.md`, `wrFr73e-s02-*.jpg` | Real-solver and on-screen evidence |
| `docs/design-notes.md` | Citation retargeted to TOR-02-JUj2d4X |

## Spec Deviations

| TOR ID | As-Written | As-Implemented | Reason |
|---|---|---|---|

(none: every anchor's Given/When/Then is met as written)

## Key Decisions

- **Derived Min level = Max level.** The spec's starting rule (Min = Max − 1) would have left the
  wing's flat faces at 15.6 mm, over TOR-02-uCWaKpo's 10 mm, because snappyHexMesh applies Max only
  at sharp features. The spec's note is updated.
- **Graded near-surface distance shell.** On real v2406, at a 500 mm base, surface refinement
  alone found the 100 mm-thick wing at level 1 and then lost it ("0 cells marked"), because the
  child cells' centre-to-centre segments missed it. `case_writer` now also writes a `mode
  distance` refinement on the geometry surface: one parent-cell size per level, up to the
  surface-wide Min level. The user's surface levels are unchanged. This is not MSH-12's
  user-configurable shells, which remain deferred to #76.
  - It is shown on S-02 ("Near-surface refinement (added automatically so the surface levels
    are reached): level 6 within 15.625 mm, …") and recorded in each run's change-history entry.
  - It is traced in the spec as part of TOR-02-uCWaKpo / TOR-02-lPT1Yub (PR #86 review).
- **PR #86 review fixes:**
  - Min/Max level labels name the patch.
  - "Remove" on a zone asks first, with Cancel as the default and Escape cancelling.
  - The zones list has an empty-state text.
  - A project with no folder is not meshed, with a named fix, so every run is recorded.
  - `clear_previous_mesh` documents that it deletes unreconstructed parallel results, since
    re-meshing invalidates them.
- **Measurement on the castellated mesh with `writeFlags (scalarLevels)`.** Neither v2406 nor 11
  has the `snappyHexMesh -writeLevel` option that TOR-02-lPT1Yub's Then names. Both write the
  same `cellLevel` field with that dict entry. The app's own pipeline does not write levels. The
  measured quantity is unchanged; the wording is a reword candidate
  (`/peak-workflow:capture-requirements TOR-02-lPT1Yub`).
- **The domain-encloses-patches check lives in `meshing::case_writer`**, not `geometry::domain`
  as the plan said. It needs the patch-to-face ownership that `case_writer` already computes.
- **Zones and S-01 boxes use generated dict keys** (`zone<i>`, `geometryBox<i>`). A
  closed-surface STL is re-parsed and re-written as `zone<i>.stl` in metres, so no user text or
  path reaches the case.
- **`maxLocalCells`/`maxGlobalCells`** are raised to 10,000,000 / 50,000,000. The 2 M cap would
  stop the reference meshes (1.4 M castellated cells in the zones case).
- **Legacy projects.** A project file with the old global `surface_level_min/max` loads; the pair
  becomes each surface's user levels on the first sync.
- **Real-backend runner fixes made here** (each blocked this epic's validation):
  - OpenFOAM 11's `reconstructParMesh` only prints that it has been superseded. The runner now
    picks the program from the installation's version (`runner::reconstruct_program`):
    `reconstructPar -constant` on OpenFOAM 11, `reconstructParMesh -constant` on v2406.
  - After #78, `run_mesh_sequence` and `begin_mesh` take the chosen `OpenFoamInstallation`.
  - `decomposePar -force` and clearing the previous mesh make re-meshing work on the real
    backend.
- **Issues filed for bugs found but outside this epic:**
  - #81: the gate fails on `-allGeometry` concave cells; P1.
  - #82: a core count of 1 aborts snappyHexMesh.
  - #83: "Add Refinement Box" is sized to the body, so it refines no fluid cells.
- Design skills used: `frontend-design:frontend-design`.

## TOR Coverage (self-assessment)

Implementer's own assessment; `/peak-workflow:wrapup-epic` re-verifies independently.

| TOR | Verdict | Test (impl) |
|---|---|---|
| TOR-02-92ZLqEt | PASS | `case_writer.rs` `test_tor_02_92zlqet_wing_box_base_250mm_gives_124_81_81_cells`; `mesh_workspace_resolution_tests.rs` `test_tor_02_92zlqet_shows_achieved_size_per_axis`, `…_remesh_from_populated_state_uses_edited_base`; real `real_tor_02_lpt1yub_…` (124 × 81 × 81) (impl `case_writer::background_cells`, `mesh_resolution::achieved_cell_size`) |
| TOR-02-uCWaKpo | PASS | `resolution_defaults.rs` `test_tor_02_ucwakpo_wing_box_defaults_resolve_wing`; `mesh_workspace_resolution_tests.rs` `test_tor_02_ucwakpo_defaults_shown_labelled_and_recorded`; real `real_tor_02_ucwakpo_defaults_resolve_wing_at_most_10mm` (7.813 mm ≤ 10 mm, both versions); on screen |
| TOR-02-YcWdTQp | PASS | `mesh_workspace_resolution_tests.rs` `test_tor_02_ycwdtqp_invalid_base_and_levels_show_field_errors_and_start_nothing`; `case_writer.rs` validate tests (impl `mesh_resolution::parse_for_mesh`) |
| TOR-02-lPT1Yub | PASS | `case_writer.rs` `test_tor_02_lpt1yub_region_levels_written_per_patch`; real `real_tor_02_lpt1yub_wing_level_5_castellated_cell_size` (all 10,352 `wing` cells at level 5, within 1%, both versions) |
| TOR-02-MJCfHfs | PASS | `case_writer.rs` `test_tor_02_mjcfhfs_zone_dict_text_per_shape`; real `real_tor_02_mjcfhfs_zones_refine_to_their_levels` (both versions) |
| TOR-02-5mrbAla | PASS | `mesh_workspace_resolution_tests.rs` `test_tor_02_5mrbala_box_zone_shows_default_label_until_edited`; `case_writer.rs` `test_tor_02_5mrbala_geometry_box_level_written`; real zones test (S-01 box at L3) |
| TOR-02-vxorSeC | PASS | `refinement_zone.rs` `test_tor_02_vxorsec_*`; `mesh_workspace_resolution_tests.rs` `test_tor_02_vxorsec_invalid_zone_blocks_mesh` |
| TOR-02-EioUsOx | PASS | `patch_faces.rs` `test_tor_02_eiousox_*`; `mesh_workspace_resolution_tests.rs` `test_tor_02_eiousox_zero_face_patch_fails_named_patches_check`; real `real_tor_02_eiousox_unresolved_wing_fails_named_patches` (both versions); on screen |
| TOR-02-nR3Jm1M | PASS | `case_writer.rs` `test_tor_02_nr3jm1m_patch_outside_domain`; `mesh_workspace_resolution_tests.rs` `test_tor_02_nr3jm1m_domain_not_enclosing_patch_blocks_mesh` |
| TOR-02-JUj2d4X | PASS | `mesh_workspace_resolution_tests.rs` `test_tor_02_juj2d4x_named_patches_failure_offers_no_override`; retargeted override tests in `mesh_workspace.rs`; on screen (no Override…) |

## Verification Results (self-assessment)

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` (twice) | PASS: 665 passed (after merging #78), 0 failed, both runs (plus 5 ignored real-solver tests) |
| `cargo build --release` | PASS |
| `cargo run -- --version` | PASS: `orion v0.1.0`, exit 0 |
| Real-solver suite, v2406 and OpenFOAM 11 | PASS: 5/5 on both (see the verification record) |
| On-screen (release build, real v2406) | PASS: see the verification record |
| `tor-lifecycle sweep TOR-02-U0wFzhR` | exit 0 |
| UX Baseline (S-02 changes) | Screen states: unchanged; the new panel shows in Empty, Error, and Populated. Keyboard & focus and Forms: every field is labelled; a rejected Mesh puts its error next to the field and moves focus there (tested). Layout floor: zone rows wrap (`horizontal_wrapped`); seen on screen at 4K only, not re-measured at 1024 × 768 in this session (CANNOT VERIFY here; for wrapup). Contrast: theme tokens only (`error_fg_color`, `weak`). Destructive actions: "Remove" deletes one unsaved zone row, which is reversible by re-adding it. |
