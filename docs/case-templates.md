# Case templates (PRJ-02)

`orion new-case <case> --template <name>` writes a complete case (mesh dictionary, every field,
`system` and `constant`) into a new or empty folder. `orion new-case --list` prints the names. A
folder that already holds another case is refused and left as it was; the same template may be
written again into its own folder.

| Template | Case | Run it with |
| --- | --- | --- |
| `external-aero` | NACA 0012 (open trailing edge, 0.25 % of chord thick), 1 m chord, 4 degrees in 50 m/s air (Reynolds number 3.3 million), 10,800-cell 2D O-grid (five blocks, the fifth behind the flat trailing edge, so the mesh passes the quality gate: non-orthogonality 61 degrees), `simpleFoam` with `kOmegaSST`, `forceCoeffs` on the airfoil | `blockMesh`, `checkMesh`, `simpleFoam` |
| `internal-flow` | Smooth water pipe, 0.05 m by 5 m, 1 m/s (the pipe template, `docs/pipe-flow.md`) | `blockMesh`, `simpleFoam` |
| `icing-prep` | 0.1 m cylinder in 50 m/s air at -10 C, 4,320-cell 2D O-grid, `simpleFoam` with `kOmegaSST`, plus `droplets.json` | `blockMesh`, `checkMesh`, `simpleFoam`, then the droplet steps below |

The pipe's wedge mesh has a collapsed axis face that `checkMesh` always reports, so the pipe runs
without that check.

## Icing preparation

The cylinder's flow has no steady solution: at a Reynolds number of about 420,000 it sheds
vortices, so `simpleFoam` does not settle. It stops at its 3000 iterations and ORION marks the run
Finished (not converged); the lift swings between about -1.7 and +1.9 from iteration to iteration.
The droplets are tracked through that last flow field, held fixed (a frozen-flow approximation).

Solve the flow, copy the solved folder, and in the copy run
`orion droplet-case . --conditions droplets.json` and `uncoupledKinematicParcelFoam`. The command
sees that the copy's `controlDict` still belongs to `simpleFoam` and makes it a transient tracking
run from the flow's last time (end time and step from `droplets.json`), changes the steady time
schemes to Euler, and gives the last time the `T` field the solver reads. Nothing is edited by
hand. `droplets.json` is a 20 micrometre, 0.5 g/m3 Appendix C continuous-maximum cloud released
0.35 m upstream; it is a starting condition, not a certified one (`docs/droplet-tracking.md`).

## What was checked

On OpenFOAM v2406 (`cargo test -p app --test real_case_templates -- --ignored`), each template
meshes and runs to the end with no edit:

* external aerodynamics: lift coefficient 0.39 and drag coefficient 0.016 at 200 iterations. The
  thin-airfoil value is 0.44; the lower lift and the high drag come from wall functions on a
  first cell with y+ near 150, so treat the numbers as a working starting point, not a validated
  polar. Refine the mesh and use `orion compare-study` before relying on them;
* internal flow: friction factor 0.0202 against 0.0209 from the Moody chart (3 percent);
* icing preparation: the flow solves and the droplet case tracks 100 parcels, 43 of which stick
  on the cylinder (efficiency 0.43). The published 0.27 (arXiv:2301.01046, Stokes number 0.65)
  is for inviscid flow and Stokes drag, while this droplet's Reynolds number is near 80, so this
  is a plausibility check only.

The templates are written for OpenFOAM v2406 (`simpleFoam`); OpenFOAM 11 was not run.

## From the GUI

In the New Project dialog, the "Start from" list offers an empty project or one of the three templates. A project started from a template gets the template written into its own case folder (`<name>.case`), by the same function `orion new-case` calls, and a note under the project buttons lists the commands to run. The case is written in metres whatever the project's length unit is.
