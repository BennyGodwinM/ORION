# Epic cWg5k62: Geometry, Mesh & Run Depth — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic cWg5k62` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 6 (undisclosed: 6, waived: 0, fixed at wrapup: 5, amended: 1, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-01-gjbVCHn | the "independent" check reused the reported distance function on the same vertices; deviation measured only at wrapped vertices; fixture not run through Repair; mm resolution passed in mesh units; wrap ran on the UI thread | **no** | — | FIXED DURING WRAPUP — voxel-band wrap with deviation ≤ h over the whole surface; two-way Hausdorff sampled every h/16 checked against an independent brute-force sampler in the test; repaired fixture with 3 open loops; resolution converted via the project unit; background wrap with progress and Cancel | — |
| TOR-02-5cX7LFj | parser read an invented log line; layer addition was never enabled; the real snappyHexMesh log has no "% of faces with the full layer count" | **no** | — | AMENDED AT WRAPUP — CR-Si9rL7G: TOR-02-5cX7LFj → TOR-02-u3UOhXx; successor PASS after FIXED DURING WRAPUP — `addLayers true` with per-wall-patch `nSurfaceLayers` and declared layer settings; real `printLayerInfo` table parsed; rows show average layers and thickness % of requested, equal to the golden log | — |
| TOR-04-PAzJ5Rl | `append_force_coeffs_function_object` had no production caller, so no real run wrote forceCoeffs | **no** | — | FIXED DURING WRAPUP — case write adds `forceCoeffs1` from validated wizard inputs (magUInf = inlet velocity, lRef prefilled from chord, Aref required, declared directions/CofR); plot shows an empty state until data arrives | — |
| TOR-04-vLvHbD1 | monitored convergence ended the run with a plain kill (no final write); parallel runs skipped reconstructPar | **no** | — | FIXED DURING WRAPUP — writes `stopAt writeNow;`, waits (bounded) for the solver's final write, restores `stopAt`, sets `startFrom latestTime`, reconstructs when cores > 1; timeout fallback stated on screen | — |
| TOR-04-RGQuJRC | default used logical cores with a silent `unwrap_or(2)`; the UI test set 7 then asserted 7 | **no** | — | FIXED DURING WRAPUP — `physical_core_count()` via Windows `GetLogicalProcessorInformationEx`; failed detection shows the reason and refuses Run/Mesh; one persisted project core count for S-02 and S-04; test injects 8 physical cores and sees "7" | — |
| TOR-02-beIdTso | "reports 4 processes" matched a line the app wrote itself | **no** | — | FIXED DURING WRAPUP — asserts `-np 4 snappyHexMesh -parallel` and parses snappyHexMesh's own `nProcs : 4`; processor directories and the reconstructed mesh observed at each program start | — |

## What Was Built

The Geometry Workspace wraps a surface Repair cannot close into a watertight surface at the
user's resolution (background, cancellable) and reports its largest deviation. The Mesh
Workspace blocks meshing when the material point is inside the geometry or outside the domain,
writes it as `locationInMesh`, calculates first-layer thickness for a target y⁺, adds boundary
layers to every wall patch and reports each patch's average layers and achieved thickness from
snappyHexMesh's own log, and meshes in parallel on the project core count. Run & Monitoring
plots lift, drag and moment coefficients live, stops on a monitored-quantity criterion with a
final write, and runs on physical cores minus one by default.

## Key Files

| File | Purpose |
|------|---------|
| `crates/geometry/src/wrap.rs`, `crates/geometry/src/fixtures.rs` | Voxel-band wrap, grid triangle index, Hausdorff deviation; repaired-surface fixture |
| `crates/meshing/src/case_writer.rs` | snappyHexMeshDict switches, `locationInMesh`, `LayerSettings`, per-patch layers |
| `crates/meshing/src/layer_coverage.rs` | Real `printLayerInfo` table parser |
| `crates/case-writer/src/dict_writer.rs` | `forceCoeffs1` written from wizard inputs |
| `crates/run-control/src/session.rs` | FinalWrite stage (`stopAt writeNow`), reconstructPar on convergence |
| `crates/wsl2-bridge/src/lib.rs` | `physical_core_count()` |
| `crates/app/src/widgets/core_count.rs` | Shared core-count field with detection-failure state |
| `crates/stub-backend/fixtures/snappyHexMesh-parallel-layers.txt` | Golden real-format snappyHexMesh log |

## Key Decisions

