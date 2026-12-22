---
title: "Limitations and roadmap"
---

# Limitations and roadmap {#sec:limits}

This chapter states what ORION 0.1.0 does not do. Status comes from the project's requirements traceability table: most requirements pass, some are being worked on, and some are not started. Nothing here is promised for a date.

## Known limitations

| Area | Limitation |
|---|---|
| Geometry | STL and STEP/STP only. IGES, OBJ and PLY are not read. No measure tool and no parametric editing. The flow direction at zero angle of attack is +X; other directions are set with the angles of attack and sideslip. |
| Patches | A patch cannot be renamed or deleted once it exists. |
| Solvers | Case Setup writes steady and transient incompressible RANS, steady and transient compressible RANS, and transient incompressible laminar cases. kEpsilon, kOmegaSST and SpalartAllmaras are the turbulence models. |
| Parallel runs | One machine. No cluster, SSH or Slurm submission, no containers, no GPU solvers. |
| History | Mesh runs and gate overrides cannot be suppressed (they are decisions). Project edits recorded before snapshots existed cannot be suppressed or rolled back to. **Undo rollback** is lost after the next edit. |
| Undo | One in-memory stack. Refused while a job runs, if the mesh on disk is from another run, and after outside edits. |
| Post-Processing | Results can come from runs ORION did not start. Exports are VTK, CSV, PNG and PDF or text reports; there is no CGNS export and no live link to ParaView (Chapter 29). |
| Delivery | The installer and the program are not code-signed, so Windows SmartScreen may warn on first run (Chapter 2). There is no update mechanism: you install a newer setup file yourself. |
| Accessibility | Screen-reader support has not been tested. Contrast and reduced-motion behaviour are covered by automated tests on the colour values, not audited on a running window across every screen. |
| Network | None is used. This is by design. |

: Known limitations in 0.1.0. {#tbl:limits}

## Still open

These items are in the requirements but are not built, or are only partly built. Do not rely on them.

**Physics**

- Large-eddy simulation and detached-eddy simulation setups.
- Multiphase, heat-transfer and combustion setups, and a warning when you change solver family on a configured case.
- Real-gas hypersonic models, wall heat flux, shock detection and shock fitting, and carbuncle warnings.
- Transition modelling, stall and time-accurate studies, moving-ground cases.
- Rotor, actuator-disk and wind-turbine tools, six-degree-of-freedom motion, store separation, fluid-structure coupling and acoustics.

**Geometry and meshing**

- IGES, OBJ and PLY import, measure tools, parametric editing and a CAD link.
- Case import from an existing OpenFOAM folder.
- Interactive performance for surfaces of ten million triangles is being worked on.

**Running**

- Decomposition preview, cluster and GPU runs, in-situ extraction and compressed storage.
- Recording GUI actions into a script and a plugin interface. Headless scripts and batch commands exist (Chapter 26).

**Projects**

- Notes, tags and search across projects, and comments and bookmarks on history.
- Comparing two project states side by side is partly built.

**Numerical trust**

- Uncertainty propagation, a validation-case library, a symmetry check and an integrated-quantity momentum balance in the GUI. Some of these exist as batch commands (`time-step-study`, `flow-balance`, `scalar-balance`).

**Delivery and documentation**

- Code signing and a signed update package.
- Runs on clean machines and the full audit of tooltips, contrast and 200 % scaling are in progress.
- Hover previews, example packs and a tutorial per solver family. A technical-writer review of this guide is in progress.
- Floating panels across several monitors.

## Roadmap

The implementation plan has phases 0 to 9. The open items above belong to the later phases. Dates are not committed. The state of every requirement is in the project's `docs/traceability-table.md`.
