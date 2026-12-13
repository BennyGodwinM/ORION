# ORION vs Simcenter STAR-CCM+ — Feature Comparison

**Date:** 2026-11-17
**Status:** Input to requirements (`/peak-workflow:capture-requirements`) and to the next
`/peak-workflow:discover` brownfield pass
**Compared against:** the TOR baseline (`docs/requirements/*.feature.md`), the full specification
(`docs/requirements-specification.md`, 364 requirements), and the product vision.

STAR-CCM+ is a commercial multiphysics CFD suite with its own solvers. ORION is a native GUI
that drives OpenFOAM. So a STAR-CCM+ feature is a gap for ORION only when OpenFOAM (v2406 or
11) or another open-source tool already provides the capability and ORION does not expose it.

## 1. Capability Map

| STAR-CCM+ capability | ORION coverage | Where |
| --- | --- | --- |
| CAD import (STEP, IGES, Parasolid, native) | STEP/IGES planned; no proprietary kernels (by design, INT-01) | GEO-02, GEO-03 |
| 3D-CAD parametric modeler | Basic edit tools only (P2); parametric CAD via open kernel | GEO-15, INT-08 |
| Surface repair | Watertight check and repair | TOR-01-aTvQGp0, TOR-01-Qok6h54, GEO-06/07 |
| **Surface wrapper** (shrink-wrap dirty assemblies) | **Missing** | — (Group B) |
| **Leak detection** before volume meshing | **Missing → added** | TOR-02-LHT4CV6 |
| Trimmed (hex) mesher | snappyHexMesh | TOR-02-yyvFKQN, MSH-03 |
| Polyhedral mesher | polyDualMesh conversion | MSH-01, MSH-04 |
| Prism layer mesher | Layer settings in spec; **no TOR** → coverage report and y+ calculator added | MSH-13/14, TOR-02-Ioz8qju, TOR-02-5cX7LFj |
| Thin mesher, directed (swept) mesher, extruder | Not planned (no OpenFOAM equivalent at parity) | — |
| **Parallel meshing** | **Missing** (only the solve is decomposed) | — (Group B) |
| **Multi-region / conformal CHT meshing** | CHT physics planned; region meshing unspecified | ADV-29, MSH-24 — (Group B) |
| Adaptive mesh refinement | dynamicRefineFvMesh | MSH-15/16 |
| **Overset meshes** (general) | Only store separation (P2) | ADV-26 — (Group B) |
| **Mesh morphing** | **Missing** | — (Group B) |
| Mesh quality report and remediation | Quality gate with override | TOR-02-O3QQncJ … TOR-02-U0wFzhR |
| Physics continua / model selection | Session wizard, Help Me Choose | PHY-01 … PHY-13 |
| RANS / LES / DES / transition | Planned | PHY-03 … PHY-05, ADV-14 |
| Compressible, coupled vs segregated | Planned | PHY-08, ADV-12 |
| VOF multiphase | interFoam | PHY-10, MSH-23 |
| Eulerian multiphase | Not explicit (multiphaseEulerFoam exists) | Noted, not proposed |
| Lagrangian particles | Planned | ADV-33 |
| DEM | Not planned (no mature OpenFOAM equivalent) | — |
| Conjugate heat transfer | Planned | ADV-29 |
| **Radiation** (S2S, DO, P1) | **Missing** (only a radiative-equilibrium wall) | ADV-05 — (Group B) |
| Combustion | Planned (P2) | ADV-34 |
| Aeroacoustics | Planned (P2) | ADV-31 |
| 6-DOF body motion (DFBI) | Planned | ADV-25 |
| FSI co-simulation | Planned via preCICE | ADV-27, ADV-28 |
| Rotating machinery (MRF, sliding mesh) | Planned | MSH-26 … MSH-30 |
| Harmonic balance, mixing plane | Not planned | — |
| **Field functions** (user expressions) | **Missing** (fixed derived-quantity list only) | PST-06 — (Group B) |
| **Tables / file-driven BCs** (time series, profiles) | **Missing** (only fully developed mapped inlet) | ADV-39 — (Group B) |
| Reports and monitors (forces, mass flow, averages) | Spec has them; **live force plot had no TOR** → added | MON-05, TOR-04-PAzJ5Rl |
| **Stopping criteria on monitors** (asymptotic) | Spec has per-value criterion; **TOR covered residuals only** → added | MON-08, TOR-04-vLvHbD1 |
| Force breakdown (pressure / viscous, per part) | Spec has per-patch totals; **no TOR** → added | PST-08, NUM-16, TOR-05-2qbyXRx |
| Derived parts and scenes (planes, isosurfaces, probes) | Planned | PST-03, PST-05, MON-13 … MON-19 |
| Derived quantities (y+, vorticity, Q, wall shear) | Spec P0; **no TOR** → added | PST-06, TOR-05-qfryvEN |
| **Scene / plot templates applied across a study** | **Missing** (study table and plots only) | PST-15, PHY-32 — (Group B) |
| Solution history, in-situ extraction | Planned | INT-17 |
| Animation | Planned (P2) | PST-12 |
| Design Manager (sweeps, DOE) | Study matrix, warm start | PHY-24 … PHY-34 |
| Optimization (HEEDS) | Interface to open-source optimizers (P2) | INT-12 |
| **Adjoint solver** (shape sensitivity) | **Missing** (adjointOptimisationFoam exists in v2406) | — (Group B) |
| Java macros, record and replay | Scripting, recorded-session replay | INT-02, INT-04 |
| Batch mode, client-server, HPC | Headless mode, SSH/Slurm, job templates | INT-03, RUN-14, INT-15 |
| Parallel solve | Spec P0; **no TOR** → added | RUN-05, TOR-04-RGQuJRC |
| Simulation templates / Simulation Assistant | Case templates, tutorials, Help Me Choose | PRJ-02, UIX-08, PHY-11 |
| Power-on-demand licensing, VR, cloud SaaS | Not applicable (offline, no licence server, no telemetry by design) | INT-22, INT-23 |

