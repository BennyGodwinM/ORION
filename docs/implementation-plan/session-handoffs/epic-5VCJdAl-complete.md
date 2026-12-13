# Epic 5VCJdAl: Settings > OpenFOAM — Choosing the OpenFOAM Installation — Complete

**Completed:** 2026-11-22
**Verified by:** Independent review via `/peak-workflow:wrapup-epic 5VCJdAl` (model: claude-opus-5-5, fresh session)
**Verified at:** `develop` 7937379 (PR #78 part A and PR #90 part B merged). The workspace tests and the
real-solver tests were run again on `develop` eb125b5 (after epic KkBQccl merged); see Verification Summary.

## Deferrals
Count: 0 (undisclosed: 0, waived: 0, fixed at wrapup: 0, amended: 0, pending: 0)

None

## What Was Built

Settings > OpenFOAM (S-07) finds the WSL2 distributions and the OpenFOAM v2406 / OpenFOAM 11 installations
in them. It adds an installation from any WSL folder with Browse…, and it keeps the chosen installation
across restarts, or picks it automatically when exactly one exists. It opens from File > Settings…
and from the "Open Settings" action on every error that names it.

Meshing, interactive runs, convergence studies and `run-script --headless` (with
`--openfoam <distribution>:<version>`) all use the chosen installation, each in its own dialect:
`simpleFoam` for v2406, `foamRun -solver incompressibleFluid` for 11. Mesh, Run and headless runs refuse
with named texts when there is no usable installation.

## Key Files

| File | Purpose |
|------|---------|
| `crates/wsl2-bridge/src/installation.rs` | `OpenFoamVersion` / `OpenFoamInstallation`, solver dialect, `WslProbe` (fixed probe scripts, paths as positional parameters), `\\wsl.localhost` path mapping |
| `crates/wsl2-bridge/src/lib.rs` | `Wsl2Bridge::for_installation`: no default installation anywhere |
| `crates/app/src/screens/openfoam_settings.rs` | S-07: detection worker, listing, Browse…, Refresh, Save, `usable()` → `Refusal` banners |
| `crates/app/src/gui.rs` | File > Settings…, persisted choice, startup detection and auto-choice, refusals before Mesh/Run, per-installation backend factories |
| `crates/app/src/cli.rs` | `--openfoam`, `resolve_installation` (option → saved → single detected), headless meshing through the shared mesher and quality gate |
| `crates/numerical-trust/src/study.rs`, `crates/run-control/src/{session,sweep}.rs` | The study, interactive and sweep runs take the installation |

## Key Decisions

- An installation is identified by distribution plus Linux folder. Its version is read from its own `WM_PROJECT_VERSION`; only v2406 and 11 are accepted.
- No silent default: every backend is built for an explicit installation, and refusals happen before any backend exists.
- The choice lives in the GUI's atomic `app-state.json` (`openfoam: { chosen, added }`), which the CLI reads too.
- A chosen installation that has disappeared is named as missing and never replaced automatically, even when another of the same version exists (seen on screen).

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-04-pSBKRkN | The Settings > OpenFOAM screen (S-07) shall list each installed WSL2 distribution and every OpenFOAM installation found in it at the standard install locations of OpenFOAM v2406 and OpenFOAM 11, with its version, without the user typing a path | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/screens/openfoam_settings/tests.rs:122, crates/wsl2-bridge/tests/real_wsl.rs:68 |
| TOR-04-bUeOlDv | The application shall choose the OpenFOAM installation automatically whenever installations are detected — at startup or on "Refresh" — and exactly one is found while none is chosen, so that meshing, runs, and headless runs use it without the user opening Settings > OpenFOAM | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5491, crates/app/src/gui/tests.rs:6021, crates/app/tests/cli.rs:502 |
| TOR-04-YAONFMQ | The Settings > OpenFOAM screen shall find an OpenFOAM installation added after it was opened when the user activates "Refresh" | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/screens/openfoam_settings/tests.rs:158 |
| TOR-04-Vu65wfm | The Settings > OpenFOAM screen shall add an OpenFOAM installation from a non-standard location chosen with "Browse…" in the native folder dialog, reading the WSL2 distribution and the Linux path from the dialog's \\wsl.localhost path | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/screens/openfoam_settings/tests.rs:180, crates/wsl2-bridge/src/installation.rs:589 |
| TOR-04-N2PnXRl | The Settings > OpenFOAM screen shall refuse a folder chosen with "Browse…" that has no etc/bashrc, naming the problem and the fix | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/screens/openfoam_settings/tests.rs:221 |
| TOR-04-ADOwizv | The Settings > OpenFOAM screen shall refuse a folder chosen with "Browse…" that is not inside a WSL2 distribution, naming the problem and the fix | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/screens/openfoam_settings/tests.rs:244 |
| TOR-04-jhW5K1V | The application shall pass an OpenFOAM installation path to the WSL2 shell exactly as written, so that shell characters in it are never run as commands | `docs/requirements/04-run-control.feature.md` | PASS | crates/wsl2-bridge/tests/real_wsl.rs:96, crates/app/src/screens/openfoam_settings/tests.rs:266 |
| TOR-04-tELvvgt | The application shall open the Settings > OpenFOAM screen from the File > Settings… menu item, which shows no accelerator | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5326 |
| TOR-04-WPrADCJ | The application shall open the Settings > OpenFOAM screen from the "Open Settings" action of every error that names Settings > OpenFOAM | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5371 |
| TOR-04-WjjeUwT | The Settings > OpenFOAM screen shall save the chosen WSL2 distribution and OpenFOAM installation, and the application shall keep using it after a restart | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5409 |
| TOR-04-YpbpMsh | The application shall mesh and run the solver with the OpenFOAM installation chosen in Settings > OpenFOAM, for interactive runs and convergence-study runs alike | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5667, crates/app/src/gui/tests.rs:5815, crates/numerical-trust/src/study.rs:769, crates/wsl2-bridge/tests/real_wsl.rs:162 |
| TOR-04-MVwrYN1 | The tool shall run a headless script with the OpenFOAM installation chosen in Settings > OpenFOAM when no --openfoam option is given | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:6021, crates/app/tests/cli.rs:502 |
| TOR-04-b7idm8a | The tool shall run a headless script with the OpenFOAM installation named by the --openfoam option instead of the one chosen in Settings > OpenFOAM | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:6021, crates/app/tests/cli.rs:502 |
| TOR-04-xubz6h0 | The tool shall exit with code 2 and start nothing when the --openfoam option names an installation that does not exist | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/tests/cli.rs:416 |
| TOR-04-LbVVre3 | The tool shall exit with code 1 and start nothing when several OpenFOAM installations are found, none is chosen, and no --openfoam option is given | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/tests/cli.rs:435 |
| TOR-04-8860YfY | The tool shall exit with code 1 and start nothing when no OpenFOAM installation is found in any WSL2 distribution | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/tests/cli.rs:451 |
| TOR-04-uNb7Htu | The tool shall exit with code 1 and start nothing when the OpenFOAM installation chosen in Settings > OpenFOAM no longer exists | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/tests/cli.rs:469 |
| TOR-04-FYjFDY2 | The application shall run a case to completion on OpenFOAM v2406 and on OpenFOAM 11 from the same case definition, matching that case run by hand with each version's own solver | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5815 |
| TOR-04-AIcOrC3 | The Settings > OpenFOAM screen shall show what is missing and what to do next when no WSL2 distribution is installed | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/screens/openfoam_settings/tests.rs:291 |
| TOR-04-egM57yq | The Settings > OpenFOAM screen shall show what is missing and what to do next when a WSL2 distribution has no OpenFOAM installation | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/screens/openfoam_settings/tests.rs:307 |
| TOR-04-b66ezBU | The application shall not start meshing while several OpenFOAM installations are found and none is chosen, and shall say how to choose one | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5556 |
| TOR-04-oIYjuop | The application shall not start meshing while no OpenFOAM installation is found, and shall say how to add one | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5566 |
| TOR-04-Dlcn7iN | The application shall not start a solver run while several OpenFOAM installations are found and none is chosen, and shall say how to choose one | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5628 |
| TOR-04-RwbAli4 | The application shall not start a solver run while no OpenFOAM installation is found, and shall say how to add one | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5637 |
| TOR-04-wjEjkTu | The Settings > OpenFOAM screen shall name a chosen OpenFOAM installation that no longer exists as missing, and shall not switch the choice to another installation by itself | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5449, crates/app/src/screens/openfoam_settings/tests.rs:328 |
| TOR-04-GAvLFt0 | The application shall start neither meshing nor a solver run while the chosen OpenFOAM installation no longer exists, and shall say how to choose another | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:5580, crates/app/src/gui/tests.rs:5650 |
| TOR-04-3mOGcaL | The tool shall run the pitzDaily tutorial headless to completion on OpenFOAM v2406 and on OpenFOAM 11, each chosen with --openfoam, matching that tutorial run by hand with that version's own solver | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/tests/real_headless_pitzdaily.rs:79 |

## Requirement Changes

None. This docs branch adds no Change Record. The epic's own amendment, CR-uxbPk3r (supersede
TOR-04-LTsOl3C → TOR-04-FYjFDY2), merged with its feature branch.

