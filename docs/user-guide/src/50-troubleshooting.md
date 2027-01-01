---
title: "Troubleshooting"
---

# Troubleshooting {#sec:troubleshooting}

Each entry gives the symptom, the cause and the fix. Where a message appears on screen, the entry quotes it. Text in angle brackets varies. The case folder of a saved project is `<project name>.case`, next to the project file; a project that has never been saved uses a temporary folder `%TEMP%\orion-case-<number>` ([Projects and Files](26-projects-files.md)). Entries are grouped by workflow stage.

## Installation and startup

### 1. `No OpenFOAM installation was found in WSL2.`

**Cause.** No distribution holds OpenFOAM under `/usr/lib/openfoam/openfoam*` or `/opt/openfoam*`.

**Fix.** Install OpenFOAM v2406 or OpenFOAM 11 in a WSL2 distribution (@sec:installation). Click **Refresh** in Settings > OpenFOAM.

### 2. `No OpenFOAM installation is chosen.`

**Cause.** Installations exist but none is selected.

**Fix.** Open Settings > OpenFOAM, select one, click **Save**.

### 3. `The chosen OpenFOAM installation '<key>' at <path> is missing.`

**Cause.** The installation was uninstalled or moved.

**Fix.** Choose another installation.

### 4. `No WSL2 distribution was found. Install a WSL2 distribution such as Ubuntu and OpenFOAM in it, then choose Refresh.`

**Cause.** WSL2 is not installed, or it has no distribution.

**Fix.** Install WSL2 and a distribution, then **Refresh**.

### 5. `No OpenFOAM installation was found in WSL2 distribution '<name>'.`

**Cause.** That distribution has no supported OpenFOAM in the standard folders.

**Fix.** Install OpenFOAM v2406 or 11 in it, or use **Browse…**.

### 6. `That folder is not an OpenFOAM installation: it has no etc/bashrc.`

**Cause.** **Browse…** pointed at a folder without `etc/bashrc`.

**Fix.** Choose the folder that contains `etc/bashrc`.

### 7. `That folder is not inside a WSL2 distribution.`

**Cause.** The folder is on a Windows drive.

**Fix.** Browse under `\\wsl.localhost\<distribution>\`.

### 8. `That folder holds <version>, which ORION does not drive.`

**Cause.** The folder holds an OpenFOAM version other than v2406 or 11.

**Fix.** Choose a v2406 or OpenFOAM 11 installation.

### 9. `That folder could not be checked in WSL2 distribution '<name>' (<detail>).`

**Cause.** The distribution did not start.

**Fix.** Run `wsl -d <name>` in a terminal, then **Browse…** again.

### 10. `ORION is still looking for OpenFOAM installations in WSL2.`

**Cause.** Detection is still running.

**Fix.** Wait a moment and try again.

### 11. A second launch does not open a second window

**Cause.** By design: a second launch focuses the running window.

**Fix.** Use the existing window.

## Projects and files

### 12. `Could not open this file: it is not a ORION project file.`

**Cause.** The file is not `*.orion.json`.

**Fix.** Choose the project file.

### 13. `Could not open project '<name>': its project file could not be read (<detail>).`

**Cause.** The file is missing, locked or unreadable.

**Fix.** Check the folder, then **File > Open Project…** again.

### 14. `Could not open project '<name>': the file is invalid — <problem>.`

**Cause.** The project JSON failed validation.

**Fix.** Open another file, or use **Recover** from the recovery dialog.

### 15. `Could not open project '<name>': it is open in another ORION window …`

**Cause.** Another process holds the lock.

**Fix.** Close the project in that window.

### 16. `Crash protection is off for this project: its lock file could not be written (<detail>).`

**Cause.** The folder is read-only.

**Fix.** Make the project folder writable, then reopen.

### 17. `Could not create the project file (<detail>). Choose a different name.`

**Cause.** The name is invalid or the folder cannot be written.

**Fix.** Use another name; check Documents.

### 18. `Enter a project name.`

**Cause.** The name field is empty.

**Fix.** Type a name.

### 19. `Project names cannot contain \ / : * ? " < > | or end with a period.`

**Cause.** The name has a forbidden character.

**Fix.** Remove those characters.

### 20. `A project named '<name>' already exists. Choose a different name, or open it with Open Project….`

