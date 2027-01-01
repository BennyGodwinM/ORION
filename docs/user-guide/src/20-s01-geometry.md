---
title: "S-01 Geometry"
---

# S-01 Geometry {#sec:s01}

The **Geometry** tab (page heading `Geometry Workspace`) is where a project begins. You create the project, import one STL or STEP surface, check that it is closed, move it into place, give its faces names, and describe the box of air around it. Everything on this screen feeds the **Mesh** screen.

## Purpose

- Create or open a project.
- Import one surface from an STL file (ASCII or binary) or a STEP file, in the unit it was written in.
- Check the surface for open edges, non-manifold edges and self-intersections, and repair or wrap it if needed.
- Scale, move, rotate or mirror it.
- Name groups of faces as **patches** and give each a type (wall, inlet, outlet, symmetry). A named patch becomes a boundary in the OpenFOAM mesh, and it is the thing you assign a role to on Case Setup.
- Define the size of the computational domain in chords.
- Add refinement boxes.
- Set the material point, a point that is in the fluid.
- Pick points, faces, parts and regions in the 3D view.

## Before you start

- Orient the geometry so the flow direction is +X. ORION always sends the free stream along +X and always places the "downstream" end of the domain at +X. If the file has a design-point file next to it (see below) that states its axes, ORION turns the geometry to ORION's axes for you. Otherwise check that x points downstream, y along the span and z up, and use **Transform** if not.
- Know the unit of the coordinates in your file. An STL file has no unit field, and a few exporters write one into the header text (`UNITS=mm`). ORION uses, in order: the unit you pick under **File unit**, the unit the file declares, the project's unit. A geometry in another unit than the project's is scaled into the project unit on import, and the screen says so (`Read in <unit> (as chosen) and converted to the project's <unit> (× <factor>).`). A STEP file carries its own unit and is converted automatically.
- If a part's largest side is over 1 km or under 1 micrometre in the project unit, a warning names the unit that would make it plausible. Import the file again with the right **File unit**.
- The surface should be a single closed shell. The checks below tell you whether it is.

## Anatomy

The Geometry tab is built from four docking panels (@fig:s01-populated). Almost all controls are in the **3D Viewport** panel.

