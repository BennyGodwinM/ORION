---
title: "Example 4: A Motorbike-Style External Flow with snappyHexMesh"
---

# Example 4: A Motorbike-Style External Flow with snappyHexMesh

`EXTERNAL AERODYNAMICS · COMPLEX STL · PARALLEL`

This is the case the application is built around: a complicated surface that nobody wants to mesh by hand, in a large air domain, with refinement concentrated where it matters, boundary layers on every wall, a parallel mesh and a parallel solve, and force coefficients at the end. It follows the OpenFOAM motorBike tutorial, which is also the reference case for the application's own Phase 2 acceptance gate (implementation plan, section 7.1: "the motorBike-style case runs from import to results with no manual file edit").

::: warning
**What this chapter can and cannot contain.** The motorBike geometry (`motorBike.obj.gz`, shipped in each OpenFOAM installation under `$FOAM_TUTORIALS/resources/geometry`) is not in this repository. The repository does record one meshing run of it through ORION's own pipeline (section 3.5): the cell count, the time and the quality gate. It records no solve of it with ORION. So this chapter gives the *procedure and the arithmetic*, with the bounding box, reference area and speed stated as **assumptions** (`ILLUSTRATIVE`), apart from the numbers of section 3.5. Replace the assumptions with the numbers the Geometry Workspace shows for your file and redo the arithmetic with the same steps. No result of the solve is printed.

What the application does not do: its domain has no ground plane or moving ground (the tutorial has a ground at z = 0, so the comparison of section 3.5 differs by about 160 layer faces and the physics is "body in free air"), and it imports STL and STEP, not OBJ. The case is therefore "motorbike-style": the body in free air.
:::

::: note
**Status tags.** `VERIFIED`: from a repository verification document or test. `ARITHMETIC`: computed here from stated inputs. `ILLUSTRATIVE`: an assumed value. Units: SI, US customary in parentheses for key quantities.
:::

## Objectives

- Prepare a tutorial geometry (OBJ) for import: convert, check watertightness, choose the project unit.
- Plan a multi-level mesh by hand: base cell size, surface level, a body zone and a wake zone, and the cell budget.
- Run the mesh in parallel, read the Mesh Check and Layer Coverage tables, and respond to a failed check.
- Set up and run the solve in parallel with force coefficients.
- Compare with a manual OpenFOAM run, which is how the acceptance gate judges the application.

## Prerequisites

- Examples 1 to 3, in particular the y-plus and cell-budget arithmetic of Example 2.
- OpenFOAM v2406 or OpenFOAM 11 under Settings > OpenFOAM, and the tutorial resources present (`$FOAM_TUTORIALS/resources/geometry/motorBike.obj.gz`).
- A machine with 8 or more physical cores and 16 GB of memory or more. The mesh in this chapter is of the order of one million cells.

## 1. Problem statement

A motorcycle with rider, 2.2 m (7.2 ft) long, stands in air moving at $U = 20$ m/s (65.6 ft/s), $\nu = 1.5\times10^{-5}$ m²/s. The flow is fully turbulent, steady RANS with kOmegaSST, wall functions on all walls.

**Assumed geometry** (`ILLUSTRATIVE`; read yours from the Geometry Workspace):

| Quantity | Assumed value | Note |
|---|---|---|
| Length $L$ (X extent) | 2.2 m | the "chord" of the application |
| Width (Y extent) | 0.8 m, $y\in[-0.4,0.4]$ | |
| Height (Z extent) | 1.5 m, $z\in[0,1.5]$ | |
| Surface area | 6 m² | total of all faces |
| Frontal area $A_\text{ref}$ | 0.75 m² | reference area for the coefficients |

