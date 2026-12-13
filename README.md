<p align="center"><img src="assets/brand/orion-wordmark-light.svg" alt="ORION" width="320"></p>

# ORION

**ORION** (OpenFOAM Research and Integrated Optimization Navigator) is a
Windows-native OpenFOAM GUI for aerospace design and research work, not limited
to any one flow regime: geometry import, meshing, case setup, run
control, live monitoring, post-processing, and numerical-trust tooling for
CFD workflows, built on a Rust/C++ core (`uom`, OpenCASCADE, VTK) with a
WSL2 bridge to OpenFOAM.

## Brand

The ORION logo and app icons live in [`assets/brand/`](assets/brand/README.md).

## Planning documents

- [`docs/requirements-specification.md`](docs/requirements-specification.md) — the full requirements specification
- [`docs/atomic-requirements-checklist.md`](docs/atomic-requirements-checklist.md) — atomic, testable requirement checklist
- [`docs/implementation-plan.md`](docs/implementation-plan.md) — phased build order, gates, and reference cases
- [`docs/traceability-table.md`](docs/traceability-table.md) — requirement ID → phase → test level → reference case

## Project board

Work is tracked on the [ORION project board](https://github.com/users/BennyGodwinM/projects/2),
organized by implementation phase (0 through 9, with 8a/8b) as milestones,
with one issue per requirement group/step from the implementation plan.

## Architecture

- `crates/` (Rust) — physics solvers, job orchestration, WSL2 bridge
- `cpp/` — narrow C++ interface over OpenCASCADE and VTK
- `app/` — GUI application (native window, GPU viewport)

See `docs/implementation-plan.md` §1 for build-order principles and
`docs/implementation-plan.md` §7.2 for the risk register.

## Documentation

- [Architecture](docs/architecture.md)
- [Design Notes](docs/design-notes.md)
- [Requirements](docs/requirements/) — TOR requirements baseline (built from the existing
  specification/traceability docs above)
- [Implementation Plan](docs/implementation-plan.md) — epic registry; run `/peak-workflow:status`
  for the dashboard once peak-workflow epics exist

## Development

See [CLAUDE.md](CLAUDE.md) for the project's development workflow conventions.

## Formerly StokesFOAM

ORION was called StokesFOAM until December 2026. It still opens projects saved under the
old name (`<name>.stokesfoam.json` is renamed to `<name>.orion.json` the first time it is
opened), reads the old settings folder `%APPDATA%\StokesFOAM`, recognizes case files that
StokesFOAM wrote, and accepts the old `STOKESFOAM_*` environment variables when the
`ORION_*` one is not set.
