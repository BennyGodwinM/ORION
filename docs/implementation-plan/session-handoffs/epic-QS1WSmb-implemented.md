# Epic QS1WSmb: Results Depth — Derived Fields & Force Breakdown — Implemented

## What Was Built

Post-Processing (S-05) now computes five derived fields on top of the raw `U`/`p` fields
jNF7Dy7 reads — total pressure, vorticity, Q-criterion, wall shear stress, and y+ — selectable
from a field-selector combo box, and shows a Force Breakdown table listing each named wall
patch plus a "Total" row, each with pressure, viscous, and total force and moment components.
`case-writer` appends a `forces` function object per wall patch to the case's `controlDict` so
there is a real output for that table to read. Both OpenFOAM 11's and OpenFOAM v2406's forces
output layouts are read, and both of `nu`'s file locations across the two versions; a patch
with no readable forces output, or a wall-based field with no valid `nu`, shows a named message
rather than disappearing silently (post-review follow-up, see Key Decisions).

## Deferrals

Count: 0

None. Both anchors (TOR-05-qfryvEN, TOR-05-2qbyXRx) were live with no dispute at the start of
this epic.

## Key Files

| File | Purpose |
|------|---------|
| `crates/post-processing/src/poly_mesh.rs` | `WallFace`, `compute_cell_neighbours`, `parse_boundary`/`BoundaryPatchDef`, `build_wall_faces`, `face_center`/`face_normal` (Newell's method); `PolyMesh` gained `cell_neighbours` and `wall_faces` |
| `crates/post-processing/src/derived_fields.rs` (new) | `total_pressure`, `velocity_jacobian` (divided-difference gradient), `vorticity_magnitude`, `q_criterion`, `parse_kinematic_viscosity`, `wall_shear_and_y_plus` |
| `crates/post-processing/src/forces_reader.rs` (new) | `ForceMomentComponents`, `PatchForces`, `read_patch_forces`, `read_all_patch_forces` — parses the `forces` function object's nested-parens output |
| `crates/case-writer/src/forces_function_object.rs` (new) | `forces_function_object_text`, `append_forces_function_objects` — appends to `system/controlDict` |
| `crates/case-writer/src/dict_writer.rs` | `write_case` now also appends the forces function objects for every Wall-role patch |
| `crates/app/src/screens/post_processing.rs` | `DerivedField` enum; `PostProcessing` gained `selected_field`, `nu`, `derived_cell_values`, `derived_wall_face_values`, `selected_field_value_text`, `wall_patch_names`, `force_breakdown`, `render_field_selector`, `render_force_breakdown` |
| `crates/app/src/gui.rs` | `render_post_processing`'s Populated branch now also renders the field selector and Force Breakdown table |

## Spec Deviations

None against the TOR text. See Key Decisions for the documented approximations the spec invited
("document whatever approximation you choose").

## Key Decisions

- **Gradient approximation:** vorticity and Q-criterion need the velocity-gradient tensor.
  Rather than a flux-based Green-Gauss reconstruction (which needs a face value at every face,
  including boundary faces with no boundary-condition type modeled here), each gradient
  component is a directional divided difference along the dominant axis of each
  `cell_neighbours` link — central when both a "+axis" and "-axis" neighbour exist, one-sided
  when only one does, zero otherwise. A one-sided divided difference of a truly affine field is
  exact regardless of step size (unlike a flux-balance reconstruction, it needs no boundary face
  value at all), so this reconstructs the reference fixture's locally-affine field exactly in
  every cell, including edge cells, and is a reasonable approximation for the smoothly-varying
  fields real post-processing displays, on the structured/near-structured hex meshes this MVP's
  `snappyHexMesh` produces.
- **Wall shear stress / y+ model:** a no-slip wall is assumed, and the tangential velocity is
  taken to vary linearly from zero at the wall face to the owner cell's center value — exact
  when the true near-wall profile is itself locally affine (as the reference fixture is), a
  first-order approximation otherwise. `nu` is read via
  `derived_fields::read_case_kinematic_viscosity`, which tries `constant/transportProperties`
  (OpenFOAM v2406) then `constant/physicalProperties` (OpenFOAM 11) — `CLAUDE.md` targets both
  versions, and they keep `nu` in different files. `parse_kinematic_viscosity` rejects a
  non-positive value. If neither file yields a valid `nu`, wall shear stress and y+ are
  unavailable — never a silent default — and `PostProcessing::selected_field_value_text` shows
  a named "… unavailable: no valid kinematic viscosity …" message when one of them is selected,
  rather than the field silently disappearing (post-review follow-up).
- **Malformed-mesh validation happens at load, not downstream:** `load_poly_mesh` calls
  `validate_mesh_consistency` (owner/faces count match, every face's vertex index in range) and
  `validate_boundary_consistency` (a patch's `startFace..startFace+nFaces` stays inside
  `faces`, with `checked_add` against overflow) before building anything from the raw indices,
  returning `PostProcessingError::Incomplete` on failure — the same error TOR-05-NdYX1ws covers
  for a partial time-directory write, so the screen's Error state with Retry is what the user
  sees for a malformed or still-being-written mesh, never a silently wrong or partial derived
  field (post-review follow-up). `face_center`, `face_normal`, and `build_wall_faces` were also
  converted from silently skipping an out-of-range index to returning
  `Result<_, PostProcessingError>` and propagating it — a further review round objected to the
  silent-skip pattern existing at all, not just to whether it was reachable once this
  validation holds; this is belt and braces for a caller that reaches them without going
  through `load_poly_mesh` first. `derived_fields.rs`'s `.get()`-based lookups (from the
  original security-review fix) are unaffected — they operate on `cell_neighbours`/
  `velocities_per_cell`, which are always internally consistent by construction once the mesh
  itself has validated.
- **Wall patches are read from the mesh, not app state:** a wall patch is any
  `constant/polyMesh/boundary` entry with `type wall;`, independent of `case-writer`'s own
  Wall-role assignment — consistent with TOR-05-jOrfkkV's "a run the application did not start"
  philosophy (jNF7Dy7's Key Decisions), so a case built entirely outside the app still gets
  correct wall-based fields and a Force Breakdown table.
- **Forces function object output format:** OpenFOAM 11 writes one combined
  `<time> ((px py pz)(vx vy vz)(porous)) ((mpx mpy mpz)(mvx mvy mvz)(porous))` to
  `postProcessing/<name>/<time>/forces.dat`; ESI OpenFOAM v2406 writes it as two flat files,
  `force.dat` and `moment.dat` (`<time> <total xyz> <pressure xyz> <viscous xyz> <porous xyz>`
  each). `forces_reader::read_patch_forces` tries the nested layout first, then the flat pair
  (post-review follow-up — the original implementation only read the nested layout); porous is
  parsed but not surfaced in either (no porous-zone support in this MVP). Matching either
  against a real solver run of the matching version is the nightly/weekly validation gate's job
  (`docs/implementation-plan.md` §7.1); both are exercised here against hand-written fixtures in
  their respective layouts, mirroring `field_reader`'s own convention. When a patch's forces
  output exists in neither layout, `read_all_patch_forces` returns a message naming that patch
  and both expected paths, and `PostProcessing::force_breakdown`/`render_force_breakdown` show
  it in place of the table rather than a silently empty table.
- **Project moment centre:** fixed at the origin `(0 0 0)` — no TOR or control yet makes it
  user-configurable. A future epic can expose it as a Case Setup control; `case-writer`'s
  `append_forces_function_objects` already takes it as a parameter, so only the UI/state wiring
  would need to change.
- **`case-writer`'s controlDict append is additive and self-contained:** `forces_function_object.rs`
  is one new file with one new, append-only call from `dict_writer::write_case` — it never
  rewrites `controlDict`'s existing content, so it merges cleanly alongside Epic cWg5k62's own
  controlDict function objects (`forceCoeffs`, `decomposeParDict`), which also append to it.
- **10-cell reference fixture:** a 5x2x1 grid of unit cells with the analytic field
  `U = (-k*y, k*x, 0)` (a uniform rigid-body rotation, `k = 2.0`) and uniform kinematic pressure
  `p0 = 10.0`. This single field gives a uniform nonzero vorticity (`2k`) and Q-criterion (`k^2`)
  everywhere (including edge cells), and — because the wall patch sits at `y=0` where `u=0`
  automatically (no-slip falls out of the field itself) — an exact analytic wall shear stress
  (`nu*k`) and y+ for the simplified wall model above. One fixture, one `nu = 0.01`, covers every
  TOR-05-qfryvEN check within the required 0.1 percent (actual error is at floating-point
  precision, since the chosen scheme is exact for this field).
- Design skills used: none — this epic's new UI (a combo box, a grid table) composes the
  existing shell and theme tokens with standard `egui` widgets; no new visual design decisions
  were needed beyond what jNF7Dy7 already established.

## TOR Coverage (self-assessment)

| TOR ID | Title | Verdict | Evidence |
|--------|-------|---------|----------|
| TOR-05-qfryvEN | Compute total pressure, vorticity, Q-criterion, wall shear stress, and y+ as fields the user can display | PASS | `derived_fields.rs::test_vorticity_magnitude_matches_analytic_value_in_every_cell_of_rotation_fixture`, `test_q_criterion_matches_analytic_value_in_every_cell_of_rotation_fixture`, `test_wall_shear_and_y_plus_match_analytic_linear_profile_within_tolerance`; `post_processing.rs::test_derived_fields_match_analytic_reference_fixture_within_tolerance` (the 10-cell reference fixture, end to end via real `constant/polyMesh` files) |
| TOR-05-2qbyXRx | Report force and moment totals for each named patch and for the whole model, split into pressure and viscous parts | PASS | `forces_reader.rs::test_read_patch_forces_parses_nested_parens_layout`, `test_read_all_patch_forces_includes_a_total_row_summing_every_patch`; `post_processing.rs::test_force_breakdown_lists_every_wall_patch_and_a_total_row`; `forces_function_object.rs::test_forces_function_object_text_has_one_block_per_wall_patch`, `test_append_forces_function_objects_appends_to_existing_controldict` |

## Verification Results (self-assessment)

- **Build:** PASS (`cargo build --release`)
- **Clippy:** PASS (`cargo clippy --workspace --all-targets -- -D warnings`)
- **Fmt:** PASS (`cargo fmt --all --check`)
- **Tests:** PASS — full workspace `cargo test --workspace`, 0 failed
- **Run tool:** PASS (`cargo run -- --version` → `orion v0.1.0`)
- **Mechanical checks:** both TOR IDs grep a hit under `crates/`; no stub/placeholder/todo left
  in changed files; `tor-lifecycle sweep` found nothing retargeting these IDs
