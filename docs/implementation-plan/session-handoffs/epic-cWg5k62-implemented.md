# Epic cWg5k62: Geometry, Mesh & Run Depth — Implemented

## What Was Built

Three existing screens were extended end to end (OpenFOAM dictionary output, log/file parsing,
and screen) with the capability the STAR-CCM+ gap analysis promised:

- **Geometry Workspace (S-01):** a "Wrap Surface" panel that replaces a surface `Repair` cannot
  close with a watertight voxel-grid wrap at the user's resolution, reporting its largest
  deviation from the original surface. A material-point editor feeds the Mesh Workspace's
  pre-mesh check.
- **Mesh Workspace (S-02):** blocks meshing outright (no process started) when the material
  point sits inside the geometry or outside the domain box, naming the problem and the fix; a
  y-plus first-layer-thickness calculator stating its `Cf = 0.026 Re^(-1/7)` formula; a Layer
  Coverage row per wall patch parsed from the layer-addition log; meshing now always runs
  `decomposePar` → `snappyHexMesh -parallel` → `reconstructParMesh` on the project's core count
  before `checkMesh`.
- **Run & Monitoring (S-04):** a live Cl/Cd/Cm force-coefficient plot beside the residual plot,
  tailed from the `forceCoeffs` function object's output file; a monitored-quantity
  convergence-criterion editor (quantity/tolerance/window) that marks the run "Converged —
  <criterion>" and stops the solver independently of (and possibly before) the residual-based
  criterion; a core-count field defaulting to physical cores minus one, driving the same
  decompose → parallel-solve → reconstruct sequence as parallel meshing.

### Coordination with epic QS1WSmb (post-processing, PR #23, not yet merged into `develop` as of
this session)

PR #23 adds its own `forces` function-object writer that also appends a top-level
`functions {}` block to `system/controlDict`. Before writing this epic's `forceCoeffs` writer,
`case-writer::dict_writer::append_force_coeffs_function_object` was built to detect an existing
`functions {}` block (via a balanced-brace scan) and insert `forceCoeffs1` *inside* it rather
than appending a second, sibling block — OpenFOAM would not merge two of those. This makes the
two epics' dict-writer additions mergeable regardless of merge order.

Separately, the two OpenFOAM distributions this project targets write different forceCoeffs
output layouts: OpenFOAM 11 writes `forceCoeffs.dat` (`Time Cm Cd Cl ...`); ESI OpenFOAM v2406
writes `coefficient.dat` (`Time Cd Cs Cl CmRoll CmPitch CmYaw ...`, no plain `Cm` column — the
aircraft pitching moment is `CmPitch`). `run_control::force_coeffs::ForceCoeffsFileFormat`
detects the layout from the file name and parses both; `find_force_coeffs_file` looks for either
file name.

## Deferrals

Count: 0

None — all 9 TORs are buildable and verified against the stub backend, as scoped.

## Key Files

| File | Purpose |
|------|---------|
| `crates/geometry/src/wrap.rs` | Voxel-grid watertight surface wrap; `point_to_mesh_distance`; `WrapReport` |
| `crates/geometry/src/domain.rs` | `world_bounds`, `point_in_mesh` (ray-cast parity), `point_in_box`, `check_material_point` |
| `crates/wsl2-bridge/src/lib.rs` | `default_core_count_from` / `detected_default_core_count` |
| `crates/stub-backend/src/lib.rs` | `programs_started` history; `with_simulated_decomposition` (fabricates processor dirs / reconstructed marker) |
| `crates/case-writer/src/dict_writer.rs` | `decompose_par_dict_text`/`write_decompose_par_dict`; `ForceCoeffsConfig`/`append_force_coeffs_function_object` (merges into an existing `functions {}` block) |
| `crates/meshing/src/yplus.rs` | `YPlusInputs`, `first_layer_thickness_m`, `CF_FORMULA_STATEMENT` |
| `crates/meshing/src/layer_coverage.rs` | `LayerCoverage`, `parse_layer_addition_log` |
| `crates/meshing/src/runner.rs` | `MeshStage` extended with `DecomposePar`/`ReconstructParMesh`; `run_mesh_sequence` now takes `num_cores` and always decomposes/reconstructs around a parallel `snappyHexMesh` |
| `crates/run-control/src/force_coeffs.rs` | `ForceCoeffSample`, `ForceCoeffsFileFormat` (dual-layout detect+parse), `find_force_coeffs_file`, `MonitoredQuantity` |
| `crates/run-control/src/convergence.rs` | `ConvergenceCriterion`, `spread_percent`, `is_converged` (asymptotic window/tolerance evaluator) |
| `crates/run-control/src/session.rs` | `RunSession` extended with a `Decomposing`/`Solving`/`Reconstructing` stage machine (only entered when `num_cores > 1`), forceCoeffs tailing, `convergence_criterion`/`converged_criterion_name` |
| `crates/app/src/screens/geometry_workspace.rs` | `material_point` field/editor; `render_wrap_panel`, `submit_wrap`, `WRAP_RESOLUTION_ERROR` |
| `crates/app/src/screens/mesh_workspace.rs` | `check_material_point`, y-plus calculator fields + `render_yplus_calculator`, `layer_coverage()` + Layer Coverage rows, `num_cores` + `render_core_count_field` |
| `crates/app/src/screens/run_monitoring.rs` | `num_cores`, convergence-criterion editor state + `apply_convergence_criterion`, `render_run_settings`, Cl/Cd/Cm plot in `render_populated_state` |
| `crates/app/src/gui.rs` | Wires the new render calls and `material_point` hand-off from Geometry to Mesh Workspace |

