# ORION Implementation Plan

Nov 12, 2026 · @Benny

This plan puts the ORION requirements into a build order. Each phase lists its requirements, its tests, and a gate that shall pass before the next phase starts.

## 1. Plan Principles

The build order follows one rule: build what the next phase depends on, and prove it before you continue. The plan has 11 phases, numbered 0 to 7, then 8a, 8b, and 9. Phase 2 is the first moment that a user can go from geometry to a solved case, and everything before it exists to make that moment safe.

### 1.1 Build Order Logic

1. Build the walking skeleton first. It is a thin path from import to a solver run to a plot, with poor quality but with all the joints in place. Then thicken each joint.
2. Build reliability early. Autosave, atomic writes, and the separate solver process are cheap in Phase 1 and very costly to add in Phase 6.
3. Build the case writer and the log parser as separate tested libraries before the GUI uses them. The GUI is then a thin layer over tested code.
4. Build the change history in Phase 3, before the many setup panels exist. Each later panel then writes its edits through the history from its first day.
5. Build numerical trust tools (Section 14 of the specification) before advanced physics. A result with no error estimate shall not be used to validate a new solver family.
6. Build the validation suite as you go, not at the end. Each phase adds its reference cases to the regression suite.

### 1.2 Definition of Done

A requirement is done only when all of these are true:

- Its test exists in the automated suite and passes.
- The test runs in continuous integration on each code change.
- The requirement ID is in the test name, so the traceability table (VER-12) is built from the code.
- Its help text, tooltip, and error messages exist (BAS-13, UIX-04).
- Its change is recorded in the change history where it edits a case (PHY-35).

### 1.3 Test Levels

| Level | What it proves | Tool and method | Speed |
| --- | --- | --- | --- |
| Unit | One function gives the correct value | Rust or C++ unit tests. Table-driven where the input space is large. | Under 1 s each |
| Property | A rule holds for all inputs | Property-based tests, for example transform then inverse transform gives the first geometry within 1e-9 | Under 5 s each |
| Integration | Two modules work together | Test harness with a stub backend. The job runner talks to a fake solver that writes known logs. | Under 30 s each |
| Golden file | The case writer gives the exact expected files | Compare generated dictionaries with stored reference dictionaries, line by line | Under 5 s each |
| System | A full workflow works through the GUI or the command line | Scripted UI test and command-line runs on tutorial cases | 1 to 20 min each |
| Fault injection | The application survives a failure | Process kill, disk full, corrupted file, and WSL absent, applied at random times | 5 to 60 min per batch |
| Validation | The physics result matches published data | Reference cases with a stated tolerance, run on the build server each night | 10 min to 4 h each |
| Performance | The speed and memory limits hold | Profiler runs on the reference machine with fixed inputs | 5 to 30 min each |
| Soak | The application stays stable for a long time | 72-hour run with a solver and monitoring views open | 72 h, weekly |

### 1.4 Test Environments

- **Reference machine:** 8-core CPU, NVMe SSD, 16 GB memory, mid-range GPU, Windows 11, WSL2 with Ubuntu. All performance numbers in the specification refer to this machine.
- **Clean machine:** a virtual machine image with Windows 10 and no development tools, reset before each release test. It proves the installer and the first-run check (BAS-16, VER-07).
- **Stub backend:** a fake OpenFOAM that writes known logs and time directories at known speeds. It lets integration tests run fast and lets fault injection run without a real solver.
- **Real backend:** OpenFOAM v2406 and OpenFOAM 11 under WSL2. Both are in the nightly run (RUN-03, RUN-04).
- **Build server:** runs the full regression suite on each code change and the validation suite each night.

## 2. Phase 0 and Phase 1: Toolchain and Foundation

### 2.1 Phase 0: Toolchain and Walking Skeleton

Goal: prove that the technical choices work before any feature is built. Phase 0 is short and it removes the largest risks.

| Task | Requirements covered | Test case that proves it |
| --- | --- | --- |
| Choose the language split: Rust for the application and job layers, C++ only behind a narrow interface for OpenCASCADE and VTK | ARC-01, ARC-10 | A build produces one executable. A dependency scan finds no Python, .NET, Java, or Electron component. |
| Build the continuous integration pipeline with the unit test runner, the golden file runner, and the build server | VER-02, VER-11 | A deliberate failing test blocks a merge. A script finds no duplicate requirement ID in the specification. |
| Build the WSL2 bridge: find the distribution, start a command, stream the output | ARC-06, RUN-03 | A test starts the OpenFOAM pitzDaily tutorial from the application code and reads the output live. The first output line shows in under 1 s. |
| Build the stub backend with the same interface as the WSL2 bridge | ARC-06 | The integration suite runs with the stub and with the real bridge. Both give the same parsed log values. |
| Open a native window with a GPU viewport that draws a triangle mesh | ARC-03, ARC-04 | A test draws a mesh of 5 million triangles at 30 frames per second or more on the reference machine. |
| Run the whole path once: import a small STL, write a minimal case, run it, plot one residual | Walking skeleton | A scripted test goes from file to plot with no manual step. The plot values equal the solver log values. |
| Make the build reproducible: pinned toolchain, fixed build paths, no timestamps in the output | VER-19 | Two builds from the same source on two machines give executables with the same checksum. |
| Order the code-signing certificate and sign the build artifacts from the CI pipeline | VER-16 (early start) | The Windows signature check shows a valid signature on the CI build artifact. The final VER-16 check runs in Phase 9. |

**Gate for Phase 0:** the walking skeleton runs on the reference machine and on the clean machine. If the GPU viewport or the WSL2 bridge fails here, change the plan before you build more.

