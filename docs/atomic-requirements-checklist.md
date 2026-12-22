# ORION Atomic Requirements Checklist

Nov 12, 2026 · @Benny

This checklist breaks each ORION requirement into atomic checks. Each check has one measured quantity, one limit, and one unit. You check it off when the measured value meets the limit.

## 1. Rules for an Atomic Check

A requirement in the specification can hold more than one claim. An atomic check holds exactly one. You can check it off with one measurement and one comparison. If you need two numbers to decide, it is two checks.

### 1.1 The Five Rules

1. **One quantity.** Each check measures one thing, for example a time, a count, a size, or an error.
2. **One limit.** Each check has one pass limit, written with a comparison: less than, at most, equal to, at least, or within a stated error.
3. **One unit.** The quantity and the limit use the same unit, and the unit is written in the check.
4. **One method.** The check names the one tool or procedure that gives the number.
5. **Binary result.** The result is pass or fail. A check never gives a partial result.

If a requirement says "and", it usually needs more than one check. If a requirement says "for example", pick the cases and make one check for each.

### 1.2 ID Scheme

The ID of a check is the ID of its parent requirement, then a dot, then a number. For example, ARC-03.1 is the first check of ARC-03. A requirement that is already atomic has one check, numbered .1.

### 1.3 Worked Example

The specification requirement REL-01 says: the application shall autosave at a set interval, with a default of 60 seconds, and only when there are unsaved changes. It has three claims, so it becomes three checks.

| Check | Quantity | Limit | Unit | Method |
| --- | --- | --- | --- | --- |
| REL-01.1 | Default autosave interval | equal to 60 | s | Read the default setting in a clean installation |
| REL-01.2 | Autosave writes while there are no unsaved changes | equal to 0 | writes in 10 min | Count recovery file writes with an idle project |
| REL-01.3 | Edits lost after a forced stop | at most 60 | s of work | Make 100 random edits, stop the process by force, compare the recovered state |

Check REL-01.2 turns the words "only when there are unsaved changes" into a count that must be zero. This is the usual way to make a negative rule measurable.

### 1.4 Columns

| Column | Meaning |
| --- | --- |
| Check | The atomic ID |
| Quantity | The one thing you measure |
| Limit | The pass limit with its comparison |
| Unit | The unit of the quantity and the limit |
| Method | The one tool or procedure that gives the number |
| Done | An empty box. Change it to a tick when the measured value meets the limit. |

### 1.5 Scope and Method of This Checklist

The specification and the reference cases give the limits. Where the specification gave a tolerance with no unit, the check states the unit. Where the specification said a property in words only, such as "shall be clear", this checklist chooses a measurable proxy and marks the check with an asterisk (\*). You shall review each starred check, because the proxy is a decision and not a fact from the specification.

## 2. Foundation Checks (ARC, BAS, REL, PRJ)

### 2.1 Architecture (ARC)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| ARC-01.1 | Python, .NET, Java, or Electron components in the installer | equal to 0 | components | Dependency scan of the installer | \[ \] |
| ARC-02.1 | Installed folder size, without OpenFOAM and WSL | at most 300 | MB | Measure the folder after install | \[ \] |
| ARC-03.1 | Median cold start to interactive window | less than 2.0 | s | 20 cold starts on the reference machine | \[ \] |
| ARC-04.1 | Viewport frame rate with a 5-million-triangle model | at least 30 | frames per s | Profiler on a mid-range GPU | \[ \] |
| ARC-05.1 | GUI input delay while the solver runs | less than 100 | ms | Input latency probe during a solve | \[ \] |
| ARC-05.2 | GUI state after the solver process is stopped | equal to responsive with failure state shown (error ÷ tolerance at most 1.0) | state | Stop the solver, check the GUI | \[ \] |
| ARC-06.1 | Full tutorial case completes through WSL2 | equal to 1 | case | Run pitzDaily through the bridge | \[ \] |
| ARC-06.2 | GUI code lines changed to swap in the stub backend | equal to 0 | lines | Swap by setting and run the suite | \[ \] |
| ARC-07.1 | Edits needed to run an application-made case from a WSL terminal | equal to 0 | edits | Run the case with the standard solver command | \[ \] |
| ARC-08.1 | Format specification published | equal to 1 | document | Check the repository | \[ \] |
| ARC-08.2 | Data lost in a version N to N+1 round trip | equal to 0 | fields | Automated round-trip test | \[ \] |
| ARC-09.1 | Idle working set after 10 minutes with a project open | at most 250 | MB | Process memory reading | \[ \] |
| ARC-10.1 | Modules that build alone in CI | equal to 6 | modules | CI build of each module | \[ \] |
| ARC-10.2 | Modules with passing unit tests | equal to 6 | modules | CI unit test run | \[ \] |

### 2.2 Baseline Behavior (BAS)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| BAS-01.1 | State differences after save and reopen | equal to 0 | differences | Automated state comparison | \[ \] |
| BAS-02.1 | Edits that do not show the unsaved marker | equal to 0 | edits | Scripted UI test of 20 edit types | \[ \] |
| BAS-02.2 | Close prompt choices offered | equal to 3 | choices | Close with unsaved changes | \[ \] |
| BAS-03.1 | State mismatches during 100 undo and 100 redo steps | equal to 0 | mismatches | Scripted edit test | \[ \] |
| BAS-04.1 | Projects in the recent list | equal to 10 | projects | Open 12 projects, count the list | \[ \] |
| BAS-04.2 | Crashes when a listed file is missing | equal to 0 | crashes | Delete a file, open the list | \[ \] |
| BAS-05.1 | Shortcuts that fail to trigger their action | equal to 0 of 7 | shortcuts | Scripted UI test | \[ \] |
| BAS-06.1 | Injected faults with no readable message | equal to 0 of 20 | faults | Fault injection run | \[ \] |
| BAS-06.2 | Raw stack traces shown in the UI | equal to 0 | traces | Search all 20 fault screens | \[ \] |
| BAS-07.1 | Operations over 1 s with no progress indicator | equal to 0 | operations | Scripted run of import, meshing, solving | \[ \] |
| BAS-07.2 | Time for Cancel to stop an operation | less than 3 | s | Timer from click to stop | \[ \] |
| BAS-08.1 | Maximum UI frame time during import, meshing, and solving | less than 50 | ms | Profiler | \[ \] |
| BAS-09.1 | Numeric fields with no unit shown | equal to 0 | fields | UI audit script | \[ \] |
| BAS-09.2 | SI to Imperial conversion error | less than 0.001 | percent | Table-driven test | \[ \] |
| BAS-10.1 | Invalid inputs accepted | equal to 0 of 30 | inputs | Invalid-input test run | \[x\] |
| BAS-10.2 | Files written after a rejected input | equal to 0 | files | Directory comparison | \[x\] |
| BAS-11.1 | Total log size after rotation | at most 100 | MB | Generate logs until rotation | \[ \] |
| BAS-12.1 | Settings lost after restart | equal to 0 | settings | Change all, restart, compare | \[ \] |
| BAS-13.1 | Setup fields with no tooltip | equal to 0 | fields | Lint check in CI | \[ \] |
| BAS-14.1 | Layout differences after restart | equal to 0 | panels | Compare saved and restored layout | \[ \] |
| BAS-15.1 | Clipped controls at 1080p and 100 percent scaling | equal to 0 | controls | Screenshot test | \[ \] |
| BAS-15.2 | Clipped controls at 4K and 200 percent scaling | equal to 0 | controls | Screenshot test | \[ \] |
| BAS-16.1 | Manual steps to reach a running tutorial on a machine with no OpenFOAM | equal to 0 | steps outside the guide | Clean machine test | \[ \] |

### 2.3 Reliability (REL)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| REL-01.1 | Default autosave interval | equal to 60 | s | Read the default on a clean install | \[ \] |
| REL-01.2 | Autosave writes while no unsaved changes exist | equal to 0 | writes in 10 min | Count recovery file writes on an idle project | \[ \] |
| REL-01.3 | Work lost after a forced stop | at most 60 | s | 100 random edits then kill, compare | \[ \] |
| REL-02.1 | Byte differences in the saved project after the recovery file is corrupted | equal to 0 | bytes | Checksum before and after | \[ \] |
| REL-03.1 | Half-written project files after simulated power cuts | equal to 0 of 1,000 | files | 1,000-trial kill during save | \[ \] |
| REL-04.1 | Maximum UI frame time during autosave of a 500 MB project | less than 50 | ms | Profiler | \[ \] |
| REL-05.1 | Time to show the recovery prompt after a crash | less than 3 | s | Timer from launch | \[ \] |
| REL-05.2 | Prompt choices offered | equal to 3 | choices | Read the prompt | \[ \] |
| REL-05.3 | State differences after Restore | equal to 0 | differences | State comparison | \[ \] |
| REL-06.1 | Sessions that recover the last autosave after forced shutdown | equal to 2 of 2 | sessions | One editing and one solving session | \[ \] |
| REL-07.1 | Autosave versions kept | equal to 10 | versions | Count after 12 autosaves | \[ \] |
| REL-07.2 | Explicit saves kept | equal to 5 | saves | Count after 7 saves | \[ \] |
| REL-07.3 | State differences when restoring any kept version | equal to 0 | differences | Restore all 15 and compare | \[ \] |
| REL-08.1 | Setups restored after stop during meshing | equal to 1 | setups | Kill during motorBike meshing | \[ \] |
| REL-09.1 | Free space that triggers the warning | equal to 5 | GB | Fill a test disk | \[x\] |
| REL-09.2 | Free space that triggers the safe pause | equal to 1 | GB | Fill a test disk | \[x\] |
| REL-09.3 | Damaged files after the disk fills | equal to 0 | files | Checksum all project files | \[x\] |
| REL-10.1 | Single flipped bits found on open | equal to 1 of 1 | faults | Flip one bit, open the file | \[ \] |
| REL-11.1 | Time for live residuals to resume after the GUI restarts | less than 5 | s | Kill GUI mid-solve, relaunch, time it | \[x\] |
| REL-11.2 | Missing points in the residual history | equal to 0 | points | Compare with the solver log | \[x\] |
| REL-12.1 | Iterations lost after the solver is killed | at most 1 | write interval | Kill at a random iteration, resume | \[ \] |
| REL-13.1 | Missing points after a GUI crash | equal to 0 | points | Compare history with the log | \[ \] |
| REL-14.1 | Truncated time directories used for resume | equal to 0 | directories | Truncate by hand, resume | \[ \] |
| REL-15.1 | Final force coefficient difference after stop and resume | within 0.1 | percent | Compare with an uninterrupted run | \[ \] |
| REL-15.2 | Gaps in iteration numbering after resume | equal to 0 | gaps | Read the solver log | \[ \] |
| REL-16.1 | Latest valid time directories removed by pruning | equal to 0 | directories | Prune with a 10 GB limit | \[ \] |
| REL-17.1 | Close choices that leave a restartable case | equal to 3 of 3 | choices | Test each choice | \[x\] |

