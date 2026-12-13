# Epic cWg5k62: Geometry, Mesh & Run Depth

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-18
**Dependencies:** Epic 5SBgt9C (Geometry Import & Preparation — the Repair flow and watertight check that surface wrap follows), Epic REIorbV (Mesh Generation & Quality Gate — the Mesh Workspace and mesher runner this extends), Epic YptOlU9 (Run Control & Monitoring — the run lifecycle and live plot this extends)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-17
**Plan branch:** docs/star-ccm-gap-analysis

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the "Wrap Surface" panel on the Geometry Workspace (S-01), for the y-plus calculator and the Layer Coverage rows on the Mesh Workspace (S-02), and for the force-coefficient plot, the monitored-quantity convergence criterion, and the core-count setting on Run & Monitoring (S-04).

---

## Description

A comparison against STAR-CCM+ (`docs/product-vision-planning/star-ccm-plus-comparison.md`)
found that ConOps Scenario 1 promises things no requirement covered, and two more capabilities
were promoted into MVP scope (discovery changelog 2026-11-18-073256). The vision promises
boundary-layer feedback before a long mesh run, live force monitoring, and parallel decomposition.
This epic delivers them on three screens that already exist.

On the Geometry Workspace it adds a "Wrap Surface" fallback for a dirty or multi-part STL that
Repair cannot close (STAR-CCM+'s surface wrapper). It validates the wrap resolution and reports
the wrapped surface's largest deviation.

On the Mesh Workspace it adds four things:
- a check that refuses to mesh when the material point is in the wrong region (STAR-CCM+'s leak check)
- a y-plus first-layer calculator
- a per-patch layer coverage report
- snappyHexMesh run in parallel on the same core count as the solve, reconstructed before the quality check

On Run & Monitoring it adds three things:
- a live Cl/Cd/Cm plot
- convergence on a monitored quantity's asymptote, which stops with a final write
- a parallel run with automatic decompose and reconstruct

Each part extends an existing slice end to end: OpenFOAM dictionary output, log parsing, and screen.

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-01-gjbVCHn | `docs/requirements/01-geometry.feature.md` |
| TOR-01-15Ha9W0 | `docs/requirements/01-geometry.feature.md` |
| TOR-02-LHT4CV6 | `docs/requirements/02-meshing.feature.md` |
| TOR-02-Ioz8qju | `docs/requirements/02-meshing.feature.md` |
| TOR-02-u3UOhXx | `docs/requirements/02-meshing.feature.md` |
| TOR-02-beIdTso | `docs/requirements/02-meshing.feature.md` |
| TOR-04-PAzJ5Rl | `docs/requirements/04-run-control.feature.md` |
| TOR-04-vLvHbD1 | `docs/requirements/04-run-control.feature.md` |
| TOR-04-RGQuJRC | `docs/requirements/04-run-control.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-01 Geometry Workspace | `docs/product-vision-planning/ux/wireframes/S-01-geometry-workspace.html` | extends — "Wrap Surface" panel (wrap resolution, deviation report, validation error) |
| S-02 Mesh Workspace | `docs/product-vision-planning/ux/wireframes/S-02-mesh-workspace.html` | extends — y-plus calculator, material-point blocking error, Layer Coverage rows, parallel meshing progress |
| S-04 Run & Monitoring | `docs/product-vision-planning/ux/wireframes/S-04-run-monitoring.html` | extends — force-coefficient plot, monitored-quantity convergence criterion, core-count setting |

## Key Components

### Core (Rust)
- `crates/geometry/src/` — surface wrap (a new `wrap.rs`): a watertight wrapped surface at a set resolution and its largest point-to-surface deviation from the original. It follows `repair.rs` and reuses `watertight.rs` for the 0-open-edge-loop check.
- `crates/geometry/src/domain.rs` — material-point inside-geometry and outside-domain tests, used before any mesher process starts
- `crates/meshing/src/` — y-plus first-layer calculator (Cf = 0.026 Re^(-1/7)), and a layer-addition log parser giving the per-patch coverage percentage
- `crates/case-writer/` — forceCoeffs function object in `controlDict`, and `decomposeParDict` (core count, shared by the parallel mesh and the parallel solve)
- `crates/meshing/src/runner.rs` — decomposePar → `snappyHexMesh -parallel` → reconstructParMesh before the quality check runs
- `crates/run-control/src/` — forceCoeffs output tailing, the asymptotic-convergence evaluator (spread over a window against tolerance), stop-with-final-write on criterion met, and the decomposePar → parallel solve → reconstructPar sequence with the physical-core default (cores − 1)
- `crates/stub-backend/` — stub output for forceCoeffs, layer-addition logs, and processor directories, so the TORs run without WSL2. Each TOR's real-solver form is checked on the WSL2 backend per `docs/implementation-plan.md` §7.1.

### Frontend
- `crates/app/src/screens/` Geometry Workspace (S-01) — "Wrap Surface" panel with a labelled wrap-resolution field, inline validation error, and the deviation report
- `crates/app/src/screens/` Mesh Workspace (S-02) — y-plus calculator panel, material-point error text, and Layer Coverage rows. Composes from the existing shell and theme tokens; no new component library and no new tokens.
- `crates/app/src/screens/` Run & Monitoring (S-04) — Cl/Cd/Cm plot beside the residual plot, convergence-criterion editor (quantity, tolerance, window), "Converged — <criterion>" marking, and the core-count field
