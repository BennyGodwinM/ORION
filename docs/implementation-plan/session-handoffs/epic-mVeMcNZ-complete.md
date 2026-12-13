# Epic mVeMcNZ: Walking Skeleton — Complete

**Completed:** 2026-11-12
**Verified by:** Independent review via `/peak-workflow:wrapup-epic mVeMcNZ` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 2 (undisclosed: 0, waived: 2, fixed at wrapup: 0, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-01-wCJb3Tc | `run-script --headless` writes no run results to stdout; prints "not yet implemented" and exits 1 | yes | defer — Epic YptOlU9 (Run Control) | FAIL — confirmed unmet (verified live: `run-script` exits 1, no stdout output) | BennyGodwinM / 2026-11-12 / headless run-script execution lands in → epic YptOlU9 |
| TOR-01-3Vko3rn | error text reads "sweep file 'missing.toml' was not read" instead of "sweep file not found" / "Check the path and try again." | yes | defer — Epic YptOlU9 (Run Control) | FAIL — confirmed unmet (verified live) | BennyGodwinM / 2026-11-12 / run-script error message lands in → epic YptOlU9 |

## What Was Built

The Rust workspace (`crates/app`, `crates/wsl2-bridge`, `crates/stub-backend`), a working
`orion` binary with `--version`/`--help`/exit codes and a `run-script --headless` CLI entry
point, a native-Windows GUI (`egui`/`eframe`/`wgpu`, `egui_dock` docking layout, `muda` native
menu bar, `rfd` native file dialogs), a theme-token system with WCAG-passing contrast in both
themes, and the Geometry Workspace (S-01) reference screen proving every baseline UX and Tool
Hygiene requirement.

## Key Files

| File | Purpose |
|------|---------|
| `crates/app/src/cli.rs` | `--version`/`--help`, exit codes, `run-script` CLI wiring |
| `crates/app/src/logging.rs` | startup version-stamp log line, level-first plain-text formatting |
| `crates/app/src/gui.rs` | app shell, workflow bar, native menu, window state, single instance |
| `crates/app/src/screens/geometry_workspace.rs` | Geometry Workspace (S-01) reference screen |
| `crates/app/src/widgets/error_banner.rs` | named-problem-and-next-action error widget |
| `crates/app/src/theme.rs` | theme tokens, WCAG contrast |
| `crates/app/src/single_instance.rs` | single-instance focus-and-restore via loopback TCP |
| `crates/wsl2-bridge/`, `crates/stub-backend/` | shared `Backend` trait and stub implementation |

## Key Decisions

- GPU viewport: `wgpu` (Vulkan/DX12). UI toolkit: `egui` + `eframe`, `egui_dock`, `muda`, `rfd`.
  CI: GitHub Actions. These resolve the `TBD` lines left in `CLAUDE.md`.
- The native menu's Undo/Redo roles are OS-predefined items; the Ctrl+Z-performs-undo mechanism
  is wired through `egui`'s key handling with a minimal in-memory demo undo stack, not the real
  `crates/change-history` crate (a later epic builds that).

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-01-uC0G9EH | Display name/version in About dialog | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:564 |
| TOR-01-SXtfmvw | Report name/version via --version, exit 0 | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/cli.rs:7 |
| TOR-01-L7NStxy | Emit startup log line with name/version | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/cli.rs:32 |
| TOR-01-p7EFKC0 | Emit DEBUG/INFO/WARN/ERROR as plain text to stderr | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/cli.rs:45 |
| TOR-01-WdZJz4m | Exit code 2 on invalid invocation | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/cli.rs:18 |
| TOR-01-wCJb3Tc | Parseable stdout, diagnostics to stderr | `docs/requirements/01-geometry.feature.md` | WAIVED | — |
| TOR-01-zunCHHB | On-screen error names problem + next action | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/widgets/error_banner.rs:49 |
| TOR-01-3Vko3rn | CLI error names problem + next action | `docs/requirements/01-geometry.feature.md` | WAIVED | — |
| TOR-01-5d8QhcF | Explicit loading/empty/error/populated states | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/geometry_workspace.rs:17 |
| TOR-01-21o2j3S | Keyboard-only operation, no trap, focus return | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/geometry_workspace.rs:43 |
| TOR-01-KWk35x0 | Labeled fields, inline error, focus on failure | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/geometry_workspace.rs:115 |
| TOR-01-lC7e5HY | Confirm before irreversible action, safe default | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/screens/geometry_workspace.rs:317 |
| TOR-01-1Dpr8YH | Progress indicator ≤1s, cancel ≥10s | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/geometry_workspace.rs:149 |
| TOR-01-4yTl4vG | Usable at 1024x768 minimum, refuses smaller | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/tests/geometry_workspace.rs:192 |
| TOR-01-BFxMmJO | Contrast ≥4.5:1 body, ≥3:1 boundaries/focus | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/theme.rs:130 |
| TOR-01-xluKxx4 | Disable animation under reduce-motion | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:747 |
| TOR-01-x9cOO3y | Unique title, one H1, current nav marked | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:577 |
| TOR-01-pjmjYL8 | Standard menus with standard roles | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:655 |
| TOR-01-i2wX5oD | Standard accelerators displayed and working | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:691 |
| TOR-01-vMMxqON | Restore window size/pos/maximized, clamped | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:620 |
| TOR-01-mT5p854 | Focus/restore running window on relaunch | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:771 |
| TOR-01-3pa5mhK | Native file dialog with type filters | `docs/requirements/01-geometry.feature.md` | PASS | crates/app/src/gui.rs:781 |

## Requirement Changes

None.

## Verification Summary

### Counts
- TOR Requirements: 20/22 PASS, 0 FAIL, 0 CANNOT VERIFY (2 waived, 0 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (N/A: Access-control [no accounts in this project], Removal gate [not a removal epic])
- Tests: 39 passed, 0 skipped, 0 failed

### Highlights
- ✅ TOR-01-SXtfmvw, L7NStxy, p7EFKC0, WdZJz4m — CLI version/logging/exit-code behavior verified live against the release binary (`crates/app/tests/cli.rs`), not just unit-tested.
- ✅ TOR-01-21o2j3S, KWk35x0, lC7e5HY — keyboard focus, form validation, and destructive-confirm tests drive the real `render_*` functions `gui.rs` calls, not stand-ins (`crates/app/tests/geometry_workspace.rs`).
- ✅ TOR-01-BFxMmJO — contrast is checked against `egui_visuals`' actually-applied strokes/fill, not just the raw token values (`theme.rs::test_rendered_visuals_carry_contrast`).
- ✅ TOR-01-mT5p854 — single-instance focus-and-restore proven end-to-end via a real loopback-TCP signal, not a documented invariant alone.
- ⚠️ TOR-01-wCJb3Tc, TOR-01-3Vko3rn — waived: `run-script --headless`'s stdout/stderr discipline and error-message text are unmet as written; both were disclosed up front and their successor (Epic YptOlU9) already lists them in its own Requirements Anchors and sidecar.

### Conclusion
20 of 22 TOR requirements are independently verified PASS with tests that exercise the real rendering/CLI code paths (confirmed by reading the implementation, not just the test), and all quality gates (build, clippy, fmt, 39/39 tests, UX Baseline, deferred-value scan) pass. The two remaining TORs name a `run-script --headless` execution that is genuinely out of this epic's scope and were disclosed and pre-wired to their successor epic rather than hidden.

### Manual verification performed: No

## Known Issues / Follow-ups

- Ctrl+Z-performs-undo is wired through a minimal in-memory demo undo stack, not the real `crates/change-history` crate (a later epic owns that integration).
- Two multi-owner warnings (non-blocking) from `tor-lifecycle check`: TOR-01-3Vko3rn and TOR-01-wCJb3Tc are listed by both this epic and Epic YptOlU9 during the deferral transition — expected until this epic's sidecar is closed out below.