### 2.4 Project and Case Management (PRJ)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| PRJ-01.1 | Missing files after zip, move, and open | equal to 0 | files | Open on a clean machine | \[ \] |
| PRJ-02.1 | Templates that run to the end with no manual edit | equal to 3 of 3 | templates | Run each template | \[ \] |
| PRJ-03.1 | Time to copy a 2 GB case | less than 10 | s | Timer | \[ \] |
| PRJ-04.1 | Cases made by a 5-value sweep | equal to 5 | cases | Count the folders | \[ \] |
| PRJ-05.1 | Run history values that differ from the logs after 3 runs | equal to 0 | values | Compare history and logs | \[ \] |
| PRJ-06.1 | Recognized parts of the imported motorBike case | equal to 3 of 3 | parts | Check geometry, mesh, settings | \[ \] |
| PRJ-07.1 | Residual difference between exported case and in-app run | equal to 0 | residual values | Run from a plain WSL terminal | \[ \] |
| PRJ-08.1 | Project objects missing from the tree | equal to 0 | objects | Compare tree and project | \[ \] |
| PRJ-08.2 | Right-click entries that fail | equal to 0 | entries | Scripted UI test | \[ \] |
| PRJ-09.1 | Force coefficient error after the reference area changes | less than 0.01 | percent | Hand calculation | \[ \] |
| PRJ-10.1 | Notes lost after restart | equal to 0 | notes | Restart and read | \[ \] |
| PRJ-11.1 | Search time over 100 cases | less than 200 | ms | Timer | \[ \] |
| PRJ-12.1 | Re-runs or deletes allowed on a locked run | equal to 0 | actions | Attempt both | \[ \] |

## 3. Geometry and Meshing Checks (GEO, MSH)

### 3.1 Geometry (GEO)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| GEO-01.1 | Load time of a binary STL of 1 million triangles | less than 3 | s | Timer | \[ \] |
| GEO-01.2 | Triangle count difference from the file header | equal to 0 | triangles | Compare counts | \[ \] |
| GEO-02.1 | Face count difference from the CAD source | equal to 0 | faces | Compare counts on the reference STEP | \[ \] |
| GEO-02.2 | Tessellation deviation | less than the set tolerance (error ÷ tolerance at most 1.0) | ratio of deviation to tolerance | Measure the maximum deviation | \[ \] |
| GEO-03.1 | Bounding box error for IGES, OBJ, and PLY files | less than 0.001 | percent | Compare with the known box | \[ \] |
| GEO-04.1 | Size of a 1000 mm part imported as mm, in SI | equal to 1.0 | m | Read the bounding box | \[ \] |
| GEO-04.2 | Warnings for an implausible size (above 1 km or below 1 micrometre) | equal to 2 of 2 | warnings | Import two test parts | \[ \] |
| GEO-05.1 | Vertex error after a 90 degree rotation and its inverse | less than 1e-9 | m | Compare with the first vertices | \[ \] |
| GEO-06.1 | Open-edge loops found in the 5-hole STL | equal to 5 | loops | Run the check | \[ \] |
| GEO-06.2 | Open-edge loops found in a clean sphere | equal to 0 | loops | Run the check | \[ \] |
| GEO-07.1 | Open-edge loops after repair of the 5-hole STL | equal to 0 | loops | Run the check after repair | \[ \] |
| GEO-07.2 | Volume change caused by repair | less than 0.1 | percent | Compare volumes | \[ \] |
| GEO-08.1 | Correctly named regions after exporting 10 face groups | equal to 10 | regions | Read the exported files | \[ \] |
| GEO-09.1 | Faces selected by one click on a cube face at 30 degrees | equal to 1 | faces | Select and count | \[ \] |
| GEO-10.1 | Feature edges found on a cube at 30 degrees | equal to 12 | edges | Extract and count | \[ \] |
| GEO-11.1 | Surface area of the unit cube | equal to 6.0 | m squared | Measure tool | \[ \] |
| GEO-11.2 | Volume of the unit cube | equal to 1.0 | m cubed | Measure tool | \[ \] |
| GEO-11.3 | Volume error of a sphere of radius 1 | within 0.5 | percent of 4.18879 | Measure tool | \[ \] |
| GEO-12.1 | Domain dimension error, 10 chords upstream and 20 downstream | equal to 0 | m | Read the box size | \[ \] |
| GEO-12.2 | Named faces on the domain | equal to 6 | faces | Count names | \[ \] |
| GEO-13.1 | Size error of each refinement shape | less than 0.01 | percent | Measure in the viewport | \[ \] |
| GEO-14.1 | Clip plane move rate | at least 60 | frames per s | Profiler | \[ \] |
| GEO-15.1 | Hole diameter error after cylinder subtract | less than 0.01 | percent | Measure the hole | \[ \] |
| GEO-16.1 | Load time of a 10-million-triangle STL | less than 20 | s | Timer | \[ \] |
| GEO-16.2 | Memory used while loading it | less than 3 | GB | Process memory reading | \[ \] |
| GEO-16.3 | Frame rate with that model | at least 30 | frames per s | Profiler | \[ \] |
| GEO-17.1 | State mismatches over 50 geometry edits undone and redone | equal to 0 | mismatches | Scripted edit test | \[ \] |

### 3.2 Mesh Types and Dimensionality (MSH-01 to MSH-08)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MSH-01.1 | Mesh types that pass checkMesh with zero failed checks | equal to 5 of 5 | types | Mesh the same body five ways | \[ \] |
| MSH-02.1 | O-grid expansion ratio difference from the dictionary | equal to 0 | ratio | Compare mesh and dictionary | \[ \] |
| MSH-02.2 | Failed checkMesh checks on the O-grid | equal to 0 | checks | Run checkMesh | \[ \] |
| MSH-03.1 | motorBike cell count difference from the expected count | less than 10 | percent | Count cells | \[x\] |
| MSH-03.2 | Failed checkMesh checks on motorBike | equal to 0 | checks | Run checkMesh | \[x\] |
| MSH-04.1 | Polyhedral cells with more than 6 faces after conversion | at least 1 | cells | Count cells by face number | \[ \] |
| MSH-04.2 | Solver iterations completed on the polyhedral mesh | at least 1 | iterations | Run one iteration | \[ \] |
| MSH-05.1 | Tutorial runs that finish on a Gmsh-made mesh | equal to 1 | runs | Import and run | \[ \] |
| MSH-06.1 | Cell layers in the thickness direction of the 2D airfoil | equal to 1 | layers | Count layers | \[ \] |
| MSH-06.2 | Faces typed empty on the 2D mesh | equal to 2 | faces | Read the boundary file | \[ \] |
| MSH-06.3 | 3D warnings in the 2D solver log | equal to 0 | warnings | Search the log | \[ \] |
| MSH-07.1 | Pipe flow profile error against the analytic profile | less than 2 | percent | Compare with analytic values | \[ \] |
| MSH-07.2 | Wedge angle | less than 5 | degrees | Read the setting | \[ \] |
| MSH-08.1 | Preview time for a 10-million-cell target | less than 5 | s | Timer | \[x\] |
| MSH-08.2 | Preview cell size error | less than 1 | percent | Compare with the setting | \[x\] |

### 3.3 Refinement and Adaptive Meshing (MSH-09 to MSH-18)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MSH-09.1 | Surface cell size error at level 5 (base size divided by 32) | less than 1 | percent | Measure cells on the wing | \[ \] |
| MSH-10.1 | Cell size error inside a refinement zone | less than 1 | percent | Measure cells | \[ \] |
| MSH-10.2 | Cells outside the buffer that differ from the base size | equal to 0 | cells | Size histogram | \[ \] |
| MSH-11.1 | Distinct cell-size groups from 3 zones with 3 sizes | equal to 3 | groups | Size histogram | \[ \] |
| MSH-12.1 | Refinement level error at 0.1, 0.5, and 1.0 chord | at most 1 | level | Measure cell levels | \[ \] |
| MSH-13.1 | Solved y-plus difference from the target | within 10 | percent | Flat plate run with the calculator height | \[ \] |
| MSH-14.1 | Layer coverage difference from the snappyHexMesh log | equal to 0 | percentage points | Compare report and log | \[ \] |
| MSH-15.1 | Shock thickness reduction against the unrefined run | at least 50 | percent | Bow-shock run | \[ \] |
| MSH-15.2 | Cell count above the set limit | equal to 0 | cells | Read the log | \[ \] |
| MSH-16.1 | Time steps in which the cell count goes above the maximum | equal to 0 of 1,000 | steps | 1,000-step run | \[ \] |
| MSH-16.2 | Cell count change after the field smooths, with unrefine on | less than 0 (a decrease) | cells | Compare counts | \[ \] |
| MSH-17.1 | Initial residual of the second run, relative to the final residual of the first | less than 10 | times | Compare residuals | \[ \] |
| MSH-18.1 | Cell count estimate error | less than 25 | percent | 5 reference geometries | \[x\] |

### 3.4 Solver-Aware Guidance (MSH-19 to MSH-25)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MSH-19.1 | Solver families with a distinct recommendation set | equal to the number of families | families | Unit test | \[ \] |
| MSH-20.1 | Warnings shown for coarse shock cells at Mach 6 | equal to 1 | warnings | Run the blunt-body case | \[x\] |
| MSH-20.2 | Warnings left after refinement | equal to 0 | warnings | Refine and check again | \[x\] |
| MSH-21.1 | Y-plus target change when wall treatment switches | not equal to 0 | change in target | Switch and read the panel | \[ \] |
| MSH-22.1 | Resolved turbulent kinetic energy at the recommended cell size | at least 80 | percent | Estimator output | \[ \] |
| MSH-23.1 | Recommended cells across the interface band | at least 10 | cells | Dam-break panel | \[ \] |
| MSH-24.1 | Fluid to solid cell size ratio at the interface | at most 2 | ratio | Measure at the interface | \[ \] |
| MSH-25.1 | Recommended leading-edge size change when chord doubles | not equal to 0 | change in size | Change chord and read | \[ \] |

