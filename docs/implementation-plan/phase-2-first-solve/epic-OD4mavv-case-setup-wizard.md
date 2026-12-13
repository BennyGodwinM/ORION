# Epic OD4mavv: Case Setup Wizard

**Phase:** 2 — First Solve
**Status:** Complete — 2026-11-18
**Dependencies:** Epic REIorbV (Mesh Generation & Quality Gate — needs a mesh that has passed the quality gate)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the Case Setup Wizard screen (S-03): the multi-step wizard flow and inline field validation.

---

## Description

This epic replaces hand-edited OpenFOAM dictionaries with a validated wizard for the MVP's single
solver family (steady incompressible RANS / simpleFoam): boundary conditions, turbulence, and
scheme defaults. It is the step in ConOps Scenario 1 where "zero manual file edits" is proven —
the wizard must write a complete, valid case with no dictionary requiring a hand edit.

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-03-gpGbgWg | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-tJKl1WO | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-IKDRVS2 | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-sQ3UyPe | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-2PuprqL | `docs/requirements/03-case-setup.feature.md` |
| TOR-03-uvQrkP0 | `docs/requirements/03-case-setup.feature.md` |

## Screens

| Screen | Wireframe | States this epic delivers |
|--------|-----------|---------------------------|
| S-03 Case Setup Wizard | `docs/product-vision-planning/ux/wireframes/S-03-case-setup-wizard.html` | empty / error / populated |

## Key Components

### Core (Rust)
- `crates/case-writer/` — the case-dictionary writer: generates controlDict, fvSchemes, fvSolution, and boundary-condition files from wizard state; validates completeness before writing

### Frontend
- `app/screens/case_setup_wizard.rs` (or equivalent) — Case Setup Wizard (S-03): solver-family selector, multi-step form, per-field inline validation with focus management, "Solve" gating
