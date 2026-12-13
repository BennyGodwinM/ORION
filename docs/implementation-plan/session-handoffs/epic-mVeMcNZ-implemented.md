## What Was Built

The Rust workspace (`crates/app`, `crates/wsl2-bridge`, `crates/stub-backend`), a working
`orion` binary with `--version`/`--help`/exit codes and a `run-script --headless` CLI entry
point, a native-Windows GUI (`egui`/`eframe`/`wgpu`, `egui_dock` docking layout, `muda` native
menu bar, `rfd` native file dialogs), a theme-token system with WCAG-passing contrast in both
themes, and the Geometry Workspace (S-01) reference screen proving every baseline UX and
Tool Hygiene requirement. GitHub Actions CI builds, tests, clippies, and fmt-checks on every
push/PR.

**Rework (2026-11-12):** an independent `/peak-workflow:wrapup-epic` review failed this epic —
14 TORs had passed self-assessment on a test that only mirrored the expected shape (duplicated
logic, a stand-in dialog, constants compared against themselves) instead of exercising the real
rendering/CLI/IPC path. This session fixed the real behavior for all 14 and rewired each test to
drive the production function directly. See Key Decisions below for what changed.

## Deferrals

Count: 2

| TOR ID | Unmet | Why | Decision | Successor epic | By | Date |
|--------|-------|-----|----------|-----------------|-----|------|
| TOR-01-wCJb3Tc | Given names `run-script sweep.toml --headless`, which does not exist in this epic | Scoping slip at requirements capture — Tool Hygiene stdout/stderr example should have used `--version`/`--help`; the headless run-script command is Epic YptOlU9's | Defer | YptOlU9 | BennyGodwinM | 2026-11-12 |
| TOR-01-3Vko3rn | Given names `run-script missing.toml --headless`, which does not exist in this epic | Same as above | Defer | YptOlU9 | BennyGodwinM | 2026-11-12 |

## Key Files

- `Cargo.toml`, `crates/app/Cargo.toml`, `crates/wsl2-bridge/Cargo.toml`, `crates/stub-backend/Cargo.toml` — workspace and crate manifests
- `.gitignore`, `.github/workflows/ci.yml` — hygiene and CI
- `crates/app/src/main.rs`, `lib.rs`, `cli.rs`, `logging.rs`, `gui.rs`, `theme.rs`, `single_instance.rs`, `test_support.rs` — application core
- `crates/app/src/screens/geometry_workspace.rs` — reference screen state/logic
- `crates/app/src/widgets/error_banner.rs` — named-problem-and-next-action error widget
- `crates/wsl2-bridge/src/lib.rs`, `crates/stub-backend/src/lib.rs` — shared `Backend` trait and its stub implementation
- `crates/app/tests/cli.rs`, `crates/app/tests/geometry_workspace.rs` — integration tests
- `CLAUDE.md`, `docs/architecture.md`, `docs/design-notes.md` — TBD values resolved, decisions recorded
- `docs/implementation-plan/phase-2-first-solve/epic-YptOlU9-run-control.md`, `docs/implementation-plan/status/epic-YptOlU9.md` — received the two deferred anchors

## Spec Deviations

None — every implemented TOR matches its Given/When/Then as written. (The two deferred TORs are
not deviations; they are unmet-as-written and recorded above.)

## Key Decisions

- GPU viewport: `wgpu` (Vulkan/DX12). UI toolkit: `egui` + `eframe`, `egui_dock` for docking,
  `muda` for the native Windows menu bar, `rfd` for native file dialogs. CI: GitHub Actions.
  All three resolve the `TBD` lines `/peak-workflow:setup` left in `CLAUDE.md`.
- Theme tokens (`crates/app/src/theme.rs`) use a graphite/instrument-blue palette tuned so both
  the line/boundary color and the accent clear WCAG's 3:1 non-text contrast minimum against
  each theme's background — the originally sketched colors from the Design pass needed
  darkening/lightening to actually pass (see the code comments there).