## Verification Summary

### Counts
- TOR Requirements: 27/27 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 0 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 5/5 PASS (fmt, clippy `-D warnings`, `build --release` + `--version`, `cargo test --workspace`, UX Baseline). N/A: brand compliance, access control, removal, deferred-value
- Tests: 630 passed, 8 skipped (`#[ignore]` real-solver tests, all 8 then run with `--ignored` and passing), 0 failed

### Re-run on `develop` eb125b5 (after epic KkBQccl merged)
- `cargo test --workspace`: 675 passed, 0 failed, 9 ignored.
- Ignored real tests: `test_tor_04_fyjfdy2_real…` (relL2 0/0 on both, banners match) and `test_tor_04_mvwryn1_b7idm8a_real…` (11, 2406, single 2406) pass. `real_headless_pitzdaily.rs` passes (iterations 281 and 287, relL2 0/0).

### Real-solver evidence (WSL2 `Ubuntu`: v2406 at `/usr/lib/openfoam/openfoam2406`, OpenFOAM 11 at `/opt/openfoam11`)
- **Release `orion.exe`, `run-script sweep.toml --headless --openfoam Ubuntu:<v>`** on each version's own pitzDaily, meshed by hand with its own blockMesh:
  - exit 0, stdout `case-0001: completed`, log ends `End`;
  - p and U compared with the hand run by an independent awk reader: relative L2 = 0 at iterations 281 (v2406) and 287 (11).
