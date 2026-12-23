---
title: "S-05 Post-Processing"
---

# S-05 Post-Processing {#sec:s05}

The **Post-Processing** tab (page heading `Post-Processing`) loads the result of a converged run and lets you colour the mesh by a field, step through the stored times, cut it with a plane, draw vectors, contours, an iso-surface, streamlines or a volume rendering, read values at a point or along a line, read forces per patch, compare two runs, check the results for non-physical values, and export data, pictures, animations and a report.

## Purpose

- Colour the mesh by any raw or derived field, with your own colour map and range.
- Step or play through the stored times.
- Place a cut plane and probe values on it; draw vectors and contours on it.
- Show an iso-surface, streamlines or a volume rendering of a field.
- Plot a field along a line.
- Read pressure, viscous and total forces and moments per wall patch, in body, stability or wind axes.
- Check the wall treatment and look for non-physical values.
- Compare two runs on the same mesh.
- Export the report (PDF or text), VTK, per-cell CSV, a picture and PNG animations.

## When results load

The tab loads results in these cases only.

| Situation | Result |
|---|---|
| The latest run of this case is `Converged` | The case loads. Opens by itself when the run converges. |
| The latest run is `Running`, `Failed`, `Stopped` or `Finished (not converged)` | The Empty state. |
| There is no run record for this case, but the case folder holds result times (a run made outside ORION) | The case loads. The run line says `Run outside ORION (not in this project's Run History) · final time <t>`. |
| Otherwise | The Empty state. |

The results of a parallel run that exist only in the `processor*` folders are not an error you must fix by hand: the Error banner offers **Reconstruct results**, which reconstructs the final time and loads it (`Reconstructing the final time of the parallel results…`).