**Cause.** The name is in use. The existing file is never replaced.

**Fix.** Choose another name.

### 21. `files left by an earlier project named '<name>' are still in this folder: …`

**Cause.** A deleted project left its lock, recovery, history or run files.

**Fix.** Click **Clear leftovers…** or choose another name.

### 22. `Recover Project?` appears at start

**Cause.** The last session did not exit cleanly.

**Fix.** **Recover** to apply the newest readable copy, or **Discard**.

### 23. `Nothing could be recovered.`

**Cause.** No recovery copy or project file could be read.

**Fix.** Open another project or create a new one.

### 24. `The project could not be saved`

**Cause.** The project file cannot be written.

**Fix.** Make the folder writable and free disk space; the next edit retries.

### 25. `The autosave could not be written`

**Cause.** The recovery file cannot be written.

**Fix.** Same.

### 26. `The change history could not be saved (<detail>).` / `Could not open project '<name>': the change history of '<current>' could not be saved (<detail>).`

**Cause.** The history file cannot be written (folder read-only or disk full). Pending edits are kept and retried with your next change.

**Fix.** Check that the project folder is writable and the disk is not full. When opening or creating another project is refused for this reason, the banner offers **Save anyway and switch…** (**Save project anyway** in the follow-up prompt).

### 27. `Change history is behind the saved project`

**Cause.** The project holds edits the history lacks.

**Fix.** Check History & Trust. **Hide for now** or **Discard the record…**.

### 28. `Could not export the report: the solver is unknown (<problem>).`

**Cause.** The solver name cannot be read from `controlDict`.

**Fix.** Fix the application entry in `system/controlDict`, then export again.

### 29. `Could not write the report (<error>).`

**Cause.** The chosen folder is not writable.

**Fix.** Choose another folder.

## Geometry (S-01)

### 30. `Could not import this file: unsupported format. Choose an STL or STEP file.`

**Cause.** Only STL and STEP (`step`, `stp`) are read; the file has another extension (OBJ, IGES, a CAD native format).

**Fix.** Export the model as STL or STEP. A STEP file that cannot be converted gives `Could not import this STEP file: <problem>.` with the reason (for example the file is not STEP data); fix or re-export the file, or export an STL instead.

### 31. `Could not import this file: the STL data is unreadable (<detail>).`

**Cause.** The STL is truncated or corrupt.

**Fix.** Re-export the model.

### 32. `Could not import this file: the import stopped unexpectedly.`

**Cause.** The import thread ended abnormally.

**Fix.** Try the import again.

### 33. `Could not repair this mesh: the repair stopped unexpectedly.`

**Cause.** The repair ended abnormally.

**Fix.** Re-import the file and repair again.

### 34. `Cannot wrap: the geometry has no triangles. Import an STL file first.`

**Cause.** No geometry is loaded.

**Fix.** Import an STL or STEP file.

### 35. `Cannot wrap: <detail>. Enter a coarser wrap resolution and confirm again.`

**Cause.** The wrap resolution is too fine.

**Fix.** Enter a coarser value.

### 36. The model looks tiny or huge

**Cause.** An STL has no unit, so the file is read in the unit you gave it: the "File unit" choice, or on "Automatic (file, else project)" the file's own unit or else the project unit.

**Fix.** Re-import with the right "File unit", or open **Transform geometry**, choose Scale and click **Apply** (**Undo** reverts it). The domain scales with the chord.

### 37. Wrong faces are named

**Cause.** The 2D box selection takes every face whose centre falls in the rectangle as seen in the view, at all depths, including faces behind the ones you see.

**Fix.** Press Escape to clear the selection. Turn the view (view cube or X, Y, Z) so the faces you want are separated from the others, or use a 3D pick mode (Face, Part or Box region), then check the face count in the face list before **Name as patch…**. Ctrl-click a face to add or remove it.

### 38. Patch name is refused

**Cause.** Names must be OpenFOAM words (letters, digits, underscores).

**Fix.** Rename without spaces or symbols.

### 39. A patch has the wrong name or the wrong faces

**Cause.** The Patches section names a face selection; it has no separate rename command in the version this guide describes ([Limitations and Roadmap](54-limitations-and-roadmap.md) lists what is planned).