- **Release binary, saved choice 11, no option:** `Using OpenFOAM 11…`, run.log `Version: 11`, `foamRun -solver incompressibleFluid`.
- **Release binary, saved 11, `--openfoam Ubuntu:v2406`:** `Version: 2406`, `simpleFoam`.
- **Release binary refusals against real WSL2:**
  - `Ubuntu:12` → exit 2, "…Use one of: Ubuntu:v2406, Ubuntu:11.";
  - none chosen → exit 1;
  - chosen 11 removed (`/opt/openfoam11` renamed for the check, then restored) → exit 1 with the TOR text;
  - no install anywhere (both renamed, then restored) → exit 1 with the TOR text;
  - each time with no case variant created.
- **Ignored real tests:**
  - `real_wsl.rs` 3/3;
  - `real_headless_pitzdaily.rs` 1/1 (relL2 0/0 on both);
  - `test_tor_04_fyjfdy2_real…`: 8000 cells, iteration 40, relL2 0/0 on both, mesh and run banners match the version;
  - `test_tor_04_mvwryn1_b7idm8a_real…`: mesh.log and run.log Version 11, 2406; single-install 2406.
- **Convergence study on the real solver (throwaway probe, not committed):** `run_study` with v2406 chosen.
  - Every process the study started reported `Version: 2406`: decomposePar, mpirun simpleFoam, reconstructPar, blockMesh, snappyHexMesh (mpirun), reconstructParMesh and checkMesh.
  - The study's second solve then stopped on the known #79 (stale `processor*` after a parallel mesh).

### On screen (release build)
- File > Settings… shows no accelerator (Open Project… shows Ctrl+O).
- S-07 shows a loading state, then lists Ubuntu with both installations and names the unattachable `OpenFOAM` distribution with its next step.
- Browse… (native folder dialog):
  - `C:\OpenFOAM` refused with the TOR-04-ADOwizv text;
  - `\\wsl.localhost\Ubuntu\home\cfd\notes` refused with the TOR-04-N2PnXRl text;
  - `…\home\cfd\OpenFOAM\OpenFOAM-11` listed as "OpenFOAM 11 /home/cfd/OpenFOAM/OpenFOAM-11".
- Chose 11 and saved, quit, relaunched: "OpenFOAM 11 /opt/openfoam11 (chosen)".
- With `/opt/openfoam11` removed: the TOR-04-wjEjkTu text shows at startup and again after Refresh, with v2406 not chosen.
- With `/opt/openfoam11` restored while S-07 was open, Refresh listed it again (TOR-04-YAONFMQ).
- With no installation anywhere: the TOR-04-egM57yq text and Refresh.
- Mesh refusals show the exact TOR-04-b66ezBU, oIYjuop and GAvLFt0 texts with "Open Settings", which opens S-07; no OpenFOAM process started in WSL.
- With only v2406 installed and nothing chosen, detection chose v2406 automatically and saved it. The real mesh run's log header read `Version: 2406`.
- **Not seen on screen:**
  - TOR-04-AIcOrC3 (no WSL2 distribution at all, which would mean uninstalling WSL);
  - the S-04 Run refusals TOR-04-Dlcn7iN, RwbAli4 and GAvLFt0-Run (the Run tab needs a solved case).
  - These rest on the `egui::Context` tests above plus inspection of `gui.rs` `start_solver_run` → `RunMonitoring::show_refusal`.