### 2.2 Phase 1: Foundation

Goal: a project that is safe. The user can create, save, edit, undo, crash, and recover with no loss.

| Requirement group | Requirements | Test case that proves it |
| --- | --- | --- |
| Project files | BAS-01, BAS-02, BAS-04, ARC-08, PRJ-01 | Save a project, open it, and run a state comparison. It shall find zero differences. Zip the folder, open it on the clean machine, and find no missing file. A file from version N opens in version N+1 in the round-trip test. |
| Undo and redo | BAS-03 | Make 100 scripted edits. Undo all 100, then redo all 100. The state matches after each step. |
| Atomic writes | REL-03 | Run 1,000 simulated power cuts during a save. No half-written project file remains in any trial. |
| Autosave | REL-01, REL-02, REL-04, REL-07 | Make 100 random edits and stop the process by force. The recovered project loses edits of the last 60 seconds or less. Change the recovery file by hand and confirm that the saved project stays byte-identical. Measure the UI frame time during an autosave of a 500 MB project. It shall stay under 50 ms. |
| Crash recovery | REL-05, REL-06, REL-10 | Stop the application by force. The next start shows the recovery prompt in under 3 s. Restore gives the state from before the crash. Change one bit in a project file. The application finds the damage on open. |
| Disk safety | REL-09 | Fill the disk in a test virtual machine. The application shows a warning at 5 GB, pauses in a safe way at 1 GB, and damages no file. |
| Responsiveness | BAS-07, BAS-08 | A profiler shows UI frame time under 50 ms during import, meshing, and solving with the stub backend. Cancel stops each operation in under 3 s. |
| Messages and validation | BAS-06, BAS-10, BAS-09 | Inject 20 faults and confirm a clear message for each. Enter 30 invalid values and confirm that all are rejected with no file written. Change between SI and Imperial and confirm conversion error under 0.001 percent. |
| Basics | BAS-05, BAS-11, BAS-12, BAS-14, BAS-15 | A scripted UI test presses each shortcut. Settings stay after a restart. The layout restores. The UI shows with no clipping at 100 percent on 1080p and 200 percent on 4K. |
| First-run check | BAS-16, VER-07 | On the clean machine with no OpenFOAM, the setup guide completes and the tutorial case runs. |
| Performance baseline | ARC-02, ARC-03, ARC-09 | Measure installed size, median cold start of 20 launches, and idle memory after 10 minutes. Record the numbers as the baseline for later phases. |
| Themes, layout, and default look | UIX-23, UIX-26, UIX-29, UIX-41, UIX-31 | Build the theme token system and the docking layout system before any other screen, because every later screen depends on them. A switch from dark to light and back takes under 1 s with no restart, and the application follows 10 of 10 Windows theme changes in follow-system mode. After 10 scripted panel moves and a restart, every panel is within 1 pixel of its saved position, and 10 saved named layouts recall exactly. At 1920 by 1080 pixels, the default layout shows the model tree, 3D view, properties panel, and bottom panel, and the 3D view uses at least 50 percent of the window. A scan finds 0 third-party brand names, logos, or unlicensed icons. Phase 1 includes a stub 3D view that draws the Phase 0 reference mesh, so the 50 percent check can run in this phase. All user-visible text is in resource files from the first screen (UIX-41). All icons come from 1 icon set, with 1 stroke width, and 0 icons are raster images. The 12 common actions use the standard symbols. |
| Button labels, command groups, and panels | UIX-32, UIX-33, UIX-37 | Build one command registry that holds the label, icon, shortcut, and workflow group of every command, and build every menu, button, and palette entry from it. An audit finds 0 buttons with no label and 0 commands in no workflow group. No command needs more than 3 clicks, and no menu or tree nests deeper than 3 levels. 20 collapsed groups stay collapsed after a restart. Each tooltip shows in under 500 ms. An audit of all panels finds 0 panels with more than 12 ungrouped options, 0 advanced options shown by default, and a search that finds each of 20 options. |

**Gate for Phase 1:** run the fault injection batch with 1,000 random stops during editing. In all trials, the recovered project opens and loses no more than 60 seconds of work. Cold start is under 2 seconds. The installer works on the clean machine. The theme switch and layout restore checks in UIX-23, UIX-26, and UIX-29 pass, and the icon audit in UIX-31 passes. The command audit in UIX-32 and UIX-33 passes.

## 3. Phase 2 and Phase 3: First Run and Reliability

### 3.1 Phase 2: First Run Pipeline

Goal: a user goes from geometry to a solved, monitored case with no manual file edit. The scope is one solver family: steady incompressible RANS with simpleFoam.

