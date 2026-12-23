# ORION — Architecture Document

> **Note:** Refreshed 2026-11-22 after Epic 5VCJdAl (Settings > OpenFOAM installation choice) and
> Epic KkBQccl (user-set force and moment references) merged (Implemented; its wrapup is pending), on top of Epic KbcEj8T (Numerical Trust)
> completed, on top of Epic QS1WSmb (Results Depth — Derived Fields & Force Breakdown) and Epic cWg5k62 (Geometry, Mesh & Run
> Depth, including its wrapup corrections: boundary layers, `locationInMesh`, `forceCoeffs1` from
> wizard inputs, final write on convergence, physical-core default, background surface wrap), and
> after Epic OD4mavv's wrapup extended the case writer to a complete steady RANS case, on top of Epic
> jNF7Dy7 (Post-Processing, including its wrapup fixes), Epic YptOlU9 (Run Control & Monitoring),
> Epic OD4mavv (Case Setup Wizard), Epic l44GpCB (Reliability), Epic REIorbV (Mesh Generation &
> Quality Gate), Epic 5SBgt9C (Geometry Import & Preparation), and Epic mVeMcNZ (Walking Skeleton).
> Epic notBBDU (Change History) is also implemented. Sections that describe unbuilt epics are marked
> *(planned)* or *(to be completed during implementation)*. Run `/peak-workflow:refresh-docs` after
> completing further epics.

---

## 1. System Overview

ORION is a Windows-native GUI that takes a CFD engineer from geometry import through
meshing, case setup, run control, live monitoring, post-processing, and numerical-trust analysis
with no manual OpenFOAM dictionary editing. It is a single-machine desktop application that
drives OpenFOAM (v2406 and OpenFOAM 11) as an external process inside WSL2, with a stub backend
standing in for the real solver during fast tests.

The built system is the application shell, the CLI entry point, the backend interface, the theme
system, the native geometry/meshing/case-writer/run-control/post-processing crates, a minimal
real 3D viewport, and the Geometry Workspace (S-01), Mesh Workspace (S-02), Case Setup Wizard
(S-03), Run & Monitoring (S-04), Post-Processing (S-05), and History & Trust (S-06, Change History
region) screens. The Geometry Workspace imports ASCII and binary STL files, runs a watertight check
and open-loop repair, offers a background, cancellable voxel-band surface wrap for surfaces repair cannot close, names
patches from selected faces, sizes a domain box, adds refinement boxes, and takes a material point
for the meshing pre-check. The Mesh Workspace writes the OpenFOAM mesh case and runs
`blockMesh` then `snappyHexMesh` then `checkMesh` (castellation, snap, and boundary layers on every wall patch, with `locationInMesh` taken from the validated material point) with progress and cancel (with a
`decomposePar` → `snappyHexMesh -parallel` → `reconstructParMesh` wrap when the project uses more
than one core). Before meshing it blocks a material point inside the geometry or outside the domain,
and it shows a y+ first-layer-thickness calculator and a per-patch Layer Coverage table. It shows a
mesh-quality check table parsed from real `checkMesh` output, highlights failed cells in the 3D
viewport, offers a documented suggested fix, and gates the Case Setup workflow-bar tab behind every
check passing or a justified override recorded in a change-history log. The Case Setup Wizard
assigns a boundary-condition role (Inlet, Outlet, Wall, or Freestream) to every patch of the real
mesh, collects inlet velocity and turbulence intensity with inline validation (neither has a
default), prefills kinematic viscosity and turbulence length scale as visible, editable declared
defaults, applies documented scheme and turbulence-model defaults unless overridden, and writes a
complete steady incompressible RANS case for both OpenFOAM v2406 and OpenFOAM 11 with no manual
dictionary edit required: both sets of property files, `fvSchemes`, `fvSolution` (solvers and
relaxation for p, U, k, and epsilon or omega), `0/{U,p,k,nut}` plus `0/epsilon` or `0/omega`, and
wall functions on Wall-role patches. The Run & Monitoring
screen starts and stops `simpleFoam` over the existing WSL2 `Backend` trait, plots live per-field
residuals and a live Cl/Cd/Cm force-coefficient plot, marks a run Converged once its residuals cross
the written `fvSolution` criteria or a user-chosen monitored quantity (Cl, Cd, or Cm) settles within
a window (auto-switching to Post-Processing), names the cause when the solver stops unexpectedly,
and keeps one Run History shared by interactive and headless runs. A core-count field (default physical cores − 1, shared with the Mesh Workspace and persisted in the
project) drives the same decompose → parallel-solve → reconstruct sequence. A monitored-quantity
convergence first requests a final write, then stops the run. `run-script` validates a sweep script, generates
one case variant per combination, and runs them under a concurrency limit without letting one failure
stop the rest. Post-Processing reads a converged run's final time directory straight from the real
`constant/polyMesh` and field files on disk, never from any in-app run metadata, so a case solved
from a plain WSL terminal reads identically to one solved through the GUI. It adds a cut plane, reads
a field value at a picked point, offers five derived fields (total pressure, vorticity, Q-criterion,
wall shear stress, y+), shows a per-wall-patch Force Breakdown table, and exports a short text report.
A project now saves and reopens exactly, including case setup, mesh settings, and both histories (atomic
writes, an autosave every 60 seconds by default with crash recovery, real undo/redo, and a relaunch that reloads the last
project) — Epic l44GpCB.

Later epics extended the same screens rather than adding new ones. The Geometry Workspace gained
a voxel-grid surface wrap for surfaces that repair cannot close, plus a material-point editor. The
Mesh Workspace gained a y-plus first-layer calculator, a per-patch layer-coverage check, and a
core-count setting that runs decomposition and reconstruction around a parallel `snappyHexMesh`
(Epic cWg5k62). Run & Monitoring gained a live Cl/Cd/Cm plot and a monitored-quantity convergence
criterion. Post-Processing gained derived fields (total pressure, vorticity, Q-criterion, wall
shear stress, y+) and a per-patch Force Breakdown (Epic QS1WSmb). The History & Trust screen gained
a mesh-convergence (Grid Convergence Index) study and a four-item simulation credibility record,
which can be attached to the exported report (Epic KbcEj8T).

Epic 5VCJdAl added Settings > OpenFOAM (S-07). It finds the WSL2 distributions and the OpenFOAM v2406
and OpenFOAM 11 installations in them, adds an installation from any WSL folder through Browse…, and keeps
the chosen installation across restarts (or chooses it automatically when exactly one exists). Mesh, interactive
runs, convergence studies, and `run-script --headless` all use the chosen installation, and refuse with
named texts when there is none. Epic KkBQccl made force and moment monitoring an explicit Case Setup choice
(off by default). With it on, the wizard takes the moment centre, freestream density, reference length and
area, and drag and lift directions, and Post-Processing reports moments about that centre.

---

## 2. Tech Stack

