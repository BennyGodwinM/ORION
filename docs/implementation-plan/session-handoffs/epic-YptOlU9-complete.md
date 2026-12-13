# Epic YptOlU9: Run Control & Monitoring — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic YptOlU9` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 7 (undisclosed: 7, waived: 0, fixed at wrapup: 7, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-04-alxx3vv | only `RunSession` was tested; nothing showed the plot gaining a point; polling stopped when another tab was shown | **no** | — | FIXED DURING WRAPUP — S-04 test adds exactly one residual point per iteration; the active run is polled every frame on every tab; a point appears at its own iteration | — |
| TOR-04-J9U9MFT | no iteration-500 setup; stub cancel only set a flag; resumability unchecked; no Resume after Stop; real cancel killed only `wsl.exe` | **no** | — | FIXED DURING WRAPUP — wrapper reports the Linux PID and cancel runs `wsl.exe --exec kill -TERM -- <pid>`; Stop sets `startFrom latestTime;`; S-04 shows "Stopped (resumable)" and Resume | — |
| TOR-04-TOXhzlQ | status line still read "Status: Running" after convergence; switch to Post-Processing untested | **no** | — | FIXED DURING WRAPUP — status derived from the run's real status; `open_post_processing_after_convergence` tested; 2D cases (no `Uz`) can now converge | — |
| TOR-04-g5MAzhl | only a start failure was tested; every failure showed "WSL2 distribution became unreachable"; Retry only reset the screen | **no** | — | FIXED DURING WRAPUP — `RunFailure` maps only a lost distribution to the Then's text; solver crashes get their own banner citing exit code and log; Retry starts a new run | — |
| TOR-04-62vW5Nx | test asserted only `!clicked` | **no** | — | FIXED DURING WRAPUP — asserts the exact empty-state text and that the Run button starts a run | — |
| TOR-04-5XAwmFI | test pushed structs into a Vec; history loaded only on Run; headless and GUI used different files; headless logs refused; headless start time was the finish time | **no** | — | FIXED DURING WRAPUP — history reloads on tab entry and shows in every state; one per-project history file shared with the CLI; logs resolved inside each record's own case folder; per-case start times; plain-text status/source | — |
| TOR-01-wCJb3Tc | stderr check was only `!is_empty()`, satisfied by the startup log line | **no** | — | FIXED DURING WRAPUP — stdout is exactly the `case-NNNN: completed|failed` lines; stderr asserted for start, per-case, failure-cause and summary lines | — |

## What Was Built

The Run & Monitoring screen (S-04) starts the solver under WSL2 (case path translated to its WSL
path), plots residuals live on every iteration on any tab, stops a run by killing the Linux
solver and leaving it resumable, marks convergence and opens Post-Processing, names the real
cause of a failure with a working Retry, and lists every interactive and headless run in one
Run History with its own log. `orion run-script <sweep> --headless` (alias `--headless`)
generates one variant per parameter combination with the parameters applied, runs them under a
concurrency limit, and keeps stdout for results and stderr for diagnostics.

## Key Files

| File | Purpose |
|------|---------|
| `crates/run-control/src/session.rs` | Run lifecycle, `RunFailure`, `ensure_resumable`, WSL path translation |
| `crates/run-control/src/sweep.rs` | Sweep validation, variant generation with applied parameters, concurrency-limited runner |
| `crates/run-control/src/history.rs` | Per-project run history shared by GUI and CLI |
| `crates/run-control/src/force_coeffs.rs` | Incremental `ForceCoeffsTail` |
| `crates/wsl2-bridge/src/lib.rs` | PID marker parsing, `kill_process_argv`, cancel |
| `crates/app/src/screens/run_monitoring.rs` | S-04 states, status text, inline field errors, Loading Cancel |
| `crates/app/src/gui.rs`, `crates/app/src/gui/tests.rs` | Background polling, auto-switch, Run menu (F5 / Shift+F5), app-level TOR tests |
| `crates/app/src/cli.rs`, `crates/app/tests/cli.rs` | `run-script` / `--headless`, debug-only `--stub-backend`; CLI TOR tests |

## Key Decisions