Build in this order, because each step feeds the next: geometry import, then patch naming, then domain and refinement shapes, then the mesher wrappers, then the mesh check gate, then case setup, then run control, then live residuals.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Geometry import | GEO-01, GEO-04, GEO-05 | Load a binary STL of 1 million triangles in under 3 s. The triangle count equals the header count. A part of 1000 mm imported as mm reads 1.0 m. A 90 degree rotation and its inverse return vertices within 1e-9. |
| 2. Geometry check and repair | GEO-06, GEO-07 | A test STL with 5 injected holes reports exactly 5 open-edge loops. After repair, the check passes and the volume changes by less than 0.1 percent. A clean sphere reports zero. |
| 3. Patches and selection | GEO-08, GEO-09, GEO-10, GEO-17 | Name 10 face groups and export. The files have 10 correct regions. A click on a cube face with a 30 degree feature angle selects exactly one face. A cube gives exactly 12 feature edges. 50 edits undo and redo to the same state. |
| 4. Domain and refinement shapes | GEO-12, GEO-13 | A domain of 10 chords upstream and 20 chords downstream has those exact dimensions and 6 named faces. Each refinement shape has the typed size within 0.01 percent. |
| 5. blockMesh and snappyHexMesh wrappers | MSH-02, MSH-03, MSH-09, MSH-10, MSH-13, MSH-14 | A 3-block O-grid passes checkMesh. The motorBike geometry gives the expected cell count within 10 percent. Level 5 on a surface gives cells of base size divided by 32 within 1 percent. The layer coverage report equals the snappyHexMesh log exactly. |
| 6. Mesh check and gate | MSH-31, MSH-32, MSH-33, MSH-36 | A skewed test mesh fails with the exact failed checks listed. The metric values equal the checkMesh output exactly. The selected failed cells equal the checkMesh failure set. The solve is blocked and the override is recorded. |
| 7. Mesh size estimate | MSH-18 | The estimated cell count is within 25 percent of the real count on 5 reference geometries. |
| 8. Case setup for simpleFoam | PHY-01, PHY-05, PHY-07, PHY-14, PHY-16, PHY-20, PHY-21, PHY-22, PHY-23 | Each combination in the wizard maps to a valid solver. Inlet turbulence from 1 percent intensity matches a hand calculation within 0.1 percent. An alpha of 5 degrees and a beta of 2 degrees match a hand calculation within 1e-6. A case with one missing boundary condition fails validation and names the patch and field. A syntax error in the raw editor blocks the save. |
| 9. Run control basics | RUN-01, RUN-02, RUN-05, RUN-07, RUN-08, RUN-09, RUN-12, RUN-17 | The Run button on pitzDaily completes all stages. A 4-core run matches the serial run within solver tolerance. A graceful stop gives a restartable directory in under 10 s. Six injected failures each give the correct cause. The in-app log equals the file on disk. |
| 10. Live residuals | MON-01, MON-02, MON-03, MON-09, MON-11, MON-21 | The panel equals the last log values and updates in under 1 s. No residual point is missing in a 10,000-iteration run. Clearing a variable removes its line in under 0.5 s. CPU use stays under 5 percent of one core while plotting 20 variables. The solver writes all time directories with no error while the application reads them. |
| Picking, query, and context menus | UIX-34, UIX-35, UIX-36 | On the unit cube and sphere, 20 scripted clicks in each of the 6 pick modes select the correct entity every time, and a box select returns the reference cell count. Every command input that needs an entity has a pick button. On 10 known points of a motorBike mesh refined to 10 million cells, the query coordinates differ from the reference by less than 0.001 mm and the field values differ from the case file by less than 0.01 percent. The query panel updates in under 200 ms on 10 million cells. A right-click on each of 20 object types opens a menu in under 100 ms, and 0 listed commands fail. |

**Gate for Phase 2:** the motorBike-style case runs from import to results with no manual file edit. Its final residuals and force coefficients equal a manual OpenFOAM run within solver tolerance (VER-01). The same case runs on OpenFOAM v2406 and OpenFOAM 11. The pick, query, and context menu checks in UIX-34, UIX-35, and UIX-36 pass.

### 3.2 Phase 3: Reliability, History, and Queue

Goal: no loss of data or progress, and full traceability. This phase makes the product safe for long runs.

| Requirement group | Requirements | Test case that proves it |
| --- | --- | --- |
| Solver survives the GUI | REL-11, ARC-05 | Stop the GUI during a solve. The solver continues. At the next start the application connects again and live residuals continue in under 5 s with no gap in the history. |
| Restart from time | REL-12, REL-13, REL-14, REL-15, RUN-09 | Stop the solver at a random iteration and resume. The loss is one write interval or less. The full residual history from iteration 1 shows after a GUI crash. A time directory that is cut short by hand is skipped. A stopped and resumed steady run reaches the same force coefficients within 0.1 percent of an uninterrupted run. |
| Shutdown handling | REL-06, REL-17 | Force a Windows shutdown during a solve. The next login recovers. Each of the 3 close choices behaves as stated and leaves a case that can restart. |
| Storage control | REL-16, REL-08 | With a limit of 10 GB, removal keeps the latest valid directory and the first one. Stopping the application during meshing restores the setup and offers a re-run. |
| Change history | PHY-35, PHY-38, PHY-39, PHY-42 | After 200 scripted edits, the history has all 200 with correct old and new values. A rollback and its undo give the exact first state. Any run can make its exact input case again with identical files. The history survives a forced stop and is plain text. |
| Rollback with replay | PHY-36, PHY-37, PHY-40 | Suppress change 3 of 10. The result equals a case built by hand with the other 9 changes. Suppressing a patch creation flags the later boundary condition that refers to it. A comparison of two states lists exactly the changed fields. |
| Run queue and limits | RUN-10, RUN-11, RUN-13, RUN-16, RUN-18 | Eight queued cases run in the set order and a cancelled case never starts. A run above its wall-time limit stops with a final write. An unstable case stops before it writes NaN. Each of 3 events gives one notification in under 2 s. The time estimate is within 15 percent after the 10 percent mark. |
| Run history and locking | PRJ-05, PRJ-07, PRJ-12 | After 3 runs the history lists all 3 with values equal to the logs. An exported case runs from a plain WSL terminal with identical residuals. A locked run refuses re-run and delete. |

**Gate for Phase 3:** run the fault injection batch with 1,000 random stops during editing, meshing, and solving (VER-04). In all trials, the recovered project opens and loses no more than the limits in REL-01 and REL-12. The suppress-and-replay test passes on a 10-change history.

