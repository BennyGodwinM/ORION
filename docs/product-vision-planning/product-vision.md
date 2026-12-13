# ORION — Product Vision & Brief

**Document Version:** 1.1
**Date:** 2026-11-17
**Status:** Draft

---

## 1. Product Name

**ORION** — *"OpenFOAM, without the dictionary files."*

## 2. Problem Statement

CFD engineers who want to use OpenFOAM today face a steep, failure-prone path: hand-editing
plain-text dictionaries (`blockMeshDict`, `controlDict`, `fvSchemes`, boundary condition files)
with no validation until the solver fails minutes or hours into a run. Meshing with
`snappyHexMesh` requires tuning dozens of parameters with no visual feedback on what a setting
will produce. There is no undo, no change history, no autosave — a crash or a bad edit can cost
hours of setup work with no way to recover it. Results are visualized only by exporting to
ParaView as a separate step, and nothing in the stock toolchain tells an engineer whether a
result is numerically trustworthy (mesh-converged, run long enough, free of a mass-balance
error) versus merely "the solver didn't crash."

Current pain points:
- Dictionary syntax errors are discovered only when the solver starts, not when they're written.
- No visual mesh-quality or boundary-layer feedback before a multi-hour meshing run.
- No autosave/undo — a crash or bad edit destroys unsaved setup work.
- No single place to see live residuals, forces, and field plots while a solver runs.
- No built-in way to know if a result is mesh-converged, iteratively converged, or physically
  trustworthy — engineers must build this tooling themselves or skip it.
- Studies (parameter sweeps, mesh convergence studies) require hand-written scripts around raw
  OpenFOAM.

## 3. Target Users

| User group | Primary need |
| --- | --- |
| CFD engineer (aerospace/mechanical) | Go from CAD geometry to a validated, documented CFD result without hand-editing OpenFOAM files |
| CFD team lead / reviewer | Trust a result's numerical credibility (GCI, convergence, mass balance) before it's used in a design decision |
| Student / new OpenFOAM user | Learn CFD workflow through a guided, discoverable interface instead of OpenFOAM's command-line tutorials |
| Simulation automation engineer | Drive studies, HPC clusters, and CI pipelines through scripting without the GUI |

## 4. Vision Statement

ORION gives CFD engineers a Windows-native path from CAD geometry to a numerically
trustworthy OpenFOAM result — with no manual dictionary editing, no lost work, and an explicit,
visible answer to "can I trust this number?" at every step.

## 5. Goals & Success Criteria (MVP)

"MVP" is the 190 P0 requirements in `docs/traceability-table.md`.

| Goal | Success criteria |
| --- | --- |
| Zero manual file edits from geometry to result | A motorBike-style case runs import → mesh → solve → plot with no manual dictionary edit; residuals and force coefficients match a manual OpenFOAM run within solver tolerance (VER-01) |
| No lost work, ever | 1,000 simulated power cuts / random stops during editing, meshing, and solving lose no more than 60s of edits or one write interval of solve progress (REL-01–REL-15, VER-04) |
| Fast enough to feel native | Cold start < 2s; UI frame time < 50ms during import/mesh/solve; GPU viewport holds 30 FPS at 5M triangles (ARC-02–ARC-04, BAS-07/08) |
| Mesh quality gated before solving | A bad mesh is caught and named (failed check + cell list) before the solver runs, with an explicit, logged override path (MSH-31–MSH-36) |
| One solver family done right at MVP | Steady incompressible RANS (simpleFoam) runs end-to-end with live residual/force monitoring and basic post-processing |
| Runs offline | The full import→mesh→solve→plot workflow completes with the network off; no telemetry (INT-22, INT-23, VER-22) |
| Signed, installable, recoverable | Clean Windows 10/11 install passes; installer and executables are signed; a corrupted project file is detected on open (REL-10, VER-07, VER-16) |

## 6. MVP Scope Summary

- **Project Management:** create/save/open projects; autosave; crash recovery; undo/redo; change
  history with rollback+replay; run queue and history; project locking.
- **Geometry:** STL import/repair/watertight-check; surface wrap for a dirty or multi-part STL
  that repair cannot close; patch naming and selection (click, feature-angle); domain and
  refinement-shape definition.
- **Meshing:** blockMesh and snappyHexMesh wrappers, with snappyHexMesh run in parallel on the
  project's core count; mesh-quality check gate with override; mesh-size estimate.
- **Case Setup:** steady incompressible RANS (simpleFoam) wizard — boundary conditions,
  turbulence, schemes/solvers — with validation before save.
- **Run Control:** run/stop/restart; parallel decomposition; queueing; failure diagnosis with
  named cause.
- **Live Monitoring:** live residuals, force coefficients, picking/query, context menus.
- **Post-Processing (minimal):** field reader on a run the app didn't start; basic cut planes and
  derived quantities.
- **Numerical Trust (minimal):** mesh convergence / GCI tooling — "no result without an error
  estimate" is a stated plan principle (`docs/implementation-plan.md` §1.1.5).