![The Geometry screen with an imported and named surface.](img/screens/s01-geometry-populated-dark.png){#fig:s01-populated width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

| Region | What it holds |
|---|---|
| **3D Viewport** panel | In the empty state: `No geometry imported yet.`, **Import Geometry…**, the **File unit** and **STEP tolerance** fields and the list of recent projects. In the populated state: a search box (`Search Geometry options`) and the **Show advanced options** switch, the summary lines, **Repair** (only when needed), and the collapsible sections **Wrap surface**, **Transform**, **Patches**, **Patch types**, **Domain & Refinement** and **Material point**, with the 3D view and a top-down preview between them. At the bottom of the panel: **New Project**, **Open Project…**, **Save** and **Save As…**. A **?** button beside an option opens its help. |
| **Model Tree** panel | A text outline of the geometry: file name and triangle count, the watertight check, one line per patch, one line per refinement box. |
| **Properties** panel | `No selection.` It holds nothing else on this screen. |
| **Log** panel | The application log, newest line last. |

: Anatomy. {#tbl:20-1-anatomy}

The panels can be rearranged, resized and detached into their own windows. **View > Workspace > Geometry** and **View > Reset Layout** restore the default arrangement (@sec:tour-workspace).

## The four states

The 3D Viewport panel shows one of four states.

| State | What you see | How you get there |
|---|---|---|
| **Empty** | `No geometry imported yet.`, the button **Import Geometry…**, **File unit** (`Automatic (file, else project)` or a unit) and **STEP tolerance** (default 0.1 mm), then the recent-projects list. | A new project, or a project with no surface. |
| **Loading** | `Importing geometry…`. A spinner appears after one second and a **Cancel** button after ten seconds. | After you pick a file. |
| **Error** | A banner with a problem line, a fix line and the button **Retry**. **Retry** reopens the file dialog. | A failed import or repair. |
| **Populated** | The summary and all the controls described below. | A successful import. |

: The four states. {#tbl:20-2-the-four-states}

![The Empty state of a new project, with Import Geometry, New Project and Open Project.](img/screens/s01-geometry-empty-dark.png){#fig:s01-empty width=90% fig-alt="The Geometry screen before any import: the 3D Viewport panel says No geometry imported yet, with the Import Geometry button and, below it, New Project and Open Project."}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

![The Loading state of a long import, with its progress bar and the Cancel button.](img/screens/s01-geometry-loading-dark.png){#fig:s01-loading width=90% fig-alt="The 3D Viewport panel during an import: the line Importing geometry, a progress bar and a Cancel button."}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

![The Error state after a failed import, with the problem, the fix and Retry.](img/screens/s01-geometry-error-dark.png){#fig:s01-error width=90% fig-alt="A red banner in the 3D Viewport panel: Could not import this file, the STL data is unreadable, then Choose a valid STL file and the Retry button. The Log panel shows the same error."}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

::: warning
**Import Geometry…** appears only in the Empty state. Once a surface is imported, there is no button to import a different one into the same project. To work on another surface, create a new project with **New Project** (it switches to the new project), or open a different project. If the file was in the wrong unit, a warning offers **File unit** and **STEP tolerance** again so you can import it anew.
:::

## Procedure: create a project

1. Click **New Project**.
2. In the **New Project** dialog, type a **Project name**.
3. Choose **Units**: `mm`, `cm`, `m`, `in` or `ft`. The default comes from **Settings > General**.
4. Optionally choose **Start from**: **Empty project**, or a ready-made case (external aerodynamics, internal flow, external flow for icing preparation). A template is written into the project's case folder, and a note under the project buttons lists the commands to run. It uses metres whatever the project unit is. The same cases come from `orion new-case`.
5. Click **Create**.

**Expected result.** The dialog closes and the project exists. ORION writes `<name>.orion.json` into your Documents folder (the Windows Documents folder of your account; if that cannot be found, the Windows temporary folder). The dialog does not ask for a folder. **Save As…** writes a copy under a new name.

If a project was already open, ORION switches to the new one the same way it does when you open a project: the old one is flushed and released first.

### Project name rules

| You see | Cause | Fix |
|---|---|---|
| `Enter a project name.` | The name is empty or only blanks. | Type a name. |
| `Project names cannot contain \ / : * ? " < > \| or end with a period. Remove those characters.` | The name will become a file name, and Windows rejects those characters. | Remove them. |
| `A project named '<n>' already exists. Choose a different name, or open it with Open Project….` | A project file of that name exists in the folder. Nothing is overwritten. | Choose another name or open the existing project. |
| `Could not create the project file (<error>). Choose a different name.` | Windows refused to create the file (for example a read-only Documents folder). | Check the folder is writable. |
| The dialog also shows a **Clear leftovers…** button | Companion files of an earlier project with the same name remain (recovery copies, histories, studies, credibility record). | Click it only if you want to delete them. See the warning below. |

: Project name rules. {#tbl:20-3-project-name-rules}

::: warning
**Clear leftovers…** opens a **Clear leftover files?** dialog that lists the files. Confirming with **Clear leftovers** deletes them for good: recovery copies, change history, run history, convergence studies and the credibility record belonging to that name. **Cancel** is the default button. If you might want any of those files, choose another project name instead.
:::

## Procedure: import a surface

1. Optional: choose **File unit** if you know the file's unit and it declares none.
2. Click **Import Geometry…**. A Windows file dialog opens with the filter **Geometry**.
3. Choose an `.stl`, `.step` or `.stp` file.

**Expected result.** After the Loading state, the 3D Viewport panel shows:

- `<file name> · N triangles`
- `Watertight check: N open-edge loops`
- a line with the count of non-manifold edges and self-intersecting triangle pairs
- the unit conversion note, if the file's unit differs from the project's

The same lines appear in the **Model Tree** panel.

Both ASCII and binary STL files import. The importer welds vertices that have the same position, so that shared edges can be found by the watertight check.

### STEP files

STEP files (AP203, AP214 and AP242) are read through OpenCASCADE, which runs in a separate helper program, `orion-step`, so a bad file cannot take the application down. **STEP tolerance** is how far the triangles may stray from the CAD surface, in millimetres (default 0.1). Smaller is more accurate but makes more triangles. After the import the screen reports `STEP <schema> · N CAD faces · N solids · tessellated at <tol> mm: largest deviation <d> mm (within tolerance)`; if the deviation is above the tolerance, the line is highlighted and tells you to import again with a smaller tolerance, and faces that could not be tessellated are counted. When a STEP file holds several solids, each solid becomes a wall patch named after the body. Cancel stops the helper at once. If the helper cannot be run, the import fails with `Could not import this STEP file: <problem>.`

### Design-point file

If `model.design-point.json` (format `orion-design-point/1`, JSON) sits next to `model.stl`, ORION reads it on import. Its length unit becomes the file unit (unless you picked one under **File unit**) and its axes turn the geometry into ORION's axes. The screen says what it did. Without the file it says the file states no axes and asks you to check them. Case Setup can then fill the reference values from the same file (Chapter 22).

### Linked CAD file

The geometry stays linked to the file it was read from. The link (the file's place, size, time and a checksum) is saved beside the project file as `<project>.cad-link.json`. About once a second ORION looks at the file. When its content changes, the Geometry screen shows **The CAD file has changed** with two buttons. **Update geometry** reads the file again with the same import, so the new geometry and its size appear in the change history (Chapter 25); patches and refinement boxes you set on the old geometry are cleared, and Undo brings them back. **Keep current geometry** stops the offer until the file changes again. If the file is moved or deleted, the screen says **The CAD file cannot be found**; move it back, or import it again. A file that was only touched (same content) is not a change.

### Parametric models

A model written in OpenSCAD (`.scad`) imports like any other geometry; choose it in the import dialog. ORION builds it with OpenSCAD, which must be installed (openscad.org); if ORION cannot find it, set the `ORION_OPENSCAD` environment variable to the program file. The named dimensions of the model are the numbers assigned at the top of the file, outside any braces and before a `/* [Hidden] */` line, for example `chord = 100; // mm`. The **Model dimensions** section lists them. Change one and press **Rebuild geometry**: the geometry is built again with the new value and the change history shows the new size. A dimension changed by 10 percent changes the measured size by 10 percent. The numbers have no unit of their own; they are read in the unit chosen as **File unit** (millimetres when it is Automatic). The values you chose are saved beside the project with the link to the file (see **Linked CAD file**), so they come back when the project is opened.

### Import messages

| Message | Cause | What to do |
|---|---|---|
| `Could not import this file: unsupported format.` / `Choose an STL or STEP file.` | The extension is not `.stl`, `.step` or `.stp` (case does not matter). | Convert the file to STL or STEP in your CAD or mesh tool. |
| `Could not import this file: the STL data is unreadable (<detail>).` / `Choose a valid STL file.` | The file is truncated, corrupt, or not STL inside. | Re-export the file; open it in another viewer to check it. |
| `Could not import this STEP file: <problem>.` | The STEP reader could not read or tessellate the file. | Re-export the file, or try a larger **STEP tolerance**. |
| `Could not import this file: the import stopped unexpectedly.` / `Try the import again.` | The background import ended without a result. | Click **Retry**. If it repeats, check available memory. |
| Loading state lasts a long time | A very large file. | Click **Cancel** (shown after 10 seconds). |

: Import messages. {#tbl:20-4-import-messages}

## The watertight check and Repair

`Watertight check: N open-edge loops` counts the closed loops of edges that belong to only one triangle. A closed surface has `0 open-edge loops`. Each loop is a hole in the surface. The line under it counts non-manifold edges (edges shared by more than two triangles) and self-intersecting triangle pairs; ORION reports them but does not fix them.

If N is greater than 0, a **Repair** button appears.

### Procedure: repair open edges

1. Click **Repair**.
2. In the **Repair this mesh?** dialog, read the text: `Repair closes every open-edge loop by filling it with new triangles. This changes the mesh; Edit > Undo (Ctrl+Z) restores the unrepaired surface.`
3. Click **Repair** to continue, or **Cancel** (the default; Escape also cancels).

**Expected result.** `Repairing geometry…` appears (with a spinner, and **Cancel repair** after 10 seconds), then the line `Repaired: N loops closed · volume change X%` and an updated watertight line, normally `0 open-edge loops`.

Read the volume change. Filling a hole in a thin shell changes the volume very little. A large change means the hole was large, and the filling may not be what you intended.

::: note
A repair is one change in the project: **Edit > Undo** (Ctrl+Z) restores the unrepaired surface. Keep your original file anyway.
:::

If you cancel, the screen says `Repair cancelled — the geometry is unchanged. Click Repair to try again.` If the repair thread dies, the screen shows `Could not repair this mesh: the repair stopped unexpectedly.` with `Re-import the file and try repairing again.` and **Retry**.

::: note
ORION does not block meshing when the watertight check reports open-edge loops. A surface with holes can make snappyHexMesh produce a mesh that leaks into the body, or fail. Repair or wrap the surface first.
:::

## Wrap Surface

**Wrap Surface** replaces the imported surface with a new, watertight surface that follows it at a resolution you choose. It is for surfaces with many small gaps, overlapping parts or internal clutter that **Repair** cannot sort out.

### Procedure: wrap the surface

1. Open the **Wrap surface** section and click **Wrap Surface**. A field labelled **Wrap resolution (mm)** appears.
2. Type a size in millimetres. The field is always in millimetres, whatever the project unit is.
3. Click **Confirm** (or **Cancel** to leave).

**Expected result.** `Wrapping surface… N%` with a spinner, and a **Cancel wrap** button. When it finishes, two report lines appear:

- `Wrapped surface: 0 open-edge loops · largest deviation of the wrapped surface from the original X mm`
- `Largest deviation of the original surface from the wrapped surface: X mm`, followed by a hint that this second number is reported, not bounded by the wrap resolution.

### Wrap messages

| Message | Cause | What to do |
|---|---|---|
| `Enter a wrap resolution greater than 0 mm.` | The field is empty, zero, negative or not a number. | Enter a positive number. |
| `Cannot wrap: <reason>. Enter a coarser wrap resolution and confirm again.` | The resolution is so fine that the wrap would be too large. | Use a larger number. |
| `Cannot wrap: the geometry has no triangles. Import an STL file first.` | Nothing is imported. | Import first. |
| `Cannot wrap: the project has no length unit yet, so a resolution in mm cannot be applied to the geometry. Create a project (File > New Project) first.` | No project exists. | Click **New Project**. |
| `Wrap cancelled — the geometry is unchanged. Click Wrap Surface to try again.` | You clicked **Cancel wrap**. | Nothing. |
| `Wrapping replaced the surface, so its patch names were cleared. Name the patches again before meshing (Edit > Undo restores the unwrapped surface and its patches).` | The wrapped surface has new triangles, so old patch names no longer apply. | Name the patches again, or press Ctrl+Z to restore the old surface and its patches. |

: Wrap messages. {#tbl:20-5-wrap-messages}

::: warning
A wrap deletes your patch names on that surface. Wrap first, name patches afterwards.
:::

## Transform

The **Transform** section scales, moves, rotates or mirrors the imported geometry by typed numbers. Choose **Scale**, **Move**, **Rotate** or **Mirror**, fill in the fields, and click **Apply <kind>**:

| Kind | Fields |
|---|---|
| **Scale** | **Factor** (x, y, z) and **About point** |
| **Move** | **Move by** (x, y, z) |
| **Rotate** | **Axis**, **Angle (degrees)** and **About point** |
| **Mirror** | **Plane normal** (an axis) and **Plane at <axis> =** |

: Transform fields. {#tbl:s01-transform}

A bad entry shows `Enter a number for <field>.` next to the field. The pivot and the mirror plane can be set with a **Pick** button on the surface. A transform also moves the material point and the refinement boxes with the geometry. Each applied transform is listed under the fields (`1. <description>`), recorded in the change history in plain words, and taken back by Ctrl+Z.

## Naming patches

A patch is a named set of triangles. You name patches by selecting faces and clicking **Name as patch…**.

### Selecting faces

There are three ways to select faces, and they share one selection.

**3D view.** Above the view the toolbar `Pick:` offers **Off**, **Point**, **Edge**, **Face**, **Cell**, **Part** and **Box region**. With **Off**, clicking only moves the camera. For naming patches use:

| Mode | What it does |
|---|---|
| **Face** | `Click a face to pick it.` Selects that triangle. |
| **Part** | `Click a part to pick all of it.` Selects every triangle of the part: a named patch is a part, and unnamed triangles are grouped by connectivity into `Surface 1`, `Surface 2`, and so on. |
| **Box region** | `Drag a rectangle to pick everything inside it. Right-drag turns the view.` Selects the triangles whose centres show inside the rectangle. |

: Picking in the 3D view. {#tbl:s01-selection}

**Point** and **Edge** pick a point on the surface or an edge (a feature edge where the face has one). They fill an armed input rather than selecting faces: see **Pick** buttons below. The line under the view shows `Selected: <what was picked>`, or why nothing was picked. Right-click in the view for a menu with **Zoom to selection**, **Copy coordinates**, **Clear selection**, **Zoom to fit** and **Reset view**. Right-drag orbits, middle-drag pans, the wheel zooms.

**Top-down preview.** Under the 3D view, drag a rectangle in the flat preview to select every face whose centre falls inside it. Right-click in the preview and choose **Name as patch…**. For surfaces over 20,000 triangles the preview draws sampled points.

**Face list.** The list under **Patches** has one row per triangle (`face 0`, `face 1`, and so on). Click a row to select that face alone; Ctrl-click a row to add it.

The line `N face(s) selected` shows the count.

**Pick buttons.** The material point, each refinement box and the transform pivot and mirror plane have a **Pick** button. Click it, then click in the 3D view: the point fills the material point (move it into the fluid afterwards), a box region sets the box's centre and half-size, a point sets the pivot. The note `Picking <input>: <hint>` shows while it is armed.

### Procedure: name a patch

1. Select faces.
2. Click **Name as patch…** (greyed out until something is selected), or right-click the view or a face row and choose **Name as patch…** (the first item of the view's context menu).
3. In the **Name as patch** dialog, type a **Patch name**. The dialog repeats the face count.
4. Click **Create** (or **Cancel**; Escape also cancels).

**Expected result.** The selection clears, the patch appears in the list as `<name> — N face(s)`, and the Model Tree shows `Patch <name> — N faces`.

Notes on names:

- Leave the name field blank and **Create** does nothing.
- Each named patch is listed in **Patch types** as `<name> — N face(s)` with a **Patch type** list: **Wall**, **Inlet**, **Outlet** or **Symmetry**. The type is written into `snappyHexMeshDict` and is the starting role in Case Setup. The default is **Wall**.
- A patch name becomes an OpenFOAM patch name, so use letters, digits and underscores, and begin with a letter.
- Triangles you never name are meshed too, as one region called the unnamed region. Naming every triangle you care about is the safest route; the walls of the body should carry a name so that Case Setup can give them the Wall role.
- The quickstart box uses a single patch called `wing`.

::: tip
For a simple external-flow body, name the whole body as one patch. If you name the wrong faces, press Ctrl+Z.
:::

## Domain and refinement

The section **Domain & Refinement** defines the box of air around the body.

### The domain

| Field | Default | Meaning |
|---|---|---|
| **Upstream (chords)** | 10 | How far the domain extends in front of the body, and on all other sides: below, above, and to both lateral sides. |
| **Downstream (chords)** | 20 | How far the domain extends behind the body (in +X). |

: The domain. {#tbl:20-6-the-domain}

The chord is the X extent of the surface's bounding box. The line below the fields gives the result in the project unit, for example `Domain: 10000.00 mm upstream · 20000.00 mm downstream`. Hover the line for a reminder that STL has no unit.

The domain box therefore runs, in X, from the body's minimum X minus the upstream distance to its maximum X plus the downstream distance, and in Y and Z from the body's bounds minus and plus the upstream distance. Both fields must be numbers of 0 or more; otherwise you see:

`Upstream (chords) must be a number of 0 or more. Enter 0 or a positive number of chords.` (or the same for Downstream).

The two fields are drag values: click and type, or drag sideways to change them.

### Refinement boxes

**Add Refinement Box** adds a box that covers the body plus a margin of 0.5 chord upstream and on each side, and 1.5 chords downstream for the wake. The box is clipped to the domain, so it always contains air. The note under the button says this, and that downstream is always +X.

Each box has editable **Box N centre X/Y/Z** and **Box N half-size X/Y/Z** fields (drag values), a **Pick** button that sets it from a box region in the 3D view, and a line `From (x, y, z) to (x, y, z) mm` showing its corners to four significant figures.

| Message | Cause | Fix |
|---|---|---|
| `No box was added. <problem>` | A domain value is invalid. | Fix the domain fields. |
| `No box was added: the domain leaves no room around the body. Increase Upstream or Downstream (chords), then try again.` | The clipped box would be empty. | Increase the domain. |
| `Box N extends outside the domain; the part outside refines nothing. Move it or shrink its half-size to keep it inside.` | A yellow warning: you moved the box partly out of the domain. | Adjust centre or half-size. |
| A half-size that is zero or negative, or a non-finite value | The box would be empty or inverted. | Enter a positive half-size. Values are not clamped. |

: Refinement boxes. {#tbl:20-7-refinement-boxes}

The refinement level of each box is set on the Mesh screen (**Refinement zones**, row `Geometry box N (Box)`), where its default is 2.

### The material point

**Material point (checked before meshing)** holds three drag values, **X**, **Y** and **Z**, in the project unit, and a **Pick** button. When a geometry is imported and the point is inside it or outside the domain, ORION moves it halfway between the domain's upstream face and the body, level with the centre of the body's bounding box (or downstream, or above, when that spot is not free). The mesher keeps the region that contains this point and discards the rest.

Rules the Mesh screen enforces before starting any program:

| Message on the Mesh screen | Cause | Fix |
|---|---|---|
| `Cannot mesh: the material point is inside the geometry, so the wrong region would be meshed.` / `Move the material point into the fluid region on the Geometry Workspace (S-01).` | The point is in the solid body. | Move it into the air. |
| `Cannot mesh: the material point is outside the domain.` / `Move the material point inside the domain box on the Geometry Workspace (S-01).` | The point is beyond the domain. | Move it inside. |

: The material point. {#tbl:20-8-the-material-point}

A good choice is a point upstream of the body, on the mid-height line, well inside the domain: for a body spanning 0 to 1000 mm in X, a point at X = -5000 mm works for the default domain.

## Messages and what to do

| Where | Message | Action |
|---|---|---|
| Import | See "Import messages" above. | |
| Wrap | See "Wrap messages" above. | |
| Mesh screen | `Cannot mesh: <field problem>` / `Correct it under Domain & Refinement on the Geometry Workspace (S-01); the field is selected there. Then click Mesh.` | Fix the highlighted field, then mesh. The banner clears itself once every Geometry value is valid again. |
| Mesh screen | `Cannot mesh: patch '<p>' lies on or outside the domain boundary...` | The domain does not enclose the patch. Enlarge **Upstream** or **Downstream** (chords). |
| Mesh screen | `Cannot mesh: the project has no folder...` or `...no length unit...` | Create or open a project. |

: Messages and what to do. {#tbl:20-9-messages-and-what-to-do}

## Tips

- Work in the unit your model was authored in, to avoid scale mistakes. Check the first line `<file> · N triangles` and the domain line `Domain: ... mm` against what you expect.
- Choose the flow direction before importing. If your body is oriented along another axis, rotate it in your CAD tool.
- Keep the chord realistic. The domain scales with the X extent. A long thin body along Y has a very small chord and a very small domain.
- Check the first and last lines of the Log panel after an import: they report any problem in plain text.

## Common mistakes

- **Moving the material point into the body** or changing the domain so the point falls outside it. The Mesh step refuses both.
- **Forgetting to name the surface.** An unnamed body meshes, but it has no named patch, so the Named patches check does not protect you and the wall may not get the right role.
- **Importing a file in the wrong unit.** The domain line gives it away.
- **Wrapping after naming patches.** The names are lost (Ctrl+Z restores them).
- **Expecting a second import.** There is no re-import; start a new project.
- **Importing a STEP file with a loose tolerance.** Check the deviation line after the import; if it says ABOVE tolerance, import again with a smaller **STEP tolerance**.

## What is saved and what is recorded

Every edit on this screen is saved to the project file at once. Changes to the geometry, patches, domain, refinement boxes, material point and mesh settings are recorded in the change history as project edits (Chapter 25). They can be suppressed or rolled back there; either marks the mesh out of date. Undo and redo (Ctrl+Z, Ctrl+Y) cover this screen.

## Reference: all fields on this screen

| Control | Type | Default | Range | Effect |
|---|---|---|---|---|
| Project name | text | none | not empty; no `\ / : * ? " < > \|`; no trailing period | Names the project file |
| Units | mm / cm / m / in / ft | from Settings > General (`mm`) | five choices | Length unit for the whole project |
| File unit | list | Automatic | Automatic or one of the five units | The unit the next imported file is in |
| STEP tolerance | number (mm) | 0.1 | greater than 0 up to 100 | Maximum deviation of a STEP surface's triangles |
| Transform fields | numbers | blank | finite numbers | Scale, move, rotate or mirror |
| Patch type | list | Wall | Wall / Inlet / Outlet / Symmetry | Starting role of the patch |
| Wrap resolution (mm) | number | blank | greater than 0 | Size of the wrap |
| Patch name | text | blank | not empty | Names the selected faces |
| Upstream (chords) | number | 10 | 0 or more | Domain extent in front, below, above and beside the body |
| Downstream (chords) | number | 20 | 0 or more | Domain extent behind the body |
| Box N centre X/Y/Z | number | from the body | any finite | Centre of the box |
| Box N half-size X/Y/Z | number | from the body | greater than 0 | Half-width on each axis |
| Material point X/Y/Z | number | upstream of the body | inside the domain, outside the body | The fluid region to keep |

: Reference: all fields on this screen. {#tbl:20-10-reference-all-fields-on-this-s}
