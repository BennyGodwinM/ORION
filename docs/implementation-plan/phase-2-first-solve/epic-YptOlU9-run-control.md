# Epic YptOlU9: Run Control & Monitoring

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-18
**Dependencies:** Epic OD4mavv (Case Setup Wizard — needs a validated, written case)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the Run & Monitoring screen (S-04): the live residual plot and the Run History table.

---

## Description

This epic starts and controls the solver process, shows live residuals, and introduces headless
(scripted) runs for unattended automation — the "no screen" half of ConOps Scenario 6. Interactive
and headless runs share one Run History so a headless overnight run is as inspectable as one
watched interactively.

**Deferred from Epic mVeMcNZ:** TOR-01-wCJb3Tc and TOR-01-3Vko3rn (Tool Hygiene stdout/stderr
discipline) name the `run-script --headless` invocation in their Given, which this epic builds —
the walking skeleton could not satisfy them as written. Prove the stdout/stderr split
(parseable results only on stdout, diagnostics/progress on stderr) and the named-error-with-next-
action format on this epic's own `run-script --headless` implementation.

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-04-alxx3vv | `docs/requirements/04-run-control.feature.md` |
| TOR-04-J9U9MFT | `docs/requirements/04-run-control.feature.md` |
| TOR-04-TOXhzlQ | `docs/requirements/04-run-control.feature.md` |
| TOR-04-g5MAzhl | `docs/requirements/04-run-control.feature.md` |
| TOR-04-62vW5Nx | `docs/requirements/04-run-control.feature.md` |
| TOR-04-5XAwmFI | `docs/requirements/04-run-control.feature.md` |
| TOR-04-QSCqMYm | `docs/requirements/04-run-control.feature.md` |
| TOR-04-UKZ58Gn | `docs/requirements/04-run-control.feature.md` |
| TOR-04-S1KOUGW | `docs/requirements/04-run-control.feature.md` |
| TOR-01-wCJb3Tc | `docs/requirements/01-geometry.feature.md` |
| TOR-01-3Vko3rn | `docs/requirements/01-geometry.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-04 Run & Monitoring | `docs/product-vision-planning/ux/wireframes/S-04-run-monitoring.html` | loading / empty / error / populated |

## Key Components

### Core (Rust)
- `crates/run-control/` — run/stop lifecycle over the WSL2 bridge, residual-log tailing, Run History store (interactive + headless entries)
- `crates/app/src/cli.rs` — `run-script <file> --headless`: validates the sweep script, generates case variants, enforces the concurrency limit, aggregates failures without stopping other cases, sets the process exit code per TOR-04-S1KOUGW

### Frontend
- `app/screens/run_monitoring.rs` (or equivalent) — Run & Monitoring (S-04): live residual plot, Stop control, Run History table (interactive and headless rows alike)