: Assumed motorbike dimensions {#tbl:mb-geom}

*Source: assumptions of this example, chosen to be of the right size for a motorcycle and rider. Not measured from the tutorial file.*

::: example
**CALC 35.1** · Reynolds number, dynamic pressure, force per unit coefficient `ARITHMETIC`

Length Reynolds number:

$$
Re_L = \frac{U L}{\nu} = \frac{20\times2.2}{1.5\times10^{-5}} = 2.93\times10^{6}
$$

Dynamic pressure, $\rho = 1.225$ kg/m³:

$$
q = \tfrac12\rho U^2 = 0.5\times1.225\times20^2 = 245\ \text{Pa}\ (5.12\ \text{lbf/ft}^2)
$$

Force for a coefficient of one, $A_\text{ref} = 0.75$ m² (8.07 ft²):

$$
q\,A_\text{ref} = 245\times0.75 = 183.75\ \text{N}\ (41.3\ \text{lbf})
$$

Force for a drag coefficient of 0.1:

$$
0.1\times183.75 = 18.4\ \text{N}\ (4.1\ \text{lbf})
$$

*Assumptions: sea-level air, frontal area of table @tbl:mb-geom.*
:::

The flow is incompressible ($M = 20/340 = 0.06$). A bluff vehicle shape has a drag coefficient of order one half, with separation from the screen, the rider and the rear. This is a typical magnitude for orientation, not a ORION result. Use $q A_\text{ref}$ to turn the coefficient the solver reports into a force you can check against physical sense.

## 2. Preparing the geometry

### 2.1 Convert OBJ to STL

The application imports STL and STEP. The tutorial surface is a Wavefront OBJ. Either convert it in the WSL terminal with OpenFOAM's own `surfaceConvert` (after `gunzip -k motorBike.obj.gz`: `surfaceConvert motorBike.obj bike.stl`; the repository's real test builds its STL this way), or use the script below, which reads an OBJ (vertices `v`, faces `f`, any polygon fan-triangulated) and writes an ASCII STL. The OBJ's unit is metres.

```python
import gzip, math, sys
src, dst = sys.argv[1], sys.argv[2]
opener = gzip.open if src.endswith(".gz") else open
verts, tris = [], []
with opener(src, "rt") as f:
    for line in f:
        t = line.split()
        if not t: continue
        if t[0] == "v":
            verts.append(tuple(float(x) for x in t[1:4]))
        elif t[0] == "f":
            idx = [int(w.split("/")[0]) for w in t[1:]]
            idx = [i - 1 if i > 0 else len(verts) + i for i in idx]
            for k in range(1, len(idx) - 1):
                tris.append((verts[idx[0]], verts[idx[k]], verts[idx[k + 1]]))
with open(dst, "w") as f:
    f.write("solid bike\n")
    for a, b, c in tris:
        u = [b[i]-a[i] for i in range(3)]; v = [c[i]-a[i] for i in range(3)]
        n = (u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0])
        s = math.sqrt(sum(t*t for t in n)) or 1.0
        f.write("facet normal %g %g %g\nouter loop\n" % tuple(t/s for t in n))
        for p in (a, b, c):
            f.write("vertex %.6f %.6f %.6f\n" % p)
        f.write("endloop\nendfacet\n")
    f.write("endsolid bike\n")
```

Run `python obj2stl.py motorBike.obj.gz bike.stl`. The script was not run on the tutorial file for this chapter (the file is not in the repository); it was written to the OBJ specification, so prefer `surfaceConvert` if it is at hand. Check the triangle count the application reports against the face count of the OBJ.

### 2.2 Import

1. **New Project**: name `MotorbikeStyle`, units **m**. The STL has no unit field; its coordinates are read in the unit you choose as "File unit" at import, or, with "Automatic (file, else project)", in the unit the file's header declares, else the project's. The tutorial surface is in metres, so choose m. A file in another unit than the project's is scaled into the project unit on import, and a part whose size is implausible (over 1 km or under 1 micrometre) gets a warning that names the unit that would make it plausible. If you still import in the wrong unit, **Transform geometry** scales, moves, rotates or mirrors the surface by typed numbers, and Undo (Ctrl+Z) takes the transform back.
2. **Import Geometry…**, choose `bike.stl`. The tree shows "bike.stl · N triangles" and "Watertight check: N open-edge loops".

A tutorial surface is a collection of parts, not a single closed shell; a nonzero open-edge count is likely. I have not seen the count for this file, so read it off the tree. The application offers two remedies, and they differ:

- **Repair** closes each open-edge loop by filling it with new triangles, after a confirmation (dialog "Repair this mesh?", default Cancel). The result reads "Repaired: N loop(s) closed · volume change X%". Read the volume change; a large change means the loops were large holes, not small gaps.
- **Wrap Surface** builds a new closed surface at a "Wrap resolution (mm)" you choose, with two labelled deviations from the original surface (read them on the screen before you confirm). It is the right tool for a surface with many internal parts and gaps, at the cost of detail below the wrap resolution.