## 4. Phase 4 and Phase 5: Solver Families and Advanced Meshing

### 4.1 Phase 4: Solver Families

Goal: the session wizard drives the whole interface, and each solver family works from the application with no manual edit. Add the families in this order, from the simplest to the hardest: transient incompressible, then compressible subsonic and transonic, then hypersonic, then LES and DES, then heat transfer, then multiphase.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Wizard and adaptive interface | PHY-01, PHY-02, PHY-09, PHY-13, UIX-03 | A table-driven test maps every wizard combination to a valid solver. A control audit finds zero controls from other families. Selecting single-phase incompressible shows no phase-fraction controls. A change from RANS to LES lists every removed and added field and a cancel leaves the case unchanged. |
| 2. Help Me Choose | PHY-11, PHY-12 | For 20 scripted scenarios with known best-practice answers, the recommended solver equals the expected solver in at least 18. Every recommendation lists its reasons. An accepted recommendation fills all fields and each field stays editable. |
| 3. Transient setup | PHY-06 | A transient case with an adjustable time step keeps the maximum Courant number below the user limit during the test run. |
| 4. Compressible and hypersonic setup | PHY-08, PHY-15, ADV-03, ADV-09 | A Mach 3 forward-step case runs with rhoCentralFoam and the thermophysicalProperties file equals the entered gas properties. Altitude 10,000 m gives temperature, pressure, and density within 0.1 percent of the standard atmosphere table. The viscosity at 300 K and 1000 K is within 0.5 percent of the published values for air. A pressure pulse leaves the domain with a reflected amplitude under 5 percent. |
| 5. LES and DES setup | PHY-03, PHY-04 | An LES case does not start without an averaging start time and a CFL limit, and the files have both. A DDES case writes the correct model dictionary and warns when the mesh spacing in the separated region is too large. |
| 6. Schemes and solvers | PHY-17, PHY-18, PHY-19, PHY-10 | Each preset writes a valid fvSchemes file and a run completes with each. The defaults converge the reference tutorial for each family. Each listed solver runs its reference tutorial from an application-made case. Mapping from a coarse run gives lower initial residuals than uniform initialization. |
| 7. Solver-aware mesh guidance | MSH-19 to MSH-25 | A unit test shows a different recommendation set for each family. A Mach 6 blunt-body case warns when shock-zone cells are too large, and the warning clears after refinement. Changing the wall treatment changes the y-plus target. For a given integral length scale, the panel gives a cell size that resolves at least 80 percent of the turbulent kinetic energy. |
| 8. Heat transfer and multiphase | ADV-29, ADV-35, PHY-09 | A heated plate gives a surface temperature within 3 percent of the analytic result. A scalar released in a pipe has a mass balance error under 0.1 percent. |

**Gate for Phase 4:** each solver family runs its reference tutorial from an application-made case, on both OpenFOAM lines where the solver exists in both. The Help Me Choose test passes with 18 of 20 scenarios.

### 4.2 Phase 5: Advanced Meshing

Goal: the user controls mesh type, zone fidelity, and rotating regions, and the mesh can adapt during a run.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Mesh type coverage | MSH-01, MSH-04, MSH-05 | Each mesh type (hex-dominant, tetrahedral, prismatic, polyhedral, structured) is made for the same body and passes checkMesh with zero failed checks. A converted polyhedral mesh has cells with more than 6 faces and runs one solver iteration. A Gmsh mesh imports and runs the same tutorial to the end. |
| 2. Two-dimensional and wedge meshes | MSH-06, MSH-07 | A 2D airfoil has exactly one cell layer in the thickness direction, with empty faces, and no 3D warning. A wedge pipe flow result is within 2 percent of the analytic profile. |
| 3. Zones and fidelity | MSH-10, MSH-11, MSH-12, GEO-13 | Cells inside a zone have the requested size within 1 percent. Three zones with three sizes give three groups in a size histogram. The cell size at 0.1, 0.5, and 1.0 chord follows the set levels within one level. |
| 4. Boundary layers with y-plus | MSH-13, NUM-04 | For a flat plate at a stated Reynolds number, the computed first-layer height gives a solved y-plus within 10 percent of the target. A mesh with a known out-of-range region shows the correct percentage within 1 percent. |
| 5. Preview and size estimate | MSH-08, MSH-18 | The preview shows in under 5 s for a target of 10 million cells, with cell size within 1 percent of the setting. |
| 6. Mesh fix suggestions and statistics | MSH-34, MSH-35, MSH-41 | For 5 known failure patterns the engine gives the documented remedy for each. The exported VTK mesh opens in ParaView with the same cell count. Histogram counts add up to the total cell count and percentiles equal an independent calculation within 0.1 percent. |
| 7. Rotating zones, MRF | MSH-26, MSH-27, MSH-30, ADV-18 | A rotor cell zone contains the set cylinder and the cell count is within 1 percent of an independent count. The MRFProperties file has the correct origin, axis, and omega. A fan tutorial runs to convergence. A reference propeller gives thrust and torque within the published tolerance. |
| 8. Rotating zones, AMI and dynamic motion | MSH-28, MSH-29 | In a rotating cylinder case, AMI weights stay between 0.99 and 1.01 over a full revolution. Two counter-rotating zones run for one revolution with quality metrics inside the thresholds. |
| 9. Adaptive refinement | MSH-15, MSH-16, MSH-17 | A bow-shock case refines at the shock, the cell count stays within the limit, and the shock thickness is at least 50 percent smaller than the unrefined run. The run never exceeds the maximum cell count in a 1,000-step test. The second run after remeshing starts with initial residuals under 10 times the previous final residuals. |