: When results load. {#tbl:24-1-when-results-load}

::: note
A run that ends `Finished (not converged)` is not shown here, even though its fields exist on disk. Use the monitored-quantity rule or more iterations to reach `Converged` (Chapter 23). This restriction was read from the program.
:::

Each time you enter the tab it checks again.

## Reading limits

ORION reads the result with its own reader, not with OpenFOAM. The reader needs:

- ASCII files (`writeFormat ascii`),
- uncompressed files (no `.gz`),
- results at the case root (a parallel run must have been reconstructed; ORION does this for its own runs, or use **Reconstruct results**),
- `constant/polyMesh` and a final time directory above 0.

Large cases load fields lazily: per-cell derived fields are computed only when you select them. The live field view on Run & Monitor (Chapter 23) uses a **Low-quality view (at most 25 percent of the cells)** checkbox and a **Follow latest time** checkbox.

The reader errors in "Messages" name the file and the fix.

## States

| State | What you see |
|---|---|
| **Empty** | `No converged run to inspect yet.` and the button `Go to Run`. |
| **Loading** | `Loading fields…`, a spinner, and `Elapsed: N s`. **Cancel** appears after 10 seconds. |
| **Error** | A banner with the problem, the next action and **Retry**. |
| **Populated** | The controls and views described below. |

: Screen states. {#tbl:24-2-states}

![The Empty state.](img/screens/s05-post-empty-dark.png){#fig:s05-empty width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

![The Populated state: the pressure p on the section, with its colour legend and the field summary.](img/screens/s05-post-populated-dark.png){#fig:s05-populated width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

![The velocity magnitude |U| chosen under Colour by, zoomed in with the wheel.](img/screens/s05-post-field-dark.png){#fig:s05-field width=90% fig-alt="Post-Processing with Colour by set to |U|: the 2D section coloured from dark blue to yellow, faster flow in yellow above and below the body, and the legend |U| [m/s] from 0.9 to 59.4."}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

## Anatomy of the Populated state

From top to bottom:

1. When the mesh is out of date, the notice `Mesh out of date` (Chapter 25).
2. The time controls: **Step back**, **Play** / **Pause**, **Step forward** and the **Time** slider over the stored times, with `Time <t> (<n> of <N>)`.
3. Buttons **Add Cut Plane**, **Export Report…** (hover text `Ctrl+E`), **Pick plane centre**, **Export VTK…**, **Export CGNS…**, **Export cell values…**, **Export image (PNG)…**, **Export animation…**, **Export study animation…**, **Reload Results**.
4. The fold **Compare with another run**.
5. The run line, for example `Run 1 · Converged at iteration 312`, then any warning or report status.
6. The view options, under a search box (**Show advanced options** reveals more): **Colour** (**Colour by**, **Colour range**, **Colour map**), **Cut plane**, **Iso-surface**, **Volume rendering** and **Streamlines**.
7. The 3D viewer with the coloured mesh (@sec:tour-viewer), and below it the colour bar, the cut plane line `Cut plane: z = <value> m`, and the hint `Click a point in the viewport to read a field value there.`
8. The point readout, when a point is picked, with the sampling note.
9. `Fields at time <t> (final time directory)` with one summary line per field.
10. The non-physical value check (a fold headed by its verdict).
11. **Report Preview**.
12. The list **Field** for derived fields.
13. The folds **Force Breakdown**, **Wall treatment check**, **Surface pressure force** and **Plot Over Line**.

## Procedure: colour, cut and probe

1. Open **Post-Processing** (it opens by itself after a run converges).
2. Choose a field in **Colour by**. The mesh recolours and the legend shows the range.
3. Click **Add Cut Plane**. A plane normal to Z is placed at the middle of the mesh bounds. The line `Cut plane: z = <value> m` gives its position in metres (1 m = 3.28 ft). There is one plane. To move it, open the **Cut plane** section: choose **Normal** X, Y or Z and type the **Position (m)**, or choose **Custom** and type the **Origin (x, y, z) m** and **Normal vector (nx, ny, nz)**. A wrong entry shows its error in text next to the field.
4. Click a point in the viewport. The ray from your click is intersected with the plane, and the field value at that point is shown. If the ray misses the plane or leaves the mesh bounds, a message in the error colour says so.
5. For keyboard use, click **Pick plane centre**. It picks the centre point of the plane.

**Expected result.** A readout line with the picked point and the value, followed by `Point values are reconstructed linearly at the point from the cell whose centre is nearest it: the cell value plus its gradient times the offset.`

Without a cut plane, **Pick plane centre** says to add one first.

### Vectors, contours, iso-surface, streamlines and volume rendering

Each is a section of the view options with a checkbox and its own field choice. All are drawn from the stored results and never change the case.

| Section and checkbox | Fields | What it draws |
|---|---|---|
| **Cut plane** > **Show vectors** | **Vector field** (default `U`) | Arrows on the cut plane. |
| **Cut plane** > **Show contours** | **Contour field**, **Levels** (default 10, at most 50) | Contour lines of a scalar on the cut plane. |
| **Iso-surface** > **Show iso-surface** | **Iso-surface field**, **Iso value** | The surface where the field has the value. Empty value: the middle of the field's range; the field's range is shown as a hint. |
| **Streamlines** > **Show streamlines** | **Streamline field**, **Seed start (x y z)**, **Seed end (x y z)**, **Seed count** (default 10, at most 200) | Streamlines of a vector field from seeds along a line. |
| **Volume rendering** > **Show volume rendering** | **Volume field**, **Volume opacity**, **Opacity strength**, **Volume detail** (Draft 32, Standard 48, Fine 80 voxels) | A semi-transparent rendering of a scalar through the whole volume. |

: Field-view layers. {#tbl:24-layers}

A line under each section says what was drawn or why nothing was (for example an iso value that is not a number).

### Colour range, colour map and time

**Colour range** has three modes: **Range from the latest data** (the default), **Automatic (all times shown)** (the widest range of every time shown so far, so colours stay put while you step through time) and **Fixed** (type **Minimum** and **Maximum**; `The maximum must be larger than the minimum.` if not). **Colour map** applies to the viewport and the colour bar for any variable. The colour bar is titled with the variable and unit, for example `p (Pa)`.

The time controls step through the stored result times. **Play** shows each time for at least half a second and stops at the last. While a time loads, the previous view stays up and the line reads `Loading time <t>… (<n> of <N>)`; the cut plane, picked point and line inputs are kept. The time you step to is the one used by the field summary, the exports and the readout.

### The 3D viewer on this screen

The view is the 3D viewer of Chapter 4, with its toolbar and menus. The fields load in the background with the results and are listed by name in the viewer's **Colour** menu (`p [Pa]`, `|U| [m/s]` and so on; a vector field is shown as its magnitude). The field chosen there and the one in **Colour by** are the same: changing either changes the other. The default colour map is Viridis; the **Colour** menu also sets the **Map**, **Auto range** or your own **Min** and **Max**, **Log scale** and **Bands**. With your own range, the legend under the view reads `Colour: <field> from <min> (low) to <max> (high) <unit> (range set in the view)`, adding `log scale` or `<N> bands` when set. Choose **Solid colour** or **By patch** to see the plain surface. The viewer's own colour legend, scale bar, view cube and axis triad are under **Display**.

The viewer's **Slice** cuts through the mesh's cells, coloured by the chosen field, once the volume mesh has loaded (a moment after the fields). **Slice** and **Tools > CLIP** change the drawing only. They do not move the cut plane of **Add Cut Plane**, and a click reads values on the cut plane, not on the viewer's slice.

Enter or Space on the focused viewer picks at the centre of the view; on this screen that reads the value at the centre of the cut plane, as **Pick plane centre** does.

### Procedure: save a picture of the view

1. Set up the view: field, orientation, zoom.
2. Click **Image…** in the viewer's toolbar. Choose the **Scale** (1×, 2× or 4×) and, if wanted, **Transparent background**, then click **Save PNG…**.
3. In the dialog **Export view image**, choose a folder and a name (default `view.png`) and click **Save**.

**Expected result.** The viewer's status reads `Saved <name>`. The PNG has the scale and background chosen in the popover (@sec:tour-viewer-image). For publication pictures with other sizes, use **Render images** in ParaView (Chapter 29).

## Derived fields

The list **Field** selects one derived field. The value at the picked point appears beneath it.

| Field | Unit | Meaning |
|---|---|---|
| **Total pressure** | m²/s² (kinematic) | Static pressure plus dynamic pressure, divided by density. |
| **Vorticity** | 1/s | Magnitude of the curl of the velocity. |
| **Q-criterion** | 1/s² | Second invariant of the velocity gradient; positive in vortex cores. |
| **Wall shear stress** | m²/s² (kinematic) | Shear at the wall patches. |
| **y+** | none | Dimensionless wall distance of the first cell. |
| **Mach number** | none | Local speed over the speed of sound, for a compressible case. |

: Derived fields. {#tbl:24-3-derived-fields}

Choosing a per-cell field computes it on a background thread (`Computing <field> (N s so far)…`) with **Cancel computing**. The pressure and stress fields of an incompressible solver are kinematic: multiply by the density (for example 1.225 kg/m³, 0.0765 lb/ft³) to get pascals. y+ is OpenFOAM's own `yPlus` where available, computed from each wall's `nut` model; otherwise ORION says in a line that it is an estimate and why.

::: note
Check **y+** against the range the chosen wall function expects (about 30 to 300 for standard wall functions). The Mesh screen's y-plus calculator gives a first estimate of the first-layer thickness (Chapter 21).
:::

## Force Breakdown

Click **Force Breakdown** to expand it. The table has the columns **Patch**, **Quantity**, **Part**, **x-component**, **y-component**, **z-component**.

- **Quantity**: `Force (<unit>)` or `Moment (<unit>)`. A line above the table names the moment centre and the units.
- **Part**: `Pressure`, `Viscous` and `Total` for each patch.
- A row `Total` sums all wall patches.

Below it, **Along the case axes** shows, for each patch and the total, the drag (force along the drag direction), the lift (force along the lift direction) and the pitching moment (about the pitch axis, lift × drag). The directions come from Case Setup and are printed above the table.

| Text | Meaning | What to do |
|---|---|---|
| `Force and moment monitoring was off for this run. Turn it on in Case Setup and solve again.` | The run had no force function objects. | Turn on **Monitor forces and moments**, **Solve**, **Run**. |
| `No wall patches in this case: the Force Breakdown lists forces on wall patches only. Assign the Wall role to a patch in Case Setup, re-write and re-run the case, then click Reload Results.` | No patch has the Wall role. | Assign Wall, re-solve and re-run. |
| A message in the error colour with **Reload Results** | The force output could not be read yet. | Click **Reload Results**. |

: Force Breakdown messages. {#tbl:24-4-force-breakdown}

The wall-axis system of the table can be changed. Under the table, **Axis system** chooses body axes (the case's own x, y, z), stability axes or wind axes; for the last two type **Angle of attack alpha (deg)** and **Sideslip beta (deg)** (each between -180 and 180). **Moment centre (x, y, z) m**, **Drag direction (x, y, z)** and **Lift direction (x, y, z)** can be edited; **Apply axes** recomputes the table and **Use setup values** returns to the values of Case Setup. A line names the axes in use.

## Wall treatment check

The fold **Wall treatment check** (its heading gives the percentage of wall faces out of range) compares the y+ of each wall patch with the range its wall model needs. The table has **Patch**, **Wall model**, **Needs y+**, **y+ min to max** and **Faces out of range**. The result line tells you what to change when faces are out of range: the first-layer height on the Mesh tab, or the wall treatment in Case Setup. A patch without a wall model with a known range is listed as `not checked: no known range`.

## Surface pressure force

**Surface pressure force** integrates pressure over each wall patch itself (the sum of p × face area × outward normal, with `pRef` 0) and, when the force function object ran, shows the difference to its output in percent. It is an independent check on the Force Breakdown.

## Non-physical value check

The fold headed `Non-physical value check: …` states the verdict. It looks for temperature or density at or below zero, a Mach number above the limit, and negative `k`, `epsilon` or `omega`. Each finding names the field, the number of cells and the worst value. The Mach number is the case's `Ma` field, or is worked out from `U` and `T` for air; a case with neither has no Mach check and says so. Under it, **Mach limit** (default 5) can be changed, and **Show flagged cells in the viewport** marks the flagged cells (at most 5000 markers). The check is written into the report.

## Plot Over Line

Open **Plot Over Line**, type **Start (x, y, z) m** and **End (x, y, z) m** and the number of **Points** (a whole number of 2 or more; the defaults are a line through the middle of the mesh, 100 points), choose a **Variable** (each scalar, and each vector's magnitude and components) and click **Plot**. The plot shows the value against **Distance along the line (m)**. Points outside the mesh are reported and left out. **Export line (CSV)…** saves the samples.

## Compare with another run

Open **Compare with another run**, choose the **Other run (case folder)** with **Browse…** and click **Compare**. The other run must have the same mesh; if not, the message says what differs. The difference fields are added as `<field>_diff` (for example `p_diff`) to **Colour by**. **Cancel comparison** stops a load and **Clear comparison** removes the difference fields.

## Exports

| Button | Writes |
|---|---|
| **Export VTK…** | The mesh and the shown time's cell fields as `<case>.vtu`, for ParaView. |
| **Export CGNS…** | The mesh and the shown time's cell fields as `<case>.cgns` (cell-centred solution, a vector as X, Y and Z parts), for ParaView, Fluent and other CGNS tools. The project's marking and the configuration identity go into the file as an `OrionExportStamp` node. |
| **Export cell values…** | One row per cell: centre and every field. |
| **Export image (PNG)…** | The 3D view as a picture; if the capture fails, use the Windows Snipping Tool (Win+Shift+S). |
| **Export animation…** | One PNG per stored time, to a folder you choose. Needs at least two stored times. |
| **Export study animation…** | One PNG per study case with results (Chapter 22). Needs at least two. |
| **Export line (CSV)…** | The Plot Over Line samples. |

: Exports. {#tbl:24-exports}

VTK, CSV and animation exports run in the background with a progress line and **Cancel** (**Cancel animation** for animations).

## Report

**Export Report…** (Ctrl+E from any tab) opens a Windows Save dialog with the suggested name `<project>-report.pdf`; the filters are **PDF report** and **Text report** (`.txt`). It writes the case line, the solver, the cell count, the run line, the final time, the cut plane, the field summary, the point readout, the non-physical value check and, when attached, the credibility record (Chapter 25). It also adds the setup, mesh statistics, convergence history, the history state of the run, the configuration identity (ORION and OpenFOAM versions) and the project's handling marking (Chapter 25). The PDF includes charts of the residual history and probe pressure.

**Expected result.** `Report written to <name> in the folder you chose.`

The **Report Preview** shows the first lines exactly as written. It also shows `Residuals converged.` for a converged run.

| Message | Cause | What to do |
|---|---|---|
| `Could not export the report: the solver is unknown (<problem>).` / `Add an application entry to the case's system/controlDict, then click Export Report… again.` | The solver name cannot be read from `controlDict`. | Fix `controlDict`. |
| `Could not write the report (<error>).` / `Choose a folder you can write to, then click Export Report… again.` | The folder is not writable. | Choose another. |
| `Nothing to export yet: Post-Processing has no converged run open.` | Ctrl+E with nothing loaded. | Load a converged run. |

: Report export messages. {#tbl:24-5-report}

## The field summary

Under the viewport, `Fields at time <t> (final time directory)` lists one line per field in the final time directory. Each line gives the minimum, the maximum and the unweighted mean over all cells, with the unit of the field. Vector fields are summarised by magnitude. The form is:

`p: min 100.25 · max 101.35 · mean 100.8 Pa`

The mean is a plain average over cells, not a volume-weighted average. A coarse refinement region therefore pulls it toward the fine cells. Use the summary as a sanity check, not as a result.

| Check | What to look for |
|---|---|
| `U` maximum | Not far above the inlet speed times about 1.5 for external flow around a bluff body. A value many times the inlet speed points to a bad cell. |
| `p` range | Matches the dynamic pressure scale, $\tfrac{1}{2}U_\infty^2$ in kinematic units. |
| `nut` maximum | Not many orders above the molecular viscosity unless the flow is turbulent by design. |

: Quick checks on the field summary. {#tbl:s05-summary-checks}

*Source: engineering rules of thumb, not ORION limits. $U_\infty$ is the inlet speed in m/s (1 m/s = 2.24 mph).*

## Loading, cancel and reload

Entering the tab starts a load on a background thread, so the window stays responsive. The Loading state shows `Loading fields…`, a spinner and the elapsed time. After 10 seconds **Cancel** appears. Cancel stops the load and shows the Error state with a banner that says the load was cancelled and a **Retry** button. The case is not changed.

1. Click **Cancel** if a load runs longer than you expect.
2. Check the case folder size and the disk. Large fields on a slow disk load slowly.
3. Click **Reload Results** (or **Retry** after an error) to start again.

**Expected result.** The Populated state returns when the load finishes, or the Error banner names the file that failed.

::: note
**Reload Results** is the right action after you re-run the solver on the same project. The tab does not watch the folder for changes.
:::

## Keyboard operation

All controls are reachable with Tab and Shift+Tab, and Space or Enter presses a button. **Pick plane centre**, or Enter on the focused viewer, is the keyboard alternative to clicking a point: it reads the field at the centre of the cut plane. The viewer keys of @tbl:viewer-keys turn and fit the view. Ctrl+E exports the report from any tab (Chapter 28).

## Worked example: checking a drag value

You can verify the Force Breakdown against the Cd plot of Run & Monitor with two numbers. Define the drag coefficient as

$$C_D = \frac{F_D}{\tfrac{1}{2}\,U_\infty^2\,A_\text{ref}}$$

where $F_D$ is the total drag in the table, $U_\infty$ the inlet speed, and $A_\text{ref}$ the reference area set in Case Setup. In the kinematic units of `simpleFoam`, the density cancels. The numbers below are illustrative, not output of a real run.

1. Read the total drag from the **Total** row of **Along the case axes**, for example $F_D = 5.0$ in the units printed in the column header.
2. Take $U_\infty = 20$ m/s (44.7 mph) and $A_\text{ref} = 0.1\ \text{m}^2$ (1.08 ft^2).
3. Compute $C_D = 5.0 / (0.5 \times 400 \times 0.1) = 0.25$.
4. Compare with the last value of the Cd plot (Chapter 23). The two agree to the digits shown when the case is converged.

*Source: definition of the drag coefficient; the reference area and inlet speed come from Case Setup. Assumes the force unit in the table column header is the kinematic unit with density 1. If the header shows another unit, scale accordingly.*

If they disagree, the usual causes are a different reference area, force monitoring that used another patch set, or results from a different run. Click **Reload Results** and read the run line first.

## Workflow recipes

| Goal | Steps |
|---|---|
| Check that the flow is plausible | **Colour by** `U`, then `p`. Look for stagnation at the nose and a wake behind. |
| Find the cell with the highest speed | Compare the `U` maximum in the field summary with the coloured mesh. |
| Read a value at a known place | **Add Cut Plane**, click near the point, read the readout. |
| Compare two designs | Use **Compare with another run** when the meshes match; otherwise export a report for each run (Chapter 26) and compare the files. |
| Look at the wake | **Show streamlines**, or **Show iso-surface** of `Q-criterion`. |
| Judge wall treatment | Choose **y+** in **Field**, then compare against the wall-function range. |

: Common tasks. {#tbl:s05-recipes}

## Messages and what to do

| Message | Cause | What to do |
|---|---|---|
| `Could not read the result fields: the case has no result time directory (only the initial conditions in 0).` | No solver output. | Run the solver, then **Retry**. |
| `Could not read the result fields: the results are only in the processor* directories of a parallel run.` | The run was not reconstructed. | Run `reconstructPar` in the case, then **Retry**. |
| `Could not read the mesh: the case has no constant/polyMesh.` | No mesh. | Mesh the case, **Retry**. |
| `Could not read the case: <file> is incomplete: <detail>.` | A file is still being written. | Wait, **Retry**. |
| `Could not use the result fields: <file> does not match the mesh: <detail>.` | Results from another mesh. | Run again on the current mesh. |
| `Could not read the case: <file> could not be opened (<detail>).` | Permission or lock. | Close other programs, **Retry**. |
| `Could not read the result fields: the final time is still being reconstructed, or a reconstruct was stopped before it finished.` | A reconstruct is not finished. | Wait, or click **Resume** on Run & Monitor, **Retry**. |
| `Could not read the case: <file> is compressed (.gz), which ORION does not read.` | Compressed output. | Set `writeCompression off` in `controlDict` and re-run, or `gunzip`. |
| `Could not read the case: <file> holds a binary layout ORION does not read ...` | Binary output. | Set `writeFormat ascii` and re-run. |
| `Could not read the case: <file> is damaged: <detail>.` | Corrupt file. | Re-run the mesher or solver. |
| `Time <t> may be incomplete: a stopped reconstruct was writing it ... Re-run, or reconstruct it by hand, before trusting these results.` | Warning, not an error. | Re-run before trusting the numbers. |
| `Could not start loading the result fields: the system refused a new thread.` | System limit. | Close programs, **Retry**. |

: Load and read messages. {#tbl:24-6-messages-and-what-to-do}

**Reload Results** re-reads the case from disk, and so does **Retry**.

## Tips

- Use **Colour by** velocity or pressure first to confirm that the flow is plausible: stagnation at the nose, acceleration over the body, a wake behind.
- Compare the Total drag in **Force Breakdown** with the Cd plot of Run & Monitor.
- Move the cut plane in the **Cut plane** section. The viewer's own **Slice** cuts the drawing only and reads no values. For other analyses, export the result to VTK and open it in ParaView ([ParaView and VTK export](29-paraview.md)).
- The case folder is a normal OpenFOAM case. Open it in ParaView for anything this screen cannot do.

## Common mistakes

- Reading a pressure as pascals. The fields are kinematic.
- Expecting the tab to open after a run that ended `Finished (not converged)`.
- Trusting a value from a point near the mesh boundary without checking the readout note: the value is extrapolated linearly from the nearest cell centre.