| Layer | Technology | Status | Purpose |
| --- | --- | --- | --- |
| Application & job orchestration | Rust | Built (mesh runner, parallel run/mesh sequencing, project reliability); `rayon` planned | GUI logic, project/case model, run queue, change history |
| Project reliability | Rust (`crates/project-store`, no FFI) | Built | Crash-atomic writes, autosave (60 s by default) with rotating recovery segments, unclean-shutdown lock-file detection, a snapshot undo/redo stack, persisted run locks (Lock/Re-run/Delete in Run History), and one ordered `BackgroundWriter` worker that performs every project and autosave write. Generic over the caller's own state type — depends on nothing app-specific |
| WSL2 bridge | Rust (`crates/wsl2-bridge`) | Built (start/poll/wait/cancel; installation detection, Epic 5VCJdAl) | Drives OpenFOAM via `wsl.exe -d <dist> --exec bash -c <fixed script> …` with every user value passed as a separate argument. Each `Wsl2Bridge` is built for one explicit `OpenFoamInstallation` (`for_installation`); there is no default installation anywhere. Installations are found by fixed probe scripts (`installation.rs`, `WslProbe`), and the version comes from each installation's own `WM_PROJECT_VERSION` (only v2406 and 11 are accepted). Windows→WSL path translation (`windows_to_wsl_path`); OpenFOAM environment sourced per program; default core count = physical cores − 1, where the physical count comes from Windows `GetLogicalProcessorInformationEx` (`physical_core_count()`), and a failed detection is shown with its reason rather than defaulted. Stub backend implements the same trait |
| Geometry core | Rust (`crates/geometry`, no FFI) | Built (STL only) | STL parsing/writing (ASCII/binary, vertex welding), open-edge-loop watertight check, fan-triangulation repair, voxel-band surface wrap (`wrap.rs`: uniform-grid triangle index, multi-threaded, progress and cancel, two-way Hausdorff deviation report) for surfaces repair cannot close, patch naming, box-select, domain/refinement boxes, material-point check (`point_in_mesh`, `check_material_point`). STEP is not parsed |
| Meshing core | Rust (`crates/meshing`, no FFI) | Built | Minimal OpenFOAM case-dict generation (`blockMeshDict`/`snappyHexMeshDict`), the `blockMesh` → `snappyHexMesh` → `checkMesh` runner (with optional decompose/reconstruct around a parallel `snappyHexMesh`), real `checkMesh`-output quality parsing, polyMesh-based failed-cell topology, parsing of snappyHexMesh's own `printLayerInfo` table for Layer Coverage (average layers and achieved thickness as % of requested), boundary-layer settings (`LayerSettings`), y+ first-layer-thickness calculator, a documented suggested-fix rule table |
| Case setup core | Rust (`crates/case-writer`, no FFI) | Built | Wizard state (solver family, per-patch role including Freestream, inlet velocity/turbulence intensity, declared viscosity and length-scale defaults, scheme and turbulence-model defaults) and validation; writes a complete steady incompressible RANS case for OpenFOAM v2406 and 11 (`transportProperties`/`physicalProperties`, `turbulenceProperties`/`momentumTransport`, `fvSchemes`, `fvSolution`, `0/{U,p,k,nut}` and `0/epsilon` or `0/omega`, wall functions) — never a partial case (validates first). Also writes `decomposeParDict` and, only when force monitoring is on (Epic KkBQccl), the `forceCoeffs` and per-wall-patch `forces` function objects into `system/controlDict`, merged into one `functions {}` block; with it off, ORION's earlier force objects are removed |
| Run control core | Rust (`crates/run-control`, no FFI) | Built | `RunSession` drives the chosen installation's solver command (`simpleFoam` for v2406; `foamRun -solver incompressibleFluid` for OpenFOAM 11) over the existing `Backend` trait with no extra thread (`poll` is called once per UI frame); residual parsing/convergence, force-coefficient (Cl/Cd/Cm) parsing for both OpenFOAM layouts, a monitored-quantity convergence criterion, a Decomposing/Solving/Reconstructing stage machine used only when more than one core is requested, a `RunHistory` shared by interactive and headless runs (persisted via `project-store::atomic_write`), and the headless sweep executor (validates a TOML sweep script, generates case variants, runs them under a worker-pool concurrency limit) |
| Numerical trust core | Rust (`crates/numerical-trust`, no FFI) | Built | Grid Convergence Index per Celik et al. (2008) with Fs = 1.25 and named errors (`gci.rs`); Pass/Fail verdict against a stated tolerance and the ±10 % asymptotic-range check (`verdict.rs`); three-mesh study preparation and queued runs (`study.rs`, `<project>.convergence.json`); four-item credibility record (`credibility.rs`, `<project>.credibility.json`); built-in validation reference library whose tolerances come only from the specification (`reference_library.rs`) |
| Post-processing core | Rust (`crates/post-processing`, no FFI) | Built | Reads the real `constant/polyMesh/{points,faces,owner,neighbour,boundary}` and `<time>/{U,p,k,epsilon,nut…}` files OpenFOAM itself wrote (no app-specific metadata); validates mesh and boundary consistency at load; background case load with a cancel flag (`case_loader`); axis-aligned cut-plane ray intersection; point values reconstructed from the nearest-centred cell and its gradient (`reconstruct_scalar_at`); derived fields (total pressure, vorticity, Q-criterion, wall shear stress, y+) via divided differences; reads `forces` output in both OpenFOAM 11 and v2406 layouts; plain-text report generation with an optional attached credibility section |
| Change history core | Rust (`crates/change-history`, no FFI) | Built | `ChangeLog` — ordered, append-only change-history log (field/old value/new value/timestamp); `suppress`/`resolve_and_suppress` (suppress-and-replay, with dependency-graph detection between changes); reads/extends `<name>.history.jsonl` |
| Live residual and force-coefficient plots | `egui_plot` 0.28.1 | Built | Live per-field residual lines and Cl/Cd/Cm lines on the Run & Monitoring screen |
| Geometry/visualization interop | C++ (narrow interface) | Planned | Wraps OpenCASCADE (STEP import, Phase 8a) and VTK (mesh/field data, rendering). No C++ in the tree yet; no `cpp/` directory exists |
| GPU viewport | `wgpu` 0.20 via `egui-wgpu` 0.28 | Built (minimal) | A real, minimal 3D mesh view in the Mesh Workspace and Post-Processing: flat-shaded triangles, one directional light, an orbit camera, per-cell highlight recoloring and per-field colouring of the boundary surface (`set_colored_mesh`); each viewport owns its GPU vertex buffer. `eframe`'s `Renderer` is explicitly `Wgpu` (the `wgpu` feature is enabled in `crates/app/Cargo.toml`; before Epic REIorbV, `Renderer::default()` resolved to `Glow` because only the default `glow` feature was present) |
| UI toolkit | `egui` 0.28.1 + `eframe` 0.28.1 (`wgpu` renderer), `egui_dock` 0.13.0, `muda` 0.13.5, `rfd` 0.14.1 | Built | Native Rust UI, docking, Windows menu bar, native file dialogs; theme tokens in `crates/app/src/theme.rs` (including an `error` token); no web rendering layer |
| CLI | `clap` 4 | Built | `--version`, `--help`, `run-script <file> [--headless] [--openfoam <distribution>:<version>]` (validates and runs a sweep, sets the exit code per TOR-04-dOtQK8Z) |
| Logging | `tracing` 0.1 + `tracing-subscriber` 0.3 | Built | Level-first plain-text logs to stderr |
| CI | GitHub Actions | Built | `.github/workflows/ci.yml`: build, test, clippy, fmt on `windows-latest` for every push to `main` and every non-draft PR into any branch (a push to `develop` alone does not trigger it; docs-only changes skip it) |
| Project storage | Plain-text OpenFOAM-compatible dictionaries + JSON-lines change log + JSON run history | Built | No database. The change log (`<name>.history.jsonl`) is read and extended, never rewritten, by `crates/change-history`'s `ChangeLog` |
| External solver | OpenFOAM v2406 / OpenFOAM 11 under WSL2 | Built (via `Backend`); real v2406 and OpenFOAM 11 runs verified in Epic 5VCJdAl (and run by Epic KkBQccl, wrapup pending) | Real CFD computation — `blockMesh`/`snappyHexMesh`/`checkMesh`/`decomposePar`/`reconstructParMesh`/`simpleFoam` are driven against the stub backend in fast tests; a real run is the nightly/weekly validation gate's job |

---

## 3. Data Sources

Geometry input is STL (ASCII and binary), parsed by `crates/geometry/src/stl.rs` with bounded
allocation. The file dialog offers STL, STEP, and STP, but only STL is parsed: a `.step` or `.stp`
file is rejected with the named error "Could not import this file: unsupported format. Choose an
STL file." and a Retry action. Project files are written as `<name>.orion.json`
(`crates/app/src/project.rs`, `crates/app/src/project_state.rs`).

