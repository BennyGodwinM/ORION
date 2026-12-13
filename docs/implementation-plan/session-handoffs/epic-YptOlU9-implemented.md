# Epic YptOlU9: Run Control & Monitoring — Implemented

## What Was Built

The Run & Monitoring screen (S-04) starts and stops `simpleFoam` over the existing WSL2 `Backend`
trait, with no extra background thread, plotting live per-field residuals and marking a run
Converged once they cross the written `fvSolution` criteria (switching to Post-Processing). An
unreachable WSL2 distribution shows the named "stopped unexpectedly" error with Retry, and a Run
History table lists every run — interactive and headless alike — with its actual solver log a
click away. `run-script --headless` validates a sweep script, generates one case variant per
combination, runs them under a configurable concurrency limit without letting one failure stop
the rest, and follows the project's stdout/stderr and exit-code conventions — finally satisfying
the two Tool Hygiene TORs deferred from the walking skeleton.

## Deferrals

Count: 0

None.

## Key Files

| File | Purpose |
|------|---------|
| `crates/run-control/src/residual.rs` | `ResidualSample`, `ResidualAccumulator`, `is_converged` against the fixed `fvSolution` criteria |
| `crates/run-control/src/session.rs` | `RunSession` — drives one `Backend` with no extra thread; `RunStatus`, `RunEvent` |
| `crates/run-control/src/history.rs` | `RunRecord`, `RunSource`, `RunHistory` (`save`/`load` via `project_store::atomic_write`) |
| `crates/run-control/src/sweep.rs` | `SweepFile`/`parse_sweep_file`, `generate_case_variants`, `run_sweep` (worker pool), `SweepReport`/`CaseOutcome` |
| `crates/app/src/screens/run_monitoring.rs` | `RunMonitoring` — Loading/Empty/Error/Populated states, residual plot, Run History table |
| `crates/app/src/gui.rs` | `render_run_monitoring`, `start_solver_run`, `open_run_log`, tab 3 gate/dispatch, Converged→Post-Processing tab switch |
| `crates/app/src/cli.rs` | `run_script` — the real headless sweep entry point; hidden `--stub-backend` flag; `record_headless_history` |
| `crates/app/src/main.rs` | `RunScript` arm now calls `cli::run_script` instead of the walking-skeleton placeholder |
| `crates/app/src/widgets/error_banner.rs` | `ErrorBanner::solver_stopped_unexpectedly()` |
| `crates/stub-backend/src/lib.rs` | `StubBackend::with_output_per_poll` — incremental per-poll output for streaming-residual tests |
| `crates/meshing/src/case_writer.rs` | `controlDict`'s `endTime` raised from 1 to 1000 (meshing utilities never read it; `simpleFoam` does) |
| `crates/app/Cargo.toml`, `Cargo.toml` (workspace root) | `run-control` crate added; `egui_plot` dependency added |

## Spec Deviations

None.

## Key Decisions

- "WSL2 becomes unreachable mid-run" (TOR-04-g5MAzhl) is tested as a start-time failure via
  `StubBackend::forced_unreachable`, the same mapping Epic REIorbV used for an analogous mesh-
  stage failure — the `Backend` trait has no way to signal "went unreachable after already
  running" distinct from a start-time failure, and no TOR requires adding that distinction.
- A sweep script lists its combinations explicitly (`[[combinations]]`, one TOML row per case),
  not a cartesian-product grid — matches TOR-04-QSCqMYm's Given literally and avoids ever needing
  to decide how a grid's dimensions pair positionally with a "make exactly one case fail" test.
- A case variant is a copy of the base case plus a `sweep_params.json` recording that row's
  values — no OpenFOAM dict is rewritten per combination; no anchor TOR needs per-parameter dict
  injection.
- Sweep exit-code policy reflects invocation validity only (non-zero only for a missing/invalid
  sweep file); a case converging, not converging, or crashing never changes the exit code —
  matches TOR-04-S1KOUGW's Then exactly.
- The headless Run History file lives beside the sweep's base case
  (`<base_case_parent>/<base_case_name>.runs.json`); an interactive run's lives at the open
  project's own `<project_name>.runs.json`. Both go through the same `RunHistory` type and file
  format — "one Run History" means one shared mechanism, not one single global file.
- No cores-count selector: the S-04 wireframe's `<select>4 cores</select>` is wireframe-only
  chrome with no anchor TOR; `simpleFoam` runs serially.
