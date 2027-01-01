---
title: Quick start - from an STL file to a residual plot
---

# Quick start: from an STL file to a residual plot {#sec:quickstart}

This chapter walks through one complete run, click by click. At the end you will have meshed a simple box in a wind tunnel, solved the flow around it, and watched residuals and force coefficients plot while the solver ran.

Plan on about 15 minutes of your time, plus the time the mesher and solver take. The settings below are deliberately coarse so the whole run stays short. The result is a learning exercise, not an engineering answer.

::: note
This chapter needs nothing but Notepad: you create a tiny STL file yourself. It is a box 1000 mm (39.4 in) long in the flow direction, 100 mm (3.9 in) high and 200 mm (7.9 in) wide. This is the same box the project's own validation runs use.
:::

## Before you start

You need:

- ORION running (Chapter 2).
- An OpenFOAM installation chosen in **File > Settings…** (Chapter 2, Step 5). If ORION found exactly one, it chose it already. If a banner later says `No OpenFOAM installation is chosen.`, go back and finish that step.
- Notepad, to create the STL file.

## Step 1: Create the test geometry

1. Open Notepad.
2. Paste the following text exactly. It lists 12 triangles, two per face of the box. The coordinates are in millimetres.

   ```
   solid wingbox
   facet normal -1 0 0
    outer loop
     vertex 0 0 0
     vertex 0 0 200
     vertex 0 100 200
    endloop
   endfacet
   facet normal -1 0 0
    outer loop
     vertex 0 0 0
     vertex 0 100 200
     vertex 0 100 0
    endloop
   endfacet
   facet normal 1 0 0
    outer loop
     vertex 1000 0 0
     vertex 1000 100 0
     vertex 1000 100 200
    endloop
   endfacet
   facet normal 1 0 0
    outer loop
     vertex 1000 0 0
     vertex 1000 100 200
     vertex 1000 0 200
    endloop
   endfacet
   facet normal 0 -1 0
    outer loop
     vertex 0 0 0
     vertex 1000 0 0
     vertex 1000 0 200
    endloop
   endfacet
   facet normal 0 -1 0
    outer loop
     vertex 0 0 0
     vertex 1000 0 200
     vertex 0 0 200
    endloop
   endfacet
   facet normal 0 1 0
    outer loop
     vertex 0 100 0
     vertex 1000 100 200
     vertex 1000 100 0
    endloop
   endfacet
   facet normal 0 1 0
    outer loop
     vertex 0 100 0
     vertex 0 100 200
     vertex 1000 100 200
    endloop
   endfacet
   facet normal 0 0 -1
    outer loop
     vertex 0 0 0
     vertex 0 100 0
     vertex 1000 100 0
    endloop
   endfacet
   facet normal 0 0 -1
    outer loop
     vertex 0 0 0
     vertex 1000 100 0
     vertex 1000 0 0
    endloop
   endfacet
   facet normal 0 0 1
    outer loop
     vertex 0 0 200
     vertex 1000 0 200
     vertex 1000 100 200
    endloop
   endfacet
   facet normal 0 0 1
    outer loop
     vertex 0 0 200
     vertex 1000 100 200
     vertex 0 100 200
    endloop
   endfacet
   endsolid wingbox
   ```

3. Choose **File > Save As**, set **Save as type** to **All files**, name the file `wing-box.stl` and save it in your Documents folder.

**How you know it worked.** The file is 12 `facet` blocks long and ends with `endsolid wingbox`.

## Step 2: Create a project

1. Start ORION. The window opens on the **Geometry** tab and shows `No geometry imported yet.`. On the very first start a five-card tour opens: choose **Skip tour**.
2. On the 3D Viewport panel, click **New Project**, or press Ctrl+N.
3. In the **New Project** dialog, type `Quickstart` in **Project name**.
4. Set **Units** to `mm`.
5. Click **Create**.

**Expected result.** The dialog closes and the window title reads `ORION — Geometry Workspace`. A file `Quickstart.orion.json` now exists in your Documents folder. ORION chooses the folder itself and does not ask. The OpenFOAM case will live beside it, in `Quickstart.case`.

If the dialog shows `Enter a project name.`, the name field was empty. If it shows `A project named 'Quickstart' already exists...`, you have run this chapter before: choose a different name or open the old project with **File > Open Project…**.

## Step 3: Import the geometry

1. Click **Import Geometry…**.
2. In the file dialog, pick `wing-box.stl`.

**Expected result.** A brief `Importing geometry…` message, then the Populated view with these lines:

- `wing-box.stl · 12 triangles`
- `Watertight check: 0 open-edge loops`

The **Model Tree** at the left lists the same file and its checks.

A **Repair** button appears only if the count is above zero. With the file above it is zero, so no repair is needed.