### 3.5 Rotary Meshes (MSH-26 to MSH-30)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MSH-26.1 | Rotor zone cell count difference from an independent count | less than 1 | percent | Independent count | \[ \] |
| MSH-27.1 | MRFProperties origin, axis, and omega that differ from the input | equal to 0 | values | Read the file | \[x\] |
| MSH-27.2 | Fan tutorial runs that reach convergence | equal to 1 | runs | Run the fan tutorial | \[x\] |
| MSH-28.1 | Lowest AMI weight over one revolution | at least 0.99 | weight | Read the log | \[ \] |
| MSH-28.2 | Highest AMI weight over one revolution | at most 1.01 | weight | Read the log | \[ \] |
| MSH-29.1 | Quality metrics outside the thresholds over one revolution | equal to 0 | metrics | Two counter-rotating zones | \[ \] |
| MSH-30.1 | Blade surfaces with the preset level in the dictionary | equal to all | surfaces | Read the dictionary | \[ \] |

### 3.6 Automated Mesh Checks (MSH-31 to MSH-36)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MSH-31.1 | Failed checks missing from the report for the skewed mesh | equal to 0 | checks | Compare with checkMesh | \[x\] |
| MSH-31.2 | Failures reported for a good mesh | equal to 0 | failures | Run on a good mesh | \[x\] |
| MSH-32.1 | Metric values that differ from checkMesh | equal to 0 | values | Compare 6 metrics | \[ \] |
| MSH-33.1 | Selected failed cells that differ from the checkMesh set | equal to 0 | cells | Compare sets | \[x\] |
| MSH-34.1 | Known failure patterns with the documented remedy | equal to 5 of 5 | patterns | Run 5 patterns | \[x\] |
| MSH-35.1 | Cell count difference of the VTK mesh in ParaView | equal to 0 | cells | Open and compare | \[x\] |
| MSH-36.1 | Solves that start on a failing mesh with no override | equal to 0 | solves | Try to start | \[ \] |
| MSH-36.2 | Overrides with no recorded reason | equal to 0 | overrides | Read the change history | \[ \] |

### 3.7 Mesh Convergence and Quality Studies (MSH-37 to MSH-44)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MSH-37.1 | Refinement ratio of the generated meshes | at least 1.3 | ratio | Read the settings | \[ \] |
| MSH-37.2 | Cell-count ratio difference from the set ratio | less than 5 | percent | Count cells | \[ \] |
| MSH-38.1 | Extracted quantities that differ from the case output files | equal to 0 | values | Compare values | \[ \] |
| MSH-39.1 | GCI difference from the Roache example | within 1 | percent | Run the data set | \[ \] |
| MSH-39.2 | Order of convergence difference from the Roache example | within 1 | percent | Run the data set | \[ \] |
| MSH-40.1 | Plot values that differ from the table | equal to 0 | values | Compare | \[ \] |
| MSH-40.2 | Extrapolated point position | equal to 0 | cell size | Read the plot data | \[ \] |
| MSH-41.1 | Histogram count total difference from the cell count | equal to 0 | cells | Sum the bins | \[x\] |
| MSH-41.2 | Percentile difference from an independent calculation | less than 0.1 | percent | Independent script | \[x\] |
| MSH-42.1 | Trials in which the true mean is within the standard error | at least 95 | percent of 1,000 | Synthetic signal test | \[ \] |
| MSH-43.1 | Verdict flips when the tolerance is set below the measured change | equal to 1 | flip | Change the tolerance | \[ \] |
| MSH-44.1 | Meshes or results missing after reopening the project | equal to 0 | items | Reopen and compare | \[ \] |

## 4. Physics and Run Control Checks (PHY, RUN)

### 4.1 Session Start and Solver Selection (PHY-01 to PHY-13)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| PHY-01.1 | Wizard combinations with no valid solver | equal to 0 | combinations | Table-driven test over all combinations | \[ \] |
| PHY-02.1 | Controls from other families shown in each family | equal to 0 | controls | UI audit per family | \[ \] |
| PHY-03.1 | LES cases that start with no averaging start time | equal to 0 | cases | Try to start | \[ \] |
| PHY-03.2 | LES cases that start with no CFL limit | equal to 0 | cases | Try to start | \[ \] |
| PHY-04.1 | DDES model dictionary entries that differ from the expected file | equal to 0 | entries | Golden file comparison | \[ \] |
| PHY-04.2 | Grey-area warnings shown when spacing is too large | equal to 1 | warnings | Run with coarse spacing | \[ \] |
| PHY-05.1 | k and omega difference from a hand calculation at 1 percent intensity | less than 0.1 | percent | Hand calculation | \[ \] |
| PHY-06.1 | Time steps with a Courant number above the user limit | equal to 0 | steps | Read the solver log | \[ \] |
| PHY-07.1 | Residual targets in fvSolution that differ from the input | equal to 0 | values | Read the file | \[ \] |
| PHY-08.1 | Gas property values in thermophysicalProperties that differ from the input | equal to 0 | values | Read the file | \[x\] |
| PHY-08.2 | Mach 3 forward-step runs that finish | equal to 1 | runs | Run with rhoCentralFoam | \[x\] |
| PHY-09.1 | Phase or solid controls shown for single-phase incompressible | equal to 0 | controls | UI audit | \[ \] |
| PHY-10.1 | Listed solvers whose tutorial fails from an application-made case | equal to 0 of 8 | solvers | Run each tutorial | \[ \] |
| PHY-11.1 | Scenarios where the recommended solver matches the expected one | at least 18 of 20 | scenarios | Scripted scenarios | \[ \] |
| PHY-11.2 | Recommendations with no stated reasons | equal to 0 | recommendations | Read all 20 | \[ \] |
| PHY-12.1 | Prefilled fields that cannot be edited | equal to 0 | fields | Edit each field | \[ \] |
| PHY-13.1 | Removed or added fields not listed in the change warning | equal to 0 | fields | Compare warning and case diff | \[ \] |
| PHY-13.2 | Case changes after the user cancels the switch | equal to 0 | changes | State comparison | \[ \] |

### 4.2 Boundary and Initial Conditions, Numerics (PHY-14 to PHY-23)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| PHY-14.1 | Offered boundary types that fail in the solver smoke test | equal to 0 | types | Smoke test of every type | \[ \] |
| PHY-14.2 | Invalid types offered for a field | equal to 0 | types | Check the lists | \[ \] |
| PHY-15.1 | Temperature error at 10,000 m | less than 0.1 | percent | Standard atmosphere table | \[ \] |
| PHY-15.2 | Pressure error at 10,000 m | less than 0.1 | percent | Standard atmosphere table | \[ \] |
| PHY-15.3 | Density error at 10,000 m | less than 0.1 | percent | Standard atmosphere table | \[ \] |
| PHY-16.1 | Relative error of inlet velocity components, alpha 5 and beta 2 degrees | less than 1e-6 | ratio | Hand calculation | \[ \] |
| PHY-17.1 | Initial residual of the mapped case, relative to the uniform case | less than 1 | ratio | Compare initial residuals | \[ \] |
| PHY-18.1 | Scheme presets that give an invalid fvSchemes file | equal to 0 of 3 | presets | Validate each file | \[ \] |
| PHY-18.2 | Scheme presets whose run fails to complete | equal to 0 of 3 | presets | Run each | \[ \] |
| PHY-19.1 | Families whose default solvers fail to converge the tutorial | equal to 0 | families | Run each tutorial | \[ \] |
| PHY-20.1 | Flat plate coefficient error against the analytic value | less than 1 | percent | Compare with analytic values | \[ \] |
| PHY-21.1 | Selected function objects missing from controlDict | equal to 0 | objects | Read the file | \[ \] |
| PHY-21.2 | Selected function objects that give no output | equal to 0 | objects | Check output files | \[ \] |
| PHY-22.1 | Saves allowed with a syntax error | equal to 0 | saves | Try to save | \[ \] |
| PHY-22.2 | Errors reported with the wrong line number | equal to 0 | errors | Inject errors at known lines | \[ \] |
| PHY-23.1 | Missing boundary conditions not caught by validation | equal to 0 | conditions | Remove one and validate | \[ \] |
| PHY-23.2 | Validation messages that omit the patch or the field name | equal to 0 | messages | Read the message | \[ \] |

### 4.3 Parametric Models and Studies (PHY-24 to PHY-34)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| PHY-24.1 | Parameters of mixed types stored in the project | equal to 10 of 10 | parameters | Create and reopen | \[ \] |
| PHY-24.2 | Parameters shown with no unit or range | equal to 0 | parameters | Read each | \[ \] |
| PHY-25.1 | Flap angle error after a 20 degree deflection | less than 0.01 | degrees | Measure about the hinge axis | \[ \] |
| PHY-26.1 | Inlet vector difference from a hand calculation after an alpha change | equal to 0 | m/s | Hand calculation | \[ \] |
| PHY-26.2 | Force axis difference from a hand calculation after an alpha change | equal to 0 | degrees | Hand calculation | \[ \] |
| PHY-27.1 | Expression results that differ from the correct value | equal to 0 of 20 | results | 20 test inputs | \[ \] |
| PHY-27.2 | Circular references accepted | equal to 0 | references | Create one | \[ \] |
| PHY-28.1 | Cases made by a 3 by 4 by 2 full factorial | equal to 24 | cases | Count | \[ \] |
| PHY-28.2 | Combinations that appear more than once | equal to 0 | combinations | Check for duplicates | \[ \] |
| PHY-29.1 | Meshes with different settings in a 5-flap-angle study | equal to 0 of 5 | meshes | Compare settings | \[ \] |
| PHY-29.2 | Case folders with no recorded flap angle | equal to 0 of 5 | folders | Read each | \[ \] |
| PHY-30.1 | Meshes made for a 6-angle sweep with rotated inflow | equal to 1 | meshes | Count meshes | \[ \] |
| PHY-31.1 | Maximum cases running at one time with a limit of 2 | at most 2 | cases | Monitor the queue | \[ \] |
| PHY-31.2 | Cases stopped by a failing case | equal to 0 | cases | Inject one failure | \[ \] |
| PHY-32.1 | Plotted values that differ from case output files | equal to 0 | values | Compare | \[ \] |
| PHY-32.2 | CSV export row count difference from the table | equal to 0 | rows | Count rows | \[ \] |
| PHY-33.1 | Iteration reduction from warm starts against cold starts | at least 30 | percent | Reference sweep | \[ \] |
| PHY-34.1 | Cases made by adding one alpha value | equal to 1 | cases | Add and count | \[ \] |
| PHY-34.2 | Existing cases changed by that addition | equal to 0 | cases | Checksum existing cases | \[ \] |