Which to use is an engineering decision; record why in the project notes. The History & Trust screen keeps a record of what was done.

### 2.3 Patches

Name the bike surface as one patch, `bike`, by box-selecting the outline in the 2D top-down preview and **Name as patch…**. Separate patches for wheels, rider and screen would give a force breakdown by part; select each part's faces (face list, or the 3D view's Face, Part and Box region pick modes) and name them one by one. A single patch means the force breakdown has one row.

## 3. Domain and refinement planning

### 3.1 Domain

Set "Upstream (chords)" to 4 and "Downstream (chords)" to 10. The chord is the X extent, 2.2 m.

| Axis | From (m) | To (m) | Length (m) |
|---|---|---|---|
| X | −8.8 | 24.2 | 33.0 |
| Y | −9.2 | 9.2 | 18.4 |
| Z | −8.8 | 10.3 | 19.1 |

: Domain extents for the assumed bounding box, 4 chords upstream and at the sides, 10 downstream {#tbl:mb-domain}

*Source: Domain & Refinement rules of the Geometry Workspace applied to table @tbl:mb-geom. Status: `ARITHMETIC`. The domain extends 8.8 m (4 chords) below the bike: there is no ground plane.*

The blockage is the frontal area over the domain cross-section, $0.75/(18.4\times19.1) = 0.0021$ (0.2 %), small enough that the walls of the box do not matter. Four chords upstream and at the sides are fewer than the 10 used for the wing, a deliberate saving because the body is bluff and its far field decays faster than a lifting wing's.

Enter a material point in the air, e.g. $(-4, 0, 1)$ m. A point inside the geometry or outside the domain is refused before meshing.

### 3.2 Base mesh

::: example
**CALC 35.2** · Background mesh at base cell size 0.4 m `ARITHMETIC`

Cells per axis:

$$
n_x = \lceil 33.0/0.4 \rceil = 83,\quad n_y = \lceil 18.4/0.4 \rceil = 46,\quad n_z = \lceil 19.1/0.4 \rceil = 48
$$

Total:

$$
83\times46\times48 = 183\,264\ \text{cells}
$$

Achieved sizes:

$$
33.0/83 = 0.3976\ \text{m},\quad 18.4/46 = 0.4000\ \text{m},\quad 19.1/48 = 0.3979\ \text{m}
$$

*Source: Mesh screen line "Achieved background cell size". The default base size is half the largest extent of the geometry (1.1 m here); it is a poor start, so change it.*
:::

### 3.3 Surface level and $y^+$

::: example
**CALC 35.3** · Wall distance for $y^+$ targets `ARITHMETIC`

Skin friction at $Re_L = 2.93\times10^6$, the y-plus calculator correlation:

$$
C_f = 0.026\,Re^{-1/7} = 0.003098
$$

Friction velocity:

$$
u_\tau = U\sqrt{C_f/2} = 20\sqrt{0.001549} = 0.7871\ \text{m/s}
$$

Wall distance $y = y^+\nu/u_\tau$:

$$
y^+=1:\ 0.0191\ \text{mm},\quad y^+=30:\ 0.572\ \text{mm},\quad y^+=50:\ 0.953\ \text{mm}
$$

*Inputs for the Mesh screen y-plus calculator: 20 m/s, 2.2 m, 1.225 kg/m³, 1.5e-5 m²/s.*
:::

| Surface level | Cell edge (mm) | First layer $t_1$ (mm) | First-cell-centre $y^+$ | Layer stack (mm) |
|---|---|---|---|---|
| 4 | 25 | 5.208 | 136.7 | 18.96 |
| 5 | 12.5 | 2.604 | 68.3 | 9.48 |
| 6 | 6.25 | 1.302 | 34.2 | 4.74 |

: Surface level, first layer and first-cell-centre $y^+$ with the default layer settings, base 0.4 m {#tbl:mb-levels}

*Source: cell edge $= 400/2^L$ mm; $t_1 = 0.2083\,\Delta$ (3 layers, expansion ratio 1.2, final layer 0.3); $y^+ = (t_1/2)\,u_\tau/\nu$ with CALC 35.3. Status: `ARITHMETIC`.*

Level 5 gives 68, inside the 30 to 300 band for wall functions, with a 12.5 mm surface cell, which is coarse for the rider's helmet and the mirrors but adequate for the whole-body force. Level 6 gives 34, at the lower end, with a surface mesh four times larger. Use **level 5** for the first pass.

### 3.4 Zones and cell budget

The Mesh screen offers three tools, and they are not interchangeable:

- **Refinement shells** (checkbox "Use refinement shells"): nested distance bands around the surface at decreasing levels, each shell one level coarser than the one inside it.
- **Refinement zones** (**Add Zone**): a Box, Sphere, Cylinder or Closed surface at a chosen "Level", independent of the surface.
- The **S-01 refinement box** (Geometry Workspace, **Add Refinement Box**): sized from the body bounds plus 0.5 chords up front and at the sides and 1.5 chords in the wake, clipped to the domain, at the default level 2 on the Mesh screen.

For this body use the S-01 box for a modest region of refinement around it, and one wake zone.

::: example
**CALC 35.4** · Cell budget `ARITHMETIC` with factors from other cases `ILLUSTRATIVE`

Surface faces at level 5, assumed area 6 m², edge 0.0125 m:

$$
\frac{6}{0.0125^2} = 38\,400\ \text{faces}
$$

Cells added by surface refinement, 5.72 per face (the wing-box case, `VERIFIED` for that case):

$$
38\,400\times5.72 = 219\,600
$$

Layer cells at about 2.6 per face (wing-box coverage, `VERIFIED` for that case):

$$
38\,400\times2.6 = 99\,800
$$

S-01 box: body bounds plus 0.5 chords (1.1 m) up front and at the sides and 1.5 chords (3.3 m) behind give $6.6\times3.0\times3.7$ m = 73.3 m³, at level 2 (0.1 m):

$$
\frac{73.3}{0.1^3} = 73\,300\ \text{cells}
$$

Wake zone, Box $x\in[1,5]$, $y\in[-0.6,0.6]$, $z\in[0,1.5]$ m, 7.2 m³, level 4 (25 mm):

$$
\frac{7.2}{0.025^3} = 460\,800\ \text{cells}
$$

Total:

$$
183\,300 + 219\,600 + 99\,800 + 73\,300 + 460\,800 \approx 1.04\times10^{6}
$$

*Assumptions: factors measured on a different body; zones overlap with the cells counted for the background and the surface, so the true total is somewhat lower. Read the real count from the log. The application refuses shell estimates over 50,000,000 cells.*
:::

A mesh near one million cells solves in a few thousand iterations on a workstation. Compare the total with the line "Estimated mesh: about N cells before layers, about X GB of memory to mesh" on the Mesh screen, which is computed from your real geometry. Its accuracy was checked against real v2406 runs: within 25 % of the real count on five reference geometries (+3.7 % cube, +6.4 % sphere, +19.1 % cylinder, +6.2 % NACA 0012 wing, +6.9 % elongated body; `VERIFIED`, CHANGELOG MSH-18). If the count you read from the log is higher than the screen's estimate by more than that, a setting changed after you read it.

### 3.5 What the repository has recorded for the tutorial geometry

The repository meshed the real OpenFOAM v2406 motorBike tutorial geometry through ORION's own pipeline, with the tutorial's own settings, in the opt-in test `real_msh03_motorbike` (`ORION_REAL_MSH03=1`; it builds the STL from `motorBike.obj.gz` with `surfaceConvert`). The settings were a base cell size of 1 m, surface refinement levels 5 6, feature level 6, a box zone at level 4 and one boundary layer. The domain used chord multiples that give whole base cells (20 × 10 × 11 base cells). The recorded results (`VERIFIED`, CHANGELOG entry MSH-03):

| Quantity | Recorded value |
|---|---|
| Cells made by ORION | 372,534 |
| Cells of the tutorial's own mesh | 353,734 |
| Difference | +5.3 % (limit 10 %) |
| Time, 4 cores | 95 s |
| ORION quality gate | passes |

: Recorded motorBike meshing run (OpenFOAM v2406) {#tbl:mb-recorded}

*Source: CHANGELOG MSH-03 and `docs/verification/reference-cases.toml`. The settings differ from the plan of this chapter (base 0.4 m, level 5), so the cell counts of sections 3.2 to 3.4 are not comparable with this row.*

Two findings from that run matter to you. First, the tutorial's own mesh does not pass plain `checkMesh` ("Failed 1 mesh checks": 14 boundary faces with skewness up to 8.8), because `checkMesh` flags every face above 4 while the tutorial's `meshQualityDict` accepts boundary faces up to 20. The quality gate does the same as the tutorial now: a Skewness failure whose faces are all boundary faces, none above 20, passes, with "max 4 internal, 20 boundary" in its Limit column; an internal face above 4 still fails. Second, `blockMesh` rounds the cell count up, so a domain whose sides are not whole base cells has smaller base cells, and every refinement level is smaller with them: the default 2.3-chord domain made 21 × 11 × 11 cells of 0.92 to 0.98 m and +11.8 % cells. Read "Achieved background cell size" before you mesh.

## 4. Meshing in parallel

1. **Mesh** tab. "Parallel core count": the default is the number of physical cores minus one. With 1 the mesh is made serially. The pipeline, as it appears in the status line, is "Running blockMesh", "Running decomposePar", "Running snappyHexMesh", "Running reconstructParMesh" (OpenFOAM 11: `reconstructPar`) and "Running checkMesh".
2. "Base cell size (m)": 0.4. Confirm "Achieved background cell size".
3. "Min level (bike)" and "Max level (bike)": 5 and 5.
4. **Add Zone** > **Box**, the wake box of CALC 35.4 at "Level" 4.
5. Boundary layers: leave the defaults (3 layers, expansion ratio 1.2, final layer thickness 0.3, minimum thickness 0.1).
6. Click **Mesh**. If the run is long a **Cancel** button appears after ten seconds; **Kill now** ends it.

The repository's parallel check on the wing-box case (4 cores, both OpenFOAM lines) completes the full pipeline and its boundary face counts agree with plain `checkMesh`; the layer coverage reported was 2.61 layers and 85.6 % of the requested thickness on v2406 and 2.92 layers and 97 % on OpenFOAM 11 (`VERIFIED` for that case). The same two quantities are what to expect to differ between the installations on your bike mesh: they depend on the snappyHexMesh version.

![Mesh workspace after a run: the summary strip with the cell count, the checks passed and the gate. The Mesh Check table, with limits and status per check, is further down the screen.](img/screens/s02-mesh-populated-dark.png){#fig:mb-mesh width=90%}

### 4.1 Reading the quality table

Read in this order, as in @fig:mb-mesh: Named patches (must be 0 failed), Non-orthogonality (limit 70), Skewness (limit 4), Aspect ratio (limit 1000), Min volume, Volume ratio. The advisory rows (Face tets, Cell determinant, Concave cells, Interpolation weight) read "Pass (advisory)" and never fail the gate.

The repository's real v2406 run of a sheared wing-box mesh produced maximum non-orthogonality 80.5 and maximum skewness 6, both over the limits (`VERIFIED` for that mesh). That is what a failed gate looks like in a real mesh. On a motorbike, thin parts (mirror stalks, cables) and sharp feature edges are where such cells appear.

### 4.2 A failed check

Click the failed row. The viewport reads "Highlighting N failed cells in the viewport" and marks the cells. If the failure is non-orthogonality at a sharp feature, the **Suggested Fix** card offers "add a refinement level at sharp features (level a → b)" and **Apply and Re-mesh**. Take the suggestion once and re-read the table. If the failure remains, there are two honest paths:

1. Fix the geometry (Wrap Surface at a coarser resolution removes thin features that cannot be meshed) and re-mesh.
2. Override the gate ([Short Recipes](31-short-recipes.md), recipe on overriding): **Override…**, type a one-line justification (an empty one is refused: "Enter a one-line justification before overriding."), **Override and Solve**. The override and its justification are recorded in the change history as a `mesh_quality_override` entry. The override is not offered if Named patches fails; that failure has no override.

## 5. Case Setup

| Field | Value |
|---|---|
| Patch `domain` | Freestream |
| Patch `bike` | Wall |
| Inlet velocity (m/s) | 20 |
| Turbulence intensity (%) | 1 |
| Turbulence length scale (m) | default, 0.07 × chord = 0.154 |
| Kinematic viscosity (m^2/s) | 1.5e-5 |
| Turbulence model | kOmegaSST |

: Boundary conditions {#tbl:mb-bc}

*Source: Case Setup labels; values are choices of this example.*

::: example
**CALC 35.5** · Freestream turbulence with the default length scale `ARITHMETIC`

Length scale, $0.07\times2.2$ m:

$$
\ell = 0.154\ \text{m}
$$

Turbulent kinetic energy:

$$
k = 1.5\,(U I)^2 = 1.5\times(20\times0.01)^2 = 0.06\ \text{m}^2/\text{s}^2
$$

Specific dissipation:

$$
\omega = \frac{\sqrt{k}}{C_\mu^{1/4}\,\ell} = \frac{0.2449}{0.5477\times0.154} = 2.90\ \text{s}^{-1}
$$

Viscosity ratio:

$$
\frac{\nu_t}{\nu} = \frac{k}{\omega\,\nu} = \frac{0.06}{2.90\times1.5\times10^{-5}} = 1380
$$

*Source: wizard formulas (design note 60). A ratio of this size is high for an inlet; for a bluff body, whose separation is geometry-driven, the effect is smaller than on a wing. Lower the length scale to see it (exercise 3).*
:::

Tick **Monitor forces and moments** and enter, in m: moment centre at the mid-wheelbase, say $(1.1, 0, 0.5)$ (`ILLUSTRATIVE`), "Freestream density" 1.225, "Reference length" 2.2 and "Reference area" 0.75 (m², the frontal area). Leave **Force axes follow the inflow (alpha, beta)** ticked with "Angle of attack (deg)" and "Sideslip angle (deg)" at 0: drag is $(1,0,0)$, lift $(0,0,1)$ and the "Pitch axis (lift x drag)" $(0,0,1)\times(1,0,0) = (0,1,0)$. The lift axis is $Z$ because the bike's vertical axis is $Z$, as for the wing of Example 2. A yawed wind is a nonzero sideslip angle, and a set of yaw angles is a study like the polar of Example 2, section 7, with no new geometry.

::: warning
Reference area and length are numbers you type. They are not read from the geometry. The frontal area is a projected area; the surface area (6 m²) is not the right value.
:::

Numerics at defaults; Review; **Write case**. The written controlDict has `endTime 1000` (the "Number of iterations" of step 3) with residual controls of $10^{-4}$ for pressure and $10^{-5}$ for the other fields, so a large mesh may run out of iterations before it converges. Raise the iteration count in step 3 if it does. Keep the status "Finished (not converged)" in mind (section 7).

## 6. Run in parallel

On Run & Monitor, **Run settings**, "Core count": the default, or any value from 1 to 256. The solver is run as a parallel job on that many cores; the case is decomposed and the results reconstructed automatically. The pipeline is the same on v2406 (`simpleFoam`) and OpenFOAM 11 (`foamRun -solver incompressibleFluid`); the application chooses.

![Run & Monitor: residual plot and force-coefficient plot of a converged run.](img/screens/s04-run-converged-dark.png){#fig:mb-run width=90%}

Use **Stop on monitored quantity**, quantity Cd, a "Tolerance (%)" and a "Window (iterations)" only after one full run without it. The stop rule ends the run when the monitored coefficient changes by less than the tolerance over the window. It judges one number; the residual plot judges the rest.

To stop a run, click **Stop** (Shift+F5). The status line reads "Stopping the solver…", then "Status: Stopped (resumable)", and **Resume** continues from the latest written time. **Kill now** ends the processes immediately.

## 7. Judging the result

1. **Residuals** fell over several decades and flattened. With the criteria above, "Converged" means each field's residual met its limit.
2. **Force coefficients** are flat within the window. For a bluff body they often oscillate by a small amount; the mean of the last window is the figure to quote, with the amplitude stated.
3. **Mass balance and mesh sensitivity.** Check the continuity error line in the solver log (View the run's log from Run History). Run the case on the next surface level; if Cd changes by more than your tolerance, the first mesh is not enough. The GCI study of History & Trust (3 meshes, ratio √2) automates this for Cd; budget for three solves.
4. **A manual comparison.** The acceptance gate of the application's own Phase 2 compares the final residuals and force coefficients with a manual OpenFOAM run within solver tolerance. You can repeat it: choose **File > Export Case…** (or `orion export-case CASE DEST`), which writes a clean copy of `system/`, `constant/` (mesh included) and `0/` with an `Allrun`, start a WSL terminal, source the installation (`source <install>/etc/bashrc`), and run `./Allrun` in the copy, or run `decomposePar`, `mpirun -np N simpleFoam -parallel` (OpenFOAM 11: `foamRun -solver incompressibleFluid`) and `reconstructPar` yourself. Compare the last row of `postProcessing/.../coefficient.dat` (OpenFOAM 11: `forceCoeffs.dat`) with the application's figure. A difference beyond the last digits of a converged run means the two cases differ; look for a changed scheme or a different core count (decomposition changes the order of operations in the linear solvers, so a difference of order the residual tolerance is expected).

Open Post-Processing: **Force Breakdown** shows the total on the `bike` patch (Patch, Quantity, Part, x, y, z) and the "Along the case axes" table of Drag, Lift and Pitching moment. The **y+** field at a few picked points should lie around the planning figure of 68 with a spread; large areas below 30 or above 300 mean the surface level or the layers need adjusting.

## 8. What if it goes wrong

::: warning
**Import: "unsupported format".** You chose the OBJ. Convert it (section 2.1). The message names the formats the import reads: STL or STEP.

**Watertight check reports many open-edge loops.** Use Repair for small gaps or Wrap Surface for a multi-part surface (section 2.2).

**Named patches fails.** `bike` has no faces in the mesh. The base cell size is too large, the level too low, or the material point lies inside a closed part of the surface. Check all three; there is no override for this check, and Case Setup stays locked until it passes.

**Mesh refused: estimate too large.** The shell estimate passed 50,000,000 cells. Reduce the number of shells, the surface level or the shell count.

**Layer Coverage below 50 %.** Layers collapse on thin parts and in narrow gaps. Reduce the layer count or the expansion ratio, or wrap the surface.

**The run stops at 1000 iterations "Finished (not converged)".** The written "Number of iterations". Raise it in Case Setup step 3, or **Resume** from the last time; or run a headless sweep of the same case with a larger `end_time` ([Example 6](37-example-reproducible-study-headless.md)).

**Solver Failed.** Open the log from the Run History row. Divergence in the first iterations on a poor mesh is typical; read the quality table again.
:::

## 9. Variations and exercises

1. **Level 6.** Re-mesh at level 6. Predict the cell count with CALC 35.4 before you read it (surface faces $6/0.00625^2 = 153\,600$) and compare.
2. **Shells instead of a zone.** Replace the wake zone by "Use refinement shells": "Shell inner distance (m)" 0.05, "Growth ratio" 2, "Shell count" 3. The screen lists "Shell k: within d m (x chord), level L" with level = Max − k. Compare the cell count with the zone version.
3. **Length scale.** Rerun with "Turbulence length scale (m)" 0.01. Compute $\nu_t/\nu$ first as in CALC 35.5.
4. **Core count.** Time the mesh at 1, 4 and 8 cores. The mesh with 1 core is serial; with more it is decomposed.
5. **Two installations.** Run on both OpenFOAM lines. The cell counts will differ slightly (snappyHexMesh versions), and so will Layer Coverage; Cd should agree within the tolerance you set.

## Summary

- The tutorial surface needs OBJ to STL conversion (`surfaceConvert`, or the script), and the unit you read it in must match the file (a Transform panel can scale it afterwards).
- The arithmetic plan is: domain by chords (33 × 18.4 × 19.1 m for the assumed body), base 0.4 m (183,264 cells), surface level 5 ($y^+\approx$ 68), a wake zone at level 4 (about 460,000 cells), about one million cells in all. These numbers are for an assumed bounding box and must be redone for your file.
- Parallel meshing and solving use the "Parallel core count" and "Core count" fields; Stop and Resume are non-destructive.
- A failed quality row has a defined path: highlight, Suggested Fix, geometry change, or a recorded override.
- Check the result against a manual OpenFOAM run of the same case, as the application's acceptance gate does. The repository records the meshing of the real tutorial geometry (372,534 cells, +5.3 % against the tutorial, 95 s on 4 cores) and no solve.