If you see `Could not import this file: unsupported format. Choose an STL or STEP file.` the file does not end in `.stl`, `.step` or `.stp`. Rename it and import again.

## Step 4: Name the surface

The mesher refines and treats as a wall only a surface that has a patch name. Give the whole box one name.

1. In the 3D view, drag a rectangle that completely encloses the box (the line under the view says `Drag a rectangle to box-select faces (top view); right-click to name them.`). The text below the view reads `12 face(s) selected`.
2. Click **Name as patch…**.
3. In the **Name as patch** dialog, type `wing` in **Patch name** and click **Create**.

**Expected result.** The **Patch types** section lists `wing — 12 face(s)` with the type **Wall**, and the Model Tree shows `Patch 'wing' (12 faces)`. Leave the type at **Wall**: Case Setup starts from it.

::: tip
If the selection count is not 12, repeat the drag, starting outside one corner of the outline and ending outside the opposite corner. Every face whose centre falls in the rectangle is selected, at all depths, including the faces on the far side. Press F to fit the model in the view first.
:::

## Step 5: Check the domain and the material point

The **Domain & Refinement** section already holds sensible defaults.

1. Leave **Upstream (chords)** at `10` and **Downstream (chords)** at `20`. The line below reads `Domain: 10000.00 mm upstream · 20000.00 mm downstream`. One chord is the box length along X, which is 1000 mm.
2. Under **Material point (checked before meshing)**, check that **X** reads `-5000`, **Y** `50` and **Z** `100`. ORION placed it there when the box was imported: halfway between the upstream face of the domain and the box, level with the box's centre. These boxes are drag values: double-click one to type a number, then press Enter.

The material point tells the mesher which region is air. It must lie in the air, inside the domain and outside the box.

**Expected result.** No red text appears. If you move the point into the box, the next step shows `Cannot mesh: the material point is inside the geometry, so the wrong region would be meshed.`

## Step 6: Mesh

1. Click the **Mesh** tab. The screen shows `No mesh generated yet.`.
2. Under **Mesh resolution**, the **Base cell size (mm)** is `500` and is labelled `Derived from the geometry (default)`. Keep it.
3. Under **Surface refinement**, change **Min level (wing)** to `4` and **Max level (wing)** to `4`. The derived value is `6`, which is accurate but produces a much larger mesh than this exercise needs.
4. Leave **Parallel core count** at its default.
5. Click **Mesh**.

**Expected result.** `Generating mesh…` appears with a spinner, and the current program is named in `Running <program>`: first `blockMesh`, then `decomposePar`, `snappyHexMesh`, the reconstruct step, and `checkMesh`. After a minute or two the screen shows the viewport and the **Mesh Check** table.

If it fails: `Mesh generation failed: <program> exited with an error.` appears with **View log**. Click it to open `mesh-run.log` in Notepad and read the end of the file. Chapter 21 and Chapter 50 explain the common causes.

### Read the Mesh Check table

The table lists each check with its value, its limit and a status. For this box you should see **Named patches** pass, meaning `wing` has faces in the mesh. The rows for Non-orthogonality, Skewness, Aspect ratio and Volume ratio should pass as well.

The **Other checkMesh checks** row can fail on a mesh made by snappyHexMesh. If any row fails, you have two choices:

- Click **Apply and Re-mesh** in the **Suggested Fix** card, if one is shown.
- Click **Override…**, type a short sentence in **Justification** (for example `Quickstart exercise, accuracy not needed`) and click **Override and Solve**. The override is recorded in the change history.

**Expected result.** The text `Case Setup is unlocked.` appears. The **Case Setup** tab is no longer grey.

::: warning
Do not override a quality check on a mesh you intend to publish or rely on. The override exists so you can proceed knowingly. It does not make the mesh better. No override is offered when a named patch has no faces; fix the resolution instead.
:::

## Step 7: Set up the case

1. Click the **Case Setup** tab. Leave the **Physics** answers as they are (incompressible, steady, RANS), open the **Solver family** list and choose **Steady incompressible RANS (simpleFoam)**.
2. **Step 1 of 4: Patch Roles.** The rows start with the roles the geometry implies: `domainInlet` is **Inlet**, `domainOutlet` is **Outlet**, the four other `domain…` faces are **Freestream** and `wing` is **Wall**. Check them and click **Next**.
3. **Step 2 of 4: Boundary Conditions.** Fill in:
   - **Inlet velocity (m/s)**: `20` (44.7 mph)
   - **Turbulence intensity (%)**: `1`
   - **Turbulence length scale (m)**: leave the default, `Default: 0.07 × chord (0.07 m)`
   - **Kinematic viscosity (m^2/s)**: leave the default, `Default: air at 20 °C`
   - Tick **Monitor forces and moments** and fill in the fields that appear:

     | Field | Value |
     |---|---|
     | Moment centre X (mm) | `500` |
     | Moment centre Y (mm) | `50` |
     | Moment centre Z (mm) | `100` |
     | Freestream density (kg/m^3) | `1.225` |
     | Reference length (mm) | `1000` |
     | Reference area (mm^2) | `20000` |
   Leave **Force axes follow the inflow (alpha, beta)** ticked and **Angle of attack (deg)** and **Sideslip angle (deg)** at `0`. The drag direction is then `(1, 0, 0)` and the lift direction `(0, 0, 1)`, shown as text under the check box.

   - Leave **Turbulence model** as `kEpsilon`. Click **Next**.