- TOR-04-TOXhzlQ's "Post-Processing (S-05) should open automatically" is satisfied by switching
  the workflow-bar's active tab on convergence — S-05's own content is Epic jNF7Dy7's.
- `RunSession::poll` is called once per UI frame with no `std::thread::spawn` of its own, since
  `Backend::poll_output`/`try_wait` are already non-blocking — simpler than Mesh Generation's
  sequence runner, which needed its own thread only because it blocks internally across stages.
- `meshing::case_writer`'s `controlDict` `endTime` raised 1 → 1000 so a real `simpleFoam` run can
  actually reach convergence; `residualControl` (already written) makes it exit early once met.
- Design skills used: `frontend-design:frontend-design`.

## TOR Coverage (self-assessment)

| TOR ID | Title | Verdict | Evidence |
|--------|-------|---------|----------|
| TOR-04-alxx3vv | Live residual plot updates every iteration | PASS | `run-control/src/session.rs::test_poll_adds_a_new_sample_as_each_iterations_lines_arrive`; impl `RunSession::poll`, `run_monitoring.rs::render_populated_state` |
| TOR-04-J9U9MFT | Stop leaves a restartable state | PASS | `run-control/src/session.rs::test_cancel_stops_backend_without_touching_case_directory_contents`; `run_monitoring.rs::test_stop_marks_run_stopped_and_preserves_case_directory` |
| TOR-04-TOXhzlQ | Converged once residuals drop below criterion; opens Post-Processing | PASS | `run-control/src/session.rs::test_poll_marks_converged_once_residuals_cross_criteria`; `run_monitoring.rs::test_converged_run_is_recorded_in_history_with_log_path`; impl `gui.rs::render_run_monitoring` (tab switch) |
| TOR-04-g5MAzhl | Named cause when the solver stops unexpectedly | PASS | `run_monitoring.rs::test_unreachable_backend_shows_named_error_with_retry`; `error_banner.rs::test_solver_stopped_unexpectedly_exact_text` |
| TOR-04-62vW5Nx | Empty state offers a Run button | PASS | `run_monitoring.rs::test_empty_state_shows_prompt_and_run_button` |
| TOR-04-5XAwmFI | Run History lists every run with its actual log | PASS | `run-control/src/history.rs::test_history_lists_interactive_and_headless_runs_with_source_and_log_path`; `app/tests/cli.rs::test_run_script_stub_backend_exits_zero_with_one_result_line_per_case_on_stdout_only` (headless history assertion) |
| TOR-04-QSCqMYm | Validate sweep script, generate one case variant per combination | PASS | `run-control/src/sweep.rs::test_generate_case_variants_creates_one_directory_per_combination` |
| TOR-04-UKZ58Gn | Concurrency limit respected; one failure doesn't stop the rest | PASS | `run-control/src/sweep.rs::test_concurrency_limit_is_respected_and_one_failure_does_not_stop_the_rest` |
| TOR-04-S1KOUGW | Exit 0 regardless of convergence; non-zero only on invocation/setup error | PASS | `app/tests/cli.rs::test_run_script_missing_file_exit_code_and_message`, `test_run_script_stub_backend_exits_zero_with_one_result_line_per_case_on_stdout_only` |
| TOR-01-wCJb3Tc | stdout carries only parseable results, stderr carries diagnostics | PASS | `app/tests/cli.rs::test_run_script_stub_backend_exits_zero_with_one_result_line_per_case_on_stdout_only` |
| TOR-01-3Vko3rn | Error messages to stderr name the problem and next action | PASS | `app/tests/cli.rs::test_run_script_missing_file_exit_code_and_message` |

## Verification Results (self-assessment)

- **Build:** PASS (`cargo build --workspace`)
- **Clippy:** PASS (`cargo clippy --workspace --all-targets -- -D warnings`)
- **Fmt:** PASS (`cargo fmt --all --check`)
- **Tests:** PASS — 157 tests across the workspace, 0 failed
- **Run tool:** PASS (`cargo run -- --version` → `orion v0.1.0`)
- **Mechanical checks:** every TOR ID greps a hit under `crates/`; the stub/placeholder/todo scan
  over changed/new files found only legitimate `stub-backend`/`StubBackend` naming, the hidden
  `--stub-backend` flag, "not placeholders" negated comments, and one pre-existing, unrelated
  "fixed for now" comment in `meshing::case_writer` from Epic REIorbV; `tor-lifecycle sweep` was
  skipped (no retargeted/amended IDs this run)