- Sweep files require a `project` field; headless runs write that project's run-history file, the same one the GUI reads.
- Supported sweep parameters are `end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`; an unknown parameter exits 2 with a named error (`inlet_velocity` is not supported — the inlet patch cannot be found reliably in `0/U`). `base_case` resolves relative to the sweep file.
- Only a lost distribution (wsl.exe exit -1 or failed wait) shows the "became unreachable" text; a distribution missing at start shows "Could not start the solver: WSL2 distribution '…' was not found…".
- `--stub-backend` exists only in debug builds.
- Run (F5) / Stop (Shift+F5) live in a Run menu and are handled via egui input.
- Design skills used: `frontend-design:frontend-design`.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-04-alxx3vv | The Run & Monitoring screen shall start the solver and update the live residual plot on every solver iteration | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:2072 |
| TOR-04-J9U9MFT | The Run & Monitoring screen shall stop a running solver and leave a restartable state when the user clicks Stop | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:2146 |
| TOR-04-TOXhzlQ | The Run & Monitoring screen shall mark a run Converged once its residuals drop below the configured convergence criterion | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:2225 |
| TOR-04-g5MAzhl | The Run & Monitoring screen shall show the named cause when the solver process stops unexpectedly | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:2276 |
| TOR-04-62vW5Nx | The Run & Monitoring screen shall render an empty state offering a Run button before any run exists | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:2044 |
| TOR-04-5XAwmFI | The Run & Monitoring screen shall list every run — interactive and headless — in a Run History table with its actual log available | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/src/gui/tests.rs:2469 |
| TOR-04-QSCqMYm | The tool shall validate a sweep script and generate one case variant per combination when invoked with run-script --headless | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/tests/cli.rs:134 |
| TOR-04-UKZ58Gn | The tool shall respect the configured concurrency limit during a headless run, and shall not stop the remaining cases when one fails | `docs/requirements/04-run-control.feature.md` | PASS | crates/run-control/src/sweep.rs:723 |
| TOR-04-S1KOUGW | The tool shall exit 0 when every headless case ran to completion regardless of convergence, and exit non-zero only on an invocation or setup error | `docs/requirements/04-run-control.feature.md` | PASS | crates/app/tests/cli.rs:192 |
| TOR-01-wCJb3Tc | The tool shall write parseable automation output to standard output and diagnostics to standard error | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/cli.rs:203 |
| TOR-01-3Vko3rn | The tool shall emit user-facing error messages to standard error that name the problem AND the next user action | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/cli.rs:119 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 11/11 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 7 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 401 passed, 0 skipped, 0 failed

### Highlights
- 🔧 TOR-04-J9U9MFT — fixed during wrapup: Stop on the real backend left the Linux solver running; it now kills the solver by PID and leaves the case resumable with a Resume button.
- 🔧 TOR-04-g5MAzhl — fixed during wrapup: every failure was reported as "WSL2 unreachable"; causes are now named correctly and Retry retries.
- 🔧 TOR-04-5XAwmFI — fixed during wrapup: headless runs wrote a different history file than the GUI read; one shared per-project history now lists both with their own logs.
- 🔧 Sweep parameters were never applied (all variants identical) and the sweep worker busy-looped at 100% CPU; both fixed. The solver now receives a WSL path.
- ✅ TOR-04-QSCqMYm, TOR-04-UKZ58Gn, TOR-04-S1KOUGW, TOR-01-3Vko3rn passed as built; QSCqMYm's CLI test now checks the generated directories.
- ❌ The implementer handoff reported 0 deferrals; all 7 gaps were undisclosed.

### Conclusion
Every anchor has a test that drives S-04 through the app harness or the real CLI binary and asserts the Then's exact text, files and exit codes; source inspection confirms the GUI and CLI use those paths. All quality gates pass (including release clippy). The real-backend kill path is covered by argv unit tests and needs the nightly WSL2 validation.

### Manual verification performed: No

## Known Issues / Follow-ups

- Sweep-file format change: `project` is required and `inlet_velocity` is not a supported parameter; existing sweep files without `project` exit 2.
- On real WSL2, Stop clicked before the wrapper reports the solver PID (the first instant after launch) kills only `wsl.exe`.
- The real-backend kill path and the PID marker need the nightly WSL2 validation (v2406 and OpenFOAM 11).