- The native menu's Undo/Redo roles are OS-predefined items; the actual Ctrl+Z-performs-undo
  behavior (TOR-01-i2wX5oD) is wired through `egui`'s own key handling with a minimal in-memory
  demo undo stack, not through the real `crates/change-history` crate (Epic notBBDU builds that).
- Environment note for future sessions: this machine needed the Windows 11 SDK installed
  (`Microsoft.VisualStudio.Component.Windows11SDK.22621`) before anything could link — done
  during this epic, with the user's approval, via an elevated VS Installer modify.
- Design skills used: `frontend-design:frontend-design` (visual-design guidance for the app
  shell, theme tokens, and reference screen — no shadcn/component library, per the UX Baseline's
  "no web rendering layer" declaration).
- **Rework (2026-11-12):** logging now disables ANSI and formats each line level-first
  (`logging.rs::LevelFirstFormat`) instead of a timestamp-first, colorized line. The New
  Project and Recover dialogs moved their rendering into `GeometryWorkspace::render_*` methods
  shared by `gui.rs` and the tests, with real `egui` focus-management (`request_focus`,
  stable `egui::Id`s) replacing a stand-in test window. `theme.rs::egui_visuals` now actually
  applies `line`/`accent` to the real widget strokes it previously only computed contrast for;
  `DARK.line` was further lightened so `contrast_ratio(line, fill)` — `fill`, not `paper`, is
  what panels actually render against — clears 3:1. The workflow bar uses
  `horizontal_wrapped` so nothing clips at the 1024px minimum width. The window title and the
  Geometry Workspace's single `ui.heading` both now read "Geometry Workspace" literally (the
  brand mark in the workflow bar was downgraded from `ui.heading` to a plain label so it is not
  a second page heading). Window position/size/maximized state is now tracked live from
  `egui`'s `ViewportInfo` each frame and actually persisted by `save()`, with a
  `clamp_to_visible_display` function restoring an off-screen position onto the primary
  monitor. `single_instance.rs` gained a loopback-TCP signaling mechanism: a second launch
  connects to the first instance's listener and exits before ever creating a window; the first
  instance's listener thread calls `ViewportCommand::Focus`/`Minimized(false)` on receipt.

## TOR Coverage (self-assessment)