4. **Step 3 of 4: Numerics.** Leave the defaults and click **Next**.
5. **Step 4 of 4: Review.** Read the summary. Click **Write case**.

**Expected result.** The text `Case written — no manual dictionary edit required.` appears, and the **Run & Monitor** tab becomes available.

If **Write case** is greyed out, the screen lists the fields to fix under `Write case is unavailable until every step is valid. Go Back and fix:`. If a vector is rejected, type three numbers separated by spaces, for example `1 0 0`.

## Step 8: Run and watch the residuals

1. Click the **Run & Monitor** tab. It shows `No run started yet.`.
2. Under **Run settings**, tick **Stop on monitored quantity**. Set **Quantity** to `Cd`, **Tolerance (%)** to `1` and **Window (iterations)** to `50`. Click **Apply**.

   This makes the run stop and count as converged when Cd stays within 1 % over 50 iterations. Without it, the run goes to the 1000-iteration limit the case file sets.
3. Click **Run**.

**Expected result.** `Starting solver…` appears, then `Iteration N · Status: Running`. The **Residual vs Iteration** plot fills with one curve per solved field, and the **Force coefficients** plot starts to show Cl, Cd and Cm. Both update as the solver writes data.

You can click **Stop** at any time. The run then reads `Status: Stopped (resumable)`, and **Resume** continues from the last written time.

**How you know it finished.** The status line reads `Status: Converged`. ORION then opens the **Post-Processing** tab by itself. If it ends with `Status: Finished (not converged)` the run reached the iteration limit without meeting the criterion. The plots are still valid, and you can click **Run** again.

::: note
**Post-Processing stays Empty unless the run converges.** The tab loads results only when the latest run is `Converged`. After `Finished (not converged)`, `Failed` or `Stopped` it shows `No converged run to inspect yet.` and the button `Go to Run`. Run longer, or set a monitored-quantity stop rule, until the status reads `Converged` (Chapter 23).
:::

## Step 9: Look at the result

1. On **Post-Processing**, read the line `Run 1 · Converged at iteration N`.
2. Click **Add Cut Plane**. A coloured field appears. Use **Colour by** to change the field.
3. Click in the viewport to read a value at that point. **Pick plane centre** reads the value at the middle of the plane.
4. Open **Force Breakdown** to see the pressure, viscous and total force on `wing`.
5. Click **Export Report…**, choose a folder, keep the file type **PDF report** or pick **Text report**, and open the file it writes.

**Expected result.** `Report written to <name> in the folder you chose.`

## Step 10: See what was recorded

Click **History & Trust**. The table lists every change you made on **Case Setup**, with old value, new value and UTC time. The mesh run and any override are recorded too. This is the audit trail of your run. Chapter 25 explains it.

## Step 11: Save the project

Press Ctrl+S (**File > Save**). Until you do, the window title starts with `*` and the status bar says `Autosave: unsaved changes, copy every 60 s`: ORION writes recovery copies into a `recovery` folder beside the project, but only **Save** writes the project file itself.

## What you did and where it is

| What | Where |
|---|---|
| The project | `Documents\Quickstart.orion.json` and its companion files |
| The OpenFOAM case | `Documents\Quickstart.case`, beside the project file |
| Run logs | In the case folder, one `<run-id>.log` per run, and `mesh-run.log` for meshing |
| The change history and run history | `Documents\Quickstart.history.jsonl` and `Documents\Quickstart.runs.json` |
| The exported report | The folder you chose in the dialog |

: What you did and where it is. {#tbl:03-1-what-you-did-and-where-it-is}

::: note
The case is a normal OpenFOAM case. To run it by hand, choose **File > Export Case…**: it writes a clean copy with an `Allrun` script that runs from a plain WSL terminal (Chapter 26).
:::

## Where to go next

- Chapter 20 to 25 describe each screen in full.
- Chapter 26 shows how to repeat runs with different parameters from a script, with no window, and Chapter 37 does it end to end.
- If something went wrong, search Chapter 50 for the exact message text.
