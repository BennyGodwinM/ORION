---
title: "Recipes: Index"
---

# Recipes: Index

`PART IV · RECIPES AND WORKED EXAMPLES`

Part IV has two kinds of chapter. The **recipes** ([Short Recipes](31-short-recipes.md)) are short: one task, one page at most, in four parts, Goal, Steps, Check and Why it works. The **worked examples** (Examples 1 to 6, listed below) are long: a complete study from problem statement to credibility record, with every hand calculation shown.

::: note
**How to read the tags.** `AVAILABLE` means the feature exists in the application as built. Where a task is done from the command line rather than a screen, the Screen column says so. `VERIFIED` marks a number from a repository verification document or test, `ARITHMETIC` a number computed in the text with the steps shown, and `ILLUSTRATIVE` a value chosen for the example. Units are SI, with US customary in parentheses for key quantities.
:::

## Recipes

| # | Task | Screen | Status |
|---|---|---|---|
| 1 | Import an STL or STEP file, set its unit, scale and move it | Geometry | `AVAILABLE` |
| 2 | Close open edges | Geometry | `AVAILABLE` |
| 3 | Name a patch (face list, 2D box select, 3D pick modes) | Geometry | `AVAILABLE` |
| 4 | Set the domain from chord multiples | Geometry | `AVAILABLE` |
| 5 | Add a refinement box, sphere or cylinder | Geometry, Mesh | `AVAILABLE` |
| 6 | Add distance shells around a surface | Mesh | `AVAILABLE` |
| 7 | Add boundary layers | Mesh | `AVAILABLE` |
| 8 | Change the base cell size and read the cell estimate | Mesh | `AVAILABLE` |
| 9 | Plan the first layer from a target y-plus | Mesh | `AVAILABLE` |
| 10 | Read the mesh-quality table | Mesh | `AVAILABLE` |
| 11 | Fix a skewness failure | Mesh | `AVAILABLE` (suggested fix covers non-orthogonality only) |
| 12 | Override the quality gate with a justification | Mesh | `AVAILABLE` |
| 13 | Choose a solver family and set the inlet from a Reynolds or Mach number | Case Setup | `AVAILABLE` |
| 14 | Set the turbulence at the inlet | Case Setup | `AVAILABLE` |
| 15 | Set an angle of attack and sideslip | Case Setup | `AVAILABLE` |
| 16 | Add force and moment monitors | Case Setup, Run & Monitor | `AVAILABLE` |
| 17 | Run on N cores | Run & Monitor | `AVAILABLE` |
| 18 | Stop a run gracefully and resume | Run & Monitor | `AVAILABLE` |
| 19 | Export a case and run it from a WSL terminal | File menu, command line | `AVAILABLE` |
| 20 | Run a headless sweep | command line | `AVAILABLE` |
| 21 | Sweep over angle of attack and export a polar | Case Setup, command line | `AVAILABLE` |
| 21a | Compare two runs or branch a case | Post-Processing, command line | `AVAILABLE` |
| 21b | Average a transient run and find its dominant frequency | Run & Monitor, command line | `AVAILABLE` |
| 22 | Suppress a change | History & Trust | `AVAILABLE` |
| 23 | Roll back to change #N and undo | History & Trust | `AVAILABLE` |
| 24 | Attach the credibility record to a report | History & Trust, Post-Processing | `AVAILABLE` |
| 25 | Recover after a crash | startup | `AVAILABLE` |

: Recipe index {#tbl:rec-index}

*Source: features checked against the screens' source and the command-line definitions in `crates/app/src/cli.rs`.*

## Worked examples

| Example | What it shows |
|---|---|
| [Example 1: Backward-facing step](32-example-backward-facing-step.md) | Headless run of a tutorial case, convergence judgement, a three-mesh GCI by hand, credibility record |
| [Example 2: NACA 0012 wing](33-example-airfoil-2d-naca0012.md) | Domain in chords, y-plus planning, force coefficients, a lift polar from the Study panel or an angle-of-attack sweep |
| [Example 3: Finite circular cylinder](34-example-bluff-body-3d.md) | Bluff body, steady RANS limits, the transient solver family, averaging and a spectrum |
| [Example 4: Motorbike-style external flow](35-example-motorbike-style-external.md) | snappyHexMesh with zones and layers, the recorded motorBike meshing run, parallel meshing and solving |
| [Example 5: Design iteration with history](36-example-design-iteration-with-history.md) | Suppression, dependency dialogs, rollback, out-of-date mesh |
| [Example 6: Reproducible study run headless](37-example-reproducible-study-headless.md) | Sweep file, exit codes, wrapper script, reproducibility |

: Worked examples {#tbl:rec-examples}

## Downloadable examples and video tutorials

Ready-made example projects you can open and run, and video tutorials that follow them step by step, are listed in [Downloadable examples and video tutorials](38-downloads-and-videos.md). Use them alongside the examples above.

## What no recipe can do

Some tasks readers expect are not in the graphical application as built. The recipes say so and give the nearest route rather than describing a feature that does not exist. The gaps these chapters rely on:

- no ground plane or moving-ground option for vehicle cases; the road has to be part of the geometry;
- geometry import is STL or STEP only (STEP is read by the `orion-step` helper program); there is no OBJ import;
- `orion branch-case`, `orion compare`, `orion compare-study`, `orion average` and `orion spectrum` are command-line commands with no button of their own (Post-Processing has "Compare with another run");
- the solver families are the five of Case Setup (steady and transient incompressible RANS, steady and transient compressible RANS, transient incompressible laminar); other OpenFOAM solvers need a hand-edited case;
- a sweep file varies `end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`, `alpha_deg`, `beta_deg` and `inlet_speed`; schemes and turbulence models are compared with `orion compare-study`;
- the project's case folder is `<project name>.case` next to the project file; export it with **File > Export Case…** to run it elsewhere.
