---
title: "FAQ"
---

# FAQ {#sec:faq}

Short answers, grouped by topic. Each points to the chapter that has the detail.

## About the program

**Which solvers does ORION run?**

Five solver families, chosen in Case Setup under **Solver family**: steady incompressible RANS (`simpleFoam`), transient incompressible RANS (`pimpleFoam`), steady compressible RANS (`rhoSimpleFoam`), transient compressible RANS (`rhoPimpleFoam`) and transient incompressible laminar (`icoFoam`). On OpenFOAM 11 the case is run through `foamRun` with the matching solver module.

**Does it run without WSL2?**

No. OpenFOAM runs inside a WSL2 distribution. ORION itself is a Windows program ([Installation](02-installation.md)).

**Which OpenFOAM versions work?**

v2406 and OpenFOAM 11. Other versions are refused with `That folder holds <version>, which ORION does not drive.`

**Is there an installer?**

Yes: a per-user installer (`orion-<version>-setup.exe`, no administrator rights needed, installs to `%LOCALAPPDATA%\Programs\ORION`) is built by the project's installer workflow. It does not install OpenFOAM or WSL2. Code signing is planned (@sec:limits); until then Windows may warn about an unsigned installer.

**Does it send data anywhere?**

The project states that the workflow completes with the network off and that it has no telemetry or update check. This guide did not audit network traffic.

**What version is this guide for?**

The version of ORION you have: `orion --version` prints `orion v<version>` and **Help > About ORION** shows the same version.

## Geometry and mesh

**Which geometry formats are read?**

STL (ASCII and binary) and STEP (`step`, `stp`). STEP is converted to a surface by the `orion-step` helper; "STEP tolerance" (default 0.1 mm) sets the tessellation. Anything else is refused with `Could not import this file: unsupported format. Choose an STL or STEP file.` Use **Transform geometry** (Scale, Move, Rotate, Mirror) after import.

**Can I import a second geometry into the same project?**

A project holds one geometry. Combine the parts into one file (or a STEP assembly) before import, or create a new project.

**Can I rename or delete a patch?**

There is no separate rename or delete command; to change a patch, roll back the change that created it ([History & Trust](25-s06-history-trust.md)) and name it again. Names must be OpenFOAM words: letters, digits and underscores.

**Which direction does the flow go?**

Along +X when the angle of attack and sideslip are 0. Case Setup has "Angle of attack (deg)" and "Sideslip angle (deg)": positive angle of attack turns the flow from +x toward +z (lift is +z), positive sideslip toward +y. The chord is the X extent of the bounding box.

**How big is the domain by default?**

From the geometry bounding box: 10 chords upstream and 20 chords downstream in X; the Y and Z margins are 10 chords on each side.

**What cell size does the Mesh screen choose?**

The base cell size is the largest geometry extent divided by 2. Levels are chosen so that cells at the surface are about the smallest extent divided by 10, with the minimum level equal to the maximum. The Mesh Workspace shows "Estimated mesh: about N cells before layers, about X GB of memory to mesh" before you start.

**Why does Mesh refuse to start?**

A precondition failed, for example the material point is outside the domain, or no core count is set. The banner names the problem; [Mesh Workspace](21-s02-mesh.md) lists them.

**Can I override a failed mesh-quality gate?**

Yes, with a written justification. The override is recorded in the change history as `mesh_quality_override`.

**How many cores should I use?**

Any number from 1 to 256. With 1 core the mesher runs serially. A higher count decomposes the case with `decomposePar` and reconstructs it afterwards. A sweep file can set `cores_per_case` for headless runs.

## Case Setup and runs

**Where are the OpenFOAM files?**

In the project's case folder, `<project name>.case`, next to the project file (a project never saved uses a temporary folder). They are rewritten at each Solve. **File > Export Case…** writes a clean copy with an `Allrun` script for running elsewhere.

**Can I edit the OpenFOAM dictionaries by hand?**

Case Setup writes them; you can edit them outside the program, but the change history does not record such edits and Undo is refused if the files were changed outside. To keep the edits, **File > Export Case…** and work on the copy.

**What are the default numerical schemes?**

The **Robust** preset: `bounded Gauss upwind` for convection, `Gauss linear` for gradients and `Gauss linear corrected` for Laplacians. **Balanced** uses `linearUpwind` and **Accurate** `limitedLinear`; choose in "Scheme preset" on the Numerics step.

**When is a run `Converged`?**