**Gate for Phase 5:** the validation cases pass. A rotor case runs with MRF and with AMI. An adaptive bow-shock case meets the shock thickness target without breaking the cell count limit.

## 5. Phase 6 and Phase 7: Studies, Numerical Trust, and Visualization

### 5.1 Phase 6: Parametric Studies and Numerical Trust

Goal: the user runs many cases from one model, and every result carries an error estimate. Build the study engine first, then the trust tools, because the trust tools run on top of studies.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Parameters and bindings | PHY-24, PHY-25, PHY-26, PHY-27 | Create 10 parameters of mixed types and confirm each shows unit and range. A flap deflection of 20 degrees rotates the flap about its hinge within 0.01 degrees. A change of alpha updates the inlet vector and the force axes together, equal to a hand calculation. An expression gives the correct value for 20 inputs and a circular reference is rejected. |
| 2. Study matrix and generation | PHY-28, PHY-29, PHY-30, PHY-34 | A 3 by 4 by 2 full factorial gives exactly 24 cases with each combination once. In a 5-flap-angle study all 5 meshes use the same settings and each case folder records its flap angle. A 6-angle sweep with rotated inflow makes only one mesh. One new alpha value makes exactly one new case. |
| 3. Study run management | PHY-31, PHY-33, RUN-10, PRJ-03, PRJ-04 | With 8 cases and a limit of 2, no more than 2 run at once and a failing case does not stop the others. A warm-started sweep needs at least 30 percent fewer iterations than cold starts. A copy of a 2 GB case takes under 10 s. |
| 4. Study results | PHY-32, PST-15, INT-13 | Plotted values equal each case output file exactly. Sorting 24 cases by lift gives the correct order. Two studies merge with no duplicate rows. |
| 5. Mesh convergence menu | MSH-37 to MSH-40, MSH-43, MSH-44 | Three meshes have cell-count ratios within 5 percent of the set ratio. Extracted quantities equal the case output files exactly. The Roache textbook example gives the published GCI and order within 1 percent. The verdict changes from pass to fail when the tolerance is made smaller than the measured change. |
| 6. Time-based statistics | MSH-42, NUM-06, NUM-07 | For a synthetic noisy signal with known mean, the estimated mean is within the standard error in 95 percent of 1,000 trials. Three time steps with ratio 2 give an observed order within 10 percent of the scheme order. A synthetic transient of 2 s gives a suggested averaging start between 2 and 3 s. |
| 7. Convergence and balance checks | NUM-01, NUM-02, NUM-03, NUM-05, NUM-17 | A converged run shows pass and a drifting run shows fail. The estimated iterative error is within 20 percent of the true error on a synthetic signal. The mass imbalance for a duct case is under 0.1 percent. A field with an injected negative value is found and shown. |
| 8. Uncertainty and sensitivity | NUM-08, NUM-09, NUM-10, NUM-11 | A study of 3 schemes and a study of 3 turbulence models each make the correct number of cases and plots. The combined uncertainty equals a hand calculation within 1 percent. For a linear test function, estimated mean and variance are within 2 percent of the analytic values. |
| 9. Measured data and credibility | NUM-12, NUM-13, NUM-14, NUM-15 | A CSV of 100 measured points loads and the difference table equals a hand calculation. Each library case runs and compares with published data. Each solver and model has a limits section in its help text. The credibility record lists all four items and marks a missing item as not done. |
| 10. Library source rules | NUM-19 | A script checks the validation library. It finds no case with a missing data source, tolerance, or basis for the tolerance. Run the script before each library case is added to the nightly run. |

**Gate for Phase 6:** a 24-case study runs unattended. The GCI test matches the published example. Every run in the study has a credibility record.

### 5.2 Phase 7: Visualization and Post-Processing

Goal: the user sees live fields during the run and examines the final results with correct numbers. Build the shared field reader first, then the live views, then the post-processing tools. The reader shall not lock solver files.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Field reader and large data | MON-21, PST-01, PST-16, INT-17, INT-18 | Open the motorBike results from a run that the application did not start. A 50 GB case opens in under 30 s using under 4 GB of memory. A case with in-situ slices uses at least 80 percent less disk. |
| 2. Live plots | MON-04 to MON-08, MON-10 to MON-12, MON-22 | Both initial and final residuals equal the log for 100 sampled iterations. The final force coefficient equals the postProcessing file. A history of 5 million points plots at 60 frames per second and the maxima stay visible. Each of 3 injected problems gives a warning in under 10 iterations. |
| 3. Live field views | MON-13 to MON-20 | A cut plane updates within 5 s after each solver write. A plane set to x = 1.0 m cuts at x = 1.0 m within 0.01 percent. A fixed range of 0 to 100 shows 100 in the top colour. The colour-blind-safe map passes a simulator check. Low-quality mode uses at most 25 percent of the cells and keeps 30 frames per second on 10 million cells. |
| 4. Post-processing tools | PST-02 to PST-06 | The shown time equals the selected time directory. Each tool matches an independent ParaView calculation within 0.1 percent. The area-integrated surface pressure equals the forces output within 0.5 percent. Each derived quantity equals a hand calculation on a 10-cell case within 0.1 percent. |
| 5. Wall and force analysis | PST-07, PST-08, NUM-16 | The maximum y-plus equals the yPlus utility value. Flat plate totals equal the analytic values within 1 percent. The momentum-balance drag is within 3 percent of the surface-integrated drag. |
| 6. Time and frequency analysis | PST-09, PST-10 | For a sine wave test, average and root-mean-square values equal the exact values within 0.1 percent. A 50 Hz test signal shows its largest peak at 50 Hz within 1 percent. |
| 7. Comparison, animation, export, report | PST-11 to PST-14, MON-23 | The difference field of two identical runs is zero in all cells. A 100-frame animation has all frames in order. The exported VTK file opens in ParaView with the same cell count. The report values equal the case files and state the history state of the run. A saved layout loads to the same views. |
| 8. Themes, settings, and command palette | UIX-24, UIX-25, UIX-27, UIX-28, UIX-30, UIX-40 | A contrast scan of 20 main screens in each theme finds 0 text pairs under 4.5 to 1 and 0 icon or border pairs under 3 to 1. A theme file that changes 10 tokens shows all 10 changes in under 1 s, and 20 invalid theme files are rejected with a line number and no crash. 20 settings agree between the settings screen and the settings file, 20 rebound commands work after a restart, and 10 shortcut conflicts each show a warning. The command palette opens in under 100 ms and finds each of 50 menu commands in its first 3 results. After a theme switch, the 3D view, the plots, and the wiki change in under 1 s, and each colour map legend keeps a contrast of 4.5 to 1. |

