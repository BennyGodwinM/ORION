# Epic jNF7Dy7: Post-Processing — Implemented

## What Was Built

The Post-Processing screen (S-05) — the last Phase 2 epic — reads a converged run's result
fields straight from the real `constant/polyMesh` and time-directory files on disk, with no
dependency on any in-app run metadata, so a case solved from a plain WSL terminal reads
identically to one solved through the GUI. "Add Cut Plane" adds an axis-aligned plane; clicking
in the viewport reads the field values at that point's nearest real cell via ray–plane
intersection against the picked plane. "Export Report…" writes a short text report naming the
case, mesh cell count, and the displayed field values. The screen shows the right empty state
before any run has happened and the right named error (with Retry) when the result time
directory is still being written.

## Deferrals

Count: 0

None.

## Key Files

| File | Purpose |
|------|---------|
| `crates/post-processing/src/poly_mesh.rs` | `parse_points`/`parse_faces`/`parse_owner_or_neighbour`, `compute_cell_centers`, `load_poly_mesh` |
| `crates/post-processing/src/field_reader.rs` | `parse_field_file` (uniform/nonuniform), `find_latest_time_dir`, `read_result_fields` |
| `crates/post-processing/src/cut_plane.rs` | `Axis`, `CutPlane`, `default_cut_plane`, `ray_plane_intersection`, `nearest_cell` |
| `crates/post-processing/src/report.rs` | `generate_report_text`, `write_report` |
| `crates/app/src/screens/post_processing.rs` | `PostProcessing` — Empty/Loading/Error/Populated states, `open`/`maybe_open`, click handling |
| `crates/app/src/viewport.rs` | `OrbitCamera::screen_to_ray`; `MeshViewport::ui_with_response`/`screen_to_ray` (new, `ui()` unchanged) |
| `crates/app/src/gui.rs` | `render_post_processing`, `export_post_processing_report`, tab 4 dispatch, `post_processing`/`post_viewport` fields, Converged-event now also calls `post_processing.open` |
| `crates/app/Cargo.toml`, `Cargo.toml` (workspace root) | `post-processing` crate added |

## Spec Deviations

None.

## Key Decisions

- Cell centers come from the real `constant/polyMesh/{points,faces,owner,neighbour}` files, not
  remembered block-mesh parameters — TOR-05-jOrfkkV's Given requires reading a case the
  application never generated. A cell's center is the average of the centers of every touching
  face, a documented simplification of the true volume-weighted centroid.
- The cut plane is axis-aligned (`Axis::{X,Y,Z}` + offset), not an arbitrary 3-point plane — no
  TOR or wireframe control names orientation.
- The cut plane and picked point are drawn as a 2D `egui` painter overlay on the existing
  `MeshViewport` rect, not a true translucent 3D-rendered quad — zero changes to
  `MeshViewport`'s existing, already-tested `wgpu` rendering path.
- Point-picking is ray–plane intersection against the analytic plane
  (`OrbitCamera::screen_to_ray` → `ray_plane_intersection` → `nearest_cell`), never mesh/triangle
  ray casting — the plane's analytic form makes this closed-form and exact.
- "The final time directory" is the numerically-largest directory name under `case_dir`, parsed
  as `f64`; an "incomplete" result is any read/parse failure in that directory, never a crash.
- Report export is a plain text file, not a new structured format.
- "A run has happened here" (deciding Empty vs. attempting a real read) is a file-system proxy
  — any time directory beyond `0` — not an in-app flag, since Post-Processing must work for a
  case it never drove.
- Design skills used: `frontend-design:frontend-design`.

## TOR Coverage (self-assessment)

| TOR ID | Title | Verdict | Evidence |
|--------|-------|---------|----------|
| TOR-05-jOrfkkV | Open and read the results of a run the application did not start | PASS | `post-processing/src/field_reader.rs::test_read_result_fields_from_a_hand_written_fixture_case`; `post_processing.rs::test_open_reads_an_externally_built_case` |
| TOR-05-z7SkUGs | Add a cut plane and report the field value at a user-picked point | PASS | `cut_plane.rs::test_ray_plane_intersection_on_axis_aligned_plane`, `test_nearest_cell_picks_the_closest_center`; `viewport.rs::test_screen_to_ray_through_a_known_point_hits_that_point_on_the_near_plane`; `post_processing.rs::test_add_cut_plane_and_click_reads_field_value_at_point` |
| TOR-05-7Bqk6Wh | Export a report containing the case values and metadata | PASS | `report.rs::test_generate_report_text_contains_case_name_cell_count_and_field_values`; `post_processing.rs::test_export_report_contains_case_values_and_metadata` |
| TOR-05-QgkX7gX | Empty state linking back to Run & Monitoring before any converged run exists | PASS | `post_processing.rs::test_maybe_open_stays_empty_with_no_run_on_disk` |
| TOR-05-NdYX1ws | Named error and Retry when the result time directory is incomplete | PASS | `field_reader.rs::test_incomplete_time_directory_is_reported_not_crashed`; `post_processing.rs::test_incomplete_time_directory_shows_named_error_with_retry` |

## Verification Results (self-assessment)

- **Build:** PASS (`cargo build --workspace`)
- **Clippy:** PASS (`cargo clippy --workspace --all-targets -- -D warnings`)
- **Fmt:** PASS (`cargo fmt --all --check`)
- **Tests:** PASS — 179 tests across the workspace, 0 failed
- **Run tool:** PASS (`cargo run -- --version` → `orion v0.1.0`)
- **Mechanical checks:** every TOR ID greps a hit under `crates/`; the stub/placeholder/todo scan
  over changed/new files found only pre-existing "not placeholders" negated comments in
  `gui.rs`; `tor-lifecycle sweep` was skipped (no retargeted/amended IDs this run)