When the solver stops on its `residualControl` targets (by default p 1e-4 and 1e-5 for U and the turbulence fields, editable on the Numerics step), or when a monitored-quantity stop rule fires. A run that reaches the end without meeting them reads `Finished (not converged)`.

**What does the monitored-quantity rule do?**

It stops the run when the spread of a quantity over a window, divided by the larger of the absolute mean and 1e-6, times 100, falls below your tolerance in percent. It then writes a final time step (up to 120 s).

**How do I stop a run?**

Use Run > Stop (Shift+F5). The solver gets 30 s to stop. **Kill now** ends it at once.

**Why is Post-Processing empty after a run?**

The tab opens for a `Converged` run, or for results on disk with no run record (shown as "Run outside ORION"). After `Finished (not converged)` it shows no converged run to inspect.

**Can I move the cut plane?**

Yes. **Add Cut Plane** takes a normal and a position, and **Pick at Plane Centre** reads the values there. For other slices, export the result to VTK and open it in ParaView ([ParaView and VTK export](29-paraview.md)).

## History, undo and trust

**How do I undo?**

Press Ctrl+Z or choose **Edit > Undo**. Redo is Ctrl+Y, Ctrl+Shift+Z or **Edit > Redo**. Undo is refused while meshing or the solver runs, if the mesh on disk is from a different run, and if the case files were edited outside the program.

**What can I suppress in History & Trust?**

Case Setup field edits and project edits (geometry, patches, domain, refinement boxes, material point, mesh settings, core count). Mesh runs, gate overrides and actions on the history cannot be. The **Status** column of each row says `Can be suppressed` or `Cannot be suppressed: <reason>` ([History & Trust](25-s06-history-trust.md)).

**Can I roll the whole project back to an earlier change?**

Yes. Click **Roll back to here** on the row of the change. Later changes stay listed, marked `Rolled back`. **Undo rollback** reverses it until you make the next edit ([History & Trust](25-s06-history-trust.md)).

**What is the GCI study?**

A three-mesh study that estimates discretisation error with the Grid Convergence Index of Celik et al. [@celik2008], with the safety factor 1.25.

**Which tolerance does the study use?**

Your choice, default 3 %, any value above 0 and up to 100.

## Files, settings and automation

**Is there a Save command?**

Yes. **File > Save** (Ctrl+S) and **Save As…** (Ctrl+Shift+S). Between saves the program autosaves every autosave interval (Settings > General, default 60 s, 1 to 60 s) and offers **Recover Project?** after a crash. The last 10 autosaves and 5 explicit saves can be restored.

**Where are the settings stored?**

Under `%APPDATA%\ORION`: `settings.txt`, `theme.txt` and `shortcuts.txt` hold the text behind **Settings > All settings**, **Theme** and **Shortcuts**, `app-state.json` holds the window and layout state, and logs are in `%APPDATA%\ORION\logs` ([Settings](27-settings.md)). A legacy `%APPDATA%\StokesFOAM` folder, if present from the program's former name, is migrated.

**Can I run cases without the window?**

Yes. `orion run-script <sweep.toml> --headless` (or `orion --headless <script>`) runs a sweep; [Example 6](37-example-reproducible-study-headless.md) gives the format and the exit codes. Other commands include `orion export-case`, `orion export-polar`, `orion compare`, `orion average`, `orion spectrum`, `orion branch-case` and `orion compare-study`; `orion --help` lists them all.

**What exit codes does the command line use?**

0 success, 1 operational failure, 2 invalid invocation.

**Which parameters can a sweep vary?**

`end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`, `alpha_deg`, `beta_deg` and `inlet_speed`. For schemes or turbulence models, use `orion compare-study`. Inside the GUI the Study panel on Case Setup runs a factorial or one-factor-at-a-time study over Parameters you define.

**Does the command `orion check <path>` exist?**

No. `orion check-references` exists for reference cases, but there is no `orion check <path>`.

**Which shortcuts exist?**

Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S, Ctrl+E, Ctrl+Z, Ctrl+Y (or Ctrl+Shift+Z), Ctrl+Shift+P (command palette), Ctrl+Shift+O, F1, F5, Shift+F5, F11, and Ctrl+=, Ctrl+- and Ctrl+0 for the interface size, plus the 3D viewer's keys. [Keyboard Shortcuts](28-keyboard-shortcuts-accessibility.md) lists them all.

**Can I use the program with a screen reader?**

This guide did not test one. See [Keyboard Shortcuts](28-keyboard-shortcuts-accessibility.md).