`crates/meshing/src/case_writer.rs` writes the OpenFOAM mesh case (`system/controlDict`,
`system/blockMeshDict`, `system/snappyHexMeshDict` (with `castellatedMesh`, `snap`, and `addLayers` on, one region and one `nSurfaceLayers` entry per wall patch, and `locationInMesh` from the validated material point), `constant/triSurface/geometry.stl`) under
`<project-dir>/case/` — just what `blockMesh`, `snappyHexMesh`, and `checkMesh` need. `snappyHexMesh`
then writes `constant/polyMesh/`, which `checkMesh -writeSets` and `crates/meshing/src/poly_topology.rs`
read back to map failed checks to cells. `crates/case-writer` adds `system/fvSchemes`,
`system/fvSolution`, the viscosity and turbulence property files for both OpenFOAM versions
(`constant/transportProperties` and `constant/physicalProperties`; `constant/turbulenceProperties` and
`constant/momentumTransport`), `0/{U,p,k,nut}` plus `0/epsilon` or `0/omega`, `system/decomposeParDict`
(parallel runs), the `application simpleFoam;` and `solver incompressibleFluid;` entries in
`system/controlDict` (each version reads its own), and the `forceCoeffs` and per-wall-patch `forces`
function objects appended to `system/controlDict` inside one shared `functions {}` block. With force monitoring on (Epic KkBQccl), both blocks write `CofR` from the user's moment centre (metres), `rhoInf` from the user's freestream density, and `forceCoeffs1` `lRef`/`Aref`/directions from the wizard's SI `ForceReferences`. Each force block carries a `// ORION: rhoInf …` marker line that identifies a deliberate density. Post-Processing reads `CofR` and `rhoInf` back.

Installation choice (Epic 5VCJdAl) is stored in the GUI's `app-state.json` (`%APPDATA%\ORION\app-state.json`, `openfoam: { chosen, added }`), which the CLI reads too.

Outputs read back from disk: `checkMesh` stdout (quality parser), `snappyHexMesh`'s `printLayerInfo`
table (Layer Coverage) and its `nProcs : N` banner, `<time>/` field files and `constant/polyMesh/` (Post-Processing),
`postProcessing/<name>/…` forces output (`forces.dat` for OpenFOAM 11, `force.dat`/`moment.dat` for
v2406), and the `forceCoeffs` output (`forceCoeffs.dat` for OpenFOAM 11, `coefficient.dat` for v2406),
which the Run & Monitoring screen tails. The v2406 coefficient columns are read by name from the file's `# Time …` header, and only complete lines are read.

`crates/app/src/change_log.rs` was superseded by `crates/change-history`; override and suppression
entries are appended to `<name>.history.jsonl`. The reference-case catalogue
(`docs/implementation-plan.md` §7.1) is not yet read.

Numerical-trust state is stored beside the project file: `<name>.convergence.json` (study
records), `<name>.credibility.json` (per-run basis choices), and a `convergence-study-<id>/`
folder holding the three study cases (`mesh-0` to `mesh-2`). Run-control state is `<name>.runs.json`.

---

## 4. IPC Contracts

### Backend trait

The `wsl2_bridge::Backend` trait is the shared interface both the real WSL2 bridge
(`crates/wsl2-bridge`, type `Wsl2Bridge`) and the stub backend (`crates/stub-backend`, type
`StubBackend`) implement: `start(distribution, program, args)` starts a process; `poll_output()`
drains output lines received since the last call; `try_wait()` returns `None` while still
running or `Some(Ok(exit_code))`/`Some(Err(_))` once it exits; `cancel()` stops the run. The real
`cancel()` kills the Linux process first: the wrapper script reports the Linux PID, and `cancel`
runs `wsl.exe -d <distribution> --exec kill -TERM -- <pid>` (argv only; the PID is a number) and then
kills the `wsl.exe` child. Killing `wsl.exe` alone would leave the solver running.

The real bridge starts `wsl.exe -d <distribution> --exec bash -c <fixed script> orion-openfoam
<bashrc> <program> <args…>` (built by `wsl2_bridge::openfoam_exec_argv`). `--exec` starts `bash`
directly without a Windows-side shell, the script is a fixed string that sources the OpenFOAM
`bashrc` and then `exec`s the program, and every user-supplied value (case path, arguments) is a
separate positional argument. The mesh runner translates the case directory from Windows to WSL form
with `wsl2_bridge::windows_to_wsl_path` before it reaches the argument list; the run-control path
translates its case directory the same way (`RunSession` start), so `simpleFoam` never receives a raw
Windows path. Stdout and stderr are read
on a background thread into a shared buffer `poll_output` drains. The stub (`StubBackend`) is
builder-configured (`with_output`, `with_exit_code`, `with_program_exit_code`,
`with_program_output`, `with_program_files`, `with_delay_polls`, `with_output_per_poll`,
`with_simulated_decomposition`) so a fast test can simulate a long-running, then-completing-or-
cancellable process deterministically, with a per-program exit code, output, and files, and it
records `programs_started` so a test can assert the exact stage order.

`BackendError` has two variants:

- `Unreachable { distribution }` — the WSL2 distribution could not be reached. The Geometry
  Workspace's WSL2-unreachable banner keys on this variant (`gui.rs` maps it to
  `ErrorBanner::wsl2_unreachable`); the Mesh Workspace's mesh-run failure path also surfaces it
  as the failing stage's error.
- `ProcessError(String)` — the process could not be started or waiting on it failed.

Every argument is passed as a separate `.arg()`, never a shell string, per the Security Baseline.
`crates/meshing/src/runner.rs` is the first real caller: `run_mesh_sequence` drives `blockMesh`,
`snappyHexMesh -overwrite`, and `checkMesh -allGeometry -writeSets` in sequence over this trait,
polling until each exits (checking a shared cancellation flag between polls so Cancel stops a run
within milliseconds of the flag being set, not just at a stage boundary). With more than one core it
inserts `decomposePar` before a parallel `snappyHexMesh` and `reconstructParMesh -constant` after it,
so `constant/polyMesh` is reconstructed before `checkMesh` runs. Each stage has a `FailureCause` and a
per-stage log, so the failing stage is named and "View log" opens at that stage's section.

### CLI contract

`orion` (crate `app`, binary `orion`):

| Invocation | Behavior | Exit |
| --- | --- | --- |
| `orion --version` | Prints `orion v<semver>` to stdout | 0 |
| `orion --help` | Prints usage to stdout | 0 |
| `orion` (no subcommand) | Launches the GUI | — |
| `orion run-script <file> [--headless] [--openfoam <distribution>:<version>]` | Validates the sweep file, generates one case variant per combination, runs them under the concurrency limit, prints one result line per case to stdout (diagnostics to stderr). Top-level `orion --headless <script>` is shorthand for `run-script <script> --headless`; the sweep behaves the same with or without the flag | 0 when every case ran to completion (converged or not); 1 when any case failed (mesh quality gate, solver crash or could not start), timed out or was cancelled; 2 if the sweep file is missing or invalid (including an unknown sweep parameter or a `project` that is not a project file) |
| `orion self-check-logging` (hidden) | Emits one line per log level, used by tests | 0 |
| `orion run-script … --stub-backend` (hidden) | Drives the stub backend instead of WSL2, used by CLI tests | as above |
| Invalid flag or argument | Usage hint to stderr | 2 |

Installation selection (Epic 5VCJdAl): without `--openfoam`, the headless run uses the installation saved in
Settings > OpenFOAM; if none is saved, the only detected installation is used. An `--openfoam` value that
names no installation exits 2 and starts nothing. No installation found, several found with none chosen,
or a chosen installation that no longer exists exits 1 and starts nothing.

Exit codes: 0 success, 1 operational failure, 2 invalid invocation. Headless sweep execution is
built by Epic YptOlU9 (Run Control & Monitoring). A hidden `--stub-backend` flag, used only by the
CLI tests, drives the deterministic stub backend instead of WSL2.

---

## 5. Backend Architecture

Eleven workspace crates (`Cargo.toml` members):