| TOR ID | Verdict | Test | Impl |
|---|---|---|---|
| TOR-01-uC0G9EH | PASS | gui.rs::tests::test_about_dialog_shows_version | gui.rs (about_dialog_version_text, About window) |
| TOR-01-SXtfmvw | PASS | tests/cli.rs::test_version_flag | cli.rs (parse) |
| TOR-01-L7NStxy | PASS | tests/cli.rs::test_startup_log_line | logging.rs (init) |
| TOR-01-p7EFKC0 | PASS | tests/cli.rs::test_log_levels | logging.rs (LevelFirstFormat, init) |
| TOR-01-WdZJz4m | PASS | tests/cli.rs::test_invalid_flag_exit_code | cli.rs (parse) |
| TOR-01-wCJb3Tc | FAIL (deferred) | — | — |
| TOR-01-zunCHHB | PASS | widgets/error_banner.rs::tests::test_named_error_and_next_action | widgets/error_banner.rs, gui.rs (Simulate WSL2 error) |
| TOR-01-3Vko3rn | FAIL (deferred) | — | — |
| TOR-01-5d8QhcF | PASS | screens/geometry_workspace.rs::tests::test_four_states, tests/geometry_workspace.rs::{test_four_states, test_empty_state_shows_text_and_button} | screens/geometry_workspace.rs (render_empty_state) |
| TOR-01-21o2j3S | PASS | tests/geometry_workspace.rs::test_keyboard_focus_and_dialog_trap | screens/geometry_workspace.rs (render_new_project_dialog), gui.rs |
| TOR-01-KWk35x0 | PASS | screens/geometry_workspace.rs::tests::test_form_validation_and_focus, tests/geometry_workspace.rs::test_form_validation_moves_focus_to_invalid_field | screens/geometry_workspace.rs (submit_new_project, render_new_project_dialog) |
| TOR-01-lC7e5HY | PASS | screens/geometry_workspace.rs::tests::test_destructive_confirm_escape_cancels | screens/geometry_workspace.rs (render_recover_dialog) |
| TOR-01-1Dpr8YH | PASS | screens/geometry_workspace.rs::tests::test_progress_indicator_and_cancel, tests/geometry_workspace.rs::test_loading_state_shows_progress_and_cancel_from_real_elapsed | screens/geometry_workspace.rs (render_loading_state), gui.rs |
| TOR-01-4yTl4vG | PASS | screens/geometry_workspace.rs::tests::test_minimum_window_size_enforced, tests/geometry_workspace.rs::{test_minimum_window_size_enforced, test_no_clipping_at_minimum_size} | gui.rs (NativeOptions min_inner_size, horizontal_wrapped workflow bar) |
| TOR-01-BFxMmJO | PASS | theme.rs::tests::{test_contrast_ratios, test_rendered_visuals_carry_contrast} | theme.rs (egui_visuals applying line/accent to real strokes) |
| TOR-01-xluKxx4 | PASS | gui.rs::tests::{test_animations_disabled_when_os_prefers_reduced_motion, test_animation_unaffected_when_reduced_motion_is_off} | gui.rs (apply_reduced_motion, update) |
| TOR-01-x9cOO3y | PASS | gui.rs::tests::{test_window_title_and_heading, test_exactly_one_heading_on_geometry_workspace} | gui.rs (page_heading_for_tab, window_title_for_tab) |
| TOR-01-pjmjYL8 | PASS | gui.rs::tests::test_standard_menus_and_roles | gui.rs (build_native_menu) |
| TOR-01-i2wX5oD | PASS | gui.rs::tests::{test_menu_items_display_accelerators, test_accelerator_performs_undo} | gui.rs (build_native_menu, do_undo) |
| TOR-01-vMMxqON | PASS | gui.rs::tests::test_restores_size_position_clamped | gui.rs (window_pos/window_size/maximized tracking, save, clamp_to_visible_display) |
| TOR-01-mT5p854 | PASS | single_instance.rs::tests::{test_second_acquire_is_not_first, test_second_instance_signal_focuses_first, test_should_show_window}, gui.rs::tests::test_second_launch_focuses_first_invariant_documented | single_instance.rs (signal_focus, spawn_focus_listener, should_show_window), gui.rs (run) |
| TOR-01-3pa5mhK | PASS | gui.rs::tests::test_import_opens_native_filtered_dialog | gui.rs (geometry_import_filter, rfd::FileDialog) |

## Verification Results (self-assessment)

**Rework (2026-11-12):**

- **Build:** PASS — `cargo build --release` (and `cargo build --workspace`)
- **Lint:** PASS — `cargo clippy --workspace --all-targets -- -D warnings`
- **Format:** PASS — `cargo fmt --all -- --check`
- **Tests:** PASS — `cargo test --workspace` (39/39 passed across all crates)
- **Run the tool:** PASS — `./target/release/orion.exe --version` → `orion v0.1.0`, exit 0
- **TOR-ID traceability grep (`crates/`):** PASS — every one of the 22 anchors found
- **stub/todo/placeholder marker scan:** PASS — every hit is an intentional reference to the
  designed `stub-backend` crate or the already-recorded deferral, none unrecorded
- **Walking-skeleton TBD scan of CLAUDE.md:** PASS — no `TBD`/`unconfirmed`/`Not decided yet` lines remain
- **`tor-lifecycle sweep`:** PASS — no retargeted/retired IDs in this epic, exits 0
