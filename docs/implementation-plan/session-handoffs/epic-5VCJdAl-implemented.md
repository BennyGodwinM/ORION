# Epic 5VCJdAl — Settings > OpenFOAM: implementation handoff

## What Was Built
Settings > OpenFOAM (S-07) detects the WSL2 distributions and the OpenFOAM v2406 / OpenFOAM 11 installations in them, and adds an installation from any folder with Browse…. It is opened from File > Settings… or from the "Open Settings" action on every error that names the screen.

The chosen installation persists in `app-state.json` and is chosen automatically when exactly one installation exists. Meshing, interactive runs, convergence studies and `run-script --headless` all use it, each in that version's dialect: `simpleFoam` for v2406, `foamRun -solver incompressibleFluid` for 11.

Headless runs:
- resolve their installation from `--openfoam`, else the saved choice, else the single detected one;
- exit 2 or 1 with the TOR texts before anything starts;
- mesh an unmeshed app-written base case first with the same mesher and quality gate the Mesh Workspace uses, writing `<case>/mesh.log`; a mesh that fails the gate fails the case without starting its solver;
- name a missing or unreachable WSL as itself, never as "no installation found".

Shipped as two PRs from this branch: #78 (part A: core, GUI and dialect; merged) and part B (headless and close-out).

Part B also carries the items the PM's review of #78 asked for, all done:
- **No silent fallback.** Solver `Time = …` lines that cannot be read as iterations (`Time = 12 CAD`, `0.5s`) log one WARN and show a notice on S-04: "Residuals could not be read from this solver's output (unrecognised time format '…'), so convergence on residuals cannot be detected."
- **Browse… when listing fails.** If listing the distributions fails, an installation found with Browse… is still listed and usable once saved.
- **A real check of the app's own convergence stop** (TOR-04-vLvHbD1) on both versions, on a case with no `residualControl`.
- **TOR-04-3mOGcaL** (added through docs PR #85): the real pitzDaily tutorial runs headless on both lines and matches a hand run.

## Deferrals
Count: 0
None

## Key Files
| File | Change |
|---|---|
| `crates/wsl2-bridge/src/installation.rs` | New. Contains:<br>• `OpenFoamVersion` / `OpenFoamInstallation` and the solver dialect;<br>• the `InstallationProbe` trait and the real `WslProbe` (fixed probe scripts, paths as `"$1"`);<br>• `detect_all`;<br>• the `\\wsl.localhost` → distribution + Linux path mapping (U+F0xx shell-character decoding). |
| `crates/wsl2-bridge/src/lib.rs` | `Wsl2Bridge::for_installation` replaces `new()` / `Default` / `DEFAULT_OPENFOAM_BASHRC`; the wrapper's messages are version-neutral. |
| `crates/wsl2-bridge/tests/real_wsl.rs` | New real-WSL2 tests (ignored by default): detection, injection safety, each version's solver. |
| `crates/stub-backend/src/probe.rs` | New `FixtureProbe` (same interface, in-memory installations). |
| `crates/run-control/src/session.rs` | `RunSession::start` takes the installation and runs its solver command (serial and `mpirun … -parallel`); failures name the chosen installation. |
| `crates/run-control/src/sweep.rs` | `run_sweep` takes the installation; `run_sweep_with` runs a pre-solve hook (`PreSolve`) on each case before its solver. |
| `crates/meshing/src/runner.rs` | `MeshRunOutcome::passes_quality_gate` / `first_failed_check`: the one quality gate the Mesh Workspace and headless runs share. |
| `crates/meshing/src/runner.rs` | Wrapper exits 120 / 121 become `FailureCause::OpenFoamMissing` / `ProgramMissing`. |
| `crates/numerical-trust/src/study.rs` | `run_study` takes the installation. |
| `crates/app/src/screens/openfoam_settings.rs` (+ `tests.rs`) | New S-07 screen: detection worker, listing, Browse…, Refresh, Save, refusals (`usable()` → `Refusal`), modal focus. |
| `crates/app/src/gui.rs` | Adds:<br>• File > Settings… (no accelerator);<br>• `PersistedState.openfoam`;<br>• startup detection and auto-choice;<br>• Open Settings routing;<br>• refusals before Mesh and Run;<br>• backend factories per installation. |
| `crates/app/src/widgets/error_banner.rs` | "Open Settings" action on every banner naming Settings > OpenFOAM; `open_settings` refusal banners. |
| `crates/app/src/screens/{mesh_workspace,run_monitoring,convergence_study}.rs` | `DEFAULT_DISTRIBUTION` removed; the chosen installation threaded in; named mesh and run failures. |
| `crates/app/src/cli.rs`, `crates/app/src/main.rs` | `--openfoam`, `resolve_installation`, `HeadlessOptions`, and debug-only `--stub-installations` / `--app-state` for the CLI tests. |
| `crates/app/src/gui/tests.rs`, `crates/app/tests/cli.rs` | App-level TOR tests, plus two ignored real-solver validations. |
| `crates/app/tests/real_headless_pitzdaily.rs` | New: TOR-04-3mOGcaL against the real solvers (ignored by default). |
| `crates/run-control/src/residual.rs`, `fixtures_openfoam11_foamrun.log` | OpenFOAM 11 `Time = 1s` lines; unreadable time formats reported (`unreadable_time_format`). |
| `crates/run-control/tests/real_solvers.rs` | New real-solver tests: live residuals and convergence detection; the app's own convergence stop. |
| `docs/requirements/04-run-control.feature.md`, `.tracing.json`, `changes/2026-11-22-uxbPk3r.toml` | Amendment CR-uxbPk3r. |

## Spec Deviations
| TOR ID | As-Written | As-Implemented | Reason |
|---|---|---|---|
| TOR-04-LTsOl3C → TOR-04-FYjFDY2 | p and U within 1e-6 relative L2 of each version's own pitzDaily tutorial run by hand (`incompressible/simpleFoam/pitzDaily`, `incompressibleFluid/pitzDaily`) | p and U within 1e-6 relative L2 of the same case run by hand with that version's own solver (`simpleFoam`, `foamRun -solver incompressibleFluid`); Given is "a validated case set up once in the Case Setup Wizard" | Amended in CR-uxbPk3r (owner-approved). |

Why the requirement had to change: the app meshes imported geometry with snappyHexMesh and writes its own schemes, so it cannot reproduce a tutorial's hand-built mesh. OpenFOAM 11's `incompressibleFluid/pitzDaily` is also transient.

## Key Decisions
**The installation model**
- **Installation identity:** distribution plus Linux folder. The version is read from the installation's own `WM_PROJECT_VERSION`, by sourcing its `etc/bashrc` in a subshell with cleared positional parameters.
- Only v2406 and 11 are supported. Browse… refuses any other version by name.
- **Dialect:** OpenFOAM 11 runs `foamRun -solver incompressibleFluid` with the module passed explicitly, so the solver log's `Exec` line names it. The case writer already writes both versions' dictionaries.
- **No default installation anywhere.** Every backend is made for an explicit installation, and refusals happen before any backend is made.
- **While startup detection is still running:** a saved choice is used at once. A saved choice that is missing is caught by the bridge's exit 120 and named. With nothing saved, Mesh/Run show "ORION is still looking for OpenFOAM installations in WSL2."

**How the app finds and remembers it**
- **Open Settings:** `ErrorBanner::ui` records the request in egui temp data, and the shell opens S-07 the same frame. This covers every banner, present and future, whose text names "Settings > OpenFOAM".
- **Persistence:** the choice is stored in the GUI's existing atomic `app-state.json` as `openfoam: { chosen, added }`. The CLI reads the same file and ignores every other field.
- **Headless meshing** (`cli::headless_mesh`, the sweep's pre-solve hook) runs only for an app-written case with no mesh (`system/blockMeshDict` and `system/snappyHexMeshDict`, no `constant/polyMesh/faces`).
  - It calls the Mesh Workspace's own `meshing::runner::run_mesh_sequence` on the GUI's default core count (physical cores − 1), so it gets every runner fix, PR #86's included.
  - It then applies the same quality gate (`passes_quality_gate`). A failed stage or check fails the case, names it, writes `mesh.log`, and starts no solver.
- **Tests:** unit tests run against `FixtureProbe` (the app defaults to it under `cfg(test)`). The real-WSL2 and real-solver tests are `#[ignore]` (nightly validation per implementation-plan §7.1) and were run here.

**Older defects found during real-solver validation (not this epic's anchors; reported to the PM; issues #79 and #80 are planned separately)**
- **#80:** a 1-core mesh runs `mpirun -np 1 snappyHexMesh -parallel`, which v2406 aborts.
- **#79:** after a parallel mesh, a parallel solve's `decomposePar` refuses ("Case is already decomposed"). OpenFOAM 11 refuses even with `-force`. A fix, real-validated, is in the shared notes (`issue-79-80-findings.md`); it was taken out of this epic to avoid clashing with epic wrFr73e.
- **`reconstructPar` without `-latestTime`** rebuilds every written time step (the app writes every iteration), so S-04 stays "Running" for minutes after the solve.
- **TOR-04-vLvHbD1 on real WSL2 (issue #89, P1):** both versions ignore the app's `stopAt writeNow` edit to `controlDict` on `/mnt/c`. The app's convergence stop therefore ends the run through its 120 s fallback, which stops the process, not through the solver's own final write. The run still ends Converged and resumable.

Design skills used: frontend-design:frontend-design

## TOR Coverage (self-assessment)
Implementer's own assessment; `/peak-workflow:wrapup-epic` re-verifies independently.

| TOR | Verdict | Test(s) | Implementation |
|---|---|---|---|
| TOR-04-pSBKRkN | PASS | `openfoam_settings/tests.rs` `test_tor_04_psbkrkn_*`; `wsl2-bridge` parsers; `real_wsl.rs` real detection | `installation.rs` `detect_all` / `WslProbe`; `openfoam_settings.rs` `render_states` |
| TOR-04-bUeOlDv | PASS | `test_tor_04_bueoldv_*` (screen and app); `cli.rs` resolution order; real headless run with one installation detected and none chosen: `mesh.log` reports 2406 (`test_tor_04_mvwryn1_b7idm8a_real_headless_*`) | `choose_single_installation`; `resolve_installation` single case |
| TOR-04-YAONFMQ | PASS | `test_tor_04_yaonfmq_refresh_finds_a_new_installation` | Refresh → `start_detection` |
| TOR-04-Vu65wfm | PASS | `test_tor_04_vu65wfm_*` (mapping and screen) | `wsl_unc_to_distro_path`, `browse_folder` |
| TOR-04-N2PnXRl | PASS | `test_tor_04_n2pnxrl_*` | `FolderProbe::NoBashrc` → `NO_BASHRC_TEXT` |
| TOR-04-ADOwizv | PASS | `test_tor_04_adowizv_*` | `NotInWsl` → `NOT_IN_WSL_TEXT` |
| TOR-04-jhW5K1V | PASS | `real_wsl.rs` `test_tor_04_jhw5k1v_real_*` (marker never exists); argv tests | probe and bridge argv, path as `"$1"` |
| TOR-04-tELvvgt | PASS | `test_tor_04_telvvgt_*` (native label read via Win32: no tab or accelerator) | `SETTINGS_MENU_TEXT`, `settings_id` routing |
| TOR-04-WPrADCJ | PASS | `test_tor_04_wpradcj_*`, plus Open Settings in each refusal test | `ErrorBanner::ui`, `take_open_settings_request` |
| TOR-04-WjjeUwT | PASS | `test_tor_04_wjjeuwt_*` (through the real state file and relaunch) | `PersistedState.openfoam`, `save()` |
| TOR-04-YpbpMsh | PASS | `test_tor_04_ypbpmsh_*` (stub), the numerical-trust study test, real log headers | factories per installation; `RunSession` dialect |
| TOR-04-MVwrYN1 | PASS | `cli.rs` resolution order; real headless (`mesh.log` / `run.log` "11") | `resolve_installation` saved choice; `cli::headless_mesh` (shared mesher and gate) |
| TOR-04-b7idm8a | PASS | `cli.rs` resolution order; real headless (`mesh.log` / `run.log` "2406") | `--openfoam` |
| TOR-04-xubz6h0 | PASS | `test_tor_04_xubz6h0_*`; real exit 2 | `resolve_installation` |
| TOR-04-LbVVre3 | PASS | `test_tor_04_lbvvre3_*`; real exit 1 | `resolve_installation` |
| TOR-04-8860YfY | PASS | `test_tor_04_8860yfy_*` | `none_found_message` |
| TOR-04-uNb7Htu | PASS | `test_tor_04_unb7htu_*`; real exit 1 | `resolve_installation` saved-missing |
| TOR-04-FYjFDY2 | PASS | `test_tor_04_fyjfdy2_real_*` (real solvers, relative L2 = 0 on both versions) | `RunSession` dialect, bridge per installation |
| TOR-04-AIcOrC3 | PASS | `test_tor_04_aicorc3_no_distribution` | `NO_DISTRIBUTION_TEXT` |
| TOR-04-egM57yq | PASS | `test_tor_04_egm57yq_*` | `no_installation_text` |
| TOR-04-b66ezBU | PASS | `test_tor_04_b66ezbu_*` (Mesh button, no mesher started) | `Refusal::NoneChosen` in `start_mesh_run` |
| TOR-04-oIYjuop | PASS | `test_tor_04_oiyjuop_*` | `Refusal::NoneFound` |
| TOR-04-Dlcn7iN | PASS | `test_tor_04_dlcn7in_*` (Run button, no solver started) | `start_solver_run` refusal |
| TOR-04-RwbAli4 | PASS | `test_tor_04_rwbali4_*` | as above |
| TOR-04-wjEjkTu | PASS | `test_tor_04_wjejktu_*` (screen and app start) | `chosen_missing`, never replaced |
| TOR-04-GAvLFt0 | PASS | `test_tor_04_gavlft0_mesh_*`, `test_tor_04_gavlft0_run_*` | `Refusal::ChosenMissing` |
| TOR-04-3mOGcaL | PASS | `crates/app/tests/real_headless_pitzdaily.rs` (real solvers: v2406 pitzDaily and 11 pitzDailySteady, 12225 cells, iterations 281 and 287, relative L2 = 0) | `cli::run_script` with `--openfoam`; per-version dialect |

## Verification Results (self-assessment)
**Quality gates**
- `cargo fmt --check`: PASS.
- `cargo clippy --workspace --all-targets -D warnings` (debug and release): PASS.
- `cargo test --workspace`, twice: PASS.
- `cargo build --release`: PASS. `orion --version` prints `orion v0.1.0` (exit 0).

**Real WSL2 and real solvers** (Ubuntu, v2406 at `/usr/lib/openfoam/openfoam2406`, 11 at `/opt/openfoam11`)
- `real_wsl.rs`: 3/3 pass.
- TOR-04-FYjFDY2, run through the app's Mesh, Case Setup and Run paths, then the same case by hand:

  | Version | Cells | Iteration | Relative L2 (p) | Relative L2 (U) |
  |---|---|---|---|---|
  | v2406 | 8000 | 40 | 0 | 0 |
  | 11 | 8000 | 40 | 0 | 0 |

  Each log ends with `End`. The `Exec` lines name `simpleFoam` and `foamRun -solver incompressibleFluid`.
- Real headless:
  - with 11 saved: `mesh.log` / `run.log` Version "11";
  - with `--openfoam Ubuntu:v2406`: "2406";
  - the unknown, none-chosen and missing refusals exit 2 / 1 / 1, and nothing is created.
- TOR-04-3mOGcaL, `run-script --headless --openfoam`, on each version's own pitzDaily tutorial:

  | Version | Tutorial | Cells | Iteration | Relative L2 (p) | Relative L2 (U) |
  |---|---|---|---|---|---|
  | v2406 | `incompressible/simpleFoam/pitzDaily` | 12225 | 281 | 0 | 0 |
  | 11 | `incompressibleFluid/pitzDailySteady` | 12225 | 287 | 0 | 0 |

  Both runs end `completed (converged)`.
- `real_solvers.rs`, live residuals and convergence detection (each version's steady pitzDaily, run through `RunSession`): one sample per iteration on both versions, including OpenFOAM 11's `Time = 1s` lines. Detected Converged at iteration 281 (v2406) and 287 (11).
- `real_solvers.rs`, the app's own convergence stop (no `residualControl`, endTime 100000, Cd criterion):

  | Version | Stopped at iteration | Final status |
  |---|---|---|
  | v2406 | 6060 | Converged; `stopAt` restored; resumable |
  | 11 | 2224 | Converged; `stopAt` restored; resumable |

  The stop came through the 120 s fallback (see Key Decisions).

**On screen** (release `orion.exe`)
- File menu shows `Settings…` with no accelerator.
- S-07 lists Ubuntu with both installations and names the broken `OpenFOAM` distribution with its next action.
- Escape closes it.

**UX Baseline**
- Screen states: S-07 has loading, empty, error and populated states, and Mesh/Run have the refusal error states. PASS.
- Keyboard & focus: focus moves in on open, Tab stays inside the dialog, Escape closes it, and focus returns to the invoker (tests). PASS.
- Forms: no text fields; Browse… errors are shown as text naming the problem and the fix. PASS.
- Destructive actions: N/A — S-07 deletes nothing.
- Progress feedback: a spinner and the loading text show at once. Detection runs off the UI thread, and Close works at any time. PASS.
- Layout floor: the dialog is at most 720 px wide inside the 1024 × 768 window. PASS.
- Contrast: theme tokens and the theme's error colour only. PASS.
- Reduced motion: the only animation is the progress spinner, which is essential. PASS.
- Navigation: the dialog has a unique title and a matching single heading, "Settings > OpenFOAM". PASS.
