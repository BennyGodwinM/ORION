# Example 1: 2D NACA 0012 lift and drag polar

A complete, runnable ORION study. A two-dimensional NACA 0012 airfoil (chord 1 m, 30 m/s, Reynolds
number 2 million) is meshed with a structured O-grid, solved with steady RANS (`simpleFoam`,
k-omega SST with wall functions) at five angles of attack, and the five results are exported as a
drag polar for AVIDES. ORION turns the inflow and the force axes for each angle for you.

Everything here was run for real: OpenFOAM v2406, the `orion` binary built from this repository,
no stub backend. The numbers in `expected/` are what that run gave. Your numbers should match them
to about three digits on the same OpenFOAM version (the mesh and the case files are identical).

## What is in this folder

| File | What it is |
|---|---|
| `NACA 0012 polar.orion.json` | The ORION project file (units: metres). Open it with **File > Open Project**. |
| `naca0012-base/` | The base case: `0/`, `constant/` and `system/` written by ORION's Case Setup. It holds the 14,000-cell mesh in `constant/polyMesh` and the recipe that made it (`system/blockMeshDict`). The mesh is shipped on purpose: its worst non-orthogonality is 80.8, above the 70 that ORION's quality check allows, so ORION refuses to build it again. With the mesh in place the sweep uses it as it is. |
| `naca0012-setup.toml` | The Case Setup inputs as text. In the app: **Case Setup > Import setup (text)**. |
| `sweep.toml` | The headless sweep: five angles of attack, two cases at a time. |
| `run-example.ps1`, `run-example.sh` | One command each for Windows PowerShell and for a Linux or WSL shell. |
| `expected/` | `polar.csv`, `polar.json` and `aero_cfd.toml` from the verified run. |

## Run it (about 4 minutes on 4 cores)

You need ORION (v0.1.0 or later) and OpenFOAM v2406 in WSL2 (`openfoam2406-default`). Unzip this
folder somewhere you can write to, then:

```powershell
# Windows PowerShell, in this folder
.\run-example.ps1
```

or by hand:

```text
orion --headless sweep.toml --openfoam Ubuntu:v2406
orion export-polar --out polar sweep-variants
```

`sweep.toml` names the project file and the base case beside it, so run the command from this
folder. The sweep prints one line per case (`case-0001: completed` and so on), writes each case to
`sweep-variants/case-000N/` and records the five runs in `NACA 0012 polar.runs.json`. Change
`Ubuntu:v2406` to the name of your WSL2 distribution if it is not `Ubuntu`.

## What you should see

`polar/polar.csv` (compare with `expected/polar.csv`):

| alpha (deg) | CL | CD | Cm (about c/4) | iterations |
|---|---|---|---|---|
| 0 | 0.0000 | 0.01479 | 0.0000 | 1000 |
| 2 | 0.2041 | 0.01275 | 0.0025 | 611 |
| 4 | 0.4054 | 0.01359 | 0.0047 | 534 |
| 6 | 0.5959 | 0.01713 | 0.0084 | 751 |
| 8 | 0.7629 | 0.02270 | 0.0131 | 1000 |

* **Lift slope** is 0.096 per degree. Thin-airfoil theory gives 0.110 per degree and wind-tunnel data for this
  section is between 0.10 and 0.11, so this coarse wall-function mesh is 5 to 13 % low. That is the
  expected size of error for 14,000 cells and a wall function.
* **CL at 0 degrees** is zero to six digits: the airfoil is symmetric, so this is a check that the
  setup is symmetric too.
* **CD at 0 degrees** (0.0148) is higher than the measured value near 0.008. A wall-function mesh
  with the first cell at y+ of about 50 does this. Do not use this drag number for design; use the
  example to learn the workflow and the trends.
* `expected/aero_cfd.toml` is the AVIDES `[aero_cfd]` table fitted to the polar:
  `cd0 = 0.012614`, `k1 = 0.037235`, `cl_alpha_per_deg = 0.095883`.
* Cases at 0 and 8 degrees run to the 1000-iteration limit; ORION marks the polar points as settled
  because the last 50 samples of CL and CD stop changing.

### What the app cannot do for this example yet

* **No 2D airfoil mesh tool in the app.** The O-grid comes from `orion airfoil-grid` (a command), in the x-z plane.
* **Import mesh cannot load it.** It reads Gmsh and Fluent files only, and the mesh gate refuses a maximum
  non-orthogonality above 70 (this grid reaches 81 near the trailing edge). So the finished mesh ships in the ZIP.
* The angle-of-attack study itself does work in the app: see the finite-wing example, which follows the same steps.

The video `orion-airfoil-polar.mp4` is a terminal recording of the sweep for that reason.

### Known limits of this example

* The O-grid has a maximum non-orthogonality of 81 degrees and a maximum skewness of 16 in a few
  cells next to the trailing edge (`checkMesh` says so). The solver is unaffected at these angles,
  but a production mesh would remove them.
* At 10 degrees the same setup diverges in its first 30 iterations (floating-point exception in the
  pressure solver). The example stops at 8 degrees on purpose. Going further needs a
  more robust numerical setup (the Case Setup scheme presets and the potential-flow start are the
  places to look); this example does not cover it.

## How the case was made (to rebuild it yourself)

```text
orion airfoil-grid naca0012-base --plane xz --radial-cells 70 --cells-per-sector 50 --radial-grading 3400
```

writes `system/blockMeshDict`. `--plane xz` matters: ORION turns the inflow by the angle of attack in
the x-z plane, so the 2D mesh has to lie there too (its empty direction is y). Then:

1. In ORION, **Case Setup**, choose **Steady incompressible RANS (simpleFoam)**, assign the roles
   `airfoil` = Wall and `farfield` = Freestream, and enter the values of `naca0012-setup.toml`
   (velocity 30 m/s, intensity 0.5 %, kOmegaSST, force monitoring on: moment centre 0.25 0 0, density
   1.225, reference length 1 m, reference area 0.1 m2 = chord times the 0.1 m mesh thickness).
2. Write the case, then run the sweep above.

## Cite and compare

* Thin-airfoil lift slope: 2 pi per radian = 0.110 per degree.
* Measured section data: Ladson, NASA TM-4074 (1988), NACA 0012 at Re = 3 million.

If your numbers differ from `expected/` by more than a few percent, check that OpenFOAM v2406 (not 11)
ran the cases (the first line of each `run.log`), and open an issue on the ORION repository.

Checked by unzipping the downloadable ZIP into an empty folder and running `run-example.sh` there: CL, CD, Cm and iteration counts matched `expected/polar.csv` exactly. Only the time stamps, the OpenFOAM line and the input checksums in the file header differed.
