# Epic wrFr73e: Mesh Resolution — Base Cell Size, Surface Levels & Refinement Zones — Complete

**Completed:** 2026-11-23
**Verified by:** Independent review via `/peak-workflow:wrapup-epic wrFr73e` (model: claude-sonnet-5-5 as run by the verifier subagent, fresh session)

## Deferrals
Count: 0 (undisclosed: 0, waived: 0, fixed at wrapup: 0, amended: 0, pending: 0)

None

## What Was Built

The Mesh Workspace (S-02) takes a global base cell size, per-patch Min/Max surface levels, and
box/sphere/cylinder/closed-surface refinement zones, all with geometry-derived defaults shown
labelled and recorded in the change history. Invalid input is refused next to the field before any
mesher starts. Meshing is blocked when the domain does not enclose every named patch, and a new
non-overridable "Named patches" check fails a mesh in which a named patch has 0 faces.

## Key Files

| File | Purpose |
|------|---------|
| `crates/meshing/src/case_writer.rs` | `MeshSettings` base size / surface levels / zones, `background_cells` (ceil), dict text, near-surface refinement, domain-encloses-patches check |
| `crates/meshing/src/resolution_defaults.rs` | Geometry-derived defaults (pure, unit-tested) |
| `crates/meshing/src/refinement_zone.rs` | Zone shapes and their validation messages |
| `crates/meshing/src/patch_faces.rs` | Reads `boundary` `nFaces`; the "Named patches" check |
| `crates/app/src/screens/mesh_resolution.rs` | The S-02 resolution panel: fields, achieved size, parse and errors, history text |
| `crates/app/src/screens/mesh_workspace.rs` | Run start, pre-mesh block, Named patches failure, hidden override |
| `crates/meshing/tests/real_solver_wing_box.rs` | Real-solver validation on v2406 and OpenFOAM 11 |

## Key Decisions

