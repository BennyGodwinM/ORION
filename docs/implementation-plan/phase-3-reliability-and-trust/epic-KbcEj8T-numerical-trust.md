# Epic KbcEj8T: Numerical Trust (Mesh Convergence / GCI)

**Phase:** 3 — Reliability & Trust
**Status:** Complete — 2026-11-18
**Dependencies:** Epic notBBDU (Change History & Rollback — shares the History & Trust screen shell), Epic REIorbV (Mesh Generation — needs to generate refined meshes), Epic YptOlU9 (Run Control — needs to queue and run the study's cases)
**Planned by:** BennyGodwinM
**Planned:** 2026-11-12
**Plan branch:** docs/stokesfoam-discovery

> **Design:** UI epic — `/peak-workflow:start-epic` runs a Design pass for the convergence-study and credibility-record regions added to the existing History & Trust screen (S-06, shell built by Epic notBBDU).

---

## Description

This epic implements the plan's principle that no result is used without an error estimate: a
mesh-convergence/GCI study against a chosen refinement ratio, a Pass/Fail verdict with an
asymptotic-range check, and an explicit credibility record (mesh convergence, iterative
convergence, code-verification basis, validation basis) that names any missing item rather than
omitting it. It implements ConOps Scenario 4 ("Trusting the Result").

## Requirements Anchors

| TOR ID | Feature File |
|--------|--------------|
| TOR-07-NFsnsuB | `docs/requirements/07-numerical-trust.feature.md` |
| TOR-07-m4G4lEn | `docs/requirements/07-numerical-trust.feature.md` |
| TOR-07-oj6yD5f | `docs/requirements/07-numerical-trust.feature.md` |
| TOR-07-96GojK7 | `docs/requirements/07-numerical-trust.feature.md` |
| TOR-07-6iiNBJ9 | `docs/requirements/07-numerical-trust.feature.md` |
| TOR-07-vX3k9qZ | `docs/requirements/07-numerical-trust.feature.md` |

## Key Components

### Core (Rust)
- `crates/numerical-trust/` — refinement-ratio mesh generation (via `crates/meshing/`), Richardson extrapolation / GCI computation, asymptotic-range check, credibility-record model

### Frontend
- Adds the "New Convergence Study…" form, study-results display, and Credibility Record card to the existing History & Trust (S-06) screen; "Attach to Report" wiring into Post-Processing's (S-05) Report Preview