## 2. Group A — Added to the TOR Baseline (this branch)

These were already inside the MVP vision or ConOps but had no TOR. The comparison surfaced them.

| Gap | TOR | Vision / ConOps source |
| --- | --- | --- |
| Live force-coefficient plot | TOR-04-PAzJ5Rl | Vision §5 goal 1, §6 Live Monitoring; ConOps §3 |
| Convergence on a monitored quantity's asymptote | TOR-04-vLvHbD1 | ConOps S1 step 10; Vision §5 goal "one solver family done right" |
| Material-point / leak check before meshing | TOR-02-LHT4CV6 | Vision §2 pain point (feedback before a multi-hour mesh); ConOps S1 steps 5–6 |
| y+ first-layer calculator | TOR-02-Ioz8qju | Vision §2 pain point (boundary-layer feedback) |
| Boundary-layer coverage report | TOR-02-5cX7LFj | Vision §2 pain point (boundary-layer feedback) |
| Parallel decomposition | TOR-04-RGQuJRC | Vision §6 Run Control; ConOps §7 |
| Derived quantities | TOR-05-qfryvEN | Vision §6 Post-Processing; ConOps §7 |
| Per-patch force breakdown | TOR-05-2qbyXRx | Vision §5 goal 1 (force coefficients) |

## 3. Group B — Needs a Vision / ConOps Update First

**Decided 2026-11-17 (discovery changelog `discovery-changelog-2026-11-18-073256.md`):** B1 and
B10 were promoted into MVP scope (ConOps Scenario 1, steps 3 and 6). The other eight went to the
product vision backlog (§11) with no TORs yet.

These have no source in the product vision, the ConOps, or the specification. A TOR for them now
would have nothing to trace to. Run `/peak-workflow:discover` (brownfield) to decide which belong
in the vision backlog (§11), and then `/peak-workflow:capture-requirements` to derive their TORs
from the changelog that pass writes.

| # | Capability | Open-source basis | Suggested priority |
| --- | --- | --- | --- |
| B1 | Surface wrapper for dirty or multi-part CAD assemblies | OpenFOAM `surfaceFeatureExtract` with snappy pre-wrap, or a CGAL-based wrapper | P1 |
| B2 | User-defined field functions (expressions) usable in boundary conditions and post-processing | OpenFOAM v2406 `exprField`, `#calc`, coded function objects | P1 |
| B3 | Table- and file-driven boundary conditions (time series, spatial profiles from CSV) | `uniformFixedValue` with `tableFile`, `timeVaryingMappedFixedValue` | P1 |
| B4 | Mesh morphing for shape variants without remeshing | `displacementLaplacian`, `moveMesh` | P2 |
| B5 | General overset meshes | `overPimpleDyMFoam` (v2406) | P2 |
| B6 | Adjoint shape sensitivity and optimization | `adjointOptimisationFoam` (v2406) | P2 |
| B7 | Radiation models (P1, fvDOM, view factor) | OpenFOAM radiation library | P1 |
| B8 | Multi-region / conformal meshing for conjugate heat transfer | `splitMeshRegions`, snappy multi-region | P1 |
| B9 | Scene and plot templates applied automatically to every run in a study, with image export | VTK rendering in the app | P1 |
| B10 | Parallel meshing | `snappyHexMesh -parallel` with `decomposePar` | P1 |

## 4. Not Proposed

Thin, directed and extruder meshers, harmonic balance, mixing plane, DEM, electrochemistry, VR,
licence servers and cloud SaaS. Each one either has no mature open-source equivalent or conflicts
with the offline, no-telemetry, open-source-only principles (INT-01, INT-22, INT-23).