### UX Baseline (S-07, and the S-02 / S-04 refusal states)
- Screen states: PASS. Loading, empty (no OpenFOAM in 'Ubuntu'), error and populated were all seen on screen.
- Keyboard & focus: PASS. Escape closes S-07 (on screen); focus moves into S-07 and back to the invoking action (`gui/tests.rs:5371`).
- Forms: PASS. There are no text fields, and the Browse… errors name the problem and the fix in text.
- Destructive actions: N/A. Nothing irreversible on S-07 or on the S-02/S-04 refusal states.
- Progress feedback: PASS. The spinner and loading text appear at once. Detection (about 10 s here) runs off the UI thread, and Close stays active.
- Layout floor: PASS. S-07 is capped at 720 px wide, inside 1024 px.
- Contrast: PASS. Theme tokens and the theme error colour only.
- Reduced motion: PASS. The only animation is the essential spinner.
- Navigation: PASS. The window title and the single heading both read "Settings > OpenFOAM".
- Desktop conventions: PASS. File > Settings… has no accelerator, as Windows has no standard one, and Browse… uses the native folder dialog.
- Wireframe fidelity: PASS (deviations noted). S-07 has no wireframe. `ux/screens.md` says "radio per installation", but the build uses selectable rows marked "(chosen)".

### Highlights
- ✅ TOR-04-3mOGcaL: the release binary runs each version's pitzDaily headless, bit-identical to the hand run (independent comparator, relL2 = 0) (crates/app/tests/real_headless_pitzdaily.rs:79, crates/app/src/cli.rs:144)
- ✅ TOR-04-FYjFDY2: one Case Setup definition runs to `End` on v2406 (`simpleFoam`) and 11 (`foamRun -solver incompressibleFluid`), relL2 = 0 against hand runs (crates/app/src/gui/tests.rs:5815)
- ✅ TOR-04-wjEjkTu / GAvLFt0 / uNb7Htu: with the chosen 11 really removed from WSL, the GUI names it missing, refuses Mesh, never switches to the remaining v2406 (or to another 11), and headless exits 1 (crates/app/src/screens/openfoam_settings.rs:338, crates/app/src/cli.rs:206)
- ✅ TOR-04-jhW5K1V: the hostile folder `OF$(id>/tmp/orion-injected)` goes through the share listing, the probe and blockMesh, and the marker file is never created (crates/wsl2-bridge/tests/real_wsl.rs:96, crates/wsl2-bridge/src/installation.rs:131-152)
- ✅ TOR-04-YpbpMsh: the convergence study on the real solver ran every process on the chosen v2406 (probe), beyond the stub-backed study test (crates/numerical-trust/src/study.rs:479)

### Conclusion
Every anchor TOR has a test that mirrors its Given/When/Then and passes. Every requirement about the
real solver was checked against real OpenFOAM v2406 and 11 in WSL2 `Ubuntu`, including runs of the
release binary that removed installations for real. Every GUI-visible TOR except AIcOrC3 and the S-04
Run refusals was seen in the release build.

### Manual verification performed: No

## Known Issues / Follow-ups

- **#98 (new, found at this wrapup):** after a Mesh or Run refusal, S-02 and S-04 stay on the stale refusal banner with no Mesh/Run control, even once a usable installation is chosen. Only a relaunch clears it. No anchor TOR states the after-fix behaviour, so the epic was not failed on it, but it is the next step the banner names.
- Pre-existing, seen again here: #79 (parallel solve after parallel mesh refuses stale `processor*` folders: hit by the convergence study, and on S-02 through the shared `%TEMP%\orion-case`), #80 (1-core `mpirun -np 1 snappyHexMesh -parallel`).
- Review findings of #90 already filed: #80, #92, #93, #94. None is required by an anchor TOR's text.
- Observed outside this epic: Mesh with no geometry imported is a silent no-op (`gui.rs` `start_mesh_run` returns early); a project file saved before the `geometry` field existed ("Wing Box 55") cannot be reopened ("missing field `geometry`").
- The real meshing of the test cube (`gui::tests::s02_app`) yields only a `domain` patch, with no `wing`/`fuselage`. The ignored real tests still pass, but they do not exercise wall patches.