### 4.4 Change History and Rollback (PHY-35 to PHY-42)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| PHY-35.1 | Edits missing from the history after 200 edits | equal to 0 | edits | Compare lists | \[ \] |
| PHY-35.2 | Old or new values that are wrong in the history | equal to 0 | values | Compare with the script | \[ \] |
| PHY-36.1 | Differences between a suppressed-change case and a hand-built case | equal to 0 | settings | Suppress change 3 of 10, compare | \[ \] |
| PHY-37.1 | Dependent changes dropped with no message | equal to 0 | changes | Suppress a patch creation | \[ \] |
| PHY-38.1 | State differences after a rollback and its undo | equal to 0 | differences | State comparison | \[ \] |
| PHY-39.1 | File differences between a re-made input case and the original | equal to 0 | files | Re-make and compare | \[ \] |
| PHY-40.1 | Changed fields missed or added by the state comparison | equal to 0 | fields | Compare with a file diff | \[ \] |
| PHY-41.1 | Comments or bookmarks lost after restart | equal to 0 | items | Restart and read | \[ \] |
| PHY-42.1 | History entries lost up to the last autosave after a forced stop | equal to 0 | entries | Kill and recover | \[ \] |
| PHY-42.2 | History files that a standard diff tool cannot read | equal to 0 | files | Run a diff | \[ \] |

### 4.5 Run Control (RUN)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| RUN-01.1 | Manual steps needed on the pitzDaily template | equal to 0 | steps | Press Run and watch | \[x\] |
| RUN-01.2 | Pipeline stages that fail to complete | equal to 0 of 5 | stages | Read the stage log | \[x\] |
| RUN-02.1 | Stages that leave an invalid case when run alone | equal to 0 of 4 | stages | Validate after each | \[x\] |
| RUN-03.1 | OpenFOAM versions detected correctly | equal to 2 of 2 | versions | v2406 and 11 machines | \[ \] |
| RUN-04.1 | Lines for which pitzDaily fails to complete | equal to 0 of 2 | lines | Run on both lines | \[ \] |
| RUN-05.1 | Processors made by a 4-core decomposition | equal to 4 | processors | Count directories | \[x\] |
| RUN-05.2 | Default core count difference from physical cores minus one | equal to 0 | cores | Read the default | \[x\] |
| RUN-05.3 | Reconstructed result difference from serial | within the solver tolerance (error ÷ tolerance at most 1.0) | ratio | Compare fields | \[x\] |
| RUN-06.1 | Load imbalance difference from an independent calculation | less than 1 | percent | Independent script | \[x\] |
| RUN-07.1 | Time to a restartable directory after a graceful stop | less than 10 | s | Timer | \[x\] |
| RUN-07.2 | Time to end all solver processes after an immediate stop | less than 3 | s | Timer | \[x\] |
| RUN-07.3 | Orphan processes after an immediate stop | equal to 0 | processes | List processes | \[x\] |
| RUN-08.1 | Delay for an end-time change to take effect | at most 1 | write interval | Change during a run | \[x\] |
| RUN-08.2 | End-time changes missing from the history | equal to 0 | changes | Read the history | \[x\] |
| RUN-09.1 | Restart options that start from the wrong time | equal to 0 of 3 | options | Read the first log line | \[ \] |
| RUN-10.1 | Queued cases that run out of order | equal to 0 of 8 | cases | Read the run order | \[ \] |
| RUN-10.2 | Cancelled cases that start | equal to 0 | cases | Cancel and watch | \[ \] |
| RUN-11.1 | Runs that exceed the wall-time limit without a final write | equal to 0 | runs | Set a short limit | \[ \] |
| RUN-12.1 | Failure types given the wrong cause | equal to 0 of 6 | types | Inject 6 failures | \[ \] |
| RUN-13.1 | NaN fields written by an unstable case | equal to 0 | fields | Inspect output | \[ \] |
| RUN-14.1 | Slurm test cases with no live residuals returned | equal to 0 | cases | Submit one case | \[ \] |
| RUN-15.1 | Machines without GPU support that show the option | equal to 0 | machines | Check on a CPU-only machine | \[ \] |
| RUN-16.1 | Notifications per event | equal to 1 | notifications | Trigger each of 3 events | \[ \] |
| RUN-16.2 | Time from event to notification | less than 2 | s | Timer | \[ \] |
| RUN-17.1 | Lines that differ between the in-app log and the file | equal to 0 | lines | Compare | \[ \] |
| RUN-17.2 | Search time over a 1-million-line log | less than 500 | ms | Timer | \[ \] |
| RUN-18.1 | Time estimate error after the 10 percent mark | within 15 | percent | 2,000-iteration run | \[ \] |

## 5. Monitoring, Post-Processing, and Interface Checks (MON, PST, UIX)

### 5.1 Live Monitoring (MON)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MON-01.1 | Panel values that differ from the last solver log values | equal to 0 | values | Compare after each log line | \[ \] |
| MON-01.2 | Panel update delay after a log line | less than 1 | s | Timer | \[ \] |
| MON-02.1 | Residual points that differ from the solver log | equal to 0 | points | Compare to the log | \[ \] |
| MON-02.2 | Missing points in a 10,000-iteration run | equal to 0 | points | Count points | \[ \] |
| MON-03.1 | Time for a cleared variable to disappear from the plot | less than 0.5 | s | Timer | \[ \] |
| MON-03.2 | Variable choices lost after restart | equal to 0 | choices | Restart and read | \[ \] |
| MON-04.1 | Initial or final residual values that differ from the log | equal to 0 of 100 | values | 100 sampled iterations | \[ \] |
| MON-05.1 | Final plotted coefficient difference from the postProcessing file | equal to 0 | coefficient units | Compare | \[ \] |
| MON-06.1 | Delay before a probe added mid-run shows data | at most 1 | write step | Add during a run | \[ \] |
| MON-07.1 | Minimum or maximum values that differ from the log | equal to 0 | values | Compare | \[ \] |
| MON-08.1 | Iterations between reaching the residual target and the converged state | equal to 0 | iterations | Scripted converging log | \[ \] |
| MON-08.2 | Iterations to show diverging when residuals grow | at most 20 | iterations | Scripted diverging log | \[ \] |
| MON-09.1 | CPU use of the monitoring view with 20 plotted variables | less than 5 | percent of one core | Profiler over 1 hour | \[ \] |
| MON-09.2 | Memory used by the monitoring view with 20 plotted variables | less than 200 | MB | Profiler over 1 hour | \[ \] |
| MON-10.1 | Plot frame rate with a 5-million-point history | at least 60 | frames per s | Profiler | \[ \] |
| MON-10.2 | Peaks hidden after thinning | equal to 0 | peaks | Compare maxima and minima | \[ \] |
| MON-11.1 | Cursor values that differ from the stored value | equal to 0 | values | Sample 100 points | \[ \] |
| MON-12.1 | CSV row count difference from the plot point count | equal to 0 | rows | Count rows | \[ \] |
| MON-13.1 | Delay for a cut plane to update after a solver write | less than 5 | s | Timer | \[ \] |
| MON-13.2 | Cut planes that show an older time directory than the latest | equal to 0 | planes | Compare times | \[ \] |
| MON-14.1 | Variables listed that the solver does not write | equal to 0 | variables | Compare list and output | \[ \] |
| MON-14.2 | Variables written by the solver but missing from the list | equal to 0 | variables | Compare list and output | \[ \] |
| MON-15.1 | Cut plane position error for x equal to 1.0 m | less than 0.01 | percent | Measure the cut | \[ \] |
| MON-16.1 | Colour maps available for each variable | at least 4 | maps | Count the maps | \[ \] |
| MON-16.2 | Colour-blind-safe map failures in a simulator check | equal to 0 | failures | Simulator on the map | \[ \] |
| MON-17.1 | Value of 100 shown in the top colour with a fixed range of 0 to 100 | equal to 1 | colour | Inspect the render | \[ \] |
| MON-17.2 | Range modes available | equal to 3 | modes | Count modes | \[ \] |
| MON-18.1 | Live views with no colour bar label or unit | equal to 0 | views | View audit | \[ \] |
| MON-19.1 | Iso-surface cells that do not cross the set value | equal to 0 | cells | Check cell values | \[ \] |
| MON-20.1 | Cells used in low-quality mode | at most 25 | percent | Count cells in the view | \[ \] |
| MON-20.2 | Frame rate in low-quality mode on 10 million cells | at least 30 | frames per s | Profiler | \[ \] |
| MON-21.1 | Solver write errors while the application reads | equal to 0 | errors | Read stress test | \[ \] |
| MON-22.1 | Iterations to show a warning for each injected problem | less than 10 | iterations | Inject 3 problems | \[ \] |
| MON-23.1 | Differences between a saved and a reloaded layout | equal to 0 | settings | Compare | \[ \] |

