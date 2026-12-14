# ORION interface contracts (managed file)

Managed from the `BennyGodwinM/interface-contracts` repository (source of truth for the schemas). This tool's own agent implements the items below and marks them done. Do not edit schemas here; propose changes in interface-contracts. Last updated 2026-12-14 by the Tool Contracts project. Refreshed nightly.

Status: `todo` / `doing` / `done` / `blocked (waiting on Benny)`. Priority P1 (next) to P3.

## Contracts ORION produces or consumes

| Contract | Version | Role for ORION | ORION state (develop 5b083bf, v0.1.0) |
|---|---|---|---|
| `orion-to-alder` | 0.1.0 (stable) | ORION exports forces, coefficients and (planned) sectional loads for ALDER | exporter built: `orion export-alder` (schema 0.1, with `sectional_loads`). Not verified end to end against ALDER's importer |
| `stokesfoam-to-alder` | 0.1.0 (deprecated alias) | old name, identical fields | not needed; use `orion-to-alder` |

Required top-level fields of `orion-to-alder`: `schema_version`, `producer` (`tool` = `ORION`, `tool_version`, `openfoam_flavour`, `openfoam_version`), `case` (`name`, `solver`, `result_time`), `frame`, `reference`, `provenance`. SI only. `sectional_loads` is optional and planned (ADV-27).

## Work items

| # | Pri | Status | Item | Reason |
|---|---|---|---|---|
| 1 | P1 | done | Add an exporter (e.g. `orion export-alder <case> -o export.toml`) producing a document that validates against `orion-to-alder` 0.1: coefficients and per-patch forces first, with `frame` and `reference` taken from the force-reference inputs (CofR, rhoInf, lRef, Aref, liftDir, dragDir, pitchAxis), converted to SI. Golden test validated against the vendored schema. | ALDER can already import it. Today no ORION result reaches ALDER. |
| 2 | P1 | done | Record the OpenFOAM flavour and version in the project and case metadata so `producer.openfoam_flavour` and `openfoam_version` can be filled. | Required fields. Done: flavour and version are read from the first solver log header (`alder_export.rs`). Not verified on a real OpenFOAM run by this project. |
| 3 | P2 | done | Sectional loads export (ADV-27): integrate surface pressure along the span per lifting surface; the integral must match the CFD force within 0.5 percent (ADV-27.1). Fill `sectional_loads` in the export. | ALDER needs spanwise distributions; it does not read raw OpenFOAM files. |
| 4 | P2 | todo | Add a schema/format version field to the project file `<name>.orion.json` (none found). | VER-18 migration; also needed to trace exports. |
| 5 | P2 | todo | Vendor the `orion-to-alder` schema and run interface-contracts `tools/check_vendored.py` in CI, pinning 0.1. | Detect drift. |
| 6 | P3 | blocked (waiting on Benny) | Axes and units of the exported geometry and loads (ORION x chord/downstream, y span, z up; ALDER x aft, y right, z up; geometry input has user-chosen units). The export carries an explicit `frame`; whether ORION or ALDER converts is undecided. | Conflicts C1, C2. |
| 7 | P3 | todo | Document the headless sweep file schema (`run-script --headless`). | Gap: undocumented, needed for AVIDES-driven batches. |
| 8 | P3 | todo | Accept AVIDES geometry beyond STL (STEP is planned, Phase 8a). | AVIDES can write STEP/STL via its OpenVSP hook. |

## Done

- Rename StokesFOAM to ORION in the app, CLI and project files (see CHANGELOG [Unreleased]).
- Exporter `orion export-alder` and sectional loads (ORN-C-008, ORN-C-009), seen in develop 5b083bf on 2026-12-14.
- `orion export-polar` writes `aero_cfd.toml` for AVIDES (ORN-C-005). No contract for it exists in interface-contracts yet (open conflict C15, waiting on Benny).

## Open for Benny

- C13 names in golden examples (new `ORION` names recommended), C14 `alder-contract` 0.6 vs published 0.1.1 (ALDER side), C15 polar contract. Do not act on these until Benny decides.
- Suggested next check: run `orion export-alder` on a real case and import it with `alder import orion`; neither tool's CI crosses that boundary.
