# Case templates (PRJ-02)

`orion new-case <case> --template <name>` writes a complete case (mesh dictionary, every field,
`system` and `constant`) into a new or empty folder. `orion new-case --list` prints the names. A
folder that already holds another case is refused and left as it was; the same template may be
written again into its own folder.

| Template | Case | Run it with |
| --- | --- | --- |
| `external-aero` | NACA 0012 (open trailing edge, 0.25 % of chord thick), 1 m chord, 4 degrees in 50 m/s air (Reynolds number 3.3 million), 10,800-cell 2D O-grid (five blocks, the fifth behind the flat trailing edge, so the mesh passes the quality gate: non-orthogonality 61 degrees), `simpleFoam` with `kOmegaSST`, `forceCoeffs` on the airfoil | `blockMesh`, `checkMesh`, `simpleFoam` |
| `internal-flow` | Smooth water pipe, 0.05 m by 5 m, 1 m/s (the pipe template, `docs/pipe-flow.md`) | `blockMesh`, `simpleFoam` |
| `icing-prep` | 0.1 m cylinder in 50 m/s air at -10 C, 3,600-cell 2D half O-grid with a symmetry plane, `simpleFoam` with `kOmegaSST`, plus `droplets.json` | `blockMesh`, `checkMesh`, `simpleFoam`, then the droplet steps below |

The pipe's wedge mesh has a collapsed axis face that `checkMesh` always reports, so the pipe runs
without that check.

## Icing preparation

The mesh is the upper half of the cylinder (y >= 0) with a `symmetryPlane` patch on y = 0. On the
full circle the flow has no steady solution: at a Reynolds number of about 420,000 it sheds
vortices, `simpleFoam` never settles, and the answer at the last iteration changed with the number
of cores (90.4 m/s on one, 84.4 m/s on three). The symmetry plane holds the wake symmetric, so the
steady solver converges (about 300 iterations) and gives the same answer on one or three cores
(largest velocity 72.71 m/s both, drag coefficient 0.803 both).

What the simplification leaves out: the unsteady, alternating vortex street and the time-varying
lift it drives, and any asymmetry (angle of attack, a growing ice shape that is not symmetric). The
result is a steady, time-averaged-like field, not the flow at an instant; the largest velocity and
the wake are those of the symmetric solution, which is not the mean of the shedding flow. Droplet
impingement on a cylinder in a uniform stream is symmetric, so the droplets are released over the
upper half of the stream only (50 parcels over y = 0 to r). The lift of the half body is not a
lift of the cylinder; read only the drag. The droplets are tracked through the converged flow,
held fixed (a frozen-flow approximation).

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
* icing preparation: the flow converges and the droplet case tracks 50 parcels over the upper half
  of the stream, 21 of which stick on the cylinder (efficiency 0.42; 0.43 on the earlier full
  circle). The published 0.27 (arXiv:2301.01046, Stokes number 0.65)
  is for inviscid flow and Stokes drag, while this droplet's Reynolds number is near 80, so this
  is a plausibility check only.

The templates are written for OpenFOAM v2406 (`simpleFoam`); OpenFOAM 11 was not run.

## From the GUI

In the New Project dialog, the "Start from" list offers an empty project or one of the three templates. A project started from a template gets the template written into its own case folder (`<name>.case`), by the same function `orion new-case` calls, and a note under the project buttons lists the commands to run. The case is written in metres whatever the project's length unit is.