### 5.2 Post-Processing (PST)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| PST-01.1 | Completed runs from outside the application that open | equal to 1 of 1 | runs | Open the motorBike results | \[ \] |
| PST-02.1 | Time shown that differs from the selected time directory | equal to 0 | time directories | Step through all | \[ \] |
| PST-03.1 | View data difference from an independent ParaView calculation | less than 0.1 | percent | Compare for each tool | \[ \] |
| PST-04.1 | Area-integrated pressure difference from the forces output | less than 0.5 | percent | Compare | \[ \] |
| PST-05.1 | Line plot values that differ from sampled values | equal to 0 of 100 | points | Compare 100 points | \[ \] |
| PST-06.1 | Derived quantity error against a hand calculation | less than 0.1 | percent | 10-cell test, 6 quantities | \[ \] |
| PST-07.1 | Maximum y-plus difference from the yPlus utility | equal to 0 | y-plus | Compare | \[ \] |
| PST-08.1 | Flat plate force total error against the analytic value | less than 1 | percent | Compare | \[ \] |
| PST-09.1 | Average and RMS error on a sine wave | less than 0.1 | percent | Exact values | \[ \] |
| PST-10.1 | Peak frequency error for a 50 Hz test signal | less than 1 | percent | Spectrum | \[ \] |
| PST-11.1 | Non-zero cells in the difference of two identical runs | equal to 0 | cells | Count | \[ \] |
| PST-12.1 | Frames missing or out of order in a 100-frame animation | equal to 0 | frames | Check the frame list | \[ \] |
| PST-13.1 | Cell count difference of the exported VTK file in ParaView | equal to 0 | cells | Open and compare | \[ \] |
| PST-14.1 | Report values that differ from the case files | equal to 0 | values | Compare | \[ \] |
| PST-14.2 | Reports that omit the history state of the run | equal to 0 | reports | Read the report | \[ \] |
| PST-15.1 | Rows in the wrong order after sorting 24 cases by lift | equal to 0 | rows | Check the order | \[ \] |
| PST-16.1 | Open time of a 50 GB case | less than 30 | s | Timer | \[ \] |
| PST-16.2 | Memory used by a 50 GB case | less than 4 | GB | Process memory reading | \[ \] |

### 5.3 User Interface and Help (UIX)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| UIX-01.1 | Icons with no text label in the default setting | equal to 0 | icons | Audit toolbar and tree | \[ \] |
| UIX-02.1 | Workflow bar states that are wrong in 10 conditions | equal to 0 | states | Scripted conditions | \[ \] |
| UIX-03.1 | Controls from other families shown | equal to 0 | controls | Audit per family | \[ \] |
| UIX-04.1 | Marked hard options with no help button | equal to 0 of 100 | options | Option list audit | \[ \] |
| UIX-04.2 | Help texts that lack any of the 4 parts | equal to 0 | texts | Read all 100 | \[ \] |
| UIX-05.1 | Search terms that miss the correct topic | equal to 0 of 10 | terms | Search 10 terms | \[ \] |
| UIX-05.2 | Search time | less than 200 | ms | Timer | \[ \] |
| UIX-06.1 | Controls with no tooltip after 0.5 s | equal to 0 | controls | Scripted hover test | \[ \] |
| UIX-07.1 | Times the tour shows after the first start | equal to 0 | times | Start twice | \[ \] |
| UIX-07.2 | Time for Skip to end the tour | less than 1 | s | Timer | \[ \] |
| UIX-08.1 | New users who finish the steady RANS tutorial in under 30 minutes | at least 4 of 5 | users | Usability test | \[ \] |
| UIX-09.1 | Zone types that show at the wrong size or position | equal to 0 | types | Viewport check | \[ \] |
| UIX-10.1 | Actions with more than one name | equal to 0 | actions | Terminology audit | \[x\] |
| UIX-11.1 | Changes missing from the history panel | equal to 0 | changes | Compare with the history file | \[ \] |
| UIX-11.2 | State difference between a panel rollback and a PHY-36 rollback | equal to 0 | differences | Compare | \[ \] |
| UIX-12.1 | Status bar items that show a wrong value in 10 states | equal to 0 | items | Scripted states | \[ \] |
| UIX-13.1 | Words that miss the correct command | equal to 0 of 20 | words | Command search test | \[ \] |
| UIX-14.1 | Messages with a sentence of more than 25 words | equal to 0 | messages | Script over all messages | \[ \] |
| UIX-15.1 | Workflow steps that need mouse input | equal to 0 | steps | Keyboard-only pitzDaily run | \[x\] |
| UIX-15.2 | Screens with no visible focus mark | equal to 0 of 100 | screens | Audit | \[x\] |
| UIX-16.1 | Clipped labels at 200 percent text scaling | equal to 0 | labels | Screenshot test of 20 screens | \[x\] |
| UIX-17.1 | Controls with no name or role for the screen reader | equal to 0 | controls | Accessibility scan | \[ \] |
| UIX-18.1 | States a reviewer cannot identify in grey scale | equal to 0 | states | Grey-scale screenshots | \[ \] |
| UIX-19.1 | Modules and terms with no wiki page | equal to 0 | pages | Page count check against the master list | \[ \] |
| UIX-19.5 | Edit controls on wiki pages | equal to 0 | controls | Scan of all pages | \[ \] |
| UIX-19.2 | Time to open the wiki with the network off | less than 2 | s | Timer with the network off | \[ \] |
| UIX-19.3 | Time for a search to find the correct page, for each of 20 listed terms | less than 200 | ms | Scripted search test | \[ \] |
| UIX-19.4 | Wiki pages that fail to load with the network off | equal to 0 | pages | Crawl of all pages with the network off | \[ \] |
| UIX-20.1 | Time to show the preview box, for each of 200 random links | less than 300 | ms | Scripted hover test | \[ \] |
| UIX-20.2 | Cross-references and citations with no summary | equal to 0 | links | Link check of all pages | \[ \] |
| UIX-20.3 | Summaries longer than 40 words | equal to 0 | summaries | Word count of every summary | \[ \] |
| UIX-21.1 | Solver types with fewer than 2 example cases | equal to 0 | solver types | Manifest check | \[ \] |
| UIX-21.2 | Applications with fewer than 2 example cases | equal to 0 | applications | Manifest check | \[ \] |
| UIX-21.3 | Run time of each example case on the reference machine | less than 10 | min | Timed run of every example | \[ \] |
| UIX-21.4 | Advanced options used in an example case | equal to 0 | options | Scan of example settings against the advanced option list | \[ \] |
| UIX-21.5 | Listed examples missing from the disk after an install with the examples component | equal to 0 | files | Install with the component, then compare the disk with the manifest | \[ \] |
| UIX-21.6 | Example cases with more than 1 goal | equal to 0 | examples | Manifest check of the goal field | \[ \] |
| UIX-22.1 | Guides with no expected result and no tolerance | equal to 0 | guides | Guide scan | \[ \] |
| UIX-22.2 | Manual file edits needed to follow a guide, for each of 10 random guides | equal to 0 | edits | Tester follows the guide | \[ \] |
| UIX-22.3 | Guides that do not open their example case in the application | equal to 0 | guides | Scripted open test of every guide | \[ \] |
| UIX-22.4 | Help buttons that open the wrong wiki page, in a test of 100 | equal to 0 | buttons | Scripted click test | \[ \] |
| UIX-22.5 | Guides with no link from the wiki | equal to 0 | guides | Link check from the wiki index | \[ \] |
| UIX-23.1 | Time to switch between dark and light theme | less than 1 | s | Timer, no restart | \[ \] |
| UIX-23.2 | Windows theme changes, of 10, that the application does not follow in follow-system mode | equal to 0 | changes | Scripted OS theme change | \[ \] |
| UIX-24.1 | Text pairs under 4.5 to 1 contrast, 20 screens, both themes | equal to 0 | pairs | Automated contrast scan | \[ \] |
| UIX-24.2 | Icon and border pairs under 3 to 1 contrast, 20 screens, both themes | equal to 0 | pairs | Automated contrast scan | \[ \] |
| UIX-25.1 | Named colour tokens in the application | at least 100 | tokens | Token list count | \[ \] |
| UIX-25.2 | Token changes, of 10 in a theme file, that do not show on screen | equal to 0 | changes | Screenshot compare | \[ \] |
| UIX-25.3 | Time to show a theme file change | less than 1 | s | Timer, no restart | \[ \] |
| UIX-25.4 | Invalid theme files, of 20, that crash the application or give no line number | equal to 0 | files | Invalid file test | \[ \] |
| UIX-25.5 | Colour differences after an export and import round trip | equal to 0 | tokens | Token compare | \[ \] |
| UIX-26.1 | Panel position error after 10 moves and a restart | less than or equal to 1 | pixel | Scripted moves and restart | \[ \] |
| UIX-26.2 | Built-in layouts (setup, meshing, monitoring) | at least 3 | layouts | Layout list count | \[ \] |
| UIX-26.3 | Saved named layouts, of 10, that recall with a panel more than 1 pixel off | equal to 0 | layouts | Save and recall test | \[ \] |
| UIX-27.1 | Settings, of 20, that differ between the settings screen and the settings file | equal to 0 | settings | Change in each place, then compare | \[ \] |
| UIX-27.2 | Rebound commands, of 20, that fail after a restart | equal to 0 | commands | Rebind, restart, run | \[ \] |
| UIX-27.3 | Shortcut conflicts, of 10, that show no warning | equal to 0 | conflicts | Deliberate conflict test | \[ \] |
| UIX-28.1 | Time to open the command palette | less than 100 | ms | Timer | \[ \] |
| UIX-28.2 | Menu commands, of 50, that are not in the first 3 palette results | equal to 0 | commands | Scripted search | \[ \] |
| UIX-28.3 | Time for the palette to show results for each search | less than 100 | ms | Timer in scripted search | \[ \] |
| UIX-29.1 | Regions missing from the default layout (tree, 3D view, properties, bottom panel) | equal to 0 | regions | Screenshot test at 1920 by 1080 | \[ \] |
| UIX-29.2 | Share of the window area used by the 3D view at 1920 by 1080 | at least 50 | percent | Screenshot measure | \[ \] |
| UIX-29.3 | Tools with an icon and no text label | equal to 0 | tools | Tool audit | \[ \] |
| UIX-29.4 | Third-party brand names, logos, or icon sets not in the licence list | equal to 0 | items | Scan of text, icons, and installer files | \[x\] |
| UIX-30.1 | Time for the 3D view, the plots, and the wiki to change after a theme switch | less than 1 | s | Timer on each of the 3 | \[ \] |
| UIX-30.2 | Elements that keep the old theme, 20 screens | equal to 0 | elements | Screenshot scan | \[ \] |
| UIX-30.3 | Colour map legends under 4.5 to 1 contrast in either theme | equal to 0 | legends | Contrast scan of every colour map | \[ \] |
| UIX-31.1 | Icon sets in the application | equal to 1 | sets | Icon audit | \[ \] |
| UIX-31.2 | Icons with a stroke width different from the set width | equal to 0 | icons | Automated file scan | \[ \] |
| UIX-31.3 | Raster icons (not vector) | equal to 0 | icons | File type scan | \[ \] |
| UIX-31.4 | Common actions, of 12, that do not use the standard symbol in the style guide | equal to 0 | actions | Comparison with the style guide list | \[ \] |
| UIX-31.5 | Common icons, of 12, that fewer than 4 of 5 new users name correctly | equal to 0 | icons | Naming test with 5 new users | \[ \] |
| UIX-31.6 | Icons that keep their old colour after a theme switch | equal to 0 | icons | Screenshot scan before and after the switch | \[ \] |
| UIX-32.1 | Buttons with no text label in the default mode | equal to 0 | buttons | Button audit | \[ \] |
| UIX-32.2 | Buttons with no tooltip in compact mode | equal to 0 | buttons | Button audit in compact mode | \[ \] |
| UIX-32.3 | Time to show a tooltip | less than 500 | ms | Scripted hover timer | \[ \] |
| UIX-32.4 | Labels with more than 3 words | equal to 0 | labels | Word count of every label | \[ \] |
| UIX-33.1 | Commands in no workflow group | equal to 0 | commands | Command registry audit | \[ \] |
| UIX-33.2 | Commands that need more than 3 clicks from the main window | equal to 0 | commands | Scripted click count | \[ \] |
| UIX-33.3 | Menu or tree levels deeper than 3 | equal to 0 | levels | Command registry audit | \[ \] |
| UIX-33.4 | Collapsed groups, of 20, that open again after a restart | equal to 0 | groups | Collapse, restart, compare | \[ \] |
| UIX-34.1 | Time to open a context menu | less than 100 | ms | Scripted right-click on 20 object types | \[ \] |
| UIX-34.2 | Object types, of 20, with a context menu that lists no command | equal to 0 | types | Scripted right-click | \[ \] |
| UIX-34.3 | Listed context menu commands that fail when run on the object | equal to 0 | commands | Run every listed command | \[ \] |
| UIX-35.1 | Coordinate difference at 10 known points | less than 0.001 | mm | Compare with the reference file | \[ \] |
| UIX-35.2 | Field value difference from the case file at 10 known points | less than 0.01 | percent | Compare with the case file | \[ \] |
| UIX-35.3 | Items missing from the query panel for a cell (of 6) | equal to 0 | items | Panel check | \[ \] |
| UIX-35.4 | Time to update the query panel on a mesh of 10 million cells | less than 200 | ms | Timer | \[ \] |
| UIX-36.1 | Wrong entities picked in 20 clicks in each of the 6 pick modes | equal to 0 | clicks | Scripted clicks on the unit cube and sphere | \[ \] |
| UIX-36.2 | Cell count difference of a box select from the reference count | equal to 0 | cells | Box select on a known region | \[ \] |
| UIX-36.3 | Command inputs that need an entity and have no pick button | equal to 0 | inputs | Command registry audit | \[ \] |
| UIX-36.4 | Time to show the selection highlight | less than 100 | ms | Timer | \[ \] |
| UIX-37.1 | Panels with more than 12 ungrouped options | equal to 0 | panels | Panel audit | \[ \] |
| UIX-37.2 | Advanced options shown by default | equal to 0 | options | Comparison with the advanced option list | \[ \] |
| UIX-37.3 | Options, of 20 searched, that the panel search does not find | equal to 0 | options | Scripted search | \[ \] |
| UIX-38.1 | Installed size of wiki, hover summaries, icons, and fonts | at most 60 | MB | A size script sums these files on a clean install | \[ \] |
| UIX-38.2 | Installed size of the whole application | less than 300 | MB | A size script measures the folder of a clean install, without OpenFOAM and WSL | \[ \] |
| UIX-39.1 | Examples without an application version range or an OpenFOAM line in the manifest | equal to 0 | examples | A manifest check reads every example | \[ \] |
| UIX-39.2 | Network requests from the application while it opens the wiki and 10 examples | equal to 0 | requests | A network trace of one full session | \[ \] |
| UIX-40.1 | Panels outside the visible area after removal of 1 of 2 monitors | equal to 0 | panels | A script removes a monitor and reads the panel positions | \[ \] |
| UIX-40.2 | Icon size error after a move between a 100 percent and a 150 percent monitor | at most 1 | pixel | A screenshot measure before and after the move, with no restart | \[ \] |
| UIX-41.1 | User-visible string literals outside the resource files | equal to 0 | literals | A source scan | \[ \] |
| UIX-41.2 | Truncated labels in a test language 40 percent longer than English, on 20 listed screens | equal to 0 | labels | A screenshot audit of the 20 screens | \[ \] |
| UIX-41.3 | Failures to open and run a project in a folder with 10 non-ASCII characters in its name | equal to 0 | failures | A scripted open and run of the reference case | \[x\] |