**Gate for Phase 7:** the monitoring view meets MON-09 during a 1-hour run. Post-processing matches the ParaView check on the reference cases. A report builds for the 24-case study. The contrast scan in UIX-24 and the theme checks in UIX-30 pass.

## 6. Phases 8a, 8b, and 9: Advanced Physics, Integration, and Release

### 6.1 Phase 8a: Internal Flow, Subsonic, Rotors, and Integration

Goal: cover the application areas that most users need, and open the application to scripting and other tools. Phase 8a holds 38 requirements. Each ADV requirement is done only when its reference case meets the published tolerance on the nightly validation run. Before this phase starts, every reference case it uses shall have a written definition with an open data source and a tolerance (NUM-20). Order the work by how many users need it: pipes and subsonic first, rotors next, then scripting, formats, and HPC.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Pipe and internal flow | ADV-36, ADV-37, ADV-38, ADV-39, ADV-40 | Water at a stated Reynolds number gives a friction factor within 3 percent of the Moody chart. The mass flow balance error is under 0.1 percent and a 90 degree bend pressure drop is within 10 percent of the handbook value. A power-law fluid profile is within 2 percent of the analytic result. The pipe exit profile differs from the inlet profile by under 1 percent. A venturi shows a vapour region below the vapour pressure. |
| 2. Subsonic and transonic | ADV-12, ADV-13, ADV-14, ADV-15, ADV-16, ADV-17 | A transonic airfoil shock position agrees within 2 percent chord with both solver choices. A Mach 0.1 case with a compressible solver shows the warning. A flat plate transition point is within 15 percent of the correlation. A stalled airfoil shows the steady-solver warning. A moving ground wall has zero relative velocity with the freestream. The inlet profile follows the log law within 1 percent at 10 heights. |
| 3. Rotors, propellers, turbines, fans | ADV-19 to ADV-24 | A reference propeller gives thrust and torque within the published tolerance. An actuator disk thrust equals the set value within 2 percent. A wind turbine wake deficit at 5 diameters is within 15 percent of the reference. A pitch change of 2 degrees rotates each blade by 2 degrees. A sweep of 8 values plots the power coefficient curve. A fan curve matches published data within 5 percent. |
| 4. Scripting and command line | INT-02, INT-03, INT-04, INT-06 | A script makes a project, meshes, runs, and exports with no GUI input and gives the same results as a GUI run. A command-line run completes on a machine with no display. A recorded session of 50 actions replays to the same case files. Two setups that differ in one value give a one-line text difference. |
| 5. Plugins | INT-05 | A sample plugin adds a solver template that shows in the wizard and makes a valid case. |
| 6. CAD and formats | INT-07 to INT-10, GEO-02, GEO-03, GEO-15, GEO-16 | A change of one CAD dimension updates the geometry and the history shows it. A named dimension changed by 10 percent changes the measured size by 10 percent. A mesh round trip through each format keeps the cell count and the patch names. A model of 10 million triangles loads in under 20 s using under 3 GB. |
| 7. HPC and containers | INT-15, INT-16, INT-21, RUN-14, RUN-15 | A case runs on a test cluster and the copied-back files equal the cluster files. A case in the container image gives the same results as the WSL2 run. Two OpenFOAM installations are found and the project uses the selected one. Live residuals stream back from a Slurm run. |

**Gate for Phase 8a:** all P0 and P1 requirements in Phase 8a pass on the nightly validation run. A script runs the full workflow with no GUI and with the network off.

### 6.2 Phase 8b: Hypersonic, Moving Bodies, Coupling, and Specialist Physics

