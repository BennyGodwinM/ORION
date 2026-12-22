# Example 3: finite wing with sectional loads

A complete, runnable ORION study of a **half wing**: a NACA 0012 section, chord 1 m, half-span 2 m,
no twist and no taper, on a symmetry plane (so the full wing has a span of 4 m and an aspect
ratio of 4). It is meshed with about 111,000 tetrahedra (110,865 cells), solved with steady RANS (`simpleFoam`,
k-epsilon with wall functions, 10 m/s, Reynolds number 1 million) at three angles of attack, and
for each case ORION writes the **surface pressure loads and the sectional loads** (20 strips along the span) that a
structural tool needs.

Everything here was run for real: OpenFOAM v2406, the `orion` binary built from this repository,
no stub backend. The numbers in `expected/` are what that run gave. Unzipped into an empty folder
and run again, the polar was identical to the last digit.

## What is in this folder

| File | What it is |
|---|---|
| `Finite wing loads.orion.json` | The ORION project file (units: metres). **File > Open Project**. |
| `wing.msh` | The mesh as Gmsh wrote it (`make-mesh.py`, patches `wing_wall`, `inlet`, `outlet`, `symmetry`, `farfield`). In the app: **Mesh > Import mesh** (the GUI path below). |
| `make-mesh.py` | The script that made `wing.msh` (needs `pip install gmsh numpy`). Gmsh is not part of ORION. |
| `wing-base/` | The base case: `0/`, `constant/` and `system/` written by ORION's Case Setup, with the mesh already converted into `constant/polyMesh`. The headless sweep needs this ready-made mesh, because ORION's own meshers do not rebuild a Gmsh mesh. |
| `wing-setup.toml` | The Case Setup inputs as text. In the app: **Case Setup > Import setup (text)**. |
| `sweep.toml` | The headless sweep: 0, 4 and 8 degrees, three cases at a time. |
| `run-example.ps1`, `run-example.sh` | One command each for Windows PowerShell and for a Linux or WSL shell. |
| `expected/` | `polar.csv`, `polar.json` and the three sectional-load files of the verified run. |

## Run it (about 1.5 minutes on 4 cores)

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
orion export-loads sweep-variants\case-0003 --out loads\wing-alpha8-loads.csv --patches wing_wall --axis y --sections 20 --label "alpha 8 deg"
```

The script exports the loads of all three cases. `--patches wing_wall` is the wing's surface,
`--axis y` cuts the strips along the span, and `--sections 20` gives 20 equal strips.
Each export writes two files: `wing-alpha8-loads.csv` (one row per wall face, 6,170 rows: position,
area vector, pressure and force) and `wing-alpha8-loads-sections.csv` (one row per strip).

## What you should see

`polar/polar.csv` (compare with `expected/polar.csv`); coefficients are for the half wing with
reference area 2 m2 and chord 1 m, so they are the same as for the full wing:

| alpha (deg) | CL | CD | Cm (about c/4) | iterations |
|---|---|---|---|---|
| 0 | 0.0008 | 0.02850 | 0.0000 | 349 |
| 4 | 0.2568 | 0.03837 | -0.0025 | 400 |
| 8 | 0.5032 | 0.06947 | -0.0048 | 388 |

* **Lift slope** is 0.063 per degree. Lifting-line theory for an elliptic wing of aspect ratio 4
  gives 0.073 per degree, and a rectangular wing is a little lower. This coarse mesh is therefore about 10 to 15 % low,
  the expected size of error for 111,000 tetrahedra and wall functions.
* **CL at 0 degrees** is below 0.001: the section is symmetric.
* **CD is not a design number.** CD at 0 degrees (0.0285) is about three times what a smooth
  NACA 0012 wing gives. A wall-function mesh with no prism layers on the wing does this. Use the example to learn the workflow and the lift trend.
* In the sectional files, `# total force N:` is the force on the wing and `# sum of sections:` the sum of the 20 strips.
  They agree to 12 digits: every wall face belongs to exactly one strip.
* **Loads are pressure only.** The file header says `forces: PRESSURE ONLY`, because the cases have no
  `wallShearStress` field. For lift that is what you want; for drag it leaves out the skin friction.

`expected/wing-alpha8-loads-sections.csv` holds, per strip: the centre `station_m`, the `width_m`,
the force and moment components, `normal_force_per_m` (lift per metre of span, in N/m) and the local
`chord_m`. At 8 degrees the lift per metre falls from 38 N/m at the root to 20 N/m in the last strip
(with 20 strips the last one lies at 1.9 m), the tapering-off near the tip a finite wing has.

## Follow it in the GUI

Everything up to the study results is done in the app (checked by hand, and recorded in the video
`orion-finite-wing.mp4`):

1. **New Project**, name it `Finite wing`, units `m`, then **Create**.
2. **Mesh > Import mesh** and pick `wing.msh`. ORION converts it with `gmshToFoam`, runs `checkMesh
   -allGeometry` and shows the Mesh Check table: 110,865 cells, maximum non-orthogonality 68.9 (the limit is 70),
   10 of 10 checks pass. The patch named `symmetry` becomes a symmetry plane because of its name.
3. **Case Setup**: choose the solver family **Steady incompressible RANS (simpleFoam)**, then **Import setup
   (text)** and pick `wing-setup.toml`. The patch roles (`wing_wall` = Wall; `inlet`, `outlet`, `farfield` =
   Freestream), the inflow, k-epsilon, force monitoring and the reference values are filled in.
4. Add the study: under **Parameters** add a parameter named `alpha` (type Angle of attack), under **Study
   matrix** click **Add factor**, choose `alpha` and type `0, 4, 8`. Click **Next** until the review page, then
   **Solve** to write the case, then **Run study**.
5. **Run & Monitor**: set **Cases at once** to 3 and click **Run queue** (about 1.5 minutes on 3 cores; alpha 4
   uses all 400 iterations and the queue marks it *Finished (not converged)*, the polar export still settles it).
6. **Case Setup > Study results > Refresh** shows the table and the Cl against alpha plot.
7. The sectional-load export is a command (`orion export-loads`, see `run-example.sh`); the GUI has no button
   for it yet.

## Known limits

* The mesh has 110,865 cells and was made with Gmsh outside ORION. Its worst non-orthogonality (68.9) is just under the limit of 70.
* Case Setup writes first-order upwind convection here (the `Robust` preset): it converges on this mesh and is diffusive.
* The example stops at 8 degrees. Larger angles were not run.

## Cite and compare

* Prandtl lifting-line theory, elliptic loading: a = a0 / (1 + a0 / (pi AR)), a0 = 2 pi per radian.
* Measured section data: Ladson, NASA TM-4074 (1988).

Checked by unzipping the downloadable ZIP into an empty folder and running `run-example.sh` there: CL, CD, Cm and iteration counts matched `expected/polar.csv` exactly.
