# Epic QS1WSmb: Results Depth — Derived Fields & Force Breakdown

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-18
**Dependencies:** Epic jNF7Dy7 (Post-Processing — the field reader and Post-Processing screen this extends)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-17
**Plan branch:** docs/star-ccm-gap-analysis

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass with the design skills installed at that time for the derived-field entries in the field selector and the Force Breakdown table on Post-Processing (S-05).

---

## Description

The vision's minimal post-processing scope names "derived quantities", and its first goal is
force coefficients that match a manual OpenFOAM run. No requirement covered either until the
STAR-CCM+ comparison (`docs/product-vision-planning/star-ccm-plus-comparison.md`).

This epic adds two things to Post-Processing:
- total pressure, vorticity, Q-criterion, wall shear stress, and y-plus as fields the user can display
- a per-patch force and moment table split into pressure and viscous parts, like STAR-CCM+'s force reports

It is a separate epic from jNF7Dy7, whose scope stays fixed to its five original anchors. This
one extends the screen jNF7Dy7 builds.

## Requirements Anchors

> The TOR requirement IDs listed below are the acceptance criteria and verification baseline for
> this epic. Each ID maps to a Gherkin scenario in the referenced feature file, which is the only
> place its title and text live.
> `/peak-workflow:start-epic` reads each TOR's Given/When/Then to drive implementation and tests.
> `/peak-workflow:wrapup-epic` independently verifies each TOR's Given/When/Then is satisfied.

| TOR ID | Feature File |
|--------|--------------|
| TOR-05-qfryvEN | `docs/requirements/05-post-processing.feature.md` |
| TOR-05-2qbyXRx | `docs/requirements/05-post-processing.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-05 Post-Processing | `docs/product-vision-planning/ux/wireframes/S-05-post-processing.html` | extends — derived fields in the field selector, Force Breakdown table |

## Key Components

### Core (Rust)
- `crates/post-processing/` (created by jNF7Dy7) — derived-field computation on the cell data: total pressure (kinematic p + ½|U|²), vorticity (∇×U), Q-criterion, wall shear stress, y-plus. Also a forces-output reader for per-patch pressure and viscous force and moment totals about the project moment centre.
- `crates/case-writer/` — a forces function object per wall patch, so the breakdown has a source
- A 10-cell reference case with an analytic velocity and pressure field, as a test fixture for the ±0.1 percent check

### Frontend
- `crates/app/src/screens/` Post-Processing (S-05) — field-selector entries for the five derived fields, and the Force Breakdown table (per patch plus Total; pressure, viscous, and total components). Composes from the existing shell and theme tokens.