Goal: add the areas that need the most specialist knowledge and the most reference data. Phase 8b holds 22 requirements, and 21 of them are P1 or P2, so a late 8b shall not delay release 1.0. Before this phase starts, every reference case it uses shall have a written definition with an open data source and a tolerance (NUM-20); this covers the ramp inlet, nozzle, store separation, and flexible flap cases. Each ADV requirement is done only when its reference case meets the published tolerance on the weekly validation run.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Hypersonic | ADV-01, ADV-02, ADV-04 to ADV-08, ADV-10, ADV-11, MSH-25 | A Mach 10 blunt body gives a shock stand-off distance that differs from the perfect-gas result in the published direction. A Mach 12 case at 30 km shows the nonequilibrium warning and a Mach 2 case does not. Flat plate heat flux at Mach 6 is within 15 percent of the Eckert method. A wedge shock angle is within 1 degree of theory, and the Mach 6 wedge shows the shock-zone refinement guidance. A known carbuncle case triggers the warning and the suggested scheme removes it. A ramp inlet recovery is within 2 percent of the published value. A nozzle thrust is within 3 percent of the isentropic calculation. |
| 2. Moving bodies and coupling | ADV-25 to ADV-28 | A falling sphere reaches terminal velocity within 3 percent of the drag balance. Exported surface loads integrate to the CFD force within 0.5 percent. A porous zone pressure drop is within 5 percent of the Darcy-Forchheimer value. A flexible flap tip displacement is within 5 percent of the reference. |
| 3. Acoustics, icing, particles, combustion | ADV-30 to ADV-34 | A pulsating sphere far-field pressure is within 5 percent of the analytic result. A cylinder collection efficiency is within 10 percent of published data. A particle in uniform flow reaches the flow velocity with the correct relaxation time within 5 percent. A reference flame speed is within 10 percent of the published value. |
| 4. SU2, optimizer, and surrogate | INT-11, INT-12, INT-14 | A reference compressible case in SU2 gives coefficients within 5 percent of the OpenFOAM result. An optimizer finds the known minimum in 20 evaluations. A surrogate table interpolates a held-out case within 2 percent. |

**Gate for Phase 8b:** all P0 and P1 requirements in Phase 8b pass on the weekly validation run. Each failing P2 requirement has a record in the known-issues list.

### 6.3 Phase 9: Release Hardening

Goal: prove that the whole application is stable, fast, honest, and safe to ship. This phase adds no new application features. It adds the help wiki and the example cases, because they need every solver family to exist first.

| Step | Requirements | Test case that proves it |
| --- | --- | --- |
| 1. Help, wiki, and example cases | UIX-01, UIX-04 to UIX-08, UIX-13, UIX-19 to UIX-22, BAS-13 | An audit finds a label on each icon. A list of 100 marked hard options shows a help button with 4 parts on each. A search of 10 terms finds the correct topic in under 200 ms. In a usability test, at least 4 of 5 new users finish a steady RANS tutorial in under 30 minutes with no help from a person. With the network off, the wiki opens in under 2 s and a search for each of 20 listed terms finds the correct page in under 200 ms. A hover on each of 200 random links shows a preview box in under 300 ms, and 0 links lack a summary. The example manifest lists 2 or more basic examples for each solver type and each application, and an install with the examples component leaves 0 listed examples missing from the disk. A tester follows 10 random guides with 0 manual file edits and reaches the expected result within the tolerance. All 100 tested help buttons open the matching wiki page. |
| 2. Consistency | UIX-02, UIX-09, UIX-10, UIX-11, UIX-12, UIX-14 | The workflow bar shows the correct state in 10 scripted conditions. A terminology audit finds no two terms for one action. A technical writer finds no sentence over 25 words in the messages. |
| 3. Full regression | VER-01, VER-02, VER-03, VER-09, VER-11, VER-12, VER-20 | Ten tutorial cases match manual runs within solver tolerance. The validation set (flat plate, cylinder, airfoil, backward-facing step, supersonic wedge) is within published tolerances. Range tests accept all limit values and reject all out-of-range values. The traceability table has no requirement without a test. Every example case passes on the validation run, and 0 solver types or applications have fewer than 2 passing examples. |
| 4. Fault injection | VER-04 | Stop the application at 1,000 random times during editing, meshing, and solving. In all trials the recovered project opens and loses no more than the limits in REL-01 and REL-12. |
| 5. Soak | VER-05 | Run 72 hours with a solver and monitoring views open. Memory grows by under 5 percent. No crash and no freeze. |
| 6. Performance | VER-06 | The results meet ARC-03, ARC-09, BAS-08, MON-09, and GEO-16 on the reference machine. |
| 7. Clean install | VER-07, VER-08 | The installer completes on clean Windows 10 and clean Windows 11. The first-run check and the tutorial pass. After uninstall, all test projects remain on disk. |
| 8. Security and licences | VER-14, VER-15, INT-19, INT-20, INT-22, INT-23, INT-24 | A forced crash shows the consent prompt. A network monitor shows no outgoing project data during a full workflow. The About window lists every library and licence and shows the OpenFOAM notice. In locked mode no network connection opens. With the network off, the pitzDaily workflow completes. |
| 9. Release documents | VER-13 | Release notes and a known-issues list exist before publication. |
| 10. Accessibility | UIX-15, UIX-16, UIX-17, UIX-18 | A keyboard-only run of pitzDaily needs no mouse input, and 100 screens show a visible focus mark. 20 main screens at 200 percent text scaling show no clipped label. An accessibility scan finds a name and a role on all controls of 20 screens. Grey-scale screenshots of the workflow bar, the mesh check report, and the residual plot let a reviewer identify every state. |
| 11. Signing, release, updates, and migration | VER-16, VER-17, VER-18, VER-21 to VER-24 | The Windows signature check shows a valid signature on the installer and each executable, and the installer runs on a clean machine with no SmartScreen block. An update with a bad signature is rejected, and the rollback command restores the previous version with its projects. A project from each earlier released version opens in the new version, and a backup file exists before each migration. The release script builds the installer, update package, and manifest from one tag with 0 manual steps, and every manifest hash equals its file hash. With the update source set to none, a 24-hour network trace shows 0 requests. A newer signed package in a local folder is offered with 0 requests. Release notes show before each install, and an active run is never stopped. A stable-channel user sees 0 preview releases. |

**Gate for Phase 9 (release 1.0):** all P0 requirements pass. VER-04 and VER-05 pass. The usability test passes. The example case check in VER-20 passes. The size check in UIX-38 and the manifest and network checks in UIX-39 pass. The catalogue in Appendix A.1 of the specification was confirmed on 12 November 2026, so Phase 4 can start. The release and update checks in VER-21 to VER-23 pass. A reviewer approves the licence list. The signature check passes on a clean machine.