**Fix.** Roll back the change that created the patch on [History & Trust](25-s06-history-trust.md) and name it again, or start a new project.

### 40. A second geometry file cannot be added

**Cause.** A project holds one geometry. A second import replaces the first, or is not offered once the geometry is populated.

**Fix.** Merge the parts into one file outside ORION (or in one STEP assembly) and import that; or start a new project.

### 41. `Box <n> centre <axis> must be a finite number. Enter a coordinate.`

**Cause.** A refinement-box field is empty or not a number.

**Fix.** Enter a number.

### 42. `Box <n> half-size <axis> must be a number greater than 0.`

**Cause.** A half-size is 0 or negative.

**Fix.** Enter a positive size.

## Mesh (S-02)

### 43. `Cannot mesh: the material point is outside the domain.`

**Cause.** The material point is outside the domain box.

**Fix.** Move it inside the domain on S-01.

### 44. `Cannot mesh: the material point is inside the geometry, so the wrong region would be meshed.`

**Cause.** The point lies in the solid.

**Fix.** Move it into the fluid on S-01.

### 45. `Cannot mesh: patch '<patch>' lies on or outside the domain boundary …`

**Cause.** A named patch touches or leaves the domain.

**Fix.** Enlarge the domain on S-01.

### 46. `Cannot mesh: the project has no core count.`

**Cause.** The core count is empty.

**Fix.** Enter 1 to 256 in **Parallel core count**, then click **Mesh**.

### 47. `Cannot mesh: the project has no length unit …`

**Cause.** No project exists.

**Fix.** Create one with **New Project** on S-01.

### 48. `Cannot mesh: the refinement shells would make about <n> cells …`

**Cause.** The refinement would exceed 50,000,000 cells.

**Fix.** Lower levels or enlarge the base cell size.

### 49. `Cannot mesh: <field problem>`

**Cause.** An S-01 field is invalid.

**Fix.** The app switches to Geometry and focuses the field. Correct it, click **OK**, mesh again.

### 50. `Could not start meshing: the case files could not be written.`

**Cause.** The case folder (`<project name>.case`) is locked or the disk is full.

**Fix.** Close programs using it; free space; click **Mesh** again.

### 51. `Could not start meshing: the run's resolution could not be recorded in the change history (<detail>).`

**Cause.** The history is not writable.

**Fix.** Fix the folder; click **Mesh** again.

### 52. `Mesh generation failed: <program> exited with an error.`

**Cause.** A stage returned an error.

**Fix.** Click **View log**, then fix the cause and **Re-mesh**.

### 53. `Mesh generation failed: <program> could not start because the OpenFOAM installation <name> is missing.`

**Cause.** The chosen installation was removed.

**Fix.** Choose one in Settings > OpenFOAM, then **Re-mesh**.

### 54. `Mesh generation failed: <program> was not found in the OpenFOAM installation <name>.`

**Cause.** The installation lacks that tool.

**Fix.** Reinstall OpenFOAM or choose another installation.

### 55. `Mesh generation failed: <program> could not start because WSL2 distribution '<name>' was not found.`

**Cause.** The distribution was renamed or removed.

**Fix.** Choose another installation.

### 56. `Mesh generation failed: the run stopped unexpectedly.`

**Cause.** The process ended without a result.

**Fix.** Try meshing again.

### 57. `Mesh quality could not be checked: checkMesh reported no quality checks.`

**Cause.** checkMesh gave no usable output.

**Fix.** Open the log, then **Re-mesh**.

### 58. The mesh gate fails

**Cause.** A quality limit is exceeded: non-orthogonality 70, skewness 4, aspect ratio 1000, volume ratio 0.01, or a non-positive volume.

**Fix.** Use Suggested Fix, change levels and **Re-mesh**, or override with a justification.

### 59. `Override mesh-quality gate?` dialog needs a justification

**Cause.** An override is recorded as `mesh_quality_override`.

**Fix.** Type a reason, then confirm.

### 60. `Could not record the override in the change history: <detail>.`

**Cause.** The history is not writable.

**Fix.** Fix the folder; click **Override and Solve** again.

### 61. A cancelled mesh returns to Empty

**Cause.** By design.

**Fix.** Start the mesh again.

### 62. Meshing is slow

**Cause.** Many cells, or one core.