## 6. Advanced Physics and Numerical Quality Checks (ADV, NUM)

In this section, a check marked with the word "published" uses the reference value in the validation library. The library entry shall name the data source, the tolerance, and the basis of the tolerance (NUM-19). A check marked with an asterisk (\*) uses a measurable proxy that you shall review.

### 6.1 Hypersonic and High-Speed Flow (ADV-01 to ADV-11)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| ADV-01.1 | Real-gas stand-off distance difference from the perfect-gas result, in the published direction | equal to the published sign (sign match, 1 of 1) | direction | Mach 10 blunt body | \[ \] |
| ADV-02.1 | Nonequilibrium warnings at Mach 12 and 30 km | equal to 1 | warnings | Run the case | \[ \] |
| ADV-02.2 | Nonequilibrium warnings at Mach 2 | equal to 0 | warnings | Run the case | \[ \] |
| ADV-03.1 | Air viscosity error at 300 K | less than 0.5 | percent | Published values | \[ \] |
| ADV-03.2 | Air viscosity error at 1000 K | less than 0.5 | percent | Published values | \[ \] |
| ADV-04.1 | Flat plate heat flux error at Mach 6 | within 15 | percent | Eckert reference temperature method | \[ \] |
| ADV-05.1 | Wall types that write the wrong boundary condition | equal to 0 of 3 | types | Read each file | \[ \] |
| ADV-05.2 | Radiative-equilibrium wall temperature error | within 2 | percent | Hand calculation | \[ \] |
| ADV-06.1 | Detected shock angle error on a Mach 3 wedge | less than 1 | degree | Oblique shock theory | \[ \] |
| ADV-07.1 | Shock-region cell count reduction at the same shock thickness | at least 30 | percent | Before and after the aid | \[ \] |
| ADV-08.1 | Carbuncle warnings on the known case | equal to 1 | warnings | Run the case | \[ \] |
| ADV-08.2 | Carbuncles left after the suggested scheme | equal to 0 | carbuncles | Run with the scheme | \[ \] |
| ADV-09.1 | Reflected pressure pulse amplitude | less than 5 | percent | Pulse test | \[ \] |
| ADV-10.1 | Ramp inlet pressure recovery error | within 2 | percent | Published value | \[ \] |
| ADV-11.1 | Nozzle thrust error | within 3 | percent | Isentropic calculation | \[ \] |

### 6.2 Subsonic, Transonic, and Low-Speed Flow (ADV-12 to ADV-17)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| ADV-12.1 | Shock position error with the density-based solver | within 2 | percent of chord | Transonic airfoil | \[ \] |
| ADV-12.2 | Shock position error with the pressure-based solver | within 2 | percent of chord | Transonic airfoil | \[ \] |
| ADV-13.1 | Warnings for a compressible solver at Mach 0.1 | equal to 1 | warnings | Run the case | \[ \] |
| ADV-13.2 | Incompressible solver offered in that warning | equal to 1 | offers | Read the warning | \[ \] |
| ADV-14.1 | Transition point error on a flat plate | within 15 | percent | Empirical correlation | \[ \] |
| ADV-15.1 | Steady-solver warnings on a stalled airfoil | equal to 1 | warnings | Run the case | \[ \] |
| ADV-15.2 | Lift history samples with a defined mean in the transient option | at least 1 | mean value | Run the transient option | \[ \] |
| ADV-16.1 | Relative velocity between moving ground and freestream | equal to 0 | m/s | Read the field | \[ \] |
| ADV-17.1 | Inlet profile error against the log law at 10 heights | less than 1 | percent | Compare 10 points | \[ \] |

### 6.3 Rotors, Propellers, Wind Turbines, Fans (ADV-18 to ADV-24)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| ADV-18.1 | Propeller thrust error | within the published tolerance (error ÷ tolerance at most 1.0) | ratio | Reference propeller | \[ \] |
| ADV-18.2 | Propeller torque error | within the published tolerance (error ÷ tolerance at most 1.0) | ratio | Reference propeller | \[ \] |
| ADV-18.3 | Rotor outputs missing from the report (thrust, torque, power, power coefficient, thrust coefficient, figure of merit) | equal to 0 of 6 | outputs | Read the report | \[ \] |
| ADV-19.1 | Actuator disk thrust error against the set value | within 2 | percent | Run the case | \[ \] |
| ADV-20.1 | Wake velocity deficit error at 5 diameters | within 15 | percent | Published reference | \[ \] |
| ADV-21.1 | Rotors that report their own thrust | equal to 2 of 2 | rotors | Two-rotor run | \[ \] |
| ADV-22.1 | Blade rotation error after a 2 degree pitch change | less than 0.01 | degrees | Measure about the pitch axis | \[ \] |
| ADV-23.1 | Cases made by an 8-value sweep | equal to 8 | cases | Count | \[ \] |
| ADV-23.2 | Points on the power coefficient curve | equal to 8 | points | Read the plot | \[ \] |
| ADV-24.1 | Fan pressure rise error against published data | within 5 | percent | Fan curve | \[ \] |

### 6.4 Moving Bodies and Coupled Physics (ADV-25 to ADV-30)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| ADV-25.1 | Falling sphere terminal velocity error | within 3 | percent | Drag balance | \[ \] |
| ADV-26.1 | Store path error against the published path | within 10 | percent | Reference store separation | \[ \] |
| ADV-27.1 | Exported load difference from the CFD force | less than 0.5 | percent | Integrate the loads | \[ \] |
| ADV-28.1 | Flap tip displacement error | within 5 | percent | Flexible flap reference | \[ \] |
| ADV-29.1 | Heated plate surface temperature error | within 3 | percent | Analytic result | \[ \] |
| ADV-30.1 | Porous zone pressure drop error | within 5 | percent | Darcy-Forchheimer value | \[ \] |

