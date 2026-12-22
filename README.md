<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/orion-wordmark-dark.svg">
    <img src="assets/brand/orion-wordmark-light.svg" alt="ORION" width="320">
  </picture>
</p>

# ORION

**ORION** (OpenFOAM Research and Integrated Optimization Navigator) is a Windows-native
desktop application for running OpenFOAM CFD studies from start to finish without
hand-editing dictionaries. It takes an aerospace design or research engineer from a surface
geometry through meshing, case setup, solving with live monitoring, post-processing, and
numerical-trust checks, and it records every change along the way. It is not tied to one flow
regime: the plan covers incompressible and compressible RANS, LES, multiphase, internal flow,
rotors, and hypersonic work.

ORION drives OpenFOAM (v2406 from openfoam.com and OpenFOAM 11 from openfoam.org) as an
external process inside WSL2. It is written in Rust with an `egui` interface and a `wgpu` 3D
viewport, and it has no Python, .NET, Java, or Electron component in the shipped build.

> **Status:** early development. The MVP pipeline (Phases 0 to 3) is built and tested;
> later solver families, advanced meshing, studies, and release hardening are planned. See
> [Project status and schedule](#project-status-and-schedule) and the
> [live Gantt chart](https://bennygodwinm.github.io/ORION/gantt/).

## Contents

- [Features](#features)
- [Requirements](#requirements)
- [Install and build](#install-and-build)
- [Usage](#usage)
- [Architecture](#architecture)
- [Testing](#testing)
- [Project status and schedule](#project-status-and-schedule)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License and third-party notices](#license-and-third-party-notices)
- [Formerly StokesFOAM](#formerly-stokesfoam)

## Features

What is on `develop` today, by workflow step:

- **Geometry workspace.** Import ASCII and binary STL with unit choice, check that the surface
  is watertight, repair or wrap it (background surface wrap with a set resolution),
  transform it, detect feature edges, and name patches (wall, inlet, outlet, symmetry). Pick
  faces, edges, and patches in the 3D viewport.
- **Meshing.** blockMesh background mesh with a six-patch domain box, structured multi-block
  O-grids around a cylinder (`orion o-grid`: graded cells, curved edges), 2D O-grids around a
  NACA airfoil (`orion airfoil-grid`, one empty layer), axisymmetric wedge pipe meshes
  (`orion wedge-pipe`), snappyHexMesh with base cell size, per-surface refinement levels,
  refinement zones, distance shells, and boundary layers. An optional switch converts the
  finished mesh to polyhedral cells (polyDualMesh). Gmsh and Fluent `.msh` meshes can be imported ("Import mesh…", converted with gmshToFoam or fluentMeshToFoam and then checked). A mesh quality gate runs `checkMesh`, lists
  every failed check with the exact values, highlights the failed cells, blocks the solve, and records any override. A y+
  estimate and suggested fixes help reach a passing mesh. Mesh quality statistics show
  histograms and percentiles of non-orthogonality, skewness, aspect ratio, and volume
  ratio. Meshing guidance gives the first-cell y+ for each wall treatment (RANS) and the
  cell size that resolves 80% of the turbulent kinetic energy (LES), plus solver-family
  guidance (interface band, leading-edge cell size by chord). Rotating parts get a rotor
  cell zone with MRF or rotating AMI zones with transient motion, and a blade surface
  refinement preset. Adaptive refinement has a guaranteed cell limit, the mesh can be refined
  between runs from the previous result (also from the Run queue), and a cut-off meshing run
  can be re-run with the same dictionaries. The Mesh Workspace previews the base grid,
  offers five mesh types and size groups, and refines adaptively at a shock. Five known mesh-failure
  patterns come with remedies, and the mesh can be exported with `foamToVTK` after a cell-count
  check.
- **Case setup wizard.** Writes a complete RANS case (`0/`, `constant/`, `system/`) for
  steady incompressible, transient (pimpleFoam), and compressible (rhoSimpleFoam,
  rhoPimpleFoam) flow from guided inputs: flow conditions, turbulence model, boundary conditions, force and
  moment references (centre, density, axes), residual targets, and function objects. A
  standard-atmosphere calculator fills flow conditions from altitude and Mach number, and
  numerical-scheme presets (Robust, Balanced, Accurate) set `fvSchemes`/`fvSolution` in one
  step, and linear-solver presets set the solvers and tolerances. Hot and cold MIL-HDBK-310 atmospheres are
  offered too. Initial conditions can be
  uniform, potential flow, or mapped from a previous solution. The whole setup can be
  exported and imported as a TOML text file for diffing and reuse. Force axes can follow
  the inflow angles (alpha, beta). A design-point file (`orion-design-point/1`, JSON) next to
  an STL sets its unit and axes and fills the reference values, each with its source. A physics wizard maps every
  combination of physics type, time treatment, and turbulence approach to the right solver
  for each OpenFOAM line, and Help Me Choose recommends a setup from a few questions about
  the flow. Case files are written byte-identically for the same inputs. A preflight check runs
  before every solve.
- **Parametric studies (Phase 6, in progress).** Define named parameters (flow conditions,
  alpha and beta, control-surface deflections bound to a hinged patch) with units, ranges,
  and expressions. Build a study matrix (full factorial, one factor at a time, or an
  explicit list), preview and export it as CSV, run every case through the queue, and plot,
  sort, and export the results. Flow-only studies share one mesh, and re-running a study
  makes only new or out-of-date cases. Measured data (wind tunnel or flight test CSV) can
  be overlaid on the results plot with the difference, and two studies' results tables can
  be merged into one. Parameter and matrix edits are in the change history, and
  headless sweeps can vary `alpha_deg`, `beta_deg`, and `inlet_speed`. Each case can warm
  start from the nearest completed case, results are linked to the mesh version they used
  (checked on reopen), stability and control derivatives are computed from a study with
  uncertainty columns, and a flight-envelope load-case template sets up FAA load cases. The
  run queue runs several cases at once, the study table shows numerical uncertainty and
  the comparison error, and a parameter-study animation steps through the cases.
- **Run control and monitoring.** Start, stop (with a final write), resume, and queue runs;
  run in parallel with `decomposePar`/`mpirun`; watch live residuals, force coefficients,
  and the solver log while the solver writes, without reading half-written files. Each
  plotted value is marked converged, not converged, or diverging against its own
  criterion; hovering a plot line reads the exact stored value, and each plot has a Reset
  view button. Each finished run gets an end-of-run convergence report with an iterative-error estimate,
  and transient runs get a suggested time to start averaging. A live estimate of the time
  remaining shows its accuracy. An optional divergence guard stops a run that blows up
  and keeps the last good time, a wall-time limit and a memory cap stop a run with a final
  write, and Resume skips a cut-off final time directory. A results storage limit warns
  when stored time folders grow too large and offers to remove older ones (never the
  latest valid time). Queued runs and headless sweeps get the same guards and record their
  inputs. Run warnings flag residual growth, high Courant numbers, and negative values;
  plots can show initial or final residuals, continuity, and every field's min and max,
  probes can be added or removed during a run, plots export as CSV and PNG, time averages
  report their statistical convergence, and a notification appears when a run finishes,
  fails, or converges. Closing the app during a solve offers keep running, stop, or stop
  now. Surface-averaged values are monitored, a low-quality live view keeps large cases
  responsive, monitoring layouts can be saved and deleted, transient runs get a residual
  sample per time step, and probes and field reads skip data still being written.
- **Post-processing.** Load results (including runs ORION did not start, in ASCII or binary format), cut planes, colour maps, derived fields (including Mach number), force and
  moment breakdowns (with a moment centre and drag/lift axes you can change after the run),
  and a report. A wall-treatment check compares
  each wall's y+ with the range its wall model needs; y+ is computed the way OpenFOAM's yPlus
  utility computes it for each wall function, so the two agree. A non-physical value check flags negative temperature,
  density, or turbulence quantities, NaNs, and excessive Mach numbers, and marks the cells
  in the viewport. Clicking a point, face, cell, or part in the 3D view opens a query panel
  (for a cell: ID, coordinates, patch, volume, mesh quality, and field values).
  A time slider steps through every written time, colour ranges can be automatic, fixed,
  or follow the latest time, the colour bar names the variable and its unit, every
  scalar and vector field the solver writes is offered, and Plot Over Line samples any
  field along a line. A cut plane set by its normal and position slices the field in the
  3D view (with its area and mean value), five colour maps are offered including a
  colour-blind-safe one, each wall's surface pressure force is checked against the forces
  output. Vector arrows and contour lines can be drawn on a cut plane, the clip it makes
  reports the kept cells, their volume and the field's mean over them, an iso-surface of any field can be shown in the 3D view (coloured by another field, with its area), streamlines from a seed line are drawn as tubes coloured by speed, volume rendering shows a field through the whole domain, and the field view
  updates live while the solver runs. Results export to VTK (`.vtu`, opens in ParaView),
  a per-cell CSV, and a PNG image of the 3D view; large exports run in the background
  with a progress bar and a Cancel button. The stored times export as a PNG animation
  sequence, a PDF report holds the setup, mesh statistics, convergence history, and history
  state (with residual, force-coefficient, and surface-average charts), and the Force
  Breakdown offers body, stability, and wind axes. Large cases open faster and in less
  memory (compact, lazy, streamed field reads, checked on a 50 GB case).
- **Application templates (advanced physics).** Pipe flow with a real-solver friction
  factor check, power-law fluids, a 90 degree bend loss coefficient, mass flow balance and
  pressure drop, a fully developed (mapped) inlet, and a passive scalar; droplet and
  particle tracking setup with an icing record and analytical rime ice shape export; and a
  venturi cavitation case on interPhaseChangeFoam.
- **Change history.** Every edit is logged (field, old value, new value, time).
  Any kind of change (geometry, mesh, setup, run settings) can be undone, rolled back to,
  or suppressed and replayed, backed by case snapshots and a crash-safe journal. Every run
  is linked to the exact inputs that made it, and those inputs can be rebuilt.
- **Credibility and standards support.** Each run's credibility record holds the intended
  use, acceptability criteria with a pass or fail for each, and a register of assumptions
  and limitations. Projects can carry a handling marking (DoD distribution statements,
  export-control warning, CUI), shown in a window banner and put on every export. ORION
  generates a V&V report, an evidence package (export and import), a validation and
  analysis report, a software version description, a tool qualification kit, and a hazard
  log; it records measured-data pedigree, lists result-affecting problems on project open,
  and classifies result-affecting changes in its release notes.
- **Numerical trust.** Mesh-convergence studies compute the Grid Convergence Index with a
  pass/fail verdict (after checking that the cell counts match the refinement ratio within
  5%) and plot each quantity against cell size with GCI error bars and the
  extrapolated value. Each run gets a credibility record. Validation comparisons carry
  ASME V&V 20 validation uncertainty, validation ranges, and a mark on extrapolated
  results. A time-step report and a time-step convergence study cover the transient case.
- **Reliability.** Explicit Save with an unsaved marker, autosave with rotating recovery
  points, crash recovery on the next launch, project locking, and a single running instance.
  The last 10 autosaves and 5 saves are kept and can be restored, and project and recovery
  files and every change-history line carry a SHA-256 checksum, so a damaged file is
  detected and a backup is offered.
  Every save, autosave, and Save As first checks for free disk space.
  A diagnostics log is written to `%APPDATA%\ORION\logs\orion.log` (rotated, at most
  100 MB).
- **Desktop conventions.** Native Windows menus and file dialogs, standard shortcuts,
  restored window placement and docking layout, keyboard operation throughout, and dark,
  light, or follow-system themes (also as a text file, with a matching 3D view). A status
  bar, a workflow bar with step states, rebindable shortcuts, a searchable all-settings
  screen, searchable help (F1), a first-start guided tour, tooltips, screen-reader names on
  every control, and checked contrast and 200% text. A command palette (Ctrl+Shift+P) with 50 commands, a right-click menu in
  the 3D view, grouped and searchable settings with an advanced toggle, and support for
  non-ASCII project folders and names.
- **Headless mode and exports.** Run sweeps of cases from a script with no GUI, export a
  clean, portable case folder with an `Allrun`, and export a drag polar (CL, CD, Cm against
  angle of attack) as CSV, JSON, and an AVIDES `[aero_cfd]` table. `orion export-loads`
  writes per-face surface loads and spanwise sectional loads as CSV for structural tools,
  `orion export-alder` writes the ALDER aero exchange file, and `orion spectrum` turns a
  probe's signal into a frequency spectrum and reports its peak, and `orion average` gives
  the time average and RMS of the force coefficients or a probe from a chosen start time.
  A finished transient run's Run Monitoring screen shows the same averages (from a start
  you type, or the suggested one) and the lift coefficient's peak frequency.
  `orion compare` compares two runs on the same mesh cell by cell and can write the
  difference fields as a VTK file; Post-Processing's "Compare with another run" shows the
  same differences as colour fields in the app. Exported reports, polar
  and loads files carry a configuration identity (ORION version and build, OpenFOAM
  version and flavour, WSL2 distribution, whether the run converged, and a SHA-256 hash of
  the case inputs and of each source file) for traceability.

## Requirements

- **Windows 10 or 11 (x64)** with **WSL2** and an Ubuntu distribution.
- **OpenFOAM inside WSL2:** OpenFOAM v2406 (`openfoam2406-default`) and/or OpenFOAM 11
  (`openfoam11`). Pick the installation in **Settings > OpenFOAM**.
- A GPU with DirectX 12 or Vulkan support for the 3D viewport.
- To build: the stable **Rust** toolchain (via [rustup](https://rustup.rs)) and the Visual
  Studio C++ Build Tools.

ORION works with the network off. It sends no telemetry and makes no update checks.

## Install and build

An unsigned per-user Windows installer is built by the `installer` GitHub Actions workflow
(see [docs/installer.md](docs/installer.md)); signing and an update package are still to do.
To build from source:

```powershell
git clone https://github.com/BennyGodwinM/ORION.git
cd ORION
git checkout develop
cargo build --release
.\target\release\orion.exe
```

STEP import needs the `orion-step.exe` helper beside `orion.exe`. It compiles OpenCASCADE from
source (needs CMake and a C++ compiler; about 30-60 minutes the first time):

```powershell
cargo build --release -p step-import --features occt --bin orion-step
```

Set up OpenFOAM in WSL2 once (in an Ubuntu shell):

```bash
# OpenFOAM v2406 (openfoam.com)
curl -s https://dl.openfoam.com/add-debian-repo.sh | sudo bash
sudo apt-get install openfoam2406-default

# OpenFOAM 11 (openfoam.org)
sudo sh -c "wget -O - https://dl.openfoam.org/gpg.key > /etc/apt/trusted.gpg.d/openfoam.asc"
sudo add-apt-repository http://dl.openfoam.org/ubuntu
sudo apt-get update && sudo apt-get install openfoam11
```

Then open **Settings > OpenFOAM** in ORION and choose the distribution and version.

Building on Linux works for development and tests (install `libgtk-3-dev` and `libxdo-dev`
first), but ORION targets Windows: some features, such as driving `wsl.exe`, only run there.

## Usage

```text
orion                                   Launch the GUI
orion --version                         Print "orion v<version>" and exit
orion --headless <SCRIPT>               Run a sweep script with no GUI
orion --headless <SCRIPT> --openfoam Ubuntu:v2406   Pick the OpenFOAM installation
orion export-case <CASE> <DEST>         Export a clean, portable case folder
orion export-polar --out <DIR> <CASES>  Export a drag polar for AVIDES (CSV, JSON, TOML)
orion --help                            Full usage
```

The GUI follows a workflow bar: **Geometry**, **Mesh**, **Case Setup**, **Run & Monitor**,
**Post-Processing**, and **History & Trust**. A project is saved as `<name>.orion.json` with its OpenFOAM case in
`<name>.case/`, all plain text.

Headless mode writes one parseable result line per case to stdout and diagnostics to stderr.
Exit codes: `0` success, `1` an operational failure (a solver crash, a mesh that fails the
quality gate, a timeout, WSL2 unreachable), `2` an invalid invocation.

## Architecture

A Cargo workspace of focused crates under [`crates/`](crates/):

| Crate | Role |
| --- | --- |
| `app` | The `orion` binary: GUI shell (eframe/egui, egui_dock, muda menus, rfd dialogs), wgpu viewport, screens, CLI and headless mode, theme tokens (`src/theme.rs`) |
| `geometry` | STL import, watertight check, repair, wrap, transforms, feature edges, patches, domain box |
| `meshing` | blockMesh/snappyHexMesh dictionaries and runner, refinement zones and shells, checkMesh quality parsing, y+ |
| `case-writer` | Writes the OpenFOAM case (`0/`, `constant/`, `system/`) and the preflight check |
| `run-control` | Solver runs, stop/resume, parallel decomposition, run queue, residual and force monitoring |
| `post-processing` | Reads fields, meshes, and forces; cut planes, derived fields, reports |
| `change-history` | Change log, suppress-and-replay, dependency graph between changes |
| `study` | Parametric studies (no I/O): parameters, expressions, study matrix, wind axes, hinge rotation |
| `numerical-trust` | Grid Convergence Index studies, verdicts, credibility records, validation library |
| `project-store` | Crash-atomic writes, autosave and recovery, lock files, undo/redo |
| `wsl2-bridge` | The `Backend` trait and its real implementation, which spawns `wsl.exe` with argument lists (never a shell string) |
| `stub-backend` | A fake OpenFOAM backend with the same trait, for fast tests without WSL2 |
| `spec-check` | Development tool: checks the requirements specification for duplicate IDs and missing priorities or tests |
| `readme-status` | Development tool: regenerates this README's status section |

More detail: [`docs/architecture.md`](docs/architecture.md) and
[`docs/design-notes.md`](docs/design-notes.md).

## Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- **Unit, integration, and golden-file tests** run against the stub backend, so they need no
  WSL2 or OpenFOAM. UI behaviour (keyboard focus, form validation, dialogs) is tested at the
  `egui::Context` level with synthetic input.
- **Real-OpenFOAM tests** are marked `#[ignore]` and need WSL2 Ubuntu with both OpenFOAM
  v2406 and OpenFOAM 11 installed. Run them with:

  ```bash
  cargo test --workspace -- --ignored
  ```

  They cover real solver runs, headless meshing and exit codes, stop and resume, force
  monitoring, post-processing of real results, and a 2D mesh-convergence study.
- **Validation** against the reference-case catalogue
  ([`docs/implementation-plan.md` §7.1](docs/implementation-plan.md)) runs nightly and
  weekly on the real backend as later phases land.
- **CI** ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) runs fmt, clippy, and tests
  on `windows-latest` for every non-draft pull request and every push to `main`.
  Documentation-only changes skip CI.

On Linux the same command passes with no failures: the Windows path code treats an absolute
Linux path as the folder OpenFOAM sees, and the real-OpenFOAM tests are `#[ignore]`d. Two checks
read the dependency list through `cargo metadata` and need the crates for the build machine
downloaded, so they fail in a container with no network (`spec-check third_party_licences`
and `bill_of_materials`); that is the environment, not a regression. A failing test elsewhere is
a real failure: do not compare against `develop` and ignore it. Real-OpenFOAM tests also run on
Linux with a `wsl.exe` stand-in that runs the command directly (the notes in
`crates/run-control/tests/real_solvers.rs` say how).

## Project status and schedule

This section is generated. To refresh it, download the Gantt data and run the generator:

```bash
curl -sL https://bennygodwinm.github.io/ORION/gantt/data.json -o data.json
cargo run -p readme-status -- data.json README.md
```

<!-- STATUS:BEGIN (generated by crates/readme-status; do not edit by hand) -->
_Generated 2026-12-22 04:53:08 UTC from `develop` at [`b007ad4`](https://github.com/BennyGodwinM/ORION/commit/b007ad4). The [live Gantt chart](https://bennygodwinm.github.io/ORION/gantt/) shows the same data as a timeline._

- **Stage:** MVP (Phases 0 to 3). 15 of 16 planned epics are complete, and 1 more is implemented and awaiting wrap-up.
- **Requirements:** 390 in the [traceability table](docs/traceability-table.md) (190 are P0). 179 of them are written as testable TOR scenarios in [`docs/requirements/`](docs/requirements/), and 144 of those are verified.
- **Traceability status:** 244 passing, 70 in progress, 75 not started.
- **Activity:** 442 pull requests merged into `develop` (211 in the last 7 days). [27 open issues](https://github.com/BennyGodwinM/ORION/issues) (9 labelled bug).

#### Schedule by phase

Phases come from the [implementation plan](docs/implementation-plan.md); each ends at a gate that must pass before the next starts. Dates are the first epic start and the last epic completion. Phases with no epics yet are not scheduled.

| Phase | Scope | Requirements (P0 / P1 / P2) | Epics done | Status | Dates |
| --- | --- | --- | --- | --- | --- |
| 0 | Toolchain and walking skeleton | 10 (8 / 2 / 0) | Delivered by the Walking skeleton epic | Complete | with Phase 1 |
| 1 | Foundation | 36 (26 / 10 / 0) | 1 / 1 | Complete | 2026-11-12 to 2026-11-13 |
| 2 | First run pipeline | 51 (47 / 4 / 0) | 11 / 11 | Complete | 2026-11-12 to 2026-11-24 |
| 3 | Reliability, history, and queue | 28 (16 / 12 / 0) | 3 / 4 | In progress | 2026-11-12 to open |
| 4 | Solver families | 27 (19 / 7 / 1) | none planned yet | Not started | not scheduled |
| 5 | Advanced meshing | 22 (10 / 11 / 1) | none planned yet | Not started | not scheduled |
| 6 | Studies and numerical trust | 51 (20 / 27 / 4) | none planned yet | Not started | not scheduled |
| 7 | Visualization and post-processing | 44 (17 / 24 / 3) | none planned yet | Not started | not scheduled |
| 8a | Internal flow, subsonic, rotors, scripting, formats, HPC | 38 (7 / 25 / 6) | none planned yet | Not started | not scheduled |
| 8b | Hypersonic, moving bodies, coupling, specialist physics | 24 (1 / 13 / 10) | none planned yet | Not started | not scheduled |
| 9 | Release hardening | 59 (19 / 30 / 10) | none planned yet | Not started | not scheduled |

#### Epics

| Phase | Epic | Status | Started | Completed | TORs verified |
| --- | --- | --- | --- | --- | --- |
| 1 | [Walking skeleton](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-1-foundation/epic-mVeMcNZ-walking-skeleton.md) (`mVeMcNZ`) | Complete | 2026-11-12 | 2026-11-13 | 20 / 22 |
| 2 | [Geometry Import & Preparation](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-5SBgt9C-geometry-import.md) (`5SBgt9C`) | Complete | 2026-11-12 | 2026-11-17 | 9 / 9 |
| 2 | [Mesh Generation & Quality Gate](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-REIorbV-mesh-generation.md) (`REIorbV`) | Complete | 2026-11-12 | 2026-11-19 | 8 / 8 |
| 2 | [Case Setup Wizard](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-OD4mavv-case-setup-wizard.md) (`OD4mavv`) | Complete | 2026-11-12 | 2026-11-19 | 6 / 6 |
| 2 | [Run Control & Monitoring](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-YptOlU9-run-control.md) (`YptOlU9`) | Complete | 2026-11-12 | 2026-11-19 | 11 / 11 |
| 2 | [Post-Processing](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-jNF7Dy7-post-processing.md) (`jNF7Dy7`) | Complete | 2026-11-12 | 2026-11-19 | 5 / 5 |
| 2 | [Geometry, Mesh & Run Depth](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-cWg5k62-geometry-mesh-and-run-depth.md) (`cWg5k62`) | Complete | 2026-11-17 | 2026-11-19 | 9 / 9 |
| 2 | [Results Depth — Derived Fields & Force Breakdown](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-QS1WSmb-results-depth.md) (`QS1WSmb`) | Complete | 2026-11-17 | 2026-11-19 | 2 / 2 |
| 2 | [Settings > OpenFOAM — Choosing the OpenFOAM Installation](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-5VCJdAl-openfoam-settings.md) (`5VCJdAl`) | Complete | 2026-11-22 | 2026-11-22 | 27 / 27 |
| 2 | [Mesh Resolution — Base Cell Size, Surface Levels & Refinement Zones](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-wrFr73e-mesh-resolution.md) (`wrFr73e`) | Complete | 2026-11-22 | 2026-11-24 | 10 / 10 |
| 2 | [Force & Moment References — Moment Centre, Density, Axes](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-KkBQccl-force-moment-references.md) (`KkBQccl`) | Complete | 2026-11-22 | 2026-11-24 | 14 / 14 |
| 2 | [Distance Refinement Shells — Graded Cell Size Outward from the Surface](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-2-first-solve/epic-hjPfSiw-distance-refinement-shells.md) (`hjPfSiw`) | Complete | 2026-11-23 | 2026-11-23 | 8 / 8 |
| 3 | [Reliability: Autosave, Crash Recovery, Project Integrity](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-3-reliability-and-trust/epic-l44GpCB-reliability.md) (`l44GpCB`) | Complete | 2026-11-12 | 2026-11-19 | 8 / 8 |
| 3 | [Change History & Rollback](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-3-reliability-and-trust/epic-notBBDU-change-history.md) (`notBBDU`) | Complete | 2026-11-12 | 2026-11-19 | 6 / 6 |
| 3 | [Numerical Trust (Mesh Convergence / GCI)](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-3-reliability-and-trust/epic-KbcEj8T-numerical-trust.md) (`KbcEj8T`) | Complete | 2026-11-12 | 2026-11-19 | 6 / 6 |
| 3 | [Roll Back & Suppress Every Kind of Change](https://github.com/BennyGodwinM/ORION/blob/develop/docs/implementation-plan/phase-3-reliability-and-trust/epic-czhzI0d-rollback-and-suppression.md) (`czhzI0d`) | Implemented | 2026-11-23 | — | 0 / 20 |

#### Requirement coverage by area

| Area | TOR scenarios | Owned by an epic | Verified |
| --- | --- | --- | --- |
| Geometry | 40 | 31 | 31 |
| Meshing | 29 | 29 | 29 |
| Case setup | 15 | 15 | 15 |
| Run control | 39 | 38 | 38 |
| Post processing | 11 | 11 | 11 |
| Change history | 26 | 26 | 6 |
| Numerical trust | 6 | 6 | 6 |
| Reliability | 13 | 8 | 8 |

#### Recent milestones

- **2026-12-13**: Work paused, then resumed. Benny paused all work at 7:55 AM PT on 13 Dec and resumed it at 5:17 PM PT the same day, with Gantt and README refreshes every 4 hours.
- **2026-12-13**: Rebrand to ORION. StokesFOAM renamed ORION (OpenFOAM Research and Integrated Optimization Navigator); the GitHub repository is now BennyGodwinM/ORION.
- **2026-12-13**: All audited MVP gaps on develop. PR 219 (residual targets, SI/Imperial, refinement shapes, layouts, icons) and PR 221 (UIX-36 pick modes) merged.
- **2026-12-11**: MVP gap audit. 95 Phase 0-3 P0 requirements checked against develop: 16 implemented, 54 partial, 20 missing, 5 not judgeable. Follow-up PRs 210 to 218 land the fixes.
- **2026-12-10**: MVP gap sprint. Overnight work closing spec-vs-code gaps: draft PRs 207 to 218.
- **2026-11-23**: 15 of 16 MVP epics complete. Every Phase 1 to 3 epic except czhzI0d (roll back and suppress every kind of change) is Complete.

#### Open pull requests

- [#196](https://github.com/BennyGodwinM/ORION/pull/196) Epic czhzI0d: roll back & suppress every kind of change (v0.2.0) _(draft)_ (into `develop`)
- [#198](https://github.com/BennyGodwinM/ORION/pull/198) chore: license the project under MIT _(draft)_ (into `develop`)
- [#203](https://github.com/BennyGodwinM/ORION/pull/203) chore: release management — CHANGELOG 0.1.0, release process, release workflow _(draft)_ (into `develop`)
- [#534](https://github.com/BennyGodwinM/ORION/pull/534) feat(ux): UIX-29 brand and licence scan (into `develop`)
- [#541](https://github.com/BennyGodwinM/ORION/pull/541) ci: re-enable CI, fix lints; VER-17/VER-21 signed release manifest and update package _(draft)_ (into `develop`)
- [#558](https://github.com/BennyGodwinM/ORION/pull/558) docs(guide): update the user guide website for develop _(draft)_ (into `develop`)
<!-- STATUS:END -->

Planning sources: [requirements specification](docs/requirements-specification.md),
[traceability table](docs/traceability-table.md),
[implementation plan](docs/implementation-plan.md) (11 phases with gates), per-epic status
in [`docs/implementation-plan/`](docs/implementation-plan/), and the
[project board](https://github.com/users/BennyGodwinM/projects/2).

## Documentation

- [Requirements specification](docs/requirements-specification.md): the source of truth for
  requirement text, including military-standards (MIL) and FAA
  certification-support (FAA) sections
- [Atomic requirements checklist](docs/atomic-requirements-checklist.md)
- [Traceability table](docs/traceability-table.md): requirement, phase, test level, and
  reference case
- [TOR requirement scenarios](docs/requirements/): testable Given/When/Then scenarios by area
- [Implementation plan](docs/implementation-plan.md): phases, gates, reference cases, risk
  register
- [Architecture](docs/architecture.md) and [design notes](docs/design-notes.md)
- [Cross-project contracts](docs/contracts/CONTRACTS.md): what ORION exchanges with AVIDES
  and ALDER, including the [polar file format](docs/contracts/polar-format.md)
- [Verification records](docs/verification/)
- [Changelog](CHANGELOG.md)
- [Brand assets](assets/brand/README.md): the ORION logo, wordmarks, and app icons

## Contributing

- Branch from `develop`: `feature/epic-<id>-<short-name>` for epics, `hotfix/issue-<N>-<slug>`
  for fixes. Pull requests target `develop`; `main` receives only releases.
- Before you push, run fmt, clippy with `-D warnings`, the tests, and
  `cargo run -- --version`. A build that compiles is not verified until it runs.
- Drive WSL2 and OpenFOAM with argument lists, never by building shell strings from user
  input, and keep full file-system paths out of error messages.
- User-facing errors name the problem and the next action to take.
- Every new behaviour traces to a requirement ID and a TOR scenario.

The full conventions (logging, exit codes, UX baseline, security baseline, release protocol)
are in [CLAUDE.md](CLAUDE.md).

## License and third-party notices

ORION does not have a license file on `develop` yet, so all rights are reserved by the
author. An MIT license is proposed in
[PR 198](https://github.com/BennyGodwinM/ORION/pull/198).

Help > About lists every third-party library ORION ships with and its licence.

OpenFOAM is free software under the GNU General Public License. ORION runs it as a separate
process and does not link to it. OPENFOAM® is a registered trademark of OpenCFD Limited, the
producer of the OpenFOAM software; ORION is not approved or endorsed by OpenCFD Limited or the
OpenFOAM Foundation.

## Formerly StokesFOAM

ORION was called StokesFOAM until December 2026. It still opens projects saved under the old
name (`<name>.stokesfoam.json` is renamed to `<name>.orion.json` the first time it is opened),
reads the old settings folder `%APPDATA%\StokesFOAM`, recognizes case files that StokesFOAM
wrote, and accepts the old `STOKESFOAM_*` environment variables when the `ORION_*` one is not
set.