## 7. Reference Cases and Risk Register

### 7.1 Reference Case Catalogue

These cases are the shared gates for many requirements. Build each one once, store its inputs and its expected results, and run it on every code change or every night. The tolerances are the ones in the specification. Published data for each case comes from OpenFOAM tutorials, textbooks, or open experimental data sets.

| Reference case | Phase | Used to prove | Runs |
| --- | --- | --- | --- |
| pitzDaily (backward-facing step, simpleFoam) | 0 | Walking skeleton, run control, first-run check, offline mode, command-line mode | Each change |
| Unit cube and sphere | 2 | Geometry measures, feature edges, selection, volume and area | Each change |
| STL with 5 injected holes | 2 | Watertight check and repair | Each change |
| motorBike (snappyHexMesh and simpleFoam) | 2 | Full first-run pipeline, mesh counts, layer coverage, manual-run match | Nightly |
| Skewed test mesh | 2 | Mesh check, quality gate, failed cell selection | Each change |
| Stub backend with scripted logs | 0 | Parser, plots, queue, fault injection, notifications | Each change |
| Flat plate (laminar and turbulent) | 4 | y-plus, force coefficients, heat flux, transition, momentum balance | Nightly |
| Forward-facing step, Mach 3 (rhoCentralFoam) | 4 | Compressible setup, gas properties, shock detection | Nightly |
| Cylinder in cross flow | 5 | Transient setup, time-step study, averaging start, force history | Nightly |
| Wedge, Mach 3 and Mach 6 | 4 and 8b | Oblique shock angle, shock-zone guidance, wall heat flux | Nightly |
| Airfoil, subsonic and transonic | 5 and 8a | 2D mesh, mesh convergence, stall warning, shock position | Nightly |
| Rotating cylinder and fan (MRF and AMI) | 5 | Rotating zones, AMI weights, fan curve | Nightly |
| Propeller and wind turbine | 8a | Thrust, torque, wake deficit, pitch, sweep | Weekly |
| Pipe, bend, and venturi | 8a | Friction factor, loss coefficient, mass balance, cavitation | Nightly |
| Blunt body, Mach 6 to 12 | 8b | Shock stand-off, carbuncle warning, nonequilibrium warning | Weekly |
| Dam break | 4 | Multiphase guidance and interface band | Weekly |
| Roache grid convergence data set | 6 | Richardson extrapolation and GCI | Each change |
| Synthetic signals (sine, noisy, drift, transient) | 6 | Averaging, standard error, iterative error, spectra | Each change |
| 24-case parametric study | 6 | Study engine, queue, warm start, report | Weekly |
| 1,000-trial stop test | 1 and 3 | Autosave, recovery, solver survival | Weekly |
| 72-hour soak | 9 | Memory growth and stability | Before release |

### 7.2 Risk Register

These are the technical risks most likely to change the plan. The first four shall be tested in Phase 0 or Phase 1, because a failure there changes the architecture.

| Risk | Likelihood | Effect | Early test | Fallback |
| --- | --- | --- | --- | --- |
| WSL2 file access is slow when the case folder is on the Windows disk | High | Slow runs and slow live plots | In Phase 0, time a run with the case on the Windows disk and on the Linux disk | Keep the working case on the Linux side and sync only the project file to Windows |
| Reading the solver files while the solver writes them gives partial data | High | Wrong plots or a crash | In Phase 2, read during writes in a stress test of 10,000 writes | Read only completed time directories and tail the log with a retry |
| The GPU viewport does not reach 30 frames per second on 5 million triangles | Medium | Poor feel at the core of the product | In Phase 0, draw the reference mesh with the chosen graphics layer | Use level of detail and a simpler draw path for large models |
| C++ libraries (OpenCASCADE, VTK) break the Rust build or the size limit | Medium | Missed size or start-time limits | In Phase 0, build and measure the installer with both libraries | Load heavy libraries on demand and keep them out of the start path |
| OpenFOAM syntax differs between the two OpenFOAM lines | High | Cases that work on one line and fail on the other | In Phase 2, run the golden files against both lines | Keep a version table and one writer per line |
| snappyHexMesh gives poor layers on complex geometry | High | Failed quality gate on real models | In Phase 2, mesh three real geometries with layers | Offer a layer relaxation ladder and cfMesh as an alternative |
| Rollback with replay becomes complex when edits depend on each other | Medium | Wrong cases after a rollback | In Phase 3, test dependency chains of 10 changes | Limit suppress to leaf changes at first and show the dependency list |
| Solver-aware guidance is wrong for a case type | Medium | Bad advice to users | In Phase 4, review every rule against its source in the help text | Show each rule with its source and let the user turn rules off |
| Validation tolerances are too tight or too loose | Medium | False failures or false confidence | In Phase 6, run each case on both OpenFOAM lines and set tolerance from the spread | Record the tolerance and its basis in the credibility record |
| Scope is too large for one team | High | Late release | At the Phase 2 gate, compare the real time against the plan | Move P2 requirements out of release 1.0 and release by phase |
| Third-party licence blocks the planned use | Low | Rework of a module | In Phase 0, list all libraries with licences | Replace the library before more code depends on it |
| The code-signing certificate takes weeks to obtain | Medium | Blocks the signed installer and the clean-machine test in Phase 9 | In Phase 0, start the order and record the real lead time | Use unsigned builds for the internal team only, and do not release to users until VER-16 passes |