| Crate | Contents |
| --- | --- |
| `crates/app` (lib `app`, bin `orion`) | `cli.rs` (argument parsing, exit codes, `run_script` — the headless sweep entry point; `resolve_installation`: option, then saved choice, then the single detected installation; `headless_mesh` through the shared mesher and quality gate), `logging.rs` (startup version stamp, level-first formatter), `gui.rs` (app shell, workflow bar with a per-tab enabled gate, native menu, import dialog with STL/STEP/STP filter, Model Tree, window-state persistence, autosave/lock/recovery/undo-redo wiring, `raw_input_hook` modal focus filter, one `ScrollArea` per tab body), `single_instance.rs` (second-launch focus), `project.rs` (`Units` with `to_meters`, `name_problem` validation, project file creation), `project_state.rs` (`ProjectState` — the full save/reopen/undo-redo snapshot spanning the screens), `theme.rs` (tokens, including `error`), `viewport.rs` (the minimal `egui-wgpu` 3D mesh viewport with `OrbitCamera::screen_to_ray`, `world_to_screen`, highlighted-cell overlay, and `set_colored_mesh`), `screens/openfoam_settings.rs` (S-07 Settings > OpenFOAM: detection worker, listing, Browse…, Refresh, Save, `usable()` refusals; Epic 5VCJdAl), `state_file.rs` (`app-state.json`), `screens/geometry_workspace.rs` (S-01 state and rendering, wrap panel, material-point editor), `screens/mesh_workspace.rs` (S-02 state and rendering, y+ calculator, Layer Coverage, core count, modal override dialog), `screens/case_setup_wizard.rs` (S-03), `screens/run_monitoring.rs` (S-04, Cl/Cd/Cm plot, convergence criterion editor, core count), `screens/post_processing.rs` (S-05: background load with Cancel, field colouring with a min/max/mean summary, cut plane and point readout, `export_report_to`, derived-field selector, Force Breakdown table), `screens/history_trust.rs` (S-06 region owner: the Change History region from Epic notBBDU, then the convergence and credibility regions, all in one vertical scroll area), `screens/convergence_study.rs` (S-06 Mesh Convergence / GCI Study region and form — Epic KbcEj8T), `screens/credibility_record.rs` (S-06 Credibility Record card and Attach to Report — Epic KbcEj8T), `widgets/` (`error_banner.rs`, with a per-error action label; `core_count.rs`, the shared core-count field with an explicit detection-failure state), `test_support.rs` (debug-only fault and latency switches) |
| `crates/change-history` (lib, pure Rust, no `app` dependency) | `ChangeEntry` (field/old value/new value/timestamp, plus `patch_created`/`patch_referenced` for dependency detection, `suppresses`/`resolves` for the two meta-entry kinds), `ChangeLog` (`load`/`record`/`entry`/`entries`/`truncate`/`is_suppressible`/`is_suppressed`/`rebuild_full`/`suppress`/`resolve_and_suppress`/`restore`/`dependents_of`/`effective_patch_referenced`/`persist_from`), `SuppressOutcome`/`DependencyConflict`, `diff`, `append_entry`/`append_entries` (all-or-nothing batch), `history_path`, `now_rfc3339` |
| `crates/geometry` (lib, pure Rust) | `stl.rs` (`parse`, `parse_bytes`, `write`, `is_supported_extension`), `mesh.rs` (`TriangleMesh`, bounding box, centroid, signed volume), `watertight.rs` (O(E) ordered boundary walk for open-edge loops), `repair.rs` (fan-triangulation hole closing, `RepairReport`), `wrap.rs` (voxel-band surface wrap, `wrap_surface` and `wrap_surface_with_control` (progress and cancel), `TriangleIndex` uniform-grid index, `point_to_mesh_distance`, two-way Hausdorff `WrapReport`), `patch.rs` (`PatchSet`, `faces_in_box` spatial box-select), `domain.rs` (`DomainBox` in chord multiples, `RefinementBox`, `world_bounds`, `point_in_mesh` ray-cast parity, `point_in_box`, `check_material_point`) — state types are serde-serializable for `ProjectState` |
| `crates/meshing` (lib, pure Rust) | `case_writer.rs` (writes `system/blockMeshDict`/`system/snappyHexMeshDict`/`system/controlDict` and the geometry STL — `controlDict`'s `endTime` is 1000, not 1, since the `simpleFoam` run reads it and `residualControl` stops it early on convergence), `runner.rs` (`run_mesh_sequence`/`run_mesh_sequence_with_progress`, `MeshStage` including `DecomposePar`/`ReconstructParMesh`, `MeshRunOutcome`, `FailureCause`, `log_from_stage`), `quality_parser.rs` (`QualityCheck`, `parse_checkmesh_output` — reads real checkMesh output; zero parsed checks or an unreadable value is an error, never a pass; `parse_label_list` for `-writeSets` sets), `poly_topology.rs` (`PolyTopology::load` — polyMesh plus checkMesh sets → failed cells/faces, `failed_cells_for_check`), `suggested_fix.rs` (`suggest_fix`, `SuggestedFix` carrying a feature-refinement level change, `sharp_feature_edges`), `yplus.rs` (`YPlusInputs`, `first_layer_thickness_m`, `CF_FORMULA_STATEMENT`), `layer_coverage.rs` (`LayerCoverage`, `parse_layer_addition_log`, which reads the real `printLayerInfo` table: average layers and achieved thickness as % of requested; `LayerSettings` with defaults 3 layers, expansion 1.2, final 0.3, minimum 0.1) — `MeshRunOutcome` (including `snappy_processes`, parsed from snappyHexMesh's own `nProcs : N` banner)/`QualityCheck`/`MeshStage` are serde-serializable |
| `crates/case-writer` (lib, pure Rust, depends on `geometry`) | `units.rs` (`LengthUnit`, the one length-unit conversion table, moved here from `meshing` by Epic KkBQccl), `forces_function_object.rs` (`DENSITY_MARKER`, `write_forces_function_objects` taking `ForceReferences`), `wizard_state.rs` (`force_monitoring`, `ForceReferences` in SI, `force_references`, `SolverFamily`, `PatchRole` = Inlet/Outlet/Wall/Freestream, `PatchAssignment`, `TurbulenceModel` = kEpsilon (default) or kOmegaSST, `SchemeDefaults`, `PhysicalInputs`, declared viscosity/length-scale defaults, `WizardState`, `FieldError`), `dict_writer.rs` (`write_case` — writes `forceCoeffs1` from wizard inputs, validates first via `WizardState::all_errors`, writes the complete RANS file set listed in §3 only on success; inflow k/epsilon/omega from intensity and length scale with C_mu = 0.09; `decompose_par_dict_text`/`write_decompose_par_dict`; `ForceCoeffsConfig`/`append_force_coeffs_function_object`), `forces_function_object.rs` (`forces_function_object_text`, `append_forces_function_objects` — one block per Wall-role patch, appended to `controlDict`), `functions_block.rs` (the shared `functions {}` block merge used by both writers, so two additions never become two sibling blocks) |
| `crates/run-control` (lib, pure Rust, depends on `wsl2-bridge` and `project-store`) | `residual.rs` (`ResidualSample`, `ResidualAccumulator`, `is_converged` against the fixed `fvSolution` criteria), `force_coeffs.rs` (`ForceCoeffSample`, `ForceCoeffsFileFormat` detected from the file name and parsed for both layouts, with columns read by name from the file's header, `find_force_coeffs_file`, `MonitoredQuantity`), `convergence.rs` (`ConvergenceCriterion`, `spread_percent`, `is_converged` — asymptotic window/tolerance check), `session.rs` (`RunSession` — drives one `Backend` with no extra thread; `RunStatus`, `RunEvent`; Decomposing/Solving/Reconstructing stages only when `num_cores > 1`; a FinalWrite stage for monitored convergence: `stopAt writeNow;`, a bounded wait of `FINAL_WRITE_TIMEOUT` (120 s) with the timeout stated on screen, then `stopAt` restored, `startFrom latestTime;`, and reconstruct when cores > 1), `history.rs` (`RunRecord` with `final_iteration`, `RunSource`, `RunHistory` — `save`/`load` via `project_store::atomic_write`), `sweep.rs` (`SweepFile`/`parse_sweep_file` — TOML `[[combinations]]` rows; `generate_case_variants`; `run_sweep` — a worker-pool over a shared queue, one worker per concurrency slot, each running one `RunSession` to completion before pulling the next case) |
| `crates/project-store` (lib, pure Rust, no `app` dependency) | `atomic_write.rs` (`atomic_write`, `save_json`/`load_json`), `autosave.rs` (`should_autosave`, rotating-segment `write_recovery_segment`/`recover`), `lock.rs` (`acquire_lock`/`release_lock`/`was_unclean_shutdown`), `undo.rs` (`UndoStack<T>`), `run_lock.rs` (`Run`, `RunLockedError`) — generic over the caller's own state type, so it has no dependency on `app` and no cycle |
| `crates/wsl2-bridge` | `installation.rs` (`OpenFoamVersion` v2406/11 from `WM_PROJECT_VERSION`, `OpenFoamInstallation` = distribution + Linux folder, `SolverCommand` per version, `WslProbe` with fixed probe scripts and paths passed as positional parameters, `detect_all`, `\\wsl.localhost` path mapping), `Backend` trait (`start`/`poll_output`/`try_wait`/`cancel`), `BackendError`, `Wsl2Bridge` (built per installation by `for_installation`; drives `wsl.exe` with piped output and a kept `Child` handle), `openfoam_exec_argv` (the argv-only `--exec bash -c` invocation), `windows_to_wsl_path` / `wsl_to_windows_path`, `contains_shell_metacharacters` (defense in depth for a path reaching argv), `default_core_count_from` / `detected_default_core_count` (physical cores − 1), `physical_core_count()` (Windows `GetLogicalProcessorInformationEx`, `RelationProcessorCore`) |
| `crates/stub-backend` | `StubBackend` (succeeds by default; `forced_unreachable(distribution)` returns `Unreachable`; per-program exit codes/output/files; `with_delay_polls`/`with_output_per_poll` for deterministic progress/cancel/streaming tests; `with_simulated_decomposition` fabricates processor directories and the reconstructed marker; `programs_started` history). Golden `checkMesh` fixtures live under `fixtures/` |
| `crates/post-processing` (lib, pure Rust, no FFI, no `app` dependency) | `case_loader.rs` (`load_case` on a background thread with a cancel flag; `CaseLoadError` variants `DecomposedOnly`, `NoResults`, `MeshMissing`, `MeshUnreadable`, `Incomplete`, `Cancelled`; `read_solver_application` from `controlDict`), `poly_mesh.rs` (`load_poly_mesh`, which keeps points and boundary faces and rejects non-finite points; `parse_points`/`parse_faces`/`parse_owner_or_neighbour`, `parse_boundary`, cell centers as the average of touching-face centers, `cell_neighbours`, `wall_faces`, Newell face normals, `validate_mesh_consistency`/`validate_boundary_consistency` at load), `field_reader.rs` (`parse_field_file` — `uniform`/`nonuniform` `internalField`, `find_latest_time_dir`, `read_result_fields`), `derived_fields.rs` (`reconstruct_scalar_at`, the nearest-centred cell value plus gradient × offset; `total_pressure`, `velocity_jacobian`, `vorticity_magnitude`, `q_criterion`, `parse_kinematic_viscosity`, `read_case_kinematic_viscosity` (`transportProperties` for v2406, `physicalProperties` for OpenFOAM 11), `wall_shear_and_y_plus`), `forces_reader.rs` (`read_patch_forces`, `read_all_patch_forces` — nested-parens OpenFOAM 11 layout first, then the flat v2406 pair; `read_forces_settings` — `CofR` and `rhoInf` from each `<patch>_forces` block in `controlDict`; `read_force_breakdown` and `ForceUnits` — units from `p`'s dimensions and `rhoInf`, with the density marker distinguishing a deliberate `rhoInf 1`; `read_force_axes` and `ForceAxes` for the case-axes table; `monitoring_was_off`), `cut_plane.rs` (`Axis`, `CutPlane`, `ray_plane_intersection`, `nearest_cell`), `report.rs` (`generate_report_text`, `write_report`, `append_credibility_section` — takes plain lines so this crate does not depend on `numerical-trust`) — reads only real on-disk OpenFOAM files, never any `app`-specific metadata |
| `crates/numerical-trust` (lib, pure Rust; depends on `meshing`, `run-control`, `post-processing`, `project-store`, `wsl2-bridge`) | `gci.rs`, `verdict.rs`, `study.rs`, `credibility.rs`, `reference_library.rs` — contents are described in the Numerical trust core row of §2 (Epic KbcEj8T) |

Geometry import and mesh generation run on a background thread with the same
channel-plus-shared-cancellation-flag shape: `GeometryWorkspace::begin_import`/`poll_import`/
`cancel_import` for the STL parse; `MeshWorkspace::begin_mesh`/`poll_mesh`/`cancel_mesh` for the
`blockMesh`/`snappyHexMesh`/`checkMesh` sequence (injecting a `Backend` via a constructor closure,
so a real `Wsl2Bridge` is used in `gui.rs` and a `StubBackend` in tests). `import_from_path` is
the blocking wrapper used by headless code and tests for import; mesh generation has no such
headless wrapper yet (not needed by this epic's TORs). The surface wrap runs on a background thread
too: `GeometryWorkspace::submit_wrap` starts it, `poll_wrap` reads progress each frame, and `cancel_wrap` (the "Cancel wrap" control) stops it.

**Reliability (Epic l44GpCB).** `OrionApp::with_undo_snapshot` wraps the central panel's render call
each frame. It fingerprints `ProjectState` before and after rendering (a cheap per-frame fingerprint, not a
full clone or compare); if the state changed, it pushes the pre-edit snapshot onto
`undo: UndoStack<ProjectState>` and queues an atomic save of the new state to the open project's file. Undo
and redo also save the project file. Every project-file and autosave-segment write goes through one
`project_store::autosave::BackgroundWriter`, a single ordered worker, so the UI frame never blocks on disk.
Each file records its write time, and recovery orders by that rather than by file mtime. `maybe_autosave`
checks once the autosave interval (60 s by default, REL-01; 1 to 60 s in Settings > General) has passed and queues a full `ProjectState` write to one of two rotating recovery-segment files;
autosave is suspended while a recovery decision is pending. A `<name>.lock` file is created whenever a project
opens (a relaunch reloads the last project and re-takes its lock) and removed only in `on_exit` (never called
on a force-kill), so its presence at the next launch means the previous shutdown was unclean. `OrionApp::new`
then opens the modal "Recover Project?" prompt, which is drawn on every tab; Recover is the default and Escape
triggers it. Recovery takes the newest readable of segment A, segment B, and the project file, and a banner
names what a damaged autosave lost. Project files are written through `project_store::atomic_write`, which calls
`sync_all` before rename (directory fsync is a documented no-op on Windows).

**Case setup (Epic OD4mavv).** `crates/case-writer` models the wizard as a `WizardState` that is
checked, not trusted: `WizardState::all_errors()` (every unassigned patch role plus the
boundary-condition field checks) is the *same* function both the Case Setup Wizard's "Solve"
button (`add_enabled`) and `dict_writer::write_case` itself call — the UI gate and the writer's
own validation can never disagree, since there is only one validation function. The dict content
only needs `WizardState`, never `TriangleMesh` directly, so `write_case` has no dependency on the
mesh beyond the patch names already carried in `WizardState::patch_roles`.

**Mesh generation and parallel sequencing (Epics REIorbV and cWg5k62).** `run_mesh_sequence`
treats a user-visible failure as data, not a panic: every stage's output is checked, an empty or
unreadable checkMesh table is an error (never an all-pass), and the Mesh Check table shows each
value exactly as checkMesh printed it against its limit. Failed-cell highlighting does not use
checkMesh's volume-cell IDs as STL triangle indices. `poly_topology::PolyTopology::load` reads
`constant/polyMesh` plus the `-writeSets` sets, rejects any cell index at or above the face count, and maps each failed check to its cells and faces,
and `MeshViewport::set_highlighted_cells` draws exactly those. With `num_cores == 1`, the path
never leaves the single-process sequence, so earlier serial behavior is unchanged. Larger counts
insert `decomposePar` → parallel `snappyHexMesh` → `reconstructParMesh` before `checkMesh`. The
same decompose/solve/reconstruct staging is used in `RunSession` when more than one core is
requested. The one exception to the pure-argv rule is `wsl2_bridge::openfoam_exec_argv`'s fixed
bash script, which is a constant string and never built from user input.

**Run control (Epic YptOlU9, extended by cWg5k62).** `RunSession` is driven directly from the UI
thread's own per-frame `poll()` call — unlike `meshing::runner::run_mesh_sequence`, it needs no
`std::thread::spawn` of its own, because `Backend::poll_output`/`try_wait` are already
non-blocking (the real `Wsl2Bridge`'s reader threads already live inside the `Backend`
implementation itself). The `forceCoeffs` output is tailed on the same poll. Convergence is
either the residual criterion or a user-chosen monitored quantity (Cl, Cd, or Cm) whose spread over
a window falls under a tolerance. In the second case the run first writes a final time directory and then stops: the FinalWrite stage sets `stopAt writeNow;` in `controlDict`, waits up to `FINAL_WRITE_TIMEOUT` (120 s) for the solver's write (per processor for a parallel run), restores the original `stopAt`, sets `startFrom latestTime;`, and reconstructs the mesh and fields when more than one core ran. If the solver does not finish its write in time it is stopped, and the screen says so. `run_control::sweep::run_sweep`'s worker pool reuses
`RunSession` per case, so the headless path and the interactive path share the exact same
convergence/failure logic — a case run headlessly and one run from the GUI are told apart only by
`RunRecord::source` in the shared `RunHistory`, not by any different code path.
The solver command is chosen per installation (Epic 5VCJdAl): `simpleFoam` for v2406, and
`foamRun -solver incompressibleFluid` for OpenFOAM 11. The `forceCoeffs` tail is read incrementally (`ForceCoeffsTail`), so each poll parses only newly appended
lines. A 2D case can converge too (no `Uz` is required). Sweep workers wait on their `RunSession` with a
20 ms poll sleep (`SWEEP_POLL_INTERVAL`), not a busy loop. A sweep's `base_case` is resolved relative to
the sweep file's folder. Its `end_time`, `delta_t`, `write_interval`, and `kinematic_viscosity` values are
written into each variant's `system/controlDict` and `constant/transportProperties` (or
`constant/physicalProperties` for OpenFOAM 11); any other parameter name is refused with exit 2. Each sweep
case is recorded in the named project's one Run History file, `<project>.runs.json` (the file the GUI reads).
Each record holds its own start time, `case_dir`, and plain-text status, and its log is opened only from
inside that record's case folder. The sweep file must name `project`.
`crates/app/src/cli.rs::run_script` gains a hidden `--stub-backend` test-only flag (mirroring the
existing hidden `self-check-logging` subcommand) so `assert_cmd` can exercise the full headless path
with no WSL2/OpenFOAM installation.

**Post-processing (Epics jNF7Dy7 and QS1WSmb).** `crates/post-processing` reads real OpenFOAM output
files directly — `constant/polyMesh/{points,faces,owner,neighbour,boundary}` and `<time>/{U,p,k,epsilon}` —
with no dependency on `run_control::session::RunSession` or any other in-app run metadata, so a case
solved from a plain WSL terminal (TOR-05-jOrfkkV) reads identically to one solved through the GUI. A
cell's center is the average of the centers of every face that touches it, a documented simplification
of the true volume-weighted centroid. Derived fields use directional divided differences along each
cell's neighbour links (central when both sides exist, one-sided otherwise), which reconstruct an affine
field exactly. Wall shear stress and y+ assume a no-slip wall with a linear near-wall profile, and `nu` is
read from `constant/transportProperties` (v2406) or `constant/physicalProperties` (OpenFOAM 11). If neither
yields a valid positive `nu`, those fields show a named "unavailable" message rather than a silent default.
Wall patches are read from `constant/polyMesh/boundary` (`type wall;`), independent of Case Setup's
Wall-role assignment. Derived fields are computed once per load on the background loader
(`derived_fields::compute_derived_fields`, O(cells + links)), and the screen only displays stored values;
Post-Processing never recomputes them per frame, and its view text is cached (`ViewCache`, rebuilt by
`refresh_view` when an input changes). The Force Breakdown is read once per load (`read_force_breakdown`)
and again only on Reload Results. It lists each wall patch plus a Total row, and a patch whose
forces output is missing from both layouts shows a named message rather than a blank table. The cut plane
is logically axis-aligned. The picked point comes from ray–plane intersection against it (`OrbitCamera::screen_to_ray` → `cut_plane::ray_plane_intersection`), and the field values there are reconstructed from the nearest-centred cell and its gradient (`derived_fields::reconstruct_scalar_at`) — never mesh/triangle ray casting. `load_poly_mesh` likewise rejects any owner/neighbour cell index at or above
the face count at load, before any derived field is computed. The plane and the picked point are drawn as a 2D `egui` painter overlay, projected through the viewport's own camera (`world_to_screen`), on the same `MeshViewport` rect Mesh Workspace uses (`PostProcessing::draw_viewport_overlay`), not a second `wgpu`
render pipeline. `MeshWorkspace` and `PostProcessing` each get their own `MeshViewport` instance (`gui.rs`'s
`viewport` and `post_viewport` fields).

**Change history & rollback (Epic notBBDU).** `crates/change-history`'s `ChangeLog` is an in-memory
view over the `<name>.history.jsonl` file. Recording: the Case Setup Wizard's `commit_edits()` queues each
completed edit (focus loss/Enter, selection change, Reset, step navigation, leaving the tab — never per
keystroke) as a field-edit entry, with wizard fields mapped to history fields by
`case-writer`'s `history_field_values`/`apply_history_field`. `gui.rs`'s `flush_case_history` writes the
queue with one atomic `append_entries`; on failure the entries are re-queued and an error banner names
the next action. Dependencies are matched by patch: a role edit creates a patch
(`field_edit_creating_patch`), and BC value edits reference the inflow patch
(`field_edit_referencing_patch`).

The log is append-only end to end: suppressing a change, resolving a dependency conflict, or restoring a
suppressed change never rewrites an earlier entry — each appends a new entry (`kind: "suppression"`,
`"dependency_resolution"`, or `"restoration"`) that *marks* an earlier one, so "is change #N suppressed"
and "what does change #N currently reference" are derived by replaying the log (`is_suppressed`,
`effective_patch_referenced`), never stored as mutable flags. A dependency exists when a live change's
effective `patch_referenced` matches another change's `patch_created`.

Suppression rebuilds the case: `rebuild_full` replays every live edit except the suppressed one (each
field starts from its first `old_value`; live edits apply last-write-wins). `HistoryTrust` applies the
rebuilt values to the live Case Setup wizard and the project, rewrites the dictionaries if the case was
already written, and renders a diff region listing each field as before → after. "Restore this change"
un-suppresses by appending a `restoration` entry and applies at once.

The History & Trust screen (S-06) owns the Change History table and its two modal dialogs (suppress
confirm, dependency conflict), which use the shared `widgets::modal` helper. History reloads on each tab
entry. Mesh-quality override rows do not offer Suppress. The mesh-convergence/GCI and credibility-record
regions (Epic KbcEj8T) render below it, described below.

**Numerical trust (Epic KbcEj8T).** A Grid Convergence Index study runs three cases through one
queue: the original plus two refinements at √2 or 2. `prepare_study` copies the case into
`convergence-study-<id>/mesh-0..2`, scales the blockMesh background cell counts by r and r², and
removes `polyMesh` so the refined meshes are generated again. `run_study` runs on a background
thread and polls the solver every 20 ms. The GCI (Celik et al. 2008, Fs = 1.25) is shown only after
all three cases succeed. The credibility record is built from the latest completed study for the
case, the selected run's convergence status, and reference-library entries whose tolerances come
from the specification. `post_processing::report::append_credibility_section` receives plain lines,
so `post-processing` does not depend on `numerical-trust`.

Not built yet: the job runner beyond `run-control`, any OpenFOAM case-file *reader* beyond
`crates/post-processing`, and any confirmation against a real WSL2 OpenFOAM run of the GCI study, the
parallel path. The forces and forceCoeffs layouts and the complete RANS case were confirmed against real
v2406 and OpenFOAM 11 runs in Epics KkBQccl and 5VCJdAl. The parallel path belongs to the nightly/weekly reference-case
gate (`docs/implementation-plan.md` §7.1); host tests use the stub backend and a fake solver that
writes the same files.

---

## 6. Frontend Architecture

`crates/app/src/theme.rs` is the single token file: a `Tokens` struct (`paper`, `fill`, `line`,
`mid`, `ink`, `accent`, `error`) with `DARK`/`LIGHT` constants, a `Mode::follow_system()` OS-theme
reader, and `egui_visuals()` that builds an `egui::Visuals` from the tokens. Every screen composes its
colors from here, never from a hard-coded literal. The `error` token is the color error text is drawn
with (`error_fg_color`) and clears 4.5:1 against `fill` and `paper` in both themes; a contrast test reads
the applied visuals, not the raw token values.

`crates/app/src/gui.rs` owns the app shell:

- **Workflow bar:** six destination tabs in order — Geometry, Mesh, Case Setup, Run & Monitor,
  Post-Processing, History & Trust. The current tab is visually marked. The bar uses
  `horizontal_wrapped` so it does not clip at the 1024x768 minimum window size.
  `OrionApp::tab_enabled(index)` gates tab 2 (Case Setup) behind
  `MeshWorkspace::case_setup_unlocked()` (every mesh-quality check passed, or a justified
  override recorded) and tab 3 (Run & Monitor) behind `CaseSetupWizard::solved` (a validated,
  written case); every other tab is always enabled. A gated tab is drawn as a greyed label (`ui.add_enabled(false, Label)`), not a disabled button: in egui 0.28 a disabled control briefly took Tab focus and dropped it, sending Tab back to the first tab. Reaching
  convergence on Run & Monitoring switches `active_tab` to Post-Processing (index 4) automatically.
- **Tab bodies:** every tab except the Geometry Workspace's own inner scroll area renders inside a
  vertical `ScrollArea`, so a 1024x768 window never clips a control.
- **Modal dialogs:** the Mesh Workspace's Override dialog disables the background and filters Tab through
  `OrionApp::raw_input_hook` (delegating to `MeshWorkspace::filter_modal_input`) so focus cannot
  leave the dialog. Focus returns to the invoking control on close. `raw_input_hook` also delegates to
  `HistoryTrust::filter_modal_input`, so the History & Trust suppress-confirm and dependency-conflict
  dialogs trap Tab the same way (Cancel is the default and Escape cancels).
- **Native menu:** File, Edit, View, Window, Help, built from `muda` predefined items with standard
  roles. Help holds the in-app About item. File > Settings… (no accelerator) opens Settings > OpenFOAM.
- **Window state:** size, position, and maximized state are tracked from `egui`'s viewport each
  frame, persisted under the storage key `orion-window-state`, and clamped to a visible
  display on restore.
- **Single instance:** see `single_instance.rs` below.

Screens live under `crates/app/src/screens/`, one module per screen. Each is a plain state struct
kept separate from its `egui` rendering, so UX-contract logic (form validation, state transitions,
progress-visibility thresholds) stays unit-testable without a windowing system. The reference
pattern is `crates/app/src/screens/geometry_workspace.rs`, joined by the Mesh Workspace, Case Setup
Wizard, Run & Monitoring, Post-Processing, and History & Trust screens. `gui.rs`'s screen dispatch is
still a plain `if self.active_tab == N` chain, not a shared `Screen` trait. Each screen's `render_*`
methods are called by both `gui.rs` and the integration tests.

The Geometry Workspace renders the mesh as a 2D top-down (XY) preview. Patches are named from a
clicked face (right-click context menu) or from a rectangle drag that selects faces by their
projected centroid (`geometry::patch::faces_in_box`). A "Wrap Surface" panel replaces a surface that
`Repair` cannot close with a watertight voxel-band wrap at the user's resolution (entered in mm and converted through the project unit), run in the background with progress and a Cancel control,, reporting its largest
deviation from the original surface; a non-positive resolution is rejected with the value and the fix
named and focus moved to the field. A material-point editor feeds the Mesh Workspace's pre-mesh check.
The Model Tree renders `GeometryWorkspace::geometry_tree_lines`: the thousands-separated triangle count,
the watertight result, the patches, and the refinement boxes. Lengths are interpreted in the project's
unit (`GeometryWorkspace::length_units`, `domain_dimensions_meters`), and no unit is assumed before a
project exists.

The Mesh Workspace (S-02) writes the OpenFOAM mesh case (`meshing::case_writer::write_case`, with boundary layers and `locationInMesh`) and runs
`blockMesh` → `snappyHexMesh` → `checkMesh` on a background thread (`MeshWorkspace::begin_mesh`/
`poll_mesh`/`cancel_mesh`), with a `decomposePar`/`reconstructParMesh` wrap when the project's core count
is above one. It shows a progress indicator always and a Cancel control after 10 seconds. The core count is the shared field also used on Run & Monitoring (persisted in the project); if physical-core detection fails, the field shows the reason and Run and Mesh are refused. Starting a mesh
run is blocked outright, with no process started, when the material point sits inside the geometry or
outside the domain; the banner names the problem and the fix. Before meshing, a y+ calculator states its
`Cf = 0.026 Re^(-1/7)` formula and reports the first-layer thickness. Its Populated state renders
`crates/app/src/viewport.rs`'s `MeshViewport` — a real, minimal `egui-wgpu` 3D view (flat-shaded triangles,
one directional light, an orbit camera driven by drag/scroll) — above an `egui::Grid` Mesh Check table
(value, limit, pass/fail) and a Layer Coverage table (one row per wall patch: average layers and achieved thickness as % of requested, from snappyHexMesh's own `printLayerInfo` table). Clicking a failed row highlights exactly that check's cells in the viewport
(`MeshWorkspace::toggle_highlighted_check`), using the cells from `PolyTopology`. A "Suggested Fix" card
(from `meshing::suggested_fix::suggest_fix`'s documented rule table) offers "Apply and Re-mesh", which
applies a feature-refinement-level change before re-meshing. An "Override…" modal dialog records a
justified override into the change-history log and unlocks the Case Setup tab. The viewport needed
`eframe`'s `wgpu` Cargo feature explicitly enabled, which is now set in `crates/app/Cargo.toml`.

Epic cWg5k62 added three controls to the same screen. A y-plus calculator states its
`Cf = 0.026 Re^(-1/7)` estimate and returns the first-layer thickness for a target y+. A Layer
Coverage row per wall patch is parsed from the snappyHexMesh layer-addition log (TOR-02-u3UOhXx). A core-count field
(default: physical cores minus one) sets the parallel decomposition used for meshing.

The Case Setup Wizard (S-03) is a four-step stepper (Patch Roles → Boundary Conditions →
Numerics → Review) over `case_writer::wizard_state::WizardState`. Choosing the one real solver
family in its Empty state seeds one `PatchAssignment` (role unset) per patch read from the real
`constant/polyMesh/boundary` (or, before meshing, the patches meshing will create: one Wall per
Geometry Workspace patch plus blockMesh's `domain` patch), and prefills kinematic viscosity
(air at 20 °C) and turbulence length scale (0.07 × chord, when a chord is known) as editable, labelled
defaults. Inlet velocity and turbulence intensity are never prefilled. `CaseSetupWizard::try_advance` mirrors the New Project dialog's
field-error-and-focus pattern: advancing past a step with a problem sets `step_error` and
`needs_focus`, which the next render moves keyboard focus to rather than just leaving a message on
screen. The Review step's "Solve" button is gated by `WizardState::all_errors().is_empty()` checked
against every step's fields, not just the one showing. Clicking Solve calls
`case_writer::dict_writer::write_case` against `MeshWorkspace::case_dir`, which re-validates before
writing anything. Force monitoring is an explicit Case Setup checkbox ("Monitor forces and moments"), off until switched on (Epic KkBQccl). With it on, the wizard requires the moment centre (project unit), freestream density, reference length and area (project unit and its square), and the drag and lift directions, none prefilled. The written `controlDict` then carries the `forceCoeffs1` function object with those SI values, `magUInf` from the inlet velocity, and the pitch axis derived as lift × drag. With it off, no force function object is written.

The Run & Monitoring screen (S-04) owns one `Option<run_control::session::RunSession>` and a
`run_control::history::RunHistory`. Clicking "Run" (Empty state) calls `RunMonitoring::begin_run`,
which starts the session against the real `Wsl2Bridge` and writes a `Running` `RunRecord` to
`<project_name>.runs.json` immediately. A start-time failure to find the WSL2 distribution shows the
"Could not start the solver: WSL2 distribution '…' was not found" banner. Only a distribution lost mid-run
(a failed wait, or `wsl.exe` exiting -1) shows `ErrorBanner::solver_stopped_unexpectedly()` ("became
unreachable"). A solver that exits non-zero shows `ErrorBanner::solver_crashed`, which cites the exit code
and the log. Retry calls `start_solver_run` again. A core-count field (default physical cores − 1, shared with S-02 and persisted in the project; a failed detection shows its reason and refuses Run)
selects the serial or decompose/parallel-solve/reconstruct path. While a run is active,
`OrionApp::render_run_monitoring` calls `RunMonitoring::poll` every frame on every tab, which delegates
to `RunSession::poll` — no background thread. The status text is derived from the run's status. The Populated
state renders one `egui_plot::Line` per residual field and a Cl/Cd/Cm plot tailed from the `forceCoeffs`
output, a convergence-criterion editor (quantity, tolerance, window) that marks the run
"Converged — <criterion>", a status line, and Stop/Resume controls. Stop leaves the run
"Stopped (resumable)" with a Resume button: `RunSession::cancel` calls `ensure_resumable`, which sets
`startFrom latestTime;` in `controlDict` so Resume continues from the last written time. The Run menu maps
Run to F5 and Stop to Shift+F5. A Run History `egui::Grid` lists the runs; a row click opens that run's log file. A monitored-quantity convergence first requests a final write (`stopAt writeNow;`, bounded wait), then stops the run; a parallel run is reconstructed afterwards. Reaching convergence (either criterion) switches
`OrionApp::active_tab` to Post-Processing and calls `PostProcessing::open` directly.

The Post-Processing screen (S-05) reads straight from disk, never from `RunSession`/`RunHistory` or any
other in-app run metadata — `PostProcessing::open` calls `post_processing::field_reader::find_latest_time_dir`
and `read_result_fields`, then `post_processing::poly_mesh::load_poly_mesh`, so a case solved from a plain
WSL terminal reads identically to one solved through the GUI (TOR-05-jOrfkkV). `PostProcessing::maybe_open` (called every frame the tab renders) keeps the Empty state while the case's latest Run History record is Running, Failed, or Stopped (`RunSignal::from_history`, re-evaluated only when the history changes or the tab is entered); with no record for the case, the on-disk time directories decide. The load runs on a background thread (`case_loader::load_case`) with a progress indicator and a Cancel control after 10 seconds, and Retry calls `open` again.
A field selector offers the raw `U`/`p` fields and the five derived fields. The boundary surface is coloured by the selected field (`MeshViewport::set_colored_mesh`), with a per-field min/max/mean summary in its units. A wall-based field with no valid `nu` shows a named "unavailable" message. The Force Breakdown is a collapsible section, closed by default, holding one long table
(Patch, Quantity: Force or Moment, Part: Pressure, Viscous or Total, and x/y/z) in a horizontal scroll
area. It has one group of rows per wall patch and a Total group. Its header states the moment centre
(the user's moment centre, read back from `controlDict`'s `CofR`) and a units note from `ForceUnits`. An "Along the case axes" table (Drag, Lift, Pitching moment) follows, and with monitoring off the section says so. Empty
and error states are explicit text; the error state offers Reload Results. "Add Cut Plane" picks an
axis-aligned plane through the mesh's bounding-box center (`cut_plane::default_cut_plane`), drawn through the viewport's own camera. A click in the viewport, or the keyboard "Pick at Plane Centre" control, casts a ray through that camera (`MeshViewport::screen_to_ray`), intersects it with the plane, and reads every loaded field at that point with its units (`derived_fields::reconstruct_scalar_at`). "Export Report…" (also File > Export Report…, Ctrl+E) writes `post_processing::report::generate_report_text`'s output through `export_report_to(path)`, which names the case, solver (from `controlDict`), cell count, field values and convergence status, states "no point picked" when none was picked, and shows a banner and logs the error if the write fails.
The Report Preview and the exported report include the attached credibility record when one has
been attached on S-06.

The History & Trust screen (S-06) owns a `change_history::ChangeLog`, opened
lazily (`HistoryTrust::open`) the first time the tab is shown or a project is (re)opened, from
`<project_name>.history.jsonl`. The Populated state's `egui::Grid` lists every entry, and clicking
"Suppress this change" calls `ChangeLog::suppress`, which either applies the suppression directly or returns
a `DependencyConflict` that opens a dependency-conflict modal naming the dependent change(s);
"Resolve and Suppress" calls `ChangeLog::resolve_and_suppress`. Both paths persist only the new entries
they append (`ChangeLog::persist_from`) — the log on disk is never rewritten.

Below the Change History region, the same screen (Epic KbcEj8T) renders two more regions inside one
vertical `ScrollArea`, so the Attach to Report control stays reachable at 1024x768. The Mesh
Convergence (GCI) Study region lists each study with its three cases, its status, and the chosen
refinement ratio and tolerance. "New Convergence Study…" opens a form dialog; closing it returns
focus to that button. A completed study shows the GCI, a Pass/Fail verdict against the stated
tolerance, the apparent order p, and the asymptotic-range ratio with its ±10 % band. The Credibility
Record card always lists four items (mesh convergence, iterative convergence, code-verification
basis, validation basis). Any item without evidence reads "Not Done", and each cited reference
shows its basis and tolerance. "Attach to Report" hands the record's report lines to
Post-Processing (S-05).

**Settings > OpenFOAM (Epic 5VCJdAl, S-07).** `screens/openfoam_settings.rs` has a plain state struct
(`OpenFoamSettings`) and its rendering, like the other screens. Detection runs on a worker thread (about
10 s on a machine with one distribution), and the screen shows a loading state until it finishes. The
screen lists each distribution with its installations and their versions, and marks the chosen one
"(chosen)". Browse… uses the native folder dialog and accepts only `\\wsl.localhost` folders that contain
`etc/bashrc`, naming the fix for anything else. Refresh finds installations added after the screen opened.
A chosen installation that has disappeared is named as missing at startup and on Refresh, and it is never
replaced automatically. Mesh and Run refuse with `Refusal` banners that name the problem and offer "Open
Settings", which opens this screen. The choice is saved to `app-state.json`, where the CLI reads it.

`crates/app/src/single_instance.rs` takes an OS-level single-instance lock (`single-instance` crate). A
second launch signals the first instance over a loopback TCP port and exits before creating a window. The
first instance's listener requests focus and un-minimizes the window.

`crates/app/src/widgets/error_banner.rs` is the shared named-problem-and-next-action error widget.

A command registry (UIX-32/33) is not yet built. The workflow bar is the only navigation surface.

---

## 7. Background Services

Autosave is decided by a per-frame timer check (`maybe_autosave`, Epic l44GpCB), but the write itself runs on the single ordered `BackgroundWriter` worker, so the UI frame never blocks on disk.
Live residual and force-coefficient tailing (Epics YptOlU9 and cWg5k62) are likewise not background
threads — `RunSession::poll` drains whatever output the `Backend`'s own reader thread (inside
`Wsl2Bridge`) has buffered, called once per UI frame, and the Decomposing/Solving/Reconstructing stages
advance on the same poll. `run_control::sweep::run_sweep`'s headless worker pool is one real use of extra
OS threads in this codebase, each blocking on its own case until it completes. Geometry import and the
Mesh Workspace's `blockMesh`/`snappyHexMesh`/`checkMesh` sequence each run on one background thread with a
shared cancellation flag, and Post-Processing's case load (`post_processing::case_loader::load_case`) runs on a background thread with the same cancel-flag shape. The surface wrap (`geometry::wrap::wrap_surface_with_control`) runs on a background thread with progress and a cancel flag, started by `GeometryWorkspace::submit_wrap`. `numerical-trust::study::run_study` uses one background thread for its three-case GCI queue,
polling the solver every 20 ms.

---

## 8. Packaging & Distribution

*(to be completed during implementation — Windows installer, code signing (VER-16), update
mechanism (VER-17/18))*

---

## 9. Security & Access

*(to be completed during implementation — no accounts; see CLAUDE.md Security Baseline for the
load-bearing reminders. Implemented so far: argv-only WSL execution (§4), named-error reporting for
an unreachable distribution, and a case-path metacharacter check in `wsl2-bridge`.)*