**Fix.** Raise the core count; coarsen levels.

### 63. A mesh stage shows Failed

**Cause.** One of blockMesh, decomposePar, snappyHexMesh, reconstructParMesh, checkMesh failed.

**Fix.** Open `mesh-run.log` in the case folder (**View log**).

## Case Setup (S-03)

### 64. The Case Setup tab is not available

**Cause.** The mesh gate has not passed and has no override, or a named patch has 0 faces.

**Fix.** Pass or override the gate; give every named patch faces.

### 65. A role cannot be assigned

**Cause.** Roles start unassigned. Each patch needs one.

**Fix.** Assign a role to every patch in step 1.

### 66. `Inlet velocity is required. Enter a value in m/s.`

**Cause.** The field is empty; it has no default.

**Fix.** Enter a value.

### 67. `Inlet velocity must be greater than 0. Enter a positive value in m/s, e.g. 10.`

**Cause.** Zero or negative.

**Fix.** Enter a positive value.

### 68. `Inlet velocity must be a number.`

**Cause.** Text that is not a number.

**Fix.** Enter a number.

### 69. `Turbulence intensity must be at most 100 %.`

**Cause.** Out of range.

**Fix.** Enter 0 to 100.

### 70. `Turbulence length scale is required. Enter a value in m.`

**Cause.** Empty.

**Fix.** Enter a value (prefill: 0.07 × chord).

### 71. `Kinematic viscosity is required. Enter a value in m^2/s.`

**Cause.** Empty.

**Fix.** Enter a value (prefill: 1.5e-5).

### 72. `Freestream density must be greater than 0. Enter a value in kg/m^3.`

**Cause.** Force monitoring is on and the density is invalid.

**Fix.** Enter, for example, 1.225.

### 73. `Drag direction cannot be zero.`

**Cause.** The drag direction vector is (0, 0, 0).

**Fix.** Enter the freestream direction.

### 74. `Lift direction must be perpendicular to the drag direction.`

**Cause.** The two directions are not at 90 degrees.

**Fix.** Enter a perpendicular direction.

### 75. `Reference area is required. Enter a value in mm^2.`

**Cause.** Force monitoring is on, no area.

**Fix.** Enter a value.

### 76. Changing the setup after Write case

**Cause.** The screen shows `Case written — no manual dictionary edit required.`

**Fix.** Click **Edit setup** (or undo with Ctrl+Z) to open the wizard again, then click **Write case**.

### 77. Case values change after a re-mesh

**Cause.** A re-mesh reopens the wizard.

**Fix.** Review each step and click **Write case** again.

## Run and Monitor (S-04)

### 78. `Could not start the solver: WSL2 distribution '<name>' was not found.`

**Cause.** The distribution was renamed or removed.

**Fix.** Pick another installation in Settings.

### 79. `Could not start the solver: the run settings have no core count.`

**Cause.** The core count is empty.

**Fix.** Set it.

### 80. `Could not start the solver: <message>`

**Cause.** The bridge could not start the process.

**Fix.** Read the message; fix the cause named in it.

### 81. `The solver process stopped unexpectedly: the next stage could not start (<message>)`

**Cause.** The process ended while stages changed.

**Fix.** Open the run log; run again.

### 82. `The run was stopped, but not cleanly: <note>`

**Cause.** The solver did not stop within the timeout.

**Fix.** Click **Resume** to continue from the last written time.

### 83. `The run is stopping, but <problem>`

**Cause.** The stop request met a problem.

**Fix.** Fix it, then click **Resume**.

### 84. Run is not `Converged` though residuals look small

**Cause.** Residual convergence is judged at exit on the final residual: Ux, Uy, Uz below 1e-4 and p below 1e-3.

**Fix.** Run longer or use a monitored-quantity rule.

### 85. Stop takes long

**Cause.** Stop waits 30 s, then kills the process.

**Fix.** Click **Kill now** to end at once.

### 86. **Solver is gone** is shown

**Cause.** The marker `.orion-unconfirmed-process` exists.

**Fix.** Run `wsl --shutdown`, then click **Solver is gone**.

### 87. `Could not open the solver log of <run-id> (<cause>).`

**Cause.** The log is missing or outside its case folder.

**Fix.** Open the log from the case folder yourself.