### 6.5 Acoustics, Icing, Combustion, Particles (ADV-31 to ADV-35)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| ADV-31.1 | Far-field pressure error for a pulsating sphere | within 5 | percent | Analytic result | \[ \] |
| ADV-32.1 | Cylinder collection efficiency error | within 10 | percent | Published data | \[ \] |
| ADV-33.1 | Particle relaxation time error | within 5 | percent | Uniform flow test | \[ \] |
| ADV-34.1 | Flame speed error | within 10 | percent | Published value | \[ \] |
| ADV-35.1 | Scalar mass balance error in a pipe | less than 0.1 | percent | Mass balance | \[ \] |

### 6.6 Internal Flow and Pipes (ADV-36 to ADV-40)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| ADV-36.1 | Friction factor error against the Moody chart | within 3 | percent | Water at a stated Reynolds number | \[ \] |
| ADV-37.1 | Mass flow balance error | less than 0.1 | percent | Inlets and outlets | \[ \] |
| ADV-37.2 | 90 degree bend pressure drop error | within 10 | percent | Handbook value | \[ \] |
| ADV-38.1 | Power-law fluid velocity profile error | within 2 | percent | Analytic result | \[ \] |
| ADV-39.1 | Pipe exit profile difference from the inlet profile | less than 1 | percent | Compare profiles | \[ \] |
| ADV-40.1 | Cells with pressure below vapour pressure that carry no vapour | equal to 0 | cells | Venturi case | \[ \] |

### 6.7 Numerical Quality and Validation (NUM)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| NUM-01.1 | Converged runs reported as fail | equal to 0 | runs | Synthetic converged run | \[ \] |
| NUM-01.2 | Drifting runs reported as pass | equal to 0 | runs | Synthetic drifting run | \[ \] |
| NUM-02.1 | Iterative error estimate error | within 20 | percent | Synthetic drift signal | \[ \] |
| NUM-03.1 | Duct mass imbalance | less than 0.1 | percent | Closed-form duct | \[x\] |
| NUM-03.2 | Report difference from an independent calculation | equal to 0 | percent | Independent script | \[x\] |
| NUM-04.1 | Out-of-range wall face percentage error | less than 1 | percentage points | Mesh with a known region | \[ \] |
| NUM-05.1 | Courant number difference from the solver log | equal to 0 | Courant number | Compare | \[x\] |
| NUM-05.2 | Warnings missing for a time step that is too large | equal to 0 | warnings | Run an oversize step | \[x\] |
| NUM-06.1 | Observed order difference from the scheme order | within 10 | percent | Three time steps, ratio 2 | \[x\] |
| NUM-07.1 | Suggested averaging start outside 2 to 3 s | equal to 0 | suggestions | Synthetic 2 s transient | \[ \] |
| NUM-08.1 | Cases made by a three-scheme study | equal to 3 | cases | Count | \[ \] |
| NUM-09.1 | Combined uncertainty difference from a hand calculation | less than 1 | percent | Known-error case | \[ \] |
| NUM-10.1 | Cases made by a three-model study | equal to 3 | cases | Count | \[ \] |
| NUM-11.1 | Output mean error on a linear test function | less than 2 | percent | Analytic value | \[ \] |
| NUM-11.2 | Output variance error on a linear test function | less than 2 | percent | Analytic value | \[ \] |
| NUM-12.1 | Measured points that fail to load from a 100-point CSV | equal to 0 | points | Load and count | \[ \] |
| NUM-12.2 | Difference table values that differ from a hand calculation | equal to 0 | values | Compare | \[ \] |
| NUM-13.1 | Library cases that fail to run and compare in one step | equal to 0 | cases | Run the library | \[ \] |
| NUM-14.1 | Solvers and models with no limits section in help | equal to 0 | entries | Help text audit | \[x\] |
| NUM-15.1 | Credibility record items missing or not marked | equal to 0 of 4 | items | Read a record | \[x\] |
| NUM-16.1 | Momentum-balance drag difference from surface-integrated drag | within 3 | percent | Flat plate | \[x\] |
| NUM-17.1 | Injected negative values not found | equal to 0 | values | Inject one | \[ \] |
| NUM-18.1 | Left-right force ratio difference from 1 | within 0.5 | percent | Symmetric cylinder | \[x\] |
| NUM-19.1 | Library cases with a missing source, tolerance, or basis | equal to 0 | cases | Library script | \[x\] |
| NUM-20.1 | Fields filled in each reference case definition | equal to 5 of 5 fields (source, citation, quantity, tolerance with unit, tolerance basis) | fields | A script reads every definition of the next phase on the day before it starts | \[x\] |
| NUM-20.2 | Reference cases of the next phase without a definition | equal to 0 cases | cases | A script lists the propeller, ramp inlet, nozzle, store separation, and flexible flap cases and counts the missing ones | \[x\] |

## 7. Integration, Verification, and Standards Checks (INT, VER, MIL, FAA)

### 7.1 Integration and Toolchain (INT)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| INT-01.1 | Closed-source tools needed to finish the pitzDaily workflow | equal to 0 | tools | Bill of materials | \[ \] |
| INT-01.2 | Core tools with no licence listed | equal to 0 | tools | Bill of materials | \[ \] |
| INT-02.1 | Result difference between a script run and a GUI run | equal to 0 | values | Run both, compare | \[x\] |
| INT-02.2 | GUI inputs needed by the script run | equal to 0 | inputs | Run with no display | \[x\] |
| INT-03.1 | Command-line pitzDaily runs that finish on a machine with no display | equal to 1 | runs | Run it | \[ \] |
| INT-04.1 | Case file differences after replaying a 50-action recording | equal to 0 | files | Replay and compare | \[ \] |
| INT-05.1 | Solver templates added by the sample plugin that show in the wizard | equal to 1 | templates | Install and open | \[ \] |
| INT-05.2 | Invalid cases made from that template | equal to 0 | cases | Validate | \[ \] |
| INT-06.1 | Text difference lines for two setups that differ in one value | equal to 1 | lines | Text diff | \[ \] |
| INT-07.1 | Geometry updates missed after one CAD dimension changes | equal to 0 | updates | Change and reload | \[ \] |
| INT-08.1 | Measured size error after a 10 percent change of a named dimension | less than 0.01 | percent | Measure | \[ \] |
| INT-09.1 | Cell count change in a round trip through each format | equal to 0 of 5 | formats | Round trip | \[ \] |
| INT-09.2 | Patch name changes in a round trip through each format | equal to 0 of 5 | formats | Round trip | \[ \] |
| INT-10.1 | Cell count difference of CGNS and VTK files in ParaView | equal to 0 | cells | Open and compare | \[ \] |
| INT-11.1 | SU2 force coefficient difference from the OpenFOAM result | within 5 | percent | Reference compressible case | \[ \] |
| INT-12.1 | Optimizer minimum error after 20 evaluations | within the set tolerance (error ÷ tolerance at most 1.0) | ratio | Known minimum | \[ \] |
| INT-13.1 | Duplicate rows after merging two studies | equal to 0 | rows | Merge and check | \[ \] |
| INT-14.1 | Held-out case error from the surrogate table | within 2 | percent | Interpolate one case | \[ \] |
| INT-15.1 | File differences between copied-back results and cluster files | equal to 0 | files | Checksum | \[ \] |
| INT-16.1 | Result difference between the container run and the WSL2 run | equal to 0 | values | Compare | \[ \] |
| INT-17.1 | Disk saved by in-situ slices against full-field writing | at least 80 | percent | Compare sizes | \[ \] |
| INT-18.1 | Disk saved by compression | greater than 0 | percent | Compare sizes | \[ \] |
| INT-18.2 | Files deleted with no prompt | equal to 0 | files | Run the cleanup | \[ \] |
| INT-19.1 | Libraries missing from the About window | equal to 0 | libraries | Compare with the bill of materials | \[ \] |
| INT-19.2 | Licences not approved by a reviewer | equal to 0 | licences | Review | \[ \] |
| INT-20.1 | Places missing the OpenFOAM notice (About window, installer) | equal to 0 of 2 | places | Read both | \[ \] |
| INT-21.1 | Projects that use a different installation from the one selected | equal to 0 | projects | Select and run | \[ \] |
| INT-22.1 | pitzDaily workflow steps that fail with the network off | equal to 0 | steps | Run offline | \[x\] |
| INT-23.1 | Outgoing project data during a full workflow | equal to 0 | bytes | Network monitor | \[x\] |
| INT-24.1 | Network connections opened in locked mode | equal to 0 | connections | Network monitor | \[ \] |

