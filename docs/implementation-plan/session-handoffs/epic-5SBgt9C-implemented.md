## What Was Built

The Geometry Workspace's `demo_patches()` stub is replaced with real geometry: a new
`crates/geometry/` lib crate (STL import, watertight check, repair, patches, domain/refinement
box) and `crates/app/src/project.rs` (minimal project-file creation). The "Import Geometry…"
native file dialog now actually imports the picked STL file instead of discarding its path;
"Repair" closes open-edge loops and reports loops fixed and volume change; a face-selection list
(click / shift-click range) feeds a right-click "Name as patch…" action; a domain-box form
(upstream/downstream chord multiples) and an "Add Refinement Box" button use the imported mesh's
bounding box; the New Project dialog gained a units selector and now writes a real
`<name>.orion.json` file on "Create".

## Deferrals

Count: 0

None.

## Key Files

- `Cargo.toml` — added `crates/geometry` workspace member
- `crates/geometry/Cargo.toml`, `src/lib.rs` — new crate
- `crates/geometry/src/mesh.rs` — `TriangleMesh`, `BoundingBox`, signed-volume
- `crates/geometry/src/stl.rs` — ASCII/binary STL parser, vertex welding, extension check
- `crates/geometry/src/watertight.rs` — open-edge-loop detection (ordered boundary walk)
- `crates/geometry/src/repair.rs` — fan-triangulation hole closing, `RepairReport`
- `crates/geometry/src/patch.rs` — `Patch`, `PatchSet`
- `crates/geometry/src/domain.rs` — `DomainBox`, `RefinementBox`
- `crates/app/src/project.rs` — `Units`, `Project`, `create()`
- `crates/app/src/lib.rs` — added `pub mod project;`
- `crates/app/Cargo.toml` — added `geometry` and `dirs` dependencies
- `crates/app/src/screens/geometry_workspace.rs` — new fields/methods
  (`create_project_file`, `import_from_path`, `repair`, `select_face`,
  `name_selected_as_patch`, `domain_dimensions`, `add_refinement_box`,
  `default_project_dir`), `render_populated_state()` replacing `demo_patches()`, units
  `ComboBox` in `render_new_project_dialog`
- `crates/app/src/gui.rs` — `geometry_import_filter()` narrowed to STL-only; Empty-state button
  now calls `import_from_path`; Populated state delegates to `render_populated_state`; Model
  Tree dock tab reads the real mesh/patches

## Spec Deviations

None — every implemented TOR matches its Given/When/Then as written.

## Key Decisions

- **No OpenCASCADE/C++ interop yet.** STL import, the watertight check, and repair are
  implemented natively in Rust (`crates/geometry/`). `cpp/geometry-interop/` stays an empty
  placeholder — OpenCASCADE's real job (STEP import) is Phase 8a, outside this epic.
- **File dialog filter narrows to STL only.** `geometry_import_filter()` now returns
  `("STL", &["stl"])`; STEP/STP are no longer offered since no parser exists for them yet.
- **Patch selection is index-based, not 3D ray-picking.** `selected_faces: Vec<u32>` with
  click (replace) / shift-click (extend range) stands in for box-select against the GPU
  viewport; real mouse-ray picking is a separate, unscoped feature.
- **"Chord" = bounding-box X-extent.** `DomainBox::dimensions` uses the imported mesh's
  bounding-box X-extent as the chord length — a disclosed approximation, since no aerodynamic
  chord-line is derivable from a raw STL.
- **Project file is a plain write, not yet atomic/autosaved.** `project::create()` writes
  `<name>.orion.json` directly; the atomic-write/autosave/crash-recovery machinery is
  Epic l44GpCB's (Not Started) and wraps this later.
- Design skills used: `frontend-design:frontend-design` (geometry-tree, patch-list,
  domain/refinement form regions — kept within the existing graphite/instrument-blue token
  system, no cards/shadows, hairline-separated rows).

## TOR Coverage (self-assessment)