### 88. `The solver log could not be written (<detail>).`

**Cause.** The case folder is not writable.

**Fix.** Make it writable; the next run writes its log there.

### 89. `The run history could not be saved: <detail>.`

**Cause.** `<project>.runs.json` is not writable.

**Fix.** Check the project folder.

### 90. `The Run History could not be read: <problem>.`

**Cause.** The runs file is damaged.

**Fix.** Close other programs using the folder; open Run & Monitor again.

### 91. A locked run cannot be deleted or re-run

**Cause.** The run is locked.

**Fix.** Click **Unlock** on its row, then retry.

### 92. The plot is empty

**Cause.** `No force-coefficient data yet — Cl, Cd and Cm are plotted as the solver writes them.`

**Fix.** Wait for the first write, or turn force monitoring on.

### 93. Re-run does not use the old settings

**Cause.** Re-run starts the current case again.

**Fix.** Check Case Setup before re-running.

## Post-Processing (S-05)

### 94. `No converged run to inspect yet.`

**Cause.** Only a Converged run opens, or results with no run record.

**Fix.** Run to convergence.

### 95. `Could not read the result fields: the case has no result time directory.`

**Cause.** No solver output exists.

**Fix.** Run the solver, then **Retry**.

### 96. `Could not read the result fields: the results are only in the processor* directories of a parallel run.`

**Cause.** The run was not reconstructed.

**Fix.** Reconstruct, then **Retry**.

### 97. `Could not read the mesh: the case has no constant/polyMesh.`

**Cause.** The case folder was cleaned.

**Fix.** Mesh and run again.

### 98. `Could not read the case: <file> is compressed (.gz) …`

**Cause.** Compressed output.

**Fix.** Set `writeCompression off`; run again.

### 99. `Could not read the case: <file> holds a binary layout ORION does not read. …`

**Cause.** ORION reads ASCII and binary output, but only binary faces stored as a `faceCompactList` and binary fields stored as scalar or vector lists. This file uses another binary layout.

**Fix.** Set `writeFormat ascii` in `system/controlDict`, run again, then **Retry**.

### 100. `Could not read the case: <file> is incomplete: <detail>.` / `…is damaged: <detail>.` / `…could not be opened (<detail>).`

**Cause.** Incomplete: the solver is still writing the file. Damaged: the file is corrupt. Could not be opened: another program has it locked or it does not exist.

**Fix.** Incomplete: wait for the run to finish writing, then **Retry**. Damaged: run the mesher or solver again, or restore the file from a backup. Could not be opened: close the other program and **Retry**.

### 101. `Could not use the result fields: <file> does not match the mesh: <detail>.`

**Cause.** Mesh and results are from different runs.

**Fix.** Run again on the current mesh.

### 102. `Force and moment monitoring was off for this run.`

**Cause.** The run had no force function objects.

**Fix.** Turn on **Monitor forces and moments**, **Write case**, **Run**.

### 103. `No wall patches in this case …`

**Cause.** No patch has the Wall role.

**Fix.** Assign Wall, re-solve, re-run, **Reload Results**.

### 104. `Could not export the report: …` / `Nothing to export yet…`

**Cause.** No converged run is open or the solver is unknown.

**Fix.** Open a converged run first.

### 105. Loading takes more than 10 s

**Cause.** Large fields or a slow disk.

**Fix.** Click **Cancel**, then **Retry**.

## History and Trust (S-06)

### 106. `Could not load the change history: the history log could not be read (<detail>).`

**Cause.** The history file is damaged or locked.

**Fix.** Open the project folder to check for a lock file; click **Retry**.

### 107. `Could not save the change history to disk (<detail>). Change #<id> was not <done>.`

**Cause.** The history file cannot be written.

**Fix.** Check the folder is writable; repeat the action.

### 108. `Could not suppress change #<id>: the case cannot take the rebuilt values (<problem>).`

**Cause.** The rebuilt values would be invalid.

**Fix.** Check the mesh still has the patches the history names; resolve dependents.

### 109. `The rebuilt case is not valid yet: <problem>`

**Cause.** The rebuilt values fail validation.

**Fix.** Open Case Setup, fix, click **Write case**.

### 110. A row shows `Cannot be suppressed: <reason>`