**Cross-cutting Concerns:** themes/layout/docking, command registry, help/tooltips, offline
operation, Windows code signing and installer.

## 7. Out of Scope for MVP

- Transient/compressible/hypersonic/LES/DES/multiphase/heat-transfer solver families beyond the
  single RANS family above.
- Advanced meshing: rotating zones (MRF/AMI), adaptive refinement, 2D/wedge meshes.
- Parametric studies, uncertainty/sensitivity analysis, measured-data comparison.
- Full visualization suite (animation, report generation, comparison tools).
- Internal-flow/subsonic/rotor validation library, SU2 integration, optimizer/surrogate modeling.
- Hypersonic, moving-body/coupling, acoustics/icing/particle/combustion physics.
- Scripting/plugin ecosystem beyond the basic headless-run capability, HPC/cluster execution,
  GPU-accelerated solving.
- Full accessibility/localization pass, example-case library, release-update mechanism beyond
  basic signed installs.

## 8. Key Business Scenarios

1. **First solve.** A CFD engineer imports an STL of an aircraft component, defines a domain,
   meshes it, sets up a steady RANS case, runs it, and watches residuals converge live — with
   zero manual file edits.
2. **Recovering from a crash.** The engineer's machine loses power mid-edit. On relaunch,
   ORION recovers the project with no more than 60 seconds of lost work.
3. **Mesh quality gate.** A snappyHexMesh run produces a skewed mesh. ORION blocks the
   solve, names the failed checks and the specific bad cells, and lets the engineer either fix
   the geometry/refinement or explicitly override, with the override logged to the change
   history.
4. **Trusting the result.** Before reporting a result to a design review, the engineer runs a
   3-mesh convergence study and gets a GCI-based pass/fail verdict with a credibility record, not
   just a plot.
5. **Undoing a mistake.** The engineer realizes a boundary condition change 10 edits ago was
   wrong. They roll back to before that change, see the case rebuilt exactly as it would have
   been without it, and replay forward.
6. **Headless overnight run.** A simulation automation engineer scripts a batch of cases to run
   overnight with no GUI, then inspects the results the next morning via the same project files.

## 9. Design Direction

- Native Rust UI with a docking panel layout (model tree, 3D viewport, properties, bottom
  log/monitor panel) — no browser chrome, no web rendering layer (per CLAUDE.md's UX Baseline:
  the specific toolkit is chosen in Phase 1, not shadcn/Tailwind).
- Dark/light/follow-system theme switch under 1s, driven by a token system (not hand-coded
  colors per widget).
- One icon set, one stroke width, throughout — no mixed icon styles.
- Information density favors a power user over a consumer app: dense tables, keyboard shortcuts
  for every common action, command palette for discoverability.
- A persistent workflow bar shows where the user is in the import→mesh→setup→run→monitor→
  post-process pipeline and what's blocking the next step (e.g. "mesh check failed").
- Plots and 3D field views use colorblind-safe palettes by default; contrast meets WCAG AA even
  in a dense technical UI.

## 10. Data Strategy

All data is local: project files on disk, OpenFOAM case directories on disk, solver processes
under WSL2. There is no cloud account, no server, and no background sync — this matches the
"runs offline" MVP goal and the no-telemetry requirement (INT-22/23). The only "live" data flow
is tailing the solver's own log and time-directory writes while it runs locally. Post-MVP, an
HPC/cluster mode (RUN-14/15) would add a second data path (copy-to-cluster, stream-back) but
stays opt-in and explicit, never a default.

## 11. Backlog / Future Vision

- Additional solver families: transient incompressible, compressible/transonic/hypersonic,
  LES/DES, heat transfer with radiation models (P1, fvDOM, view factor), multiphase.
- Advanced meshing: rotating zones (MRF/AMI), adaptive mesh refinement, 2D/wedge meshes,
  multiple mesh-type backends (tetrahedral, polyhedral, Gmsh import), general overset meshes,
  mesh morphing for shape variants without remeshing, and multi-region conformal meshing for
  conjugate heat transfer.
- Full parametric-study engine: factorial sweeps, warm starts, uncertainty/sensitivity analysis,
  measured-data comparison against a validation library.
- Full visualization suite: animation export, comparison tools, automated report generation,
  and scene and plot templates applied automatically to every run in a study.
- User-defined field functions (expressions) usable in boundary conditions and
  post-processing, and table- or file-driven boundary conditions (time series, spatial
  profiles).
- Rotor/propeller/turbine/fan validation library; internal-flow (pipe/bend/venturi) library.
- Scripting and plugin ecosystem: recorded-session replay, third-party solver templates.
- CAD-native import (STEP) with parametric dimension editing; multi-format mesh interop (CGNS,
  Gmsh).
- HPC/cluster execution and container-based deployment; GPU-accelerated solving.
- Third-party tool integration: SU2 cross-check, optimizer/surrogate modeling, adjoint shape
  sensitivity and optimization (OpenFOAM's adjoint solver).
- Accessibility pass (screen reader, keyboard-only, high-contrast), full example-case library,
  in-app update mechanism.
