---
title: "Short Recipes"
---

# Short Recipes

`PART IV · RECIPES`

Each recipe is one task in four parts: **Goal**, **Steps**, **Check** and **Why it works**. Labels in bold are the labels on the screen. Status tags are explained in the [Recipes: Index](30-recipes-index.md). Where a task is done from the command line rather than a screen, the recipe says so.

## Geometry

### Recipe 1: Import an STL or STEP file, set its unit, scale and move it `AVAILABLE`

**Goal.** Bring a surface into a project at the right size.

**Steps.**

1. **New Project**: enter "Project name", choose "Units" (mm, m or in), click **Create**. A blank name keeps the dialog open with "Enter a project name."
2. Click **Import Geometry…** and choose the `.stl` or `.step`/`.stp` file. A file of another type is refused with "Could not import this file: unsupported format. Choose an STL or STEP file." and a **Retry** button. A STEP file is converted to a surface by the `orion-step` helper; its "STEP tolerance" (default 0.1 mm) sets how finely curved faces are cut into triangles.
3. Under "File unit" leave "Automatic (file, else project)" or choose the unit the file was written in; the geometry is converted to the project unit on import.
4. Read the tree: "`file` · N triangles", "Watertight check: N open-edge loops".
5. To rescale, move, rotate or mirror the imported surface, open **Transform geometry**, choose Scale, Move, Rotate or Mirror, enter the values and click **Apply**. **Undo** reverts the last transform.

**Check.** Compare the extents of the body, shown in the tree and in the domain line, with the size you know. A wing meant to be 1 m that reads 1000 has been read in the wrong unit, or the file is in millimetres and the project in metres.

