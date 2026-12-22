---
title: "Reference: settings and fields"
---

# Reference: settings and fields {#sec:reference}

Units are SI; US customary values follow for key quantities.

## Application settings

The settings of **Settings > All settings** (@sec:settings-all). Names are exactly as shown there.

| Name | Unit | Default | Range | Effect |
|---|---|---|---|---|
| Theme | | Follow system | Dark, Light, Follow system | Window colours. |
| Default unit for new projects | | mm | mm, cm, m, in, ft | Length unit of new projects. |
| Autosave interval (seconds) | s | 60 | 1 to 60 | Period of recovery copies. |
| Play a sound with run notifications | | off | on, off | Sound when a run ends. |
| Compact toolbar | | off | on, off | Workflow bar shows icons only. |
| Stop if the run diverges | | on | on, off | Stops a run whose residuals pass the residual limit. |
| Residual limit | | 10 | above 0 | Residual above which a run counts as diverged. |
| Warn above Courant number | | 1 | above 0 | Courant number that raises a warning. |
| Wall-time limit (minutes) | min | none | above 0, or none | Stops a run that takes longer. |
| Memory cap (GB) | GB | none | above 0, or none | Stops a run that uses more. |
| Results storage limit (GB) | GB | none | above 0, or none | Warns when results grow past it. |
| Stop on monitored quantity | | off | on, off | Stops when the monitored quantity has converged. |
| Monitored quantity | | Cd | Cl, Cd, Cm | Quantity watched for convergence. |
| Convergence tolerance (%) | % | 0.1 | above 0 | Allowed spread over the window. |
| Convergence window (iterations) | iterations | 100 | 1 to 1,000,000 | Length of the window. |
| Residual plot shows | | Initial | Initial, Final | Which residual the plot draws. |
| Probe field | | p | p, U | Field a new probe records. |
| Colour map | | Viridis | Viridis, Rainbow, Cool to warm, Grey, Heat | Default map of contours. |
| Colour range | | Latest | Latest, Automatic | How the colour range is set. |
| Contour levels | | 10 | 1 to 50 | Number of contour levels. |
| OpenFOAM installation | | none | `<distribution>:<version>` | Used for mesh, run, study (Settings > OpenFOAM). |

: Application settings. {#tbl:ref-app}

## Geometry and domain

| Name | Unit | Default | Range | Effect |
|---|---|---|---|---|
| Upstream | chords | 10 | greater than 0 | Domain from bbox min in X; y and z margins. |
| Downstream | chords | 20 | greater than 0 | Domain beyond bbox max in X. |
| Refinement box margin | chords | 0.5 | fixed | Box around the body. |
| Refinement box wake | chords | 1.5 | fixed | Box length downstream. |
| Material point | model unit | 0, 0, 0 | inside the fluid, inside the domain | Seed of the fluid region. |

: Geometry fields. {#tbl:ref-geom}

## Mesh

| Name | Unit | Default | Range | Effect |
|---|---|---|---|---|
| Base cell size | mm | largest extent / 2 | up to 5000 cells per axis | Background mesh. |
| Min and Max surface level | | derived (cell about smallest extent / 10) | 0 to 10 | Surface refinement. |
| Geometry box level | | 2 | 0 to 10 | Refinement box level. |
| Core count | | none | 1 or more | Parallel ranks; 1 meshes serially. |
| Layers | | | 1 to 50 | Boundary layers. |
| Expansion ratio | | | 1 to 3 | Layer growth. |
| Refinement shells | | | up to 5 | Distance shells. |
| Global cells | | | up to 50,000,000 | Refused above. |

: Mesh fields. {#tbl:ref-mesh}

Quality limits written to `meshQualityControls`: non-orthogonality 70, internal skewness 4, boundary skewness 20, concavity 80, volume ratio 0.01.

## Case Setup

| Name | Unit | Default | Effect |
|---|---|---|---|
| Patch role | | unassigned | Boundary condition type. |
| Inlet velocity | m/s (1 m/s = 2.237 mph) | none, required | Inlet value. |
| Turbulence intensity | % | none, required | Inlet turbulence. |
| Kinematic viscosity | m2/s | 1.5e-5 | Fluid property. |
| Length scale | m | 0.07 × chord | Turbulence length scale. |
| Convection scheme | | `bounded Gauss upwind` | `fvSchemes`. |
| Gradient scheme | | `Gauss linear` | `fvSchemes`. |
| Laplacian scheme | | `Gauss linear corrected` | `fvSchemes`. |
| Residual control | | p 1e-4, U 1e-5, k and epsilon 1e-5 | `fvSolution`. |
| Relaxation | | p 0.3, equations 0.7 | `fvSolution`. |
| endTime | iterations | 1000 | `controlDict`. |
| deltaT | | 1 | `controlDict`. |
| writeInterval | iterations | 1 | `controlDict`. |

: Case Setup fields. {#tbl:ref-case}

## Run and convergence

| Name | Default | Effect |
|---|---|---|
| Residual criterion | Ux, Uy, Uz below 1e-4; p below 1e-3 | Converged at solver exit (final residual). |
| Monitored-quantity tolerance | user set | Stop when spread over the window / max(abs(mean), 1e-6) × 100 is below the tolerance. |
| Final write after stop rule | up to 120 s | `stopAt writeNow`. |
| Stop timeout | 30 s | Then the process is killed. |

: Run settings. {#tbl:ref-run}

## Convergence study

| Name | Default | Range |
|---|---|---|
| Refinement ratio | √2 | √2 or 2 |
| Output quantities | Cd | Cd, Cl, Cm |
| GCI tolerance | 3 % | above 0, at most 100 |
| Safety factor Fs | 1.25 | fixed |
| Asymptotic band | ±0.10 | fixed |

: Study settings. {#tbl:ref-study}