- Derived defaults: base = largest extent / 2, Max level from the smallest patch extent / 10, Min = Max (flat faces get only Max).
- A graded near-surface distance refinement is written so the surface levels are reached on a thin body; it is listed on S-02 and in the change history (it is not the MSH-12 shells, #76).
- Verifier decisions (no user to ask): each TOR with a screen element is judged PASS on the automated `egui::Context` frame tests plus the real-solver tests; the on-screen parts are left to the owner's check (#167) and not claimed here. The epic is marked Complete because every TOR passed its automated verification and no gate failed.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-02-92ZLqEt | The Mesh Workspace shall build the background mesh from a global base cell size that the user sets, dividing each domain axis into the domain length divided by the base cell size rounded up, and show the achieved background cell size along each axis | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace_resolution_tests.rs:137, crates/meshing/tests/real_solver_wing_box.rs:254 |
| TOR-02-uCWaKpo | The Mesh Workspace shall fill the base cell size and each named patch's surface refinement levels with defaults derived from the geometry that resolve every named patch, shown as editable values before meshing and recorded in the change history when a mesh run uses them | `docs/requirements/02-meshing.feature.md` | PASS | mesh_workspace_resolution_tests.rs:163, real_solver_wing_box.rs:289 |
| TOR-02-YcWdTQp | The Mesh Workspace shall reject an invalid base cell size or surface refinement level with an error next to the field that names the problem and the fix, and start no mesh process | `docs/requirements/02-meshing.feature.md` | PASS | mesh_workspace_resolution_tests.rs:224 |
| TOR-02-lPT1Yub | The Mesh Workspace shall refine each named patch's surface cells to its set level, giving a castellated cell edge equal to the achieved base cell size divided by 2 to the power of the level within 1 percent | `docs/requirements/02-meshing.feature.md` | PASS | real_solver_wing_box.rs:254 |
| TOR-02-MJCfHfs | The Mesh Workspace shall refine the cells inside each refinement zone (box, sphere, cylinder, or closed surface) to the zone's own level, leaving cells outside the transition buffer at the base cell size | `docs/requirements/02-meshing.feature.md` | PASS | real_solver_wing_box.rs:451 |
| TOR-02-5mrbAla | The Mesh Workspace shall list each refinement box added on the Geometry Workspace (S-01) as a box refinement zone whose level is shown as an editable value, labelled as the default until the user changes it | `docs/requirements/02-meshing.feature.md` | PASS | mesh_workspace_resolution_tests.rs:266, real_solver_wing_box.rs:451 |
| TOR-02-vxorSeC | The Mesh Workspace shall reject a refinement zone that cannot be meshed, naming the problem and the fix, and start no mesh process | `docs/requirements/02-meshing.feature.md` | PASS | mesh_workspace_resolution_tests.rs:306 |
| TOR-02-EioUsOx | The Mesh Workspace shall fail the mesh check when any patch named on the Geometry Workspace (S-01) ends up with 0 faces in the mesh, naming the patch, the cause, and the next action, and offer no override for that failure | `docs/requirements/02-meshing.feature.md` | PASS | mesh_workspace_resolution_tests.rs:430, real_solver_wing_box.rs:587 |
| TOR-02-nR3Jm1M | The Mesh Workspace shall block mesh generation when the domain does not strictly enclose every patch named on the Geometry Workspace (S-01), naming the patch and the fix | `docs/requirements/02-meshing.feature.md` | PASS | mesh_workspace_resolution_tests.rs:382 |
| TOR-02-JUj2d4X | The Mesh Workspace shall require a one-line justification to override a failed quality gate whose failed checks do not include the "Named patches" check, and record the override in the change history | `docs/requirements/02-meshing.feature.md` | PASS | mesh_workspace.rs:3100, mesh_workspace_resolution_tests.rs:466 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 10/10 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 0 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 5/5 PASS (fmt, clippy, `cargo test --workspace` twice, release build, `--version`); the Layout floor, 200% scaling and Contrast UX Baseline lines are not checkable without a screen and are left to the owner (#167)
- Tests: 966 passed, 0 failed, 42 ignored (real-solver) per `cargo test --workspace`, identical in both runs; the wing-box real-solver suite was run separately: 6 passed, 0 failed

### Highlights
- ✅ TOR-02-92ZLqEt, TOR-02-lPT1Yub — real v2406 and OpenFOAM 11: `real_tor_02_lpt1yub_wing_level_5_castellated_cell_size ... ok` (real_solver_wing_box.rs:254; impl case_writer.rs:445, mesh_resolution.rs:493); frame test shows 124 x 81 x 81 and 250.0 / 248.1 / 249.4 mm (mesh_workspace_resolution_tests.rs:137)
- ✅ TOR-02-uCWaKpo — `real_tor_02_ucwakpo_defaults_resolve_wing_at_most_10mm ... ok` (real_solver_wing_box.rs:289); labels and history entry asserted at mesh_workspace_resolution_tests.rs:163
- ✅ TOR-02-MJCfHfs, TOR-02-5mrbAla — `real_tor_02_mjcfhfs_zones_refine_to_their_levels ... ok` and `real_issue_83_added_refinement_box_refines_fluid_cells_on_both_versions ... ok` (real_solver_wing_box.rs:451, :797)
- ✅ TOR-02-EioUsOx, TOR-02-JUj2d4X — `real_tor_02_eiousox_unresolved_wing_fails_named_patches ... ok` (real_solver_wing_box.rs:587); no "Override…" (mesh_workspace.rs:1373; impl patch_faces.rs:109)
- ✅ TOR-02-YcWdTQp, TOR-02-vxorSeC, TOR-02-nR3Jm1M — exact messages next to the field, focus moves, no mesher process starts (egui frame tests)
- ⚠️ On-screen parts of S-02 (focus ring and message placement as drawn, the hidden "Override…" button and disabled Case Setup tab as drawn, 1024 x 768 layout floor, 4K 200% scaling, contrast) are not claimed here; the owner's on-screen check is tracked in #167

### Conclusion
Every anchor's Given/When/Then is mirrored by a passing test, and the solver-dependent ones (cell sizes, zone refinement, Named patches) were re-run by this verifier on the real v2406 and OpenFOAM 11 installs, 6/6 passing. The remaining item is the owner's on-screen check, which is not a TOR failure.

### Manual verification performed: No

## Known Issues / Follow-ups

- `tor-lifecycle check` reports one non-blocking E finding that predates this epic: `docs/verification/gui-pass-2026-11-18.md:25` cites the superseded TOR-01-gjbVCHn.
- TOR-02-lPT1Yub's Then names `snappyHexMesh -writeLevel`, which neither version has; the measured `cellLevel` field is the same (reword candidate, already noted in `docs/verification/wrFr73e-real-solver-2026-11.md`).
- Issue #81 (checkMesh -allGeometry concave cells) still makes "Other checkMesh checks" fail on real meshes; it does not affect these TORs.
