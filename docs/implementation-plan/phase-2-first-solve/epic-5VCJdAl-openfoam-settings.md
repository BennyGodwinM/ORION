# Epic 5VCJdAl: Settings > OpenFOAM — Choosing the OpenFOAM Installation

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-22
**Dependencies:** Epic REIorbV (Mesh Generation & Quality Gate — the meshing runs this epic points at the chosen installation), Epic YptOlU9 (Run Control & Monitoring — interactive and `run-script --headless` runs), Epic KbcEj8T (Numerical Trust — the convergence-study runs)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-22
**Plan branch:** docs/add-openfoam-settings
**Source:** Issue #48

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the new Settings > OpenFOAM screen (S-07): the distribution/installation list with the chosen one marked, the "Browse…" / "Refresh" / "Save" controls, and its loading, empty, and error states.

---

## Description

ORION can only drive one OpenFOAM installation today: the WSL2 distribution is hard-coded to
"Ubuntu" and the environment file to OpenFOAM v2406's `etc/bashrc`, and
`Wsl2Bridge::with_openfoam_bashrc` is never called. OpenFOAM 11 (RUN-04, issue #37) is therefore
unreachable, and every error that tells the user to "Open Settings > OpenFOAM" points at a screen
that does not exist (issue #48, TOR-01-zunCHHB). This epic adds Settings > OpenFOAM (S-07), which
detects the WSL2 distributions and the OpenFOAM v2406 and OpenFOAM 11 installations in them
(RUN-03), lets the user choose one — or add one from a non-standard folder — and keeps that
choice across restarts (BAS-12). Meshing, interactive runs, convergence-study runs, and
`run-script --headless` (with a `--openfoam <distribution>:<version>` override) then all use the
chosen installation, and each runs in that version's dialect (`simpleFoam` for v2406, `foamRun`
with the `incompressibleFluid` module for OpenFOAM 11).

**Reference installs for development and validation:** WSL2 distribution `Ubuntu`, OpenFOAM v2406
at `/usr/lib/openfoam/openfoam2406`, OpenFOAM 11 at `/opt/openfoam11`.

**Validation runs against the real solvers, not the stub backend.**
- TOR-04-FYjFDY2 (it supersedes TOR-04-LTsOl3C, CR-uxbPk3r): a validated case set up once in the
  Case Setup Wizard is meshed and run on v2406 and on 11. Each run's p and U must match the same
  case run by hand with that version's own solver (`simpleFoam`, `foamRun -solver
  incompressibleFluid`) at the same iteration, within 1e-6 relative L2 norm.
- TOR-04-3mOGcaL: `run-script --headless --openfoam <distribution>:<version>` runs each version's
  own pitzDaily tutorial (`incompressible/simpleFoam/pitzDaily` for v2406,
  `incompressibleFluid/pitzDailySteady` for 11). Each run must match that tutorial run by hand with
  that version's solver at the same iteration, within 1e-6 relative L2 norm.

**Security (TOR-04-jhW5K1V):** every installation path, distribution name, and program reaches WSL2
as separate `wsl.exe` arguments and, inside the fixed `bash -c` wrapper, as positional parameters
(`"$1"`, `"$@"`) — never interpolated into a shell string. The existing
`wsl2_bridge::OPENFOAM_ENV_SCRIPT` already works this way; this epic keeps every new path (detection
probes, the "Browse…" check for `etc/bashrc`, the chosen-installation launch) on that pattern.

**Folded in:** the existing error texts that send the user to "Settings > OpenFOAM"
(`crates/app/src/widgets/error_banner.rs`, `screens/run_monitoring.rs`, `screens/mesh_workspace.rs`)
get a working "Open Settings" action that opens S-07 (TOR-04-WPrADCJ), and their wording is updated
where it names v2406 only. The mesh and solver banners name the real cause rather than a generic
"exited with an error" (issue #48 point 3, TOR-01-zunCHHB — a code fix to an existing requirement).

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-04-pSBKRkN | `docs/requirements/04-run-control.feature.md` |
| TOR-04-bUeOlDv | `docs/requirements/04-run-control.feature.md` |
| TOR-04-YAONFMQ | `docs/requirements/04-run-control.feature.md` |
| TOR-04-Vu65wfm | `docs/requirements/04-run-control.feature.md` |
| TOR-04-N2PnXRl | `docs/requirements/04-run-control.feature.md` |
| TOR-04-ADOwizv | `docs/requirements/04-run-control.feature.md` |
| TOR-04-jhW5K1V | `docs/requirements/04-run-control.feature.md` |
| TOR-04-tELvvgt | `docs/requirements/04-run-control.feature.md` |
| TOR-04-WPrADCJ | `docs/requirements/04-run-control.feature.md` |
| TOR-04-WjjeUwT | `docs/requirements/04-run-control.feature.md` |
| TOR-04-YpbpMsh | `docs/requirements/04-run-control.feature.md` |
| TOR-04-MVwrYN1 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-b7idm8a | `docs/requirements/04-run-control.feature.md` |
| TOR-04-xubz6h0 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-LbVVre3 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-8860YfY | `docs/requirements/04-run-control.feature.md` |
| TOR-04-uNb7Htu | `docs/requirements/04-run-control.feature.md` |
| TOR-04-FYjFDY2 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-AIcOrC3 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-egM57yq | `docs/requirements/04-run-control.feature.md` |
| TOR-04-b66ezBU | `docs/requirements/04-run-control.feature.md` |
| TOR-04-oIYjuop | `docs/requirements/04-run-control.feature.md` |
| TOR-04-Dlcn7iN | `docs/requirements/04-run-control.feature.md` |
| TOR-04-RwbAli4 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-wjEjkTu | `docs/requirements/04-run-control.feature.md` |
| TOR-04-GAvLFt0 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-3mOGcaL | `docs/requirements/04-run-control.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-07 Settings > OpenFOAM | — | loading / empty / error / populated |
| S-02 Mesh Workspace | `docs/product-vision-planning/ux/wireframes/S-02-mesh-workspace.html` | extends — refuses "Mesh" with a named message and "Open Settings" action when no installation is chosen, none is found, or the chosen one is missing |
| S-04 Run & Monitoring | `docs/product-vision-planning/ux/wireframes/S-04-run-monitoring.html` | extends — refuses "Run" the same way |
| S-APP Application menu | — | extends — adds File > Settings… (no accelerator) |

## Key Components

### Core (Rust)
- `crates/wsl2-bridge/src/lib.rs` — installation detection: list WSL2 distributions (`wsl.exe --list --quiet`) and probe each for `etc/bashrc` under the standard v2406 and OpenFOAM 11 locations (`/usr/lib/openfoam/openfoam*`, `/opt/openfoam*`), reading the version from the install; a probe for an arbitrary folder (for "Browse…"). All probes use separate `wsl.exe` arguments and positional parameters only, like `OPENFOAM_ENV_SCRIPT`. Make `OPENFOAM_ENV_SCRIPT`'s missing-install messages version-neutral (they name v2406 today). `DEFAULT_OPENFOAM_BASHRC` stops being the silent default: the chosen installation is always explicit (`Wsl2Bridge::new()` → constructed from a chosen installation via `with_openfoam_bashrc` and the chosen distribution).
- New `OpenFoamInstallation { distribution, path, version }` (and a v2406 / 11 dialect enum) shared by the app, CLI, and study runner — in `wsl2-bridge` or a small module the app owns.
- Dialect: the solver program and arguments per version — `simpleFoam` for v2406, `foamRun` (solver module `incompressibleFluid`, already written to `controlDict` by `crates/case-writer/src/dict_writer.rs`) for OpenFOAM 11. Today `"simpleFoam"` is hard-coded in `crates/app/src/gui.rs` (solver start), `crates/app/src/screens/run_monitoring.rs`, and `crates/numerical-trust/src/study.rs`.
- `crates/app/src/state_file.rs` / `PersistedState` in `crates/app/src/gui.rs` — persist the chosen installation (distribution + path + version) in the app state file (issue #46's crash-safe `app-state.json`); the CLI reads the same file for TOR-04-MVwrYN1.
- `crates/app/src/cli.rs` — `run-script … --headless --openfoam <distribution>:<version>`; resolution order: option, else saved choice, else the single detected installation (TOR-04-bUeOlDv); exit 2 for an unknown `--openfoam` value, exit 1 for none chosen / none found / chosen-but-missing, with the exact stderr texts in the TORs. The `Wsl2Bridge::new()` call at `cli.rs:165` takes the resolved installation.

### Frontend (egui)
- New `crates/app/src/screens/openfoam_settings.rs` — Settings > OpenFOAM (S-07): distributions with their installations, the chosen one marked; "Browse…" (native folder dialog via `rfd`, mapping `\\wsl.localhost\<distro>\…` to distribution + Linux path, refusing non-WSL folders and folders without `etc/bashrc`); "Refresh"; "Save"; loading/empty/error/populated states with the exact texts in the TORs and `ux/screens.md` S-07; a chosen installation that no longer exists is shown missing and never silently replaced (TOR-04-wjEjkTu). Detection runs off the UI thread with a visible progress state.
- `crates/app/src/gui.rs` — File > Settings… menu item (`muda`, no accelerator) opening S-07; auto-choose on detection at startup and on "Refresh" when exactly one installation is found and none is chosen; hand the chosen installation to the mesh, solver, and study backends (replacing the `Wsl2Bridge::new()` factories at `gui.rs:583-584`).
- `crates/app/src/screens/mesh_workspace.rs`, `screens/run_monitoring.rs`, `screens/convergence_study.rs` — drop the hard-coded `DEFAULT_DISTRIBUTION = "Ubuntu"` in favour of the chosen installation; refuse "Mesh" / "Run" with the TOR texts and an "Open Settings" action when nothing usable is chosen; mesh and solver banners name the real cause from the log (TOR-01-zunCHHB).
- `crates/app/src/widgets/error_banner.rs` — the "Open Settings > OpenFOAM" action opens S-07 (TOR-04-WPrADCJ).

### Tests
- Unit/integration (stub backend): detection parsing, `\\wsl.localhost` path mapping and refusals, resolution order and exit codes for `--openfoam`, persistence across a relaunch through the real state file, auto-choice, the refusal texts, and S-07 states driven through `egui::Context` frames.
- Real-solver validation (WSL2 `Ubuntu`, v2406 and 11 installed): TOR-04-FYjFDY2 (an app-written case vs the same case run by hand with each version's solver, ≤ 1e-6 relative L2 at the same iteration), TOR-04-3mOGcaL (headless pitzDaily tutorial on each version vs its hand run, ≤ 1e-6), TOR-04-YpbpMsh / MVwrYN1 / b7idm8a (log headers), TOR-04-jhW5K1V (marker file absent, deleted before and after).