**Cause.** The reason names it: the row records an action or a decision, is already suppressed or rolled back, predates snapshots, a job runs, or later changes depend on it.

**Fix.** Follow the reason (@tbl:s06-suppress-reasons). For dependents, click **Suppress this change** and choose **Suppress them all**.

### 111. `Choose at least one output quantity.`

**Cause.** All of Cd, Cl, Cm are unchecked.

**Fix.** Check one.

### 112. `Tolerance must be a number greater than 0 and at most 100.`

**Cause.** The tolerance is out of range.

**Fix.** Enter a value in (0, 100].

### 113. `Cannot start the convergence study: the project has no core count.`

**Cause.** No core count.

**Fix.** Enter 1 to 256 on the Mesh screen.

### 114. `Cannot start the convergence study: <reason>.`

**Cause.** The base case has no mesh, or no run.

**Fix.** Mesh the case; run the base case; start again.

### 115. `Convergence study failed: <reason>.`

**Cause.** A mesh or solve in the study failed.

**Fix.** Check that force coefficients are on and the case meshes.

### 116. `The convergence study started but could not be saved: <reason>.`

**Cause.** `<project>.convergence.json` is not writable.

**Fix.** Check the folder.

### 117. `Could not load the convergence studies: the study file could not be read.`

**Cause.** The studies file is damaged.

**Fix.** Open the project folder and check `.convergence.json`.

### 118. `Could not build the credibility record: <detail>.`

**Cause.** Missing run or study data.

**Fix.** Run, then reopen the record.

### 119. Mesh convergence item reads `Not Done — …`

**Cause.** No study covers the latest run.

**Fix.** Run a study after the last run.

## Headless and command line

### 120. `Error: unknown option '<opt>'.`

**Cause.** An unknown flag. Exit 2.

**Fix.** Run `orion --help`.

### 121. `Error: sweep file not found. Check the path and try again.`

**Cause.** The script path is wrong. Exit 2.

**Fix.** Check the path.

### 122. `Error: sweep file is invalid: concurrency must be at least 1. …`

**Cause.** `concurrency` is 0. Exit 2.

**Fix.** Set it to 1 or more.

### 123. `…combination 1 sets unknown parameter '<name>'. Use only end_time, delta_t, write_interval, kinematic_viscosity …`

**Cause.** A parameter outside the seven allowed (`end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`, `alpha_deg`, `beta_deg`, `inlet_speed`). Exit 2.

**Fix.** Use only those seven. Keys such as `concurrency` or `cores_per_case` belong above the first `[[combinations]]` line, not inside a row.

### 124. ``sweep file is invalid: missing field `combinations`.``

**Cause.** The script has no `[[combinations]]`. Exit 2.

**Fix.** Add at least one table.

### 125. `Error: missing required argument <FILE>.`

**Cause.** `run-script` without a file. Exit 2.

**Fix.** Give the script path.

### 126. `Error: missing required argument --headless <SCRIPT>.`

**Cause.** `--openfoam` without `--headless`. Exit 2.

**Fix.** Add `--headless <SCRIPT>`.

### 127. `Error: WSL is not installed on this computer, so no OpenFOAM installation can be found. …`

**Cause.** No WSL. Exit 1.

**Fix.** Install WSL2 and OpenFOAM.

### 128. A sweep case shows `failed` on standard output

**Cause.** Meshing or solving failed, or the case timed out.

**Fix.** Read `mesh.log` and `run.log` in `case-NNNN/`.

### 129. Ctrl+C does not stop at once

**Cause.** The first Ctrl+C stops gracefully.

**Fix.** Press Ctrl+C again to quit at once.

## Reading logs

| Log | Where | Use |
|---|---|---|
| Mesh log | `<project name>.case\mesh-run.log` | Output of the mesh stages. **View log** on the Mesh Workspace opens it. |
| Solver log | `<project name>.case\<run-id>.log` | Full solver output of a run. |
| Sweep logs | `<sweep-stem>-variants\case-NNNN\mesh.log` and `run.log` | One pair per sweep case. |
| App log | `%APPDATA%\ORION\logs\orion.log` (older files `orion.1.log` to `orion.4.log`) | Diagnostics of the application itself; the first line names the version. |

: Reading logs. {#tbl:50-1-reading-logs}