## Spec Deviations

- `MeshWorkspace::check_material_point`/`RunMonitoring`'s material-point/domain error banners use
  an "OK" dismiss action (no specific action label is named by TOR-02-LHT4CV6's Given/When/Then,
  only the message text, which is reproduced verbatim).
- The y-plus calculator and wrap-resolution fields are plain `egui::TextEdit`/parsed-on-submit,
  not `egui::DragValue` — consistent with this project's existing New Project name field pattern
  for a field that needs its own validation-error text next to it.

## Key Decisions

- **Wrap algorithm:** a voxel-grid "boundary of an occupied cell set" construction — occupancy
  requires *every* corner of a cell to be within the wrap resolution of the original surface, so
  every emitted vertex is bounded by the resolution with no extra Lipschitz slack term needed,
  and the resulting mesh is *structurally* guaranteed closed (0 open-edge loops) for any
  occupancy pattern, independent of whether the wrap actually resembles the input well. This
  traded a simpler, provably-correct guarantee for an approximate surface fit — acceptable since
  the TOR only requires a bound, not a tight one.
- **Parallel mesh/solve code path:** `num_cores` of 1 never leaves the single-process path (no
  `decomposePar`/`reconstructPar` round-trip) in either `meshing::runner` or
  `run_control::session`, so every pre-existing test (and TOR) that assumed serial execution
  needed no behavior change — only `num_cores > 1` enters the new staged machinery. This kept the
  change additive rather than a rewrite of the existing run/mesh sequencing.
