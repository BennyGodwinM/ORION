# Epic mVeMcNZ: Walking Skeleton

**Phase:** 1 — Foundation
**Status:** Complete — 2026-11-12
**Dependencies:** —
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the app shell, workflow bar, and the Geometry Workspace reference screen. Note: this project has no web-rendered UI (CLAUDE.md UX Baseline — no shadcn/Tailwind), so the Design pass applies only general visual-design judgment (`frontend-design`), not any component library.

---

## Description

This epic stands the application up end to end with no domain logic: the Rust/C++ workspace,
the WSL2 bridge and its stub-backend twin, a native GPU viewport, the app shell (workflow bar,
theme, docking layout), and the Geometry Workspace (S-01) as the one reference screen that proves
every baseline UX and tool-hygiene requirement. It resolves every `TBD — set by the
walking-skeleton epic` line in `CLAUDE.md` (the GPU graphics API and the native UI toolkit),
confirming any value that requires a real decision with the user rather than picking silently.
`docs/architecture.md` is updated to record the chosen UI toolkit, the theme-token file, and the
screen-composition pattern once this epic completes, so every later UI epic composes from it
instead of inventing its own layout.

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-01-uC0G9EH | `docs/requirements/01-geometry.feature.md` |
| TOR-01-SXtfmvw | `docs/requirements/01-geometry.feature.md` |
| TOR-01-L7NStxy | `docs/requirements/01-geometry.feature.md` |
| TOR-01-p7EFKC0 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-WdZJz4m | `docs/requirements/01-geometry.feature.md` |
| TOR-01-wCJb3Tc | `docs/requirements/01-geometry.feature.md` |
| TOR-01-zunCHHB | `docs/requirements/01-geometry.feature.md` |
| TOR-01-3Vko3rn | `docs/requirements/01-geometry.feature.md` |
| TOR-01-5d8QhcF | `docs/requirements/01-geometry.feature.md` |
| TOR-01-21o2j3S | `docs/requirements/01-geometry.feature.md` |
| TOR-01-KWk35x0 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-lC7e5HY | `docs/requirements/01-geometry.feature.md` |
| TOR-01-1Dpr8YH | `docs/requirements/01-geometry.feature.md` |
| TOR-01-4yTl4vG | `docs/requirements/01-geometry.feature.md` |
| TOR-01-BFxMmJO | `docs/requirements/01-geometry.feature.md` |
| TOR-01-xluKxx4 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-x9cOO3y | `docs/requirements/01-geometry.feature.md` |
| TOR-01-pjmjYL8 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-i2wX5oD | `docs/requirements/01-geometry.feature.md` |
| TOR-01-vMMxqON | `docs/requirements/01-geometry.feature.md` |
| TOR-01-mT5p854 | `docs/requirements/01-geometry.feature.md` |
| TOR-01-3pa5mhK | `docs/requirements/01-geometry.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-01 Geometry Workspace | `docs/product-vision-planning/ux/wireframes/S-01-geometry-workspace.html` | loading / empty / error / populated |
| S-APP Application menu | — | populated |
| S-WIN Window | — | populated |

## Key Components

### Core (Rust)
- `crates/app/` — application shell, workflow-bar navigation, theme/dark-mode wiring, docking layout persistence
- `crates/wsl2-bridge/` — starts/streams OpenFOAM processes under WSL2; implements the shared backend interface
- `crates/stub-backend/` — fake OpenFOAM implementing the same interface, writing known logs/time directories at known speeds, for fast tests
- `crates/app/src/logging.rs` — `tracing`-based logger, startup version-stamp line, declared level names
- `crates/app/src/cli.rs` — `--version`, `--help`, exit-code and stdout/stderr discipline for the headless/CLI entry point
- Test-only fault/latency injection switch (env var, ignored in release builds) and a test-only data-reset mechanism for a fresh project state per test

### C++ interop
- `cpp/geometry-interop/` — narrow FFI boundary wrapping OpenCASCADE and VTK, linked into the Rust build

### UI (native, toolkit TBD — resolved by this epic)
- Design-system/theme-token file (path and toolkit recorded in `docs/architecture.md` on completion)
- `app/screens/geometry_workspace.rs` (or equivalent) — the Geometry Workspace (S-01) reference screen: app shell, workflow bar with all 6 destinations, GPU viewport rendering a test mesh at 5M triangles / 30 FPS, Help > About dialog, native file dialog wiring
- Application menu (File/Edit/View/Window/Help with standard roles and accelerators), window-state persistence, single-instance focus-and-restore

### CI / Build
- CI pipeline: unit test runner, golden-file runner, build server (per `docs/implementation-plan.md` §2.1, referenced for historical context — not itself a TOR source)