- Layer settings default to 3 layers, expansion 1.2, final 0.3, minimum 0.1 (OpenFOAM motorBike tutorial), visible and editable on S-02.
- Layer Coverage shows the log's `[%]` (achieved thickness as % of requested) and average layers verbatim — the requirement was amended to match what snappyHexMesh reports (CR-Si9rL7G).
- `lRef` is prefilled from the chord as a declared default; `Aref` is required with no default; `rhoInf 1` (does not affect the coefficients).
- The final write waits up to `FINAL_WRITE_TIMEOUT` (120 s) before falling back to stopping the solver, and says so.
- One project core count is shared by meshing and solving and persisted in the project.
- `locationInMesh` is written in the geometry's own unit, the same system as the STL and `blockMeshDict` (`scale 1`).
- Design skills used: none explicitly invoked (from the implementer handoff).

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-01-gjbVCHn | The Geometry Workspace shall replace a surface that Repair cannot close with a watertight wrapped surface at the user's wrap resolution, and report its largest deviation from the original | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui/tests.rs:3371 |
| TOR-01-15Ha9W0 | The Geometry Workspace shall reject a wrap resolution that is zero or negative, naming the problem and the fix, and run no wrap | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui/tests.rs:3450 |
| TOR-02-LHT4CV6 | The Mesh Workspace shall block mesh generation when the material point lies inside the geometry or outside the domain, naming the problem and the fix | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/screens/mesh_workspace.rs:2075 |
| TOR-02-Ioz8qju | The Mesh Workspace shall calculate the first boundary-layer thickness for a target y-plus from the freestream speed, the reference length, and the fluid properties | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/gui/tests.rs:3702 |
| TOR-02-u3UOhXx | The Mesh Workspace shall report, for each wall patch, the achieved boundary-layer thickness as a percentage of the requested thickness, equal to the snappyHexMesh layer report | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/gui/tests.rs:3608 |
| TOR-02-5cX7LFj | (superseded in CR-Si9rL7G (2026-11-18) by TOR-02-u3UOhXx) | `docs/requirements/02-meshing.feature.md` | SUPERSEDED → TOR-02-u3UOhXx (CR-Si9rL7G) | — |
| TOR-02-beIdTso | The Mesh Workspace shall run snappyHexMesh in parallel on the project's core count and reconstruct the mesh before the quality check | `docs/requirements/02-meshing.feature.md` | PASS | crates/app/src/gui/tests.rs:3658 |
| TOR-04-PAzJ5Rl | The Run & Monitoring screen shall plot the lift, drag, and moment coefficients live against iteration | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:3949 |
| TOR-04-vLvHbD1 | The Run & Monitoring screen shall mark a run Converged and stop it with a final write when a monitored quantity varies by less than the user's tolerance over the user's iteration window | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:3866 |
| TOR-04-RGQuJRC | The Run & Monitoring screen shall run the solver in parallel on a user-chosen core count, defaulting to the number of physical cores minus one, and reconstruct the result | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:3751 |

## Requirement Changes

- CR-Si9rL7G supersede — TOR-02-5cX7LFj → TOR-02-u3UOhXx — Layer Coverage reports achieved layer thickness percentage from the snappyHexMesh log (approved via wrapup, by BennyGodwinM)

## Verification Summary

### Counts
- TOR Requirements: 9/9 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 5 fixed at wrapup, 1 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 457 passed, 0 skipped, 0 failed

### Highlights
- 🔧 TOR-02-5cX7LFj — amended during wrapup (CR-Si9rL7G → TOR-02-u3UOhXx): layer addition was never enabled and the parser read an invented line; real layers are now added and the real snappyHexMesh table is reported.
- 🔧 TOR-04-PAzJ5Rl — fixed during wrapup: no production run ever wrote forceCoeffs, so the plot was always empty.
- 🔧 TOR-01-gjbVCHn — fixed during wrapup: the deviation check was not independent and the resolution's unit was wrong; now checked by an independent sampler and converted from mm.
- 🔧 snappyHexMeshDict now carries `locationInMesh` (the validated material point) and the castellatedMesh/snap/addLayers switches.
- ✅ TOR-01-15Ha9W0, TOR-02-LHT4CV6, TOR-02-Ioz8qju passed as built; tests strengthened (real focus, inline y⁺ error).
- ❌ The implementer handoff reported 0 deferrals; all 6 gaps were undisclosed.

### Conclusion
Every anchor (with TOR-02-u3UOhXx in place of the superseded TOR-02-5cX7LFj) has an app-level test that drives S-01/S-02/S-04 through egui input and the stub backend's real-format logs, and asserts the Then's texts, values and files with independent checks where numbers are compared. All quality gates pass, including release clippy. Real snappyHexMesh/solver behaviour is for the nightly WSL2 validation.

### Manual verification performed: No

## Known Issues / Follow-ups

- The whole case (STL, `blockMeshDict` with `scale 1`, refinement boxes, `locationInMesh`) is written in the geometry's own unit, so a millimetre project produces a non-SI case — a cross-cutting unit decision beyond this epic.
- The golden snappyHexMesh layer log and the `nProcs` line need confirming against real v2406 and OpenFOAM 11 runs in the nightly validation.