- **"Final write" on monitored-quantity convergence (TOR-04-vLvHbD1):** no extra explicit
  checkpoint step was added — the case's `controlDict` (`writeControl timeStep; writeInterval
  1;`, already written by `meshing::case_writer`) checkpoints every iteration, so stopping the
  backend (the same `cancel()` TOR-04-J9U9MFT already uses) leaves the run resumable from its
  last written time directory without new code.
- **`decomposeParDict`/`forceCoeffs` function-object writers live in `crates/case-writer`** (a
  new dependency added from `meshing` and `run-control` onto `case-writer`), matching the
  brief's "shared by parallel mesh and parallel solve" framing, rather than duplicating dict text
  in both crates.
- Design skills used: none explicitly invoked this session (backend/log-format/UI work, not a
  new visual design surface); new UI composes from the existing screen/widget conventions
  (`ErrorBanner`, labelled fields with inline validation text, `egui::Grid` tables) already
  established by earlier epics.

## TOR Coverage (self-assessment)

| TOR ID | Title | Verdict | Evidence |
|--------|-------|---------|----------|
| TOR-01-gjbVCHn | Wrap a surface Repair cannot close; report largest deviation | PASS | `geometry/src/wrap.rs::test_wrap_closes_open_surface_within_resolution_bound` (0 loops, deviation ≤ resolution, independent recomputation within 1%); `app/src/screens/geometry_workspace.rs::test_wrap_closes_imported_mesh_and_reports_deviation` (real import → wrap path) |
| TOR-01-15Ha9W0 | Reject a non-positive wrap resolution, naming the problem and the fix | PASS | `geometry/src/wrap.rs::test_wrap_rejects_non_positive_resolution`; `app/.../geometry_workspace.rs::test_wrap_rejects_zero_resolution_and_moves_focus` / `test_wrap_rejects_negative_resolution` (exact text, focus flag, geometry unchanged) |
| TOR-02-LHT4CV6 | Block meshing when the material point is inside the geometry or outside the domain | PASS | `geometry/src/domain.rs::test_check_material_point_reports_inside_geometry` / `..._outside_domain`; `app/.../mesh_workspace.rs::test_begin_mesh_blocked_when_material_point_inside_geometry` / `..._outside_domain` (exact banner text, no backend `start()` call recorded) |
| TOR-02-Ioz8qju | y-plus first-layer-thickness calculator with the Cf formula stated | PASS | `meshing/src/yplus.rs::test_first_layer_thickness_matches_tor_example` (within 1% of 7.69e-6 m), `test_formula_statement_names_cf_formula`; `app/.../mesh_workspace.rs::test_calculate_yplus_from_fields_matches_tor_example` |
| TOR-02-5cX7LFj | Per-patch layer coverage equal to the snappyHexMesh layer report | PASS | `meshing/src/layer_coverage.rs::test_parse_layer_addition_log_extracts_named_patch_rows`; `meshing/src/runner.rs::test_layer_coverage_rows_are_parsed_from_the_log`; `app/.../mesh_workspace.rs::test_layer_coverage_exposes_last_outcome_rows` |
| TOR-02-beIdTso | Parallel snappyHexMesh on the project core count; reconstruct before the quality check | PASS | `meshing/src/runner.rs::test_parallel_mesh_decomposes_runs_parallel_and_reconstructs` (4 processor dirs exist before snappyHexMesh; log names 4 processes; `constant/polyMesh` reconstructed before `checkMesh` runs — asserted via the exact `programs_started` order) |
| TOR-04-PAzJ5Rl | Live Cl/Cd/Cm plot, matching the forceCoeffs file's last row at run end | PASS | `run-control/src/session.rs::test_force_coeffs_file_is_tailed_into_live_samples` / `test_force_coeffs_file_tails_the_esi_layout_too`; `app/.../run_monitoring.rs::test_force_coeffs_last_sample_matches_last_file_row_at_run_end` |
| TOR-04-vLvHbD1 | Monitored-quantity asymptotic convergence stops the run with a final write | PASS | `run-control/src/convergence.rs::test_is_converged_once_spread_under_tolerance`; `session.rs::test_monitored_quantity_convergence_stops_run_and_names_criterion` (fires while residual criterion unmet); `app/.../run_monitoring.rs::test_monitored_convergence_marks_converged_with_criterion_name` ("Converged — Cd") |
| TOR-04-RGQuJRC | Parallel solve on a user-chosen core count (default physical cores − 1); reconstruct | PASS | `wsl2-bridge/src/lib.rs::test_default_core_count_is_physical_cores_minus_one` (8 → 7); `run-control/src/session.rs::test_parallel_run_decomposes_runs_parallel_and_reconstructs`; `app/.../run_monitoring.rs::test_begin_run_with_core_count_decomposes_and_reconstructs` |

## Verification Results (self-assessment)

- **Build:** PASS (`cargo build --release`)
- **Clippy:** PASS (`cargo clippy --workspace --all-targets -- -D warnings`)
- **Fmt:** PASS (`cargo fmt --all --check`)
- **Tests:** PASS — 230 tests across the workspace (app lib 93, app integration-test binaries 6+9,
  case-writer 11, geometry 34, meshing 18, post-processing 13, project-store 11, run-control 27,
  stub-backend 5, wsl2-bridge 3), 0 failed
- **Run tool:** PASS (`cargo run --release -- --version` → `orion v0.1.0`, exit 0)

## Known Issues / Follow-ups

- `layer_coverage.rs`'s log line format, `yplus.rs`'s Cf-correlation-derived numbers, and the
  parallel mesh/solve sequencing are documented engineering estimates/simplifications (consistent
  with this project's existing `quality_parser.rs`/`residual.rs` disclaimers) — confirmed against
  the real solver by the project's own nightly/weekly validation gate
  (`docs/implementation-plan.md` §7.1), not by a fast unit test.
- The ESI OpenFOAM v2406 `coefficient.dat` column layout (`Time Cd Cs Cl CmRoll CmPitch CmYaw`)
  is taken from OpenFOAM's published function-object documentation, not confirmed against a real
  v2406 run in this session — same validation-gate caveat.
- The wrap algorithm's voxel grid is brute-force (point-to-triangle distance against every
  original triangle, per grid corner); fine for the geometry sizes this epic's TORs exercise, but
  would need a spatial index before being used on a very large/dense import.
- `RunSession`'s parallel stage machine (`Decomposing`/`Solving`/`Reconstructing`) and
  `meshing::runner`'s extended stage list are additive — `num_cores <= 1` keeps both exactly on
  the pre-existing single-process path, so no prior TOR's tested behavior changed.
- OpenFOAM distribution name stays hardcoded to `"Ubuntu"` (`DEFAULT_DISTRIBUTION` in both
  `MeshWorkspace` and `RunMonitoring`) — a pre-existing gap from earlier epics, unchanged here.