| TOR ID | Verdict | Test | Impl |
|---|---|---|---|
| TOR-01-YJ2wc3w | PASS | geometry/src/stl.rs::tests::{test_parse_ascii_stl_triangle_count, test_parse_binary_stl_triangle_count}, screens/geometry_workspace.rs::tests::test_import_from_path_populates_mesh_and_watertight_count | geometry/src/stl.rs (parse), screens/geometry_workspace.rs (import_from_path) |
| TOR-01-C1IHBpC | PASS | geometry/src/stl.rs::tests::test_unsupported_extension_rejected, screens/geometry_workspace.rs::tests::test_import_from_path_rejects_unsupported_extension | geometry/src/stl.rs (is_supported_extension), screens/geometry_workspace.rs (import_from_path), gui.rs (geometry_import_filter) |
| TOR-01-aTvQGp0 | PASS | geometry/src/watertight.rs::tests::{test_closed_mesh_reports_zero_loops, test_five_injected_holes_report_five_loops}, screens/geometry_workspace.rs::tests::test_import_from_path_populates_mesh_and_watertight_count | geometry/src/watertight.rs (open_edge_loops) |
| TOR-01-Qok6h54 | PASS | geometry/src/repair.rs::tests::{test_repair_closes_hole_with_small_volume_change, test_repair_on_already_closed_mesh_is_a_no_op}, screens/geometry_workspace.rs::tests::test_repair_after_real_import_closes_hole | geometry/src/repair.rs (repair, close_loop), screens/geometry_workspace.rs (repair) |
| TOR-01-SSU1p1F | PASS | project.rs::tests::test_create_writes_project_file_with_name_and_units, screens/geometry_workspace.rs::tests::test_create_project_file_stores_project | project.rs (create), screens/geometry_workspace.rs (create_project_file, render_new_project_dialog) |
| TOR-01-38BVSPM | PASS | geometry/src/patch.rs::tests::test_name_single_selection_as_patch, screens/geometry_workspace.rs::tests::test_select_single_face_and_name_patch | geometry/src/patch.rs (name_patch), screens/geometry_workspace.rs (select_face, name_selected_as_patch) |
| TOR-01-HVR247g | PASS | geometry/src/patch.rs::tests::test_name_range_selection_as_one_patch, screens/geometry_workspace.rs::tests::test_shift_click_range_select_names_one_patch | geometry/src/patch.rs (name_patch), screens/geometry_workspace.rs (select_face shift-click range) |
| TOR-01-Mni3Uff | PASS | geometry/src/domain.rs::tests::test_domain_dimensions_match_chord_multiples, screens/geometry_workspace.rs::tests::test_domain_dimensions_after_import | geometry/src/domain.rs (DomainBox::dimensions), screens/geometry_workspace.rs (domain_dimensions) |
| TOR-01-uyJdbzz | PASS | geometry/src/domain.rs::tests::test_refinement_box_matches_mesh_bounding_box, screens/geometry_workspace.rs::tests::test_add_refinement_box_after_import | geometry/src/domain.rs (RefinementBox::around_mesh), screens/geometry_workspace.rs (add_refinement_box) |

## Verification Results (self-assessment)

- **Build:** PASS — `cargo build --workspace`
- **Lint:** PASS — `cargo clippy --workspace --all-targets -- -D warnings`
- **Format:** PASS — `cargo fmt --all -- --check`
- **Tests:** PASS — `cargo test --workspace` (61/61 passed across all crates: 34 in app::lib,
  4 in tests/cli.rs, 7 in tests/geometry_workspace.rs, 13 in geometry, 2 in stub-backend,
  1 in wsl2-bridge)
- **TOR-ID traceability grep (`crates/`):** PASS — every one of the 9 anchors found
- **stub/todo/placeholder marker scan:** PASS — every hit is an intentional reference to the
  designed `stub-backend` crate, the documented STEP-not-yet-supported scope decision, or
  comments explaining something is real (not a stub); `demo_patches()` is fully gone
- **`tor-lifecycle sweep`:** PASS — no retargeted/retired IDs in this epic