**Why it works.** An STL has no unit, so the application needs one: the "File unit" you choose (or, on Automatic, the unit the file states, else the project's unit). A wrong unit is a scale factor, and **Transform geometry** > Scale corrects it after the fact. The default for new projects is set in Settings > General ("Default unit for new projects").

### Recipe 2: Close open edges `AVAILABLE`

**Goal.** Make a surface watertight so a mesh can be built.

**Steps.**

1. If the tree reads "Watertight check: N open-edge loops" with N above zero, click **Repair**.
2. In the dialog "Repair this mesh?" read the text, then confirm (Cancel is the default).
3. Read "Repaired: N loop(s) closed · volume change X%".
4. For a surface with many gaps or internal parts, use **Wrap Surface** instead: enter "Wrap resolution (mm)" (a value of 0 or less is refused: "Enter a wrap resolution greater than 0 mm."), then **Confirm** or **Cancel wrap**. The screen lists two deviations of the wrapped surface from the original; read them first.

**Check.** The open-edge count is 0, and the volume change is small. A large volume change means the loops were large holes filled by new triangles, not small gaps.

**Why it works.** Repair fills each loop with triangles and so changes the geometry only at the loop; Wrap builds a new closed surface at the chosen resolution and loses detail below it.

### Recipe 3: Name a patch `AVAILABLE`

**Goal.** Give a part of the surface a name that Case Setup and the force breakdown can use.

**Steps.**

1. Select faces: in the 2D top-down preview drag a box around them, or in the 3D view use a pick mode (Point, Edge, Face, Cell, Part or Box region); the picks feed the same face selection, which the face list of the Patches section shows.
2. Right-click the selection in the preview and choose **Name as patch…**, or click **Name selection as patch…** in the Patches section.
3. In "Name as patch", type the "Patch name" and click **Create**.

**Check.** The tree gains "Patch NAME — N faces", with N the number of faces you intended.

**Why it works.** A patch is a named set of faces. The 2D box selects faces whose projection falls inside the box, so a part hidden behind another in the top-down view cannot be separated that way; use the 3D pick modes (Part picks a connected part, Box region a 3D box), or give the whole body one patch (as in [Example 2](33-example-airfoil-2d-naca0012.md)). The feature-edge angle is a Mesh setting that controls where snappyHexMesh keeps sharp edges; it does not name patches.

### Recipe 4: Set the domain from chord multiples `AVAILABLE`

**Goal.** Size the air box around the body.

**Steps.**

1. Under **Domain & Refinement** set "Upstream (chords)" and "Downstream (chords)".
2. Read the line "Domain: X mm upstream · Y mm downstream".
3. Enter the "Material point (checked before meshing)": X, Y, Z in the project unit, inside the domain and outside the body.

**Check.** Compute the domain extents by hand and compare with the shown lines.

::: example
**CALC 31.1** · Domain extents from chords `ARITHMETIC`

Chord, the X extent of the geometry, for a body from $x = 0$ to $x = c$. Upstream margin $m_u$ chords, downstream $m_d$ chords:

$$
x_\text{min} = -m_u\,c,\qquad x_\text{max} = c + m_d\,c
$$

For $c = 1000$ mm, $m_u = 10$, $m_d = 20$:

$$
x\in[-10000,\ 21000]\ \text{mm}
$$

The upstream margin applies at the sides ($\pm Y$, $\pm Z$) too.
:::

**Why it works.** The chord is the bounding-box X extent; the flow is along +X unless you set an angle of attack (recipe 15). A body whose longest dimension is not along X gives a "chord" that is not its length, so rotate it with **Transform geometry** before meshing. A material point inside the body or outside the domain, or a domain that does not enclose a patch, is refused before any mesh run, with the field named.

### Recipe 5: Add a refinement box, sphere or cylinder `AVAILABLE`

**Goal.** Refine a region without refining the surface.

**Steps.**

1. For a box around the body: on the Geometry Workspace click **Add Refinement Box**. It spans the body plus 0.5 chords upstream and at the sides and 1.5 chords in the wake, clipped to the domain.
2. For any region: on the Mesh screen, under **Refinement zones**, click **Add Zone** and choose Box, Sphere, Cylinder or Closed surface; set the extents and "Level".
3. Remove a zone with **Remove** and confirm with **Remove zone**.

**Check.** The cell count change is the zone volume over the cube of the cell edge at its level.

::: example
**CALC 31.2** · Cells in a zone `ARITHMETIC`

Cell edge at level $L$ from base size $\Delta_0$:

$$
\Delta_L = \Delta_0/2^L
$$

Cells in a zone of volume $V$:

$$
N = V/\Delta_L^3
$$

For $V = 8.4\times10^8$ mm³, $\Delta_0 = 200$ mm, $L = 4$ ($\Delta_4 = 12.5$ mm): $N = 430\,080$.
:::

**Why it works.** Every level halves the edge and multiplies the cell count in the region by 8. A zone one level too fine can add more cells than the body's surface. The default level of a geometry box on the Mesh screen is 2.

### Recipe 6: Add distance shells around a surface `AVAILABLE`

**Goal.** Refine in bands that get coarser with distance from the surface.

**Steps.**

1. On the Mesh screen tick **Use refinement shells**.
2. Set "Shell inner distance (mm)", "Growth ratio" (greater than 1) and "Shell count" (1 to 5).
3. Read the rows: "Shell k: within d mm (x chord), level L".

**Check.** Shell $k$ reaches $d_1 r^{k-1}$ from the surface at level Max − $k$, where $r$ is the growth ratio. A shell count that would drive the level below 0 is refused; so is an estimate above 50,000,000 cells.

**Why it works.** Levels step down by one per shell, so the transition from the surface level to the base mesh is gradual. The row "Near-surface refinement (added automatically so the surface levels are reached)" is read-only. With shells off the screen reads "Refinement shells: off".

### Recipe 7: Add boundary layers `AVAILABLE`

**Goal.** Put prism layers on every wall.

**Steps.** On the Mesh screen, **Boundary layers (every wall patch)**: "Layers per wall patch" (default 3), "Expansion ratio" (1.2), "Final layer thickness (relative to cell)" (0.3), "Minimum thickness (relative to cell)" (0.1). Click **Mesh** or **Re-mesh**.

**Check.** The **Layer Coverage** table: Patch, Faces, Average layers, Layer thickness (% of requested). Less than the requested number is normal at sharp edges: the repository's wing-box run gave 2.61 average layers and 85.6 % of the requested thickness on v2406, and 2.92 and 97 % on OpenFOAM 11 (`VERIFIED`).

::: example
**CALC 31.3** · First layer and stack from the defaults `ARITHMETIC`

Thicknesses are relative to the local cell $\Delta$. First layer, three layers, ratio 1.2, final layer 0.3:

$$
t_1 = \frac{0.3}{1.2^2}\Delta = 0.2083\,\Delta
$$

Stack:

$$
t = 0.3\,\Delta\,(1 + 1/1.2 + 1/1.44) = 0.758\,\Delta
$$
:::

**Why it works.** Layer sizes follow the cell they are on, so a finer surface level gives thinner layers; $y^+$ is a result of the level (recipe 9).

### Recipe 8: Change the base cell size and read the cell estimate `AVAILABLE`

**Goal.** Choose a base size and know the background cell count before meshing.

**Steps.**

1. Mesh screen, "Mesh resolution": edit "Base cell size (mm)". The default is the largest extent divided by 2, labelled "Derived from the geometry (default)".
2. Read "Achieved background cell size: x mm along X, …" and the line "Estimated mesh: about N cells before layers, about X GB of memory to mesh".
3. Optionally compute the background count by hand.

::: example
**CALC 31.4** · Background cells and achieved size `ARITHMETIC`

Cells per axis, domain length $D_i$, base size $\Delta_0$:

$$
n_i = \lceil D_i/\Delta_0\rceil,\qquad \Delta_i = D_i/n_i
$$

Wing-box case, 250 mm: $n = (124, 81, 81)$, $\Delta = (250.000, 248.148, 249.383)$ mm, so $124\times81\times81 = 813\,564$ cells (`VERIFIED`, `docs/requirements/fixtures/wing-box.md`).
:::

**Check.** The achieved sizes match your arithmetic. The estimate was within 25 % of the real count on every recorded check (cube +3.7 %, sphere +6.4 %, cylinder +19.1 %, NACA 0012 wing +6.2 %, elongated body +6.9 %, OpenFOAM v2406, `VERIFIED`); read the real count from the log (**View log**, `mesh-run.log`) after the run.

**Why it works.** The mesh is built from whole cells, so the achieved size differs from the request on any axis whose length is not a multiple of it. Surface refinement adds about 5.72 cells per surface face in the wing-box case (59,254 added for 10,352 faces, `VERIFIED` for that case); apply it as an order of magnitude only.

### Recipe 9: Plan the first layer from a target y-plus `AVAILABLE`

**Goal.** Choose the surface level that puts the first cell centre in the wall-function range.

**Steps.**

1. Mesh screen, **y-plus calculator**: enter "Freestream speed (m/s)", "Reference length (m)", "Density (kg/m^3)", "Kinematic viscosity (m^2/s)", "Target y-plus"; click **Calculate**.
2. Read "First-layer thickness: X m".
3. Compare with the first layer that each surface level gives (recipe 7), $0.2083\,\Delta$.

::: example
**CALC 31.5** · y-plus calculator by hand `VERIFIED` against the screen's recorded values

Reynolds number, skin friction $C_f = 0.026\,Re^{-1/7}$, friction velocity, distance:

$$
Re = UL/\nu,\quad u_\tau = U\sqrt{C_f/2},\quad y = y^+\nu/u_\tau
$$

For 50 m/s, 1 m, $\nu = 1.5\times10^{-5}$ m²/s, $y^+ = 1$: $Re = 3.33\times10^6$, $C_f = 0.00304$, $u_\tau = 1.95$ m/s, $y = 7.693\times10^{-6}$ m (the GUI pass of 2026-11-18, `docs/verification/gui-pass-2026-11-18.md`).
:::

**Check.** The wizard writes wall functions, so aim for a first-cell centre at $30\le y^+\le 300$, and verify with the **y+** field in Post-Processing.

**Why it works.** The calculator's $y$ is a distance from the wall. Treat it as the first cell *centre*; a prism layer of thickness $t_1$ has its centre at $t_1/2$.

## Mesh quality

### Recipe 10: Read the mesh-quality table `AVAILABLE`

**Goal.** Tell whether a mesh may be solved.

**Steps.** After **Mesh**, read the table, columns Check, Value, Limit and Status:

| Check | Limit |
|---|---|
| Non-orthogonality | max 70 |
| Skewness | max 4 |
| Aspect ratio | max 1000 |
| Min volume | > 0 |
| Volume ratio | min 0.01 |
| Named patches | 0 failed |
| Other checkMesh checks | 0 failed |

: Gate checks and limits {#tbl:rec-gate}

*Source: Mesh Workspace requirements and screen source. Advisory rows (Face tets, Cell determinant, Concave cells, Interpolation weight) read "Pass (advisory)" and never fail the gate.*

**Check.** The status of every gate row reads Pass. The repository's real sheared v2406 mesh gave non-orthogonality 80.5 and maximum skewness 6, both failing (`VERIFIED` for that mesh).

**Why it works.** Click a failed row: the viewport reads "Highlighting N failed cells in the viewport." so you can see where. If Named patches fails, Case Setup stays locked ("Case Setup stays locked until every named patch has faces in the mesh.") and there is no override.

### Recipe 11: Fix a skewness failure `AVAILABLE`

**Goal.** Bring a failed skewness or non-orthogonality value under its limit.

**Steps.**

1. Click the failed row and look at where the highlighted cells are.
2. If the card **Suggested Fix** appears ("Non-orthogonal cells are at a sharp feature: add a refinement level at sharp features (level a → b)."), click **Apply and Re-mesh**.
3. For skewness, which has no suggested fix, take one of these in order: raise the surface level around the highlighted cells; remove thin features of the surface with **Wrap Surface** at a coarser resolution; correct the STL (sliver triangles) outside the application and re-import.
4. Re-mesh and re-read the table.

**Check.** The value falls below the limit. Record the sequence in the project: the mesh run is written to the change history ("Mesh run resolution: …").

**Why it works.** Skewed cells arise where the snapped surface cuts a cell at a shallow angle; a smaller cell there, or a smoother surface, reduces it. If two attempts fail, override (recipe 12) with an honest justification rather than a third unrecorded attempt.

### Recipe 12: Override the quality gate with a justification `AVAILABLE`

**Goal.** Solve on a mesh that fails a gate check, with the decision on record.

**Steps.**

1. Click **Override…** (not offered when Named patches fails).
2. In "Override mesh-quality gate?" type a "Justification". An empty one is refused: "Enter a one-line justification before overriding."
3. Click **Override and Solve**, or **Cancel**.

**Check.** The screen reads "Case Setup is unlocked." History & Trust has a new entry of kind `mesh_quality_override` with your text.

**Why it works.** The gate exists to stop a solve that will probably diverge or mislead. The override is allowed because a reviewer may accept a marginal cell far from the region of interest, and the justification is what the reviewer reads.

## Case Setup

### Recipe 13: Set the inlet from a Reynolds or Mach number `AVAILABLE`

**Goal.** Turn a target nondimensional number into "Inlet velocity (m/s)".

**Steps.** Compute $U$ (or use the flow condition calculator), enter it in Case Setup step 2, **Boundary Conditions**.

::: example
**CALC 31.6** · Speed from $Re$ and from $M$ `ARITHMETIC`

From the Reynolds number on length $L$:

$$
U = \frac{Re\,\nu}{L}
$$

For $Re = 3\times10^6$, $\nu = 1.5\times10^{-5}$ m²/s, $L = 1$ m: $U = 45$ m/s (148 ft/s).

From the Mach number $M$ and the speed of sound $a$ (340 m/s, assumed):

$$
U = M\,a
$$

For $M = 0.15$: $U = 51$ m/s (167 ft/s).
:::

**Check.** $M$ should be below about 0.3 for the incompressible solver to be appropriate (a convention, not a limit the application enforces).

**Why it works.** $Re$ is set by the speed and the viscosity together. At Case Setup's start, **Physics** and **Solver family** choose between steady and transient incompressible RANS, steady and transient compressible RANS and transient incompressible laminar; use a compressible family when $M$ exceeds about 0.3. Under **Flow condition calculator** you can give altitude and "Speed given as" Velocity, Mach number or Reynolds number instead of computing $U$ by hand. The inlet direction follows the angle of attack and sideslip (recipe 15).

### Recipe 14: Set the turbulence at the inlet `AVAILABLE`

**Goal.** Write inflow turbulence from an intensity and a length scale.

**Steps.** In step 2, set "Turbulence intensity (%)" and "Turbulence length scale (m)" (default $0.07\times$ chord, shown as "Default: 0.07 × chord (… m)"), "Kinematic viscosity (m^2/s)" (default 1.5e-5, "Default: air at 20 °C") and the "Turbulence model" (kEpsilon or kOmegaSST).

::: example
**CALC 31.7** · Inlet $k$, $\varepsilon$, $\omega$ and viscosity ratio `ARITHMETIC`

$$
k = \tfrac32 (U I)^2,\quad
\varepsilon = \frac{C_\mu^{3/4}k^{3/2}}{\ell},\quad
\omega = \frac{\sqrt{k}}{C_\mu^{1/4}\ell},\quad
\frac{\nu_t}{\nu} = \frac{k}{\omega\nu},\quad C_\mu = 0.09
$$

For $U = 45$ m/s, $I = 0.5\,\%$, $\ell = 0.001$ m: $k = 0.0759$ m²/s², $\omega = 503\ \text{s}^{-1}$, $\nu_t/\nu = 10$.
:::

**Check.** Compute $\nu_t/\nu$. The default length scale on a 1 m chord with 1 % intensity gives about 1,400, which is far above clean-flow values ([Example 2](33-example-airfoil-2d-naca0012.md)).

**Why it works.** The wizard writes $k$ and $\varepsilon$ or $\omega$ from these formulas, so the three numbers are fixed by two inputs.

### Recipe 15: Set an angle of attack and sideslip `AVAILABLE`

**Goal.** Flow at angle $\alpha$ (and sideslip $\beta$) to the body.

**Steps.**

1. Case Setup step 2, **Boundary Conditions**: enter "Angle of attack (deg)" and "Sideslip angle (deg)". The inlet velocity is shown as the vector $U(\cos\alpha\cos\beta,\ \sin\beta,\ \sin\alpha\cos\beta)$.
2. In **Monitor forces and moments** leave "Force axes follow the inflow (alpha, beta)" ticked (the default): drag is along the flow, lift is $(-\sin\alpha, 0, \cos\alpha)$ and "Pitch axis (lift x drag)" is derived. Untick it to type "Drag direction (x, y, z)" and "Lift direction (x, y, z)" yourself.

**Check.** A symmetric body at $\alpha = 0$ gives zero lift. At $\alpha = 4^\circ$ and 10 m/s the inlet vector reads (9.976, 0, 0.698).

**Why it works.** The convention is x downstream, y span, z up: positive $\alpha$ turns the flow from +x toward +z, so lift is +z; positive $\beta$ turns it toward +y. The body is not rotated, so one mesh serves every angle. The vector above is $10(\cos 4^\circ, 0, \sin 4^\circ)$, ARITHMETIC.

### Recipe 16: Add force and moment monitors `AVAILABLE`

**Goal.** Get $C_D$, $C_L$, $C_m$ and their histories.

**Steps.**

1. Case Setup step 2: tick **Monitor forces and moments** (off by default).
2. Fill "Moment centre X/Y/Z" (project unit), "Freestream density (kg/m^3)", "Reference length" (unit) and "Reference area" (unit^2). The drag and lift directions follow the inflow when "Force axes follow the inflow (alpha, beta)" is ticked (recipe 15); untick it to enter them.
3. On Run & Monitor, read the "Force coefficients" plot (Cl, Cd, Cm). For an automatic stop, tick **Stop on monitored quantity**, choose "Quantity" (Cl, Cd or Cm), set "Tolerance (%)" and "Window (iterations)", click **Apply**.

**Check.** One unit of coefficient equals $q\,A_\text{ref}$ in force ([Example 2](33-example-airfoil-2d-naca0012.md): about 6,202 N for a 5 m² wing at 45 m/s, `ARITHMETIC`). A value a million times too large is an area entered in the wrong unit.

**Why it works.** The monitors are written into the case (force coefficients with `magUInf` equal to the inlet speed). The stop rule ends the run when the coefficient changes by less than the tolerance over the window; it judges one number, not the residuals. With monitoring off, Post-Processing says "Force and moment monitoring was off for this run. Turn it on in Case Setup and solve again."

## Running

### Recipe 17: Run on N cores `AVAILABLE`

**Goal.** Use more than one core.

**Steps.** Mesh screen, "Parallel core count" (default physical cores − 1; 1 is serial). Run & Monitor, **Run settings**, "Core count" (1 to 256, same default). Click **Mesh** or **Run** (F5).

**Check.** The mesh status passes through "Running decomposePar" and "Running reconstructParMesh"; the solver status shows "Decomposing the case…" and "Reconstructing the final time…".

**Why it works.** The case is decomposed, solved in parallel and reconstructed automatically. A count above the physical cores slows the run. The repository's 4-core full pipeline on the wing box matches plain `checkMesh` on both OpenFOAM lines (`VERIFIED`).

### Recipe 18: Stop a run gracefully and resume `AVAILABLE`

**Goal.** Pause without losing the run.

**Steps.**

1. Click **Stop** (Shift+F5). The status reads "Status: Stopping the solver…", then "Status: Stopped (resumable)".
2. Click **Resume** to continue from the latest written time, or **Kill now** to end the processes immediately.

**Check.** The Run History row reads Stopped. After Resume the iteration count continues from where it stopped.

**Why it works.** The written case starts from the latest time and writes every iteration, so no work is lost. Kill now can leave a partly written last time; Stop is the clean path.

### Recipe 19: Export a case and run it from a WSL terminal `AVAILABLE`

**Goal.** Run the case outside the application, for a comparison or on another machine.

**Steps.**

1. Choose **File > Export Case…** and pick a folder (the suggested name is `<project name>-case`). The export holds the inputs and mesh, no run results, plus an `Allrun` script and a `README.txt`. Without a case on disk the menu item reports "Nothing to export yet: this project has no case." The same export is available as `orion export-case <CASE> <DEST>`.
2. Copy the folder into the Linux file system of the distribution for speed (for example `cp -r /mnt/c/Users/<you>/Documents/MyCase-case ~/case`).
3. In the WSL terminal source the installation's environment (`source <install>/etc/bashrc`; Settings > OpenFOAM shows the installation) and run `./Allrun` (or `sh Allrun`). It works with OpenFOAM v2406 and OpenFOAM 11.

**Check.** The last row of `postProcessing/…/coefficient.dat` (OpenFOAM 11: `forceCoeffs.dat`) agrees with the application's figure to the last digits of a converged run.

**Why it works.** The export is a complete OpenFOAM case; the application adds nothing hidden. The project's own case folder is `<project name>.case` next to the project file, and the application reuses it when you mesh or solve again, so export before you change the project if you want to keep a state.

### Recipe 20: Run a headless sweep `AVAILABLE`

**Goal.** Run several variants unattended.

**Steps.** Write a sweep file (`project`, `base_case`, `concurrency`, optional `case_timeout_minutes`, `cores_per_case` and `memory_cap_gb`, one `[[combinations]]` row per case), then:

```text
orion run-script sweep.toml --headless --openfoam Ubuntu:v2406
```

**Check.** stdout has one `case-000N: completed|failed` line per case; exit code 0 means every case completed (converged or not), 1 any failure, 2 an invalid file.

**Why it works.** Each row is applied to a copy of the base case. The sweepable parameters are `end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`, `alpha_deg`, `beta_deg` and `inlet_speed`. [Example 6](37-example-reproducible-study-headless.md) is the reference.

### Recipe 21: Sweep over angle of attack and export a polar `AVAILABLE`

**Goal.** A polar: $C_L$ and $C_D$ against $\alpha$.

**Steps.**

1. In the GUI: on the Case Setup tab open the Parameters section, add a parameter of type "Angle of attack (alpha)", then in the Study matrix add a factor with values such as `0, 4, 8` (or `start:stop:count`) and click **Run study**. The study needs a written case and a mesh; it copies the case to `<project>.study\case-NNN`, sharing one mesh, and queues the cases in the Run queue of Run & Monitor. **Study results** collects the outcome and **Export results (CSV)…** saves it.
2. From the command line: write a sweep file with one row per angle (`alpha_deg = 0`, `alpha_deg = 4`, …), run it (recipe 20), then run `orion export-polar --out <folder> <variants folder>`. It writes `polar.csv`, `polar.json` and `aero_cfd.toml` using the mean of the last 50 force-coefficient samples of each case.

**Check.** Each variant folder has its own `sweep_params.json`, and the angle recorded in `polar.csv` matches the angle in `0/U` of that case.

**Why it works.** The flow angle is written into the inflow and the force axes, so one mesh serves the whole polar. [Example 2](33-example-airfoil-2d-naca0012.md) walks through both routes.

### Recipe 21a: Compare two runs or branch a case `AVAILABLE` (command line)

**Goal.** Say how two cases differ, or start a variant of a case without touching the original.

**Steps.** `orion compare <case1> <case2> --out diff.vtu` prints `<field> max_abs <m> rms <r>` for each field and writes the difference for ParaView; in Post-Processing the **Compare with another run** control shows two runs together. `orion branch-case <case> --out <dir> --set speed=20` copies a case and changes named values (speed, alpha, beta, end_time, delta_t, write_interval, kinematic_viscosity).

**Check.** Comparing a case with itself prints zeros.

**Why it works.** Both commands read and write plain OpenFOAM files, so a branch is an ordinary case you can open or solve with any tool.

### Recipe 21b: Average a transient run and find its dominant frequency `AVAILABLE`

**Goal.** Mean and shedding frequency of an unsteady case.

**Steps.** Choose a transient solver family in Case Setup and run. On Run & Monitor, set "Averaging start (transient run)" ("Average from (s)") after the start-up transient, and read "CL spectrum: peak at X Hz (amplitude Y)". From the command line, `orion average <case> --from <T> --field U --probe 0 --component x` prints the mean and RMS, and `orion spectrum <case> --field p --probe 0 --out spectrum.csv` prints `peak_hz` and `peak_amplitude`.

**Check.** The mean does not move when you move the start time later.

**Why it works.** Start-up transients bias a mean; dropping them leaves the statistically steady part. See [Example 3](34-example-bluff-body-3d.md).

## History and trust

### Recipe 22: Suppress a change `AVAILABLE`

**Goal.** Remove the effect of one earlier edit.

**Steps.** On History & Trust, click **Suppress this change** on the row; confirm "Suppress change #N?" (Cancel is the default). If a dialog names dependent changes, read it, then **Suppress them all** (or, for a Case Setup edit, **Resolve and Suppress**) or **Cancel**. To undo, click **Restore this change**.

**Check.** The report above the table ("Change #N suppressed — case rebuilt" or "Suppressed change #N.") lists "Fields changed as a result:" as Field and Before → After. It should account for every change.

**Why it works.** The case is rebuilt by replaying every recorded change except #N. The suppression is a new row; nothing is deleted. Rows that cannot be suppressed say why in the Status column. Suppressing a geometry, patch, domain or mesh-setting edit marks the mesh out of date.

### Recipe 23: Roll back to change #N and undo `AVAILABLE`

**Goal.** Return the whole case to the state after an earlier change.

**Steps.** Click **Roll back to here** on change #N and confirm with **Roll back** (Cancel is the default). The later changes stay listed, marked "Rolled back", and a new row reads "Rolled back to change #N". Click **Undo rollback** on that row to return to the state before the rollback; it is offered until you make the next edit.

**Check.** A state comparison finds 0 differences from the target state (TOR-06-emazp5M, TOR-06-q2GCtyK).

**Why it works.** A snapshot of the case is kept after each recorded change, and the roll-back restores it. The mesh is marked out of date if the rollback changes anything it was built from, and the solver refuses to run until you click **Mesh** (TOR-06-CGM1u0g).

### Recipe 24: Attach the credibility record to a report `AVAILABLE`

**Goal.** State in the report what has and has not been shown.

**Steps.** History & Trust: select the run, click **View Credibility Record**, read the four items (Mesh convergence (GCI), Iterative convergence, Code verification basis, Validation basis), choose a basis from the library only if it is true for the case, click **Attach to Report**. The toast reads "Credibility record attached to the report." Before attaching, you can record the "Intended use and acceptability criteria" and list assumptions with **Add assumption**. In Post-Processing, check the Report Preview, then **Export Report…** (Ctrl+E). From History & Trust, **Export V&V report…**, **Export validation and analysis report…** and **Export evidence package…** write the supporting files; `orion import-evidence` checks and re-opens a package.

**Check.** An item that has not been done reads "Not Done" with a reason. With no run the card reads "No runs yet — run the solver to create a credibility record."

**Why it works.** The record is computed from what exists; it never fills an item for you. Library entries carry tolerances (for example, the Roache grid convergence data set: 1 % on the GCI and observed order).

### Recipe 25: Recover after a crash `AVAILABLE`

**Goal.** Resume work after the application or machine stopped unexpectedly.

**Steps.** Launch ORION. A dialog "Recover Project?" offers **Recover** (the default) and **Discard**. A banner lists anything that could not be recovered.

**Check.** The geometry, patches, domain and Case Setup values are as at the last autosave. The autosave interval is in Settings > General, "Autosave interval (seconds)", from 1 to 60, default 60. You can also restore one of the last 10 autosaves or 5 explicit saves; save explicitly with **File > Save** (Ctrl+S).

**Why it works.** The project autosaves in segments. A crash costs at most the interval.

**Settings recipe, for completeness.** Choose the OpenFOAM installation in Settings > OpenFOAM: pick the distribution and version, **Browse…** for a path, **Refresh**, **Save**. A single detected installation is chosen automatically. If none is chosen, the application says "No OpenFOAM installation is chosen. Open Settings > OpenFOAM to choose one."