### 7.2 Performance, Verification, and Release (VER)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| VER-01.1 | Tutorial cases whose results differ from a manual run beyond solver tolerance | equal to 0 of 10 | cases | Run both ways | \[ \] |
| VER-02.1 | P0 requirements with no test in the suite | equal to 0 | requirements | Traceability script | \[ \] |
| VER-02.2 | CI suite run time | less than 60 | min | Build server timer | \[ \] |
| VER-03.1 | Validation cases outside the published tolerance | equal to 0 of 5 | cases | Run the set | \[ \] |
| VER-04.1 | Trials where the recovered project loses more than the limits | equal to 0 of 1,000 | trials | Random stop test | \[ \] |
| VER-05.1 | Memory growth over 72 hours | less than 5 | percent | Soak test | \[ \] |
| VER-05.2 | Crashes or freezes over 72 hours | equal to 0 | events | Soak test | \[ \] |
| VER-06.1 | Performance requirements that miss their limit on the reference machine | equal to 0 of 5 | requirements | Profiler on ARC-03, ARC-09, BAS-08, MON-09, GEO-16 | \[ \] |
| VER-07.1 | Clean machines where the installer fails | equal to 0 of 2 | machines | Windows 10 and 11 | \[ \] |
| VER-07.2 | Clean machines where the first-run check or tutorial fails | equal to 0 of 2 | machines | Windows 10 and 11 | \[ \] |
| VER-08.1 | Test projects removed by uninstall | equal to 0 | projects | Uninstall and list | \[ \] |
| VER-08.2 | Application files left after uninstall, outside user data | equal to 0 | files | Directory scan | \[ \] |
| VER-09.1 | Out-of-range values accepted | equal to 0 | values | Range test | \[ \] |
| VER-09.2 | Limit values rejected | equal to 0 | values | Range test | \[ \] |
| VER-10.1 | New users who finish a mesh and a run with no help from a person | at least 4 of 5 | users | Usability test | \[ \] |
| VER-11.1 | Duplicate requirement IDs | equal to 0 | IDs | Document script | \[ \] |
| VER-11.2 | Requirements with no priority or no pass criterion | equal to 0 | requirements | Document script | \[ \] |
| VER-12.1 | Requirements with no test or code module in the traceability table | equal to 0 | requirements | Script over the table | \[ \] |
| VER-13.1 | Releases with no release notes or no known-issues list | equal to 0 | releases | Check before publishing | \[ \] |
| VER-14.1 | Crash reports sent with no consent | equal to 0 | reports | Force a crash | \[ \] |
| VER-15.1 | Libraries with an unapproved licence | equal to 0 | libraries | Licence scan | \[ \] |
| VER-16.1 | Installer or executables with an invalid signature | equal to 0 | files | Windows signature check | \[ \] |
| VER-16.2 | SmartScreen blocks on a clean machine | equal to 0 | blocks | Run the installer | \[ \] |
| VER-17.1 | Updates with a bad signature that install | equal to 0 | updates | Offer a bad update | \[ \] |
| VER-17.2 | Projects that fail to open after an update rollback | equal to 0 | projects | Roll back and open | \[ \] |
| VER-17.3 | Update checks made without user agreement | equal to 0 | checks | Network monitor | \[ \] |
| VER-18.1 | Earlier released versions whose projects fail to open | equal to 0 | versions | Open one per version | \[ \] |
| VER-18.2 | Migrations with no backup file made first | equal to 0 | migrations | Check before each migration | \[ \] |
| VER-19.1 | Checksum difference between two builds from the same source | equal to 0 | bytes | Build on two machines | \[ \] |
| VER-20.1 | Solver types or applications released with fewer than 2 passing example cases | equal to 0 | items | Release check | \[ \] |
| VER-20.2 | Failing example cases on the validation run | equal to 0 | examples | Validation run | \[ \] |
| VER-21.1 | Manual steps to build the installer, update package, and manifest from one tag | equal to 0 | steps | Run the release script on a clean runner | \[ \] |
| VER-21.2 | Files whose manifest hash differs from the file hash | equal to 0 | files | A script computes SHA-256 of each release file and compares it with the manifest | \[ \] |
| VER-22.1 | Network requests in 24 hours with the update source set to none | equal to 0 | requests | A network trace of an idle and a working session | \[ \] |
| VER-22.2 | Network requests when a local folder holds a newer signed package | equal to 0 | requests | A network trace while the update is offered and installed | \[ \] |
| VER-22.3 | Bytes of project data or personal data sent in an update check to a URL | equal to 0 | bytes | A proxy records the request body of 10 checks | \[ \] |
| VER-23.1 | Installs that start without a confirmation or without release notes shown first | equal to 0 | installs | 10 scripted updates | \[ \] |
| VER-23.2 | Active solver runs stopped or not warned about during an update offer | equal to 0 | runs | 10 trials with a run active | \[ \] |
| VER-24.1 | Preview releases offered with the stable channel chosen | equal to 0 | releases | A test feed of 5 stable and 5 preview releases | \[ \] |

### 7.3 Military Standards Alignment (MIL)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| MIL-01.1 | DoDI 5000.61 Section 3.1 items missing from the V&V report and not marked as not provided | equal to 0 | items | Export the pitzDaily mesh study report | \[ \] |
| MIL-02.1 | Criteria with a wrong pass or fail result | equal to 0 | criteria | Study with 3 criteria, 1 set to fail | \[ \] |
| MIL-03.1 | Exported files missing any of the 4 identity fields | equal to 0 | files | One report, one plot image, one data table | \[ \] |
| MIL-03.2 | Input hash unchanged after a one-character input change | equal to 0 | hashes | Edit one case file and export again | \[ \] |
| MIL-04.1 | Uses of a data set with missing pedigree that show no mark | equal to 0 | uses | CSV with the uncertainty removed, in a plot and a report | \[ \] |
| MIL-05.1 | Setup assumptions missing from the register of a steady incompressible RANS run with a symmetry plane | equal to 0 | assumptions | Read the register | \[ \] |
| MIL-06.1 | Force coefficient difference between the original run and the evidence-package rerun | within solver tolerance | coefficient | Rerun on a second machine | \[ \] |
| MIL-06.2 | Manifest hashes that differ from the file hash | equal to 0 | files | Hash every file of the package | \[ \] |
| MIL-07.1 | Exported files of a marked project missing a set marking | equal to 0 | files | Export every output type of a test project | \[ \] |
| MIL-08.1 | Derivative error against the known value | within 1 | percent | Synthetic linear-coefficient sweep | \[ \] |
| MIL-09.1 | Axis transformation error against a hand calculation | at most 1e-9 | coefficient | Known force vector at alpha 10, beta 5 | \[ \] |
| MIL-10.1 | Hot-atmosphere temperature error at 5,000 m against MIL-HDBK-310 | within 0.5 | K | Calculator against the table | \[ \] |
| MIL-11.1 | Sum of 20 spanwise sections against total lift | within 0.5 | percent | Reference wing | \[ \] |
| MIL-12.1 | Coefficients with a blank uncertainty cell | equal to 0 | cells | Exported study table | \[ \] |
| MIL-13.1 | Hazards without severity, likelihood, criticality index, or mitigating requirement | equal to 0 | hazards | Review of the hazard log | \[ \] |
| MIL-14.1 | Releases without a software version description | equal to 0 | releases | Release package audit | \[ \] |
| MIL-15.1 | File-system writes outside the allowed folders | equal to 0 | writes | Standard-user pitzDaily run under a file-system monitor | \[ \] |

### 7.4 FAA Certification Support (FAA)

| Check | Quantity | Limit | Unit | Method | Done |
| --- | --- | --- | --- | --- | --- |
| FAA-01.1 | Outputs of a linked study missing the compliance link | equal to 0 | outputs | Record, V&V report, and evidence package | \[ \] |
| FAA-02.1 | Runs outside the validated range shown with no extrapolated mark | equal to 0 | runs | Validation set Mach 0.2 to 0.6, run at Mach 0.8 | \[ \] |
| FAA-02.2 | Runs inside the validated range shown with the mark | equal to 0 | runs | Same set, run at Mach 0.5 | \[ \] |
| FAA-03.1 | Validation uncertainty error against a hand calculation | within 1 | percent | Reference data set with known parts | \[ \] |
| FAA-04.1 | Report parts empty or left out | equal to 0 | parts | Report of a study with a compliance link | \[ \] |
| FAA-05.1 | Distinct case-file hash sets over 10 writes | equal to 1 | sets | Write the pitzDaily case 10 times | \[ \] |
| FAA-06.1 | Projects from an affected version opened with no warning | equal to 0 | projects | Test problem entry for version 0.1.0 | \[ \] |
| FAA-07.1 | Changes in the release notes without a classification | equal to 0 | changes | Review of each release | \[ \] |
| FAA-08.1 | Evidence-package files in a closed format | equal to 0 | files | Read with a text editor and ParaView | \[ \] |
| FAA-09.1 | Listed functions without requirements, a test case, or a current result | equal to 0 | functions | Kit of the current release | \[ \] |
| FAA-10.1 | Cases made from 6 corner points at 2 altitudes | equal to 12 | cases | Envelope template | \[ \] |
| FAA-11.1 | Icing condition fields missing from a case record | equal to 0 | fields | Ice-accretion case | \[ \] |

## 8. Totals

The specification has 390 requirements. This checklist breaks them into about 589 atomic checks, which is an average of 1.4 checks for each requirement. The count per section is below. The counts come from the row count of each table, not from a hand count of every row, so treat them as accurate to within one or two checks. A script shall repeat the count on each change to this document.

| Section | Requirements in the specification | Atomic checks |
| --- | --- | --- |
| ARC | 10 | 14 |
| BAS | 16 | 23 |
| REL | 17 | 27 |
| PRJ | 12 | 13 |
| GEO | 17 | 27 |
| MSH | 44 | 63 |
| PHY | 42 | 64 |
| RUN | 18 | 27 |
| MON | 23 | 34 |
| PST | 16 | 18 |
| UIX | 41 | 104 |
| ADV | 40 | 51 |
| NUM | 20 | 26 |
| INT | 24 | 30 |
| VER | 24 | 39 |
| MIL | 15 | 17 |
| FAA | 11 | 12 |
| **Total** | **390** | **589** |

### 8.1 Where the Checklist Is Weak

These are the points that you shall review. Each one is a place where I could not make a requirement fully atomic or measurable from the specification alone.

1. **Reference tolerances stated as a ratio.** Some checks, for example GEO-02.2 and ADV-18.1, compare to a published or set tolerance. The limit is written as the ratio of measured error to tolerance, at most 1.0, so each check is binary. The tolerance itself comes from the validation library entry (NUM-19) and shall be recorded there before the phase that holds the check starts. The check cannot be run until that entry exists.
2. **Qualitative claims turned into counts of zero.** Many checks of the form "items that do X equal 0" convert a word like "clear" or "correct" into a count. This is measurable, but the count is only as good as the list of cases you test. A check of "0 of 20 faults with no readable message" proves nothing about the 21st fault.
3. **Human judgment remains in a few checks.** UIX-08.1, VER-10.1, and UIX-18.1 need people. They are measurable (4 of 5 users), but the result depends on who you pick.
4. **Some checks use the specification text only.** Where the specification was vague, I did not add new numbers. For example, MON-16.1 uses "at least 4 maps" because the specification names four map types. You can raise or lower that limit.
5. **Checks that depend on other checks.** VER-06.1 passes only if ARC-03, ARC-09, BAS-08, MON-09, and GEO-16 pass. VER-02.1 and VER-12.1 depend on the traceability table. Do not check these off before the checks they depend on.
6. **No check measures how long a phase takes.** The checklist proves that the product is correct. It does not track schedule. Use the implementation plan for that.
