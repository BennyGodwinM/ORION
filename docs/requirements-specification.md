# ORION Requirements Specification

A native Windows desktop application for importing geometry, generating meshes, running OpenFOAM, and monitoring and post-processing results live.

## 1. How to Read This Document

Each requirement has an ID, a statement, a priority, and a pass criterion. The pass criterion is the test or the check that proves that the requirement is met. **P0** is required for the MVP. **P1** is required for version 1.0. **P2** is a later improvement. The ID starts with the code of the section. For example, ARC-03 is the third architecture requirement. The word shall marks a mandatory requirement.

The sections are in the order of the work of the user. The foundation is first. The order is: Architecture, Baseline Application Behavior, Reliability and Recovery, Project and Case Management, Geometry, Meshing, Physics Setup, Run Control, Live Monitoring, Post-Processing, User Interface and Help, Advanced Physics and Application Coverage, Numerical Quality and Validation, Data and Open-Source Integration, Performance, Verification, and Release, and Military Standards Alignment. The last section is the development roadmap. An appendix of definitions and catalogues follows it.

## 2. Architecture and Technology (ARC)

The application shall be native and light. The core shall be in Rust or C++. Use Rust for the application layer and the job layer. Use C++ only when a library needs it, for example OpenCASCADE or VTK. The shipped product shall not have Python or a managed runtime.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| ARC-01 | The application shall be a compiled native executable. It shall not need an interpreter or a managed runtime. | P0 | A dependency scan of the installer finds no Python, .NET, Java, or Electron component. |
| ARC-02 | The installed size shall be less than 300 MB. This size does not include OpenFOAM and WSL. | P0 | The size of the installed folder is 300 MB or less. |
| ARC-03 | The application shall start and show an interactive window in less than 2 seconds on the reference hardware. | P0 | The median of 20 cold starts is less than 2.0 s on the reference machine (8-core CPU, NVMe SSD, 16 GB RAM). |
| ARC-04 | The 3D viewport shall use the GPU through a native graphics API (Vulkan, DirectX 12, or OpenGL 4.5). | P0 | The viewport shows a model of 5 million triangles at 30 frames per second or more on a mid-range GPU. |
| ARC-05 | The solver and the mesher shall run in processes that are separate from the GUI. | P0 | When the solver process is stopped, the GUI stays active and shows a clear failure state. The GUI input delay stays less than 100 ms while the solver runs. |
| ARC-06 | The application shall run OpenFOAM through WSL2 by default. The execution layer shall be separate, so that a native Windows build or a remote Linux host can be added. | P0 | A full tutorial case runs through WSL2. A test backend replaces WSL2 through a setting, with no change to the GUI code. |
| ARC-07 | The application shall keep case data in a plain OpenFOAM case folder. The application shall not hide or lock the case files. | P0 | A case that the application makes runs without change from a manual WSL terminal with the standard solver command. |
| ARC-08 | The application shall store the project state in a documented file format that has a version number. | P1 | The format specification is published. A file that version N saves opens in version N+1 with no data loss in an automated round-trip test. |
| ARC-09 | The idle application shall use less than 250 MB of memory. | P1 | The working set is 250 MB or less after 10 minutes of idle time with a project open. |
| ARC-10 | The code shall be in separate modules: geometry, meshing, case writer, job runner, log parser, and viewer. Each module shall have unit tests. | P1 | Each module builds and passes its tests alone in continuous integration. |

## 3. Baseline Application Behavior (BAS)

These requirements are the basic functions that all users expect. They are in this document so that no one forgets them.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| BAS-01 | The application shall have the functions New, Open, Save, Save As, and Close for projects. | P0 | Each function works. A saved project opens with the same state (an automated state comparison finds zero differences). |
| BAS-02 | The application shall show a marker when a project has unsaved changes. The application shall ask the user before it closes a project with unsaved changes. | P0 | The title bar shows a marker after each edit. When the user closes the project, a prompt gives the choices Save, Discard, and Cancel. |
| BAS-03 | The application shall give multi-level undo and redo for all setup edits. | P0 | The user can undo and redo 100 edits in sequence. The state is correct at each step. |
| BAS-04 | The application shall show a list of recent projects. | P0 | The list shows the last 10 projects. A missing file shows a flag and does not cause a crash. |
| BAS-05 | The application shall give the standard keyboard shortcuts: Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+O, Ctrl+N, Delete, and Esc. | P0 | Each shortcut causes its action in a scripted UI test. |
| BAS-06 | The application shall show error messages that say what failed and what the user can do. The application shall not show raw stack traces in the UI. | P0 | 20 injected faults (for example a missing file, a bad dictionary, no WSL, or a full disk) each cause a clear message with a suggested action. |
| BAS-07 | The application shall show a progress indicator and a Cancel button for each operation that takes more than 1 second. | P0 | Import, meshing, and solving each show progress. The Cancel button stops the operation in less than 3 seconds. |
| BAS-08 | The application shall not block the UI thread. | P0 | The UI frame time is less than 50 ms during import, meshing, and solving. A profiler measures this. |
| BAS-09 | The application shall use one unit system for the project. Each numeric field shall show its unit. | P0 | Each numeric input shows a unit. When the user changes between SI and Imperial, the converted values have an error of less than 0.001 percent. |
| BAS-10 | The application shall reject impossible values before it writes files. Examples are a negative density and a vector of zero length. | P0 | 30 invalid-input test cases are all rejected with a message at the field. No file is written. |
| BAS-11 | The application shall keep a log file for diagnostics. | P1 | The log has each action and each error with a time. Log rotation limits the total size to 100 MB. |
| BAS-12 | The application shall have settings for paths, theme, default units, and the autosave interval. | P1 | A changed setting stays after a restart. |
| BAS-13 | The application shall show a tooltip and help text for each setup field. | P1 | Each field has a tooltip. A check in continuous integration finds no field without a tooltip. |
| BAS-14 | The application shall have a dark theme and a light theme. The user shall be able to resize and dock panels. The application shall save the layout between sessions. | P1 | The layout is the same after a restart. |
| BAS-15 | The application shall work on Windows 10 and Windows 11. The application shall scale for high-DPI screens from 100 percent to 250 percent. | P0 | The UI shows with no clipping on a 1080p screen at 100 percent and on a 4K screen at 200 percent. |
| BAS-16 | The application shall do a check at first start. The check shall find WSL2 and OpenFOAM. The application shall guide the user to install what is missing. | P0 | On a clean machine with no OpenFOAM, the setup guide completes and the tutorial case runs. |

## 4. Reliability, Autosave, and Recovery (REL)

A crash, a power loss, or a shutdown shall not cause the loss of more than 60 seconds of setup work. It shall not cause the loss of more than one solver write interval of simulation progress. Autosave shall not write to the saved file of the user. Autosave shall write to a separate recovery store. A bad autosave then cannot damage a good project.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| REL-01 | The application shall autosave the project state at a set interval. The default interval shall be 60 seconds. The application shall autosave only when there are unsaved changes. | P0 | After 100 random edits and a forced stop of the process, the recovered project loses only the edits of the last 60 seconds or less. |
| REL-02 | Autosave shall write to a separate recovery folder. Autosave shall not write over the saved project. | P0 | When the recovery file is changed by hand to make it bad, the saved project stays byte-identical and opens. |
| REL-03 | The application shall write files in an atomic way. It shall write to a temporary file, flush to disk, and then rename the file. | P0 | In 1,000 simulated power cuts (a stop during a write), no half-written project file remains. |
| REL-04 | Autosave shall run in a background thread. Autosave shall not freeze the UI. | P0 | The UI frame time is less than 50 ms during an autosave of a 500 MB project. |
| REL-05 | At the next start after a crash, the application shall show a recovery prompt. The prompt shall give the choices Restore, Compare, and Discard. | P0 | After a forced stop of the application, the next start shows the prompt in less than 3 seconds. Restore gives the state from before the crash. |
| REL-06 | The application shall recover after a Windows shutdown, a restart, or a failed sleep or hibernate. | P0 | After a forced shutdown during editing and during a solve, the next login recovers the last autosave. |
| REL-07 | The application shall keep the last 10 autosave versions and the last 5 explicit saves. | P1 | Restore of each of the 10 versions gives that version exactly (a state comparison finds zero differences). |
| REL-08 | Long operations (meshing and geometry import) shall write a checkpoint. The user shall then be able to continue or restart the operation. | P1 | When the application is stopped during meshing, the next start restores the setup and offers Re-run with the same dictionaries. |
| REL-09 | The application shall check the free disk space before it writes. The application shall show a warning at less than 5 GB free. The application shall stop in a safe way at less than 1 GB free. | P0 | When the disk is filled in a test virtual machine, the application shows a warning and pauses in a safe way. No file is damaged. |
| REL-10 | The application shall write a checksum in the project files and the recovery files. The application shall check the checksum when it loads a file. | P1 | One changed bit in a project file is found when the file opens. The application shows a clear error and offers a backup. |
| REL-11 | The solver run shall continue when the GUI stops. When the user starts the application again, the application shall connect to the solver run again. | P0 | The GUI is stopped during a solve. The solver continues. At the next start, the application connects again and live residuals continue in less than 5 seconds. The history has no gap. |
| REL-12 | The application shall set the OpenFOAM write intervals so that a restart is possible from the latest written time directory. | P0 | The solver is stopped at a random iteration. The Resume command restarts from the latest time directory. The loss is one write interval or less. |
| REL-13 | The application shall write the residual history and the force history to disk continuously. The application shall not keep them only in memory. | P0 | After a GUI crash and a restart, the full residual history from iteration 1 shows with zero missing points. |
| REL-14 | The application shall find an incomplete or damaged final time directory. The application shall then use the previous valid time directory. | P1 | A time directory that is cut short by hand is found and skipped. The run continues from the previous time directory. |
| REL-15 | A resumed run shall continue the iteration numbers and the time numbers. A resumed run shall add to the same plots and logs. | P0 | A steady run that is stopped and resumed reaches the same converged force coefficients within 0.1 percent of a run that is not stopped. |
| REL-16 | The application shall show a warning when the stored time directories are larger than a limit that the user sets. The application shall offer to remove old directories. The application shall never remove the latest valid time directory. | P1 | With a limit of 10 GB, the removal keeps the latest valid time directory and the first time directory. It removes only older intermediate directories. |
| REL-17 | When the user closes the application during a solve, the application shall ask the user to choose: keep the solver running, stop the solver with a final write, or stop the solver immediately. | P0 | Each of the 3 choices does what it says. Each choice leaves a case that can restart. |

## 5. Project and Case Management (PRJ)

A project is a folder. The folder holds one or more cases, the source geometry, and a project file. Each item that the application makes shall be a standard OpenFOAM case. A user can use the case without the application.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| PRJ-01 | A project shall hold the geometry, one or more cases, and the metadata in one folder. The folder shall not need other files. | P0 | A zip of the folder opens on another machine. The project is complete with no missing file. |
| PRJ-02 | The application shall give case templates for common setups: external aerodynamics, internal flow, and external flow for icing preparation. | P0 | Each template makes a case that meshes and runs to the end with no manual edit. |
| PRJ-03 | The application shall copy a case and branch a case. A branch is a copy with one changed parameter. | P1 | A copy of a 2 GB case with a changed inlet velocity takes less than 10 s. The copy uses hard links or copy-on-write for the mesh. |
| PRJ-04 | The application shall support a parameter study. The user defines a parameter and a list of values. The application makes one case for each value. | P2 | A study of 5 angles of attack makes 5 cases with correct boundary conditions. A file comparison confirms this. |
| PRJ-05 | The application shall keep a run history for each case. The history shall have the start time, the solver, the mesh size, the duration, the final residuals, and the exit status. | P0 | After 3 runs, the history lists all 3 runs. The values equal the values in the logs. |
| PRJ-06 | The application shall import an existing OpenFOAM case folder. | P1 | The import of the OpenFOAM motorBike tutorial opens with the geometry, the mesh, and the settings found. The case runs. |
| PRJ-07 | The application shall export a clean case that can be moved to another machine. | P0 | An exported case runs from a plain WSL terminal. The residuals are the same as the residuals of the run in the application. |
| PRJ-08 | The application shall show a project tree. The tree shall show the geometry, the mesh, the setup, the runs, and the results. Each item shall have a right-click menu. | P0 | Each object in the project is in the tree. Each right-click menu entry works in a scripted UI test. |
| PRJ-09 | The application shall have one unit system and one set of reference values for the project. The reference values are length, area, velocity, density, and pressure. | P0 | When the user changes the reference area, the force coefficient output changes at the next run. A hand calculation confirms the value within 0.01 percent. |
| PRJ-10 | The user shall be able to add notes and tags to projects, cases, and runs. | P2 | The notes stay after a restart and show in search. |
| PRJ-11 | The user shall be able to search and filter projects by name, tag, date, or solver. | P2 | A search of 100 cases gives the correct matches in less than 200 ms. |
| PRJ-12 | The user shall be able to lock the results of a completed run. A locked run shall not be overwritten by accident. | P1 | A locked run refuses a re-run and a delete until the user unlocks it and confirms. |

## 6. Geometry Import and Preparation (GEO)

Geometry shall be watertight and shall have the correct scale. Geometry shall have named surfaces before it goes to the mesher. This section has all the work up to that point.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| GEO-01 | The application shall import STL files in ASCII format and in binary format. | P0 | A binary STL of 1 million triangles loads in less than 3 s. The triangle count equals the count in the file header. |
| GEO-02 | The application shall import STEP files (AP203, AP214, and AP242) through OpenCASCADE. The application shall tessellate at a tolerance that the user sets. | P0 | A reference STEP assembly imports. The face count equals the count in the CAD source. The tessellation deviation is less than the set tolerance. |
| GEO-03 | The application shall import IGES, OBJ, and PLY files. | P1 | One reference file of each format loads. The bounding box is correct within 0.001 percent. |
| GEO-04 | The application shall find the units of an imported file. The user shall also be able to select the unit (mm, cm, m, in, or ft). | P0 | A part of 1000 mm that the user imports as mm reads 1.0 m in SI. A wrong-unit warning shows when the bounding box is not possible (more than 1 km or less than 1 micrometre). |
| GEO-05 | The application shall scale, move, rotate, and mirror geometry. The user shall enter numbers for each. | P0 | A rotation of 90 degrees and the inverse rotation give vertices within 1e-9 of the first vertices. |
| GEO-06 | The application shall check that the geometry is watertight. The report shall show open edges, non-manifold edges, and self-intersections. | P0 | A test STL with 5 injected holes gives exactly 5 open-edge loops. A clean sphere gives zero. |
| GEO-07 | The application shall repair geometry automatically. The repair shall fill small holes, correct inverted normals, and remove duplicate triangles and degenerate triangles. | P1 | The repair of the 5-hole test STL gives a closed surface that passes the check in GEO-06. The volume changes by less than 0.1 percent. |
| GEO-08 | The user shall assign a name and a type to groups of faces. Types include wall, inlet, outlet, and symmetry. A named group is a patch. | P0 | The user assigns names to 10 face groups and exports. The STL and the case files have 10 regions with the correct names. |
| GEO-09 | The user shall select faces by click, by box, by feature angle, and by connected surface. | P0 | A click on a face of a cube with a feature angle of 30 degrees selects exactly that planar face. |
| GEO-10 | The application shall extract feature edges (eMesh) at an angle that the user sets. | P0 | A cube gives exactly 12 feature edges at an angle of 30 degrees. |
| GEO-11 | The application shall give measure tools for distance, angle, bounding box, surface area, and enclosed volume. | P1 | A unit cube gives an area of 6.0 and a volume of 1.0. A sphere of radius 1 gives a volume within 0.5 percent of 4.18879. |
| GEO-12 | The application shall make a flow domain around the model. The domain shall be a box, a cylinder, or a half-space. The domain shall have named inlet, outlet, and far-field faces. | P0 | A domain that is 10 chord lengths upstream and 20 chord lengths downstream is a box with those exact dimensions and 6 named faces. |
| GEO-13 | The application shall give these shapes for refinement regions: box, sphere, cylinder, and surface-offset shell. | P0 | Each shape is made with typed dimensions. Each shape shows in the viewport at the correct size. The measured size is correct within 0.01 percent. |
| GEO-14 | The application shall give section views and clipping planes in the viewport. | P1 | A clip plane through the center of a sphere shows a circle. The plane moves at 60 frames per second. |
| GEO-15 | The application shall give basic edit tools for parametric geometry: extrude, offset, and boolean union and subtract on surfaces. | P2 | A subtract of a cylinder from a block gives a hole. The diameter is within 0.01 percent of the input. |
| GEO-16 | The application shall import a model of 10 million triangles. The import shall not use all the memory. | P1 | An STL of 10 million triangles loads in less than 20 s and uses less than 3 GB of memory. The view stays at 30 frames per second. |
| GEO-17 | The application shall give undo and redo for all geometry transforms and all patch edits. | P0 | 50 chained geometry edits undo and redo to the same vertex state and the same patch state. |

## 7. Meshing (MSH)

The user shall choose the mesh type, the number of dimensions, and the fidelity of each zone. The application shall write the OpenFOAM dictionaries and run the mesher. The user shall always be able to open the files that the application makes. The mesh recommendations shall change with the solver family that the user chooses in Section 8.

### 7.1 Mesh Types and Dimensionality

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MSH-01 | The application shall not limit the mesh type. The user shall be able to select hex-dominant, tetrahedral, prismatic, polyhedral, and fully structured multi-block meshes. | P0 | Each type makes a mesh for the same reference body. Each mesh passes checkMesh with zero failed checks. |
| MSH-02 | The application shall make structured multi-block meshes with blockMesh. The meshes shall have graded cells, curved edges, and multiple blocks. | P0 | A mesh of 3 blocks in an O-grid around a cylinder passes checkMesh. The expansion ratios are exactly the values in the dictionary. |
| MSH-03 | The application shall make unstructured meshes with snappyHexMesh. The user shall be able to turn each of the 3 stages (castellated, snap, and layer addition) on and off. | P0 | The mesh of the motorBike tutorial geometry has the expected cell count within 10 percent and passes checkMesh. |
| MSH-04 | The application shall convert a tetrahedral mesh or a hex-dominant mesh to a polyhedral mesh. The application shall use polyDualMesh or the polyhedral option of the selected mesher. | P1 | The conversion of a tetrahedral mesh gives cells with more than 6 faces. The mesh passes checkMesh and runs one solver iteration. |
| MSH-05 | The application shall use external open-source meshers, for example cfMesh and Gmsh. The application shall import their meshes with OpenFOAM converters, for example gmshToFoam and fluentMeshToFoam. | P1 | A mesh from Gmsh imports and runs the same tutorial solver to the end. |
| MSH-06 | The application shall give 3D meshing and 2D meshing. A 2D mesh shall have one layer of cells in the thickness direction and empty front and back patches. | P0 | A 2D airfoil case has exactly one layer of cells in the thickness direction. Both faces have the type empty. The solver runs with no 3D warning. |
| MSH-07 | The application shall make axisymmetric (wedge) meshes. The wedge angle shall be less than 5 degrees and the user shall set it. | P1 | A wedge case has front and back wedge patches. The pipe flow result is within 2 percent of the analytic profile. |
| MSH-08 | The application shall show a preview of the base grid and the surface mesh before it builds the full volume mesh. | P1 | The preview shows in less than 5 s for a target of 10 million cells. The preview cell size is within 1 percent of the setting. |

### 7.2 Refinement, Fidelity, and Adaptive Meshing

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MSH-09 | The user shall set a global base cell size. The user shall set a minimum refinement level and a maximum refinement level for each surface. | P0 | Level 5 on a wing surface gives surface cells of size (base size divided by 32). The measured size is correct within 1 percent. |
| MSH-10 | The user shall define refinement zones. A zone shall be a box, a sphere, a cylinder, or a closed surface of any shape. Each zone shall have its own refinement level. | P0 | Cells in a zone have the requested size within 1 percent. Cells outside the transition buffer have the base size. |
| MSH-11 | The user shall set the fidelity of each zone or volume alone. The settings are the target size, the growth ratio, and the layer settings. | P0 | Three zones with three sizes give three groups of cell sizes in a size histogram. |
| MSH-12 | The application shall make distance-based refinement shells. A shell grows outward from a surface at a ratio that the user sets. | P0 | The cell size at 0.1, 0.5, and 1.0 chord from the surface follows the set levels within one refinement level. |
| MSH-13 | The application shall add boundary layers. The user shall set the first-layer thickness, the total thickness, the number of layers, and the expansion ratio. The application shall have a calculator for the target y-plus. | P0 | For a flat plate at a stated Reynolds number, the first-layer height from the calculator gives a solved y-plus within 10 percent of the target. |
| MSH-14 | The application shall show a layer coverage report. The report shall give the percentage of wall faces that have full layers. | P0 | The report equals the coverage figure in the snappyHexMesh log exactly. |
| MSH-15 | The application shall refine the mesh during a run (adaptive mesh refinement) with dynamicRefineFvMesh. The user shall select the driver field. Examples are pressure gradient, density gradient, vorticity, and Q-criterion. | P1 | A shock-tube case or a bow-shock case refines at the shock. The cell count rises within the set limit. The shock thickness is at least 50 percent smaller than in the run with no refinement. |
| MSH-16 | The user shall set the controls for adaptive refinement: the refine interval, the maximum cell count, the buffer layers, and the unrefine option. | P1 | The run does not go above the maximum cell count in a test of 1,000 steps. The unrefine option reduces the cells when the field is smooth. |
| MSH-17 | The application shall refine the mesh between runs from the result of the previous run. The application shall then restart the run. | P2 | The second run starts from the mapped solution. The initial residuals are less than 10 times the final residuals of the previous run. |
| MSH-18 | The application shall estimate the cell count and the memory use before it meshes. | P0 | The estimated cell count is within 25 percent of the actual cell count on 5 reference geometries. |

### 7.3 Solver-Aware Mesh Guidance

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MSH-19 | The mesh settings panel shall show recommendations that depend on the solver family that the user chooses. | P0 | Each solver family changes the guidance in the panel. A unit test shows a different set of recommendations for each family. |
| MSH-20 | For compressible and hypersonic solvers (for example rhoCentralFoam), the guidance shall give: refinement of the shock region, cells aligned with the bow shock, wall-normal grading for heat flux, and a warning for coarse shock zones. | P0 | A blunt-body case at Mach 6 shows a warning when the shock-zone cells are larger than the recommended size. The warning goes away after refinement. |
| MSH-21 | For incompressible RANS solvers, the guidance shall give the y-plus targets for each wall treatment, the wake refinement, and a growth ratio of less than 1.3. | P0 | When the user changes the wall treatment between wall functions and low-Reynolds, the y-plus target changes in the panel. |
| MSH-22 | For LES and DES solvers, the guidance shall give: isotropic cells in the resolved region, an estimate of the filter width, and a target for the resolved turbulent kinetic energy. | P0 | For a given integral length scale, the panel gives a cell size that resolves at least 80 percent of the turbulent kinetic energy. The estimator shows this. |
| MSH-23 | For multiphase and free-surface solvers, the guidance shall give an interface refinement band and a Courant limit. | P1 | A dam-break case shows a recommendation of at least 10 cells across the interface band. |
| MSH-24 | For heat transfer and conjugate solvers, the guidance shall give matched cell sizes at the interface and grading in the solid region. | P1 | The fluid and solid cell sizes at the interface are within a factor of 2. The panel shows a warning when they are not. |
| MSH-25 | For icing and particle-tracking preparation, the guidance shall give a fine surface resolution near the leading edge. | P2 | The recommended leading-edge cell size changes with the chord and shows in the panel. |

### 7.4 Rotary Meshes

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MSH-26 | The user shall define a rotating zone with an axis, an origin, a radius, and an extent. The application shall make the cell zone automatically. | P0 | A rotor cell zone contains the set cylinder. The cell count is within 1 percent of an independent count. |
| MSH-27 | The application shall give MRF (multiple reference frame) zones. The user shall set the rotation rate in rpm or rad/s. The user shall be able to set non-rotating patches. | P0 | The MRFProperties file has the correct origin, axis, and omega. A fan tutorial runs to convergence. |
| MSH-28 | The application shall give AMI (arbitrary mesh interface) sliding interfaces with cyclic coupling. The AMI shall give true transient rotor-stator motion. | P1 | In a rotating cylinder case, the AMI weights stay between 0.99 and 1.01 during a full revolution. |
| MSH-29 | The application shall give dynamic mesh motion for rotation. The application shall support multiple rotating zones with different speeds. | P1 | Two counter-rotating zones run for one revolution. The mesh quality metrics stay within the thresholds. |
| MSH-30 | The application shall give presets for the refinement of rotor tips and blade surfaces. | P1 | The preset sets a refinement level for each blade surface. The generated dictionary shows this. |

### 7.5 Automated Mesh Checks

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MSH-31 | The application shall run checkMesh automatically after each mesh generation. The application shall show the results in a report that is easy to read. | P0 | A mesh with high skewness gives a failing report with the exact failed checks. A good mesh gives zero failures. |
| MSH-32 | The application shall show the quality metrics with thresholds. The metrics are: maximum non-orthogonality, maximum skewness, aspect ratio, minimum volume, face pyramids, and concave cells. | P0 | Each metric in the report equals the checkMesh output exactly. |
| MSH-33 | The application shall show the bad cells in the viewport with a colour map. The user shall be able to select the topoSet or the cellSet of the failures. | P0 | The selection of failed cells highlights exactly the cells in the checkMesh failure set. |
| MSH-34 | The application shall suggest fixes automatically. Examples are: more snap iterations, layer relaxation, or relaxed quality controls. | P1 | For 5 known failure patterns, the suggestion engine gives the documented remedy for each. |
| MSH-35 | The application shall use open-source mesh analysis tools and OpenFOAM utilities. The set shall include checkMesh and foamToVTK. The application shall write output that ParaView can read. | P1 | The exported VTK mesh opens in ParaView with the same cell count. |
| MSH-36 | The application shall block the start of the solver when a mandatory check fails. The user shall be able to override the block. The application shall record the reason for the override in the log. | P0 | A solve on a failing mesh shows the block. The override is in the change history. |

### 7.6 Mesh Convergence and Quality Studies Menu

This menu is separate from the main meshing workflow. This menu answers one question: does the mesh change the answer?

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MSH-37 | The application shall have a mesh convergence study wizard. The wizard shall make 3 or more meshes with a constant refinement ratio of 1.3 or more. | P0 | Three meshes are made. The ratios of the cell counts equal the set refinement ratio within 5 percent. |
| MSH-38 | The application shall run all study meshes with the same settings. The application shall collect the quantities that the user selects. Examples are lift, drag, moment, pressure drop, and heat flux. | P0 | The extracted quantities for each mesh equal the values in the output files of each case exactly. |
| MSH-39 | The application shall calculate the Richardson extrapolation and the Grid Convergence Index. The application shall give the observed order of convergence. | P0 | For the Roache textbook example data, the tool gives the published GCI and the published order of convergence within 1 percent. |
| MSH-40 | The application shall plot each quantity against cell size. The plot shall show the extrapolated value and error bars. | P0 | The plot data equals the computed table. The extrapolated point is at zero cell size. |
| MSH-41 | The application shall give a statistical analysis of mesh quality. The analysis shall give histograms and percentile tables of non-orthogonality, skewness, aspect ratio, and cell volume ratio for the full mesh. | P0 | The histogram counts add up to the total cell count. The percentiles equal an independent calculation within 0.1 percent. |
| MSH-42 | The application shall calculate time-averaged statistical convergence for unsteady runs and LES runs. The application shall give the running mean, the standard error, and the effective sample size from the autocorrelation. | P1 | For a synthetic noisy signal with a known mean, the estimated mean is within the reported standard error in 95 percent of 1,000 trials. |
| MSH-43 | The application shall give a verdict of pass or fail against a tolerance that the user sets. An example is: drag changes less than 1 percent between the two finest meshes. | P0 | The verdict changes from pass to fail when the tolerance is made smaller than the measured change. |
| MSH-44 | The application shall save the study results in the project. The application shall link each result to the mesh version that made it. | P1 | When the project opens again, the study shows with all meshes and all results. |

## 8. Physics, Solver Selection, and Case Setup (PHY)

The user shall choose what to solve at the start of a session. The application shall show only the options that apply to the chosen solver family. The application shall record each setup edit in a feature history. The feature history shall support rollback. The user shall define parametric studies here, early, so that the same model runs in many conditions.

### 8.1 Session Start and Solver Selection

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| PHY-01 | The application shall show a wizard at the start of a session. The wizard shall ask for the physics type (incompressible, compressible, hypersonic, multiphase, heat transfer, combustion, or particles), the time treatment (steady or transient), and the turbulence approach (laminar, RANS, LES, or DES). | P0 | Each combination in the wizard gives a valid OpenFOAM solver. A table-driven test covers all combinations. |
| PHY-02 | The interface shall change with the choice of the user. The interface shall show only the controls that apply to the chosen solver family. | P0 | For each family, a UI audit finds zero controls from other families. For example, an LES case shows the subgrid-scale model choices and a steady RANS case does not. |
| PHY-03 | For LES, the application shall ask for these inputs: the subgrid-scale model, the delta type, the start time of the averaging, the time step from a CFL target, and the inflow turbulence generation. | P0 | An LES case does not start without a start time for averaging and a CFL limit. The written files have both values. |
| PHY-04 | For DES, DDES, and IDDES, the application shall ask for these inputs: the RANS-LES blending model and the shielding function. The application shall show a warning for grey areas. | P1 | A DDES case writes the correct model dictionary. The application shows a warning when the mesh spacing in the separated region is larger than the recommended size. |
| PHY-05 | For RANS, the application shall ask for these inputs: the turbulence model (k-epsilon, k-omega SST, Spalart-Allmaras, and others), the wall treatment, and the inlet turbulence from the intensity and the length scale. | P0 | An intensity of 1 percent and a length scale give k and omega values within 0.1 percent of a hand calculation. |
| PHY-06 | For transient cases, the application shall ask for these inputs: the end time, the time step or the adjustable CFL, the write interval, and the time scheme. | P0 | A transient case with an adjustable time step keeps the maximum Courant number below the limit of the user during a test run. |
| PHY-07 | For steady-state cases, the application shall ask for these inputs: the number of iterations, the relaxation factors, the residual targets, and options such as SIMPLEC. | P0 | The residual-control targets in fvSolution are exactly the values that the user entered. |
| PHY-08 | For compressible and hypersonic cases, the application shall ask for these inputs: the flux scheme, the thermophysical model, the gas properties, and the shock-capturing limiters. | P0 | A Mach 3 forward-step case runs with rhoCentralFoam. The thermophysicalProperties file has the gas properties that the user entered. |
| PHY-09 | The application shall show options for multiphase, heat transfer, and conjugate cases only when the user chooses those physics. | P1 | The choice of single-phase incompressible shows no phase-fraction controls and no solid-region controls. |
| PHY-10 | The user shall be able to select all standard OpenFOAM solver families. The list shall include icoFoam, simpleFoam, pimpleFoam, rhoPimpleFoam, rhoCentralFoam, buoyantFoam, interFoam, and reactingFoam. | P0 | Each solver in the list runs its reference tutorial from a case that the application makes. No manual edit is necessary. |
| PHY-11 | The application shall have a button with the text Help Me Choose. The button shall start a short set of questions. The questions shall ask about the flow speed, the geometry, steady or unsteady behaviour, what the user wants to learn, and the available compute. The application shall then recommend a solver and a setup. | P0 | For 20 scripted scenarios with known best-practice answers, the recommended solver equals the expected solver in at least 18. Each recommendation gives its reasons. |
| PHY-12 | The user shall be able to accept the recommendation. The application shall then fill in the case. The user shall also be able to change the answers and run the questions again. | P0 | When the user accepts a recommendation, all the prefilled fields are set. Each field can be changed. |
| PHY-13 | When the user changes the solver family during a project, the application shall show a warning about incompatible settings. The application shall show exactly what will change. | P1 | A change from RANS to LES lists all the removed fields and all the added fields. When the user cancels, the case does not change. |

### 8.2 Boundary Conditions, Initial Conditions, and Numerics

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| PHY-14 | The application shall let the user assign a boundary condition to each patch. The list of valid types shall change with the physics and the field. | P0 | The user cannot select a velocity condition for a pressure field. The solver accepts each type that the application offers in a smoke test. |
| PHY-15 | The application shall let the user enter the flow condition as Mach number, Reynolds number, altitude, or velocity. The application shall have a standard atmosphere calculator. | P0 | An altitude of 10,000 m gives temperature, pressure, and density within 0.1 percent of the standard atmosphere table. |
| PHY-16 | The user shall define the flow direction with the angle of attack and the sideslip angle. The application shall calculate the correct inlet velocity components. | P0 | An alpha of 5 degrees and a beta of 2 degrees give velocity components within 1e-6 relative error of a hand calculation. |
| PHY-17 | The application shall give these initial condition options: uniform, initialization with potentialFoam, and mapping from a previous solution. | P0 | In a reference case, mapping from a coarse run gives lower initial residuals than uniform initialization. |
| PHY-18 | The application shall give presets for the discretization schemes for each solver family: robust, balanced, and accurate. The user shall be able to edit each scheme. | P0 | Each preset writes a valid fvSchemes file. A run completes with each preset. |
| PHY-19 | The application shall give presets for the linear solvers and the tolerances. The application shall have a safe default set for each family. | P0 | The defaults converge the reference tutorial for each family with no edits. |
| PHY-20 | The application shall let the user set the reference values for the force coefficients: the reference area, the reference length, the moment center, and the freestream conditions. | P0 | The calculated coefficients for a flat plate are within 1 percent of the analytic values. |
| PHY-21 | The user shall select function objects from a list. The list shall include forces, force coefficients, probes, residuals, field averaging, and surface sampling. | P0 | Each selected function object is in controlDict and gives output during a run. |
| PHY-22 | The application shall show a preview of each generated file. The user shall be able to edit the raw text. The application shall check that the file is valid before it saves. | P0 | A syntax error in the raw editor blocks the save and shows the line. |
| PHY-23 | The application shall validate the case before a run. The validation shall check that all patches have conditions, all fields have initial values, the schemes are complete, and the mesh passes the quality gate. | P0 | A case with one missing boundary condition fails the validation. The message gives the patch and the field. |

### 8.3 Parametric Models and Study Definition

The user shall set up the parametric model early, in the same way as a parametric CAD model. Parameters shall drive the geometry, the flow conditions, and the case settings together.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| PHY-24 | The user shall be able to define named parameters before meshing. The types are: flow conditions (velocity, Mach number, altitude), angles (alpha, beta, gamma), and control surface deflections (aileron, flap, elevator, rudder, gear). | P0 | 10 parameters of mixed types are stored in the project. Each parameter shows its unit and its valid range. |
| PHY-25 | The user shall be able to connect a parameter to a geometry transform. An example is the rotation of a flap about a hinge line by an angle. | P0 | A flap deflection of 20 degrees rotates the flap surface about its hinge axis. The measured angle is within 0.01 degrees. |
| PHY-26 | The user shall be able to connect a parameter to a case setting. Examples are the inlet velocity direction, the reference values, and the rotation rate. | P0 | A change of alpha changes the inlet velocity vector and the force direction axes together. A hand calculation confirms this. |
| PHY-27 | The user shall be able to write expressions and relations between parameters. An example is: the flap angle is two times a trim variable. | P1 | An expression gives the correct value for 20 test inputs. A circular reference is rejected with a message. |
| PHY-28 | The user shall define a study matrix. The types are: full factorial, one factor at a time, and a list of explicit cases. | P0 | A full factorial of 3 by 4 by 2 gives exactly 24 cases. Each combination occurs one time. |
| PHY-29 | The application shall make each case in a study from the same parametric model. The application shall mesh again automatically where the geometry changes. The application shall mark each case with its parameter values. | P0 | In a study of 5 flap angles, all 5 meshes have the same settings. Each case folder records its flap angle. |
| PHY-30 | The application shall reuse the mesh when only the flow conditions change. The application shall build the mesh one time and share it. | P1 | In a sweep of 6 angles of attack with rotated inflow, the application makes only one mesh. All 6 cases refer to it. |
| PHY-31 | The application shall manage the study runs. The application shall queue the cases. The application shall run several cases in parallel within a core limit. The application shall continue after a failed case. | P0 | With 8 cases and a limit of 2 cases, no more than 2 cases run at one time. A case that fails on purpose does not stop the other cases. |
| PHY-32 | The application shall show a results table and plots for a study. The user shall be able to plot coefficients against any parameter. Examples are lift against alpha and rolling moment against aileron deflection. | P0 | The plotted values equal the output files of each case exactly. The table exports as a CSV file. |
| PHY-33 | The application shall give a warm-start option. The option shall start each case from the nearest completed case in the study. | P1 | A sweep with warm starts needs at least 30 percent fewer iterations than a sweep with cold starts on the reference sweep. |
| PHY-34 | The user shall be able to add or change parameters later. The application shall make again only the cases that the change affects. | P1 | One new alpha value makes exactly one new case. The existing cases do not change. |

### 8.4 Change History, Traceability, and Rollback

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| PHY-35 | The application shall record each change to the geometry, the mesh, and the case setup in an ordered feature history. Each record shall have a time, what changed, the old value, and the new value. | P0 | After 200 scripted edits, the history lists all 200 edits with the correct old values and new values. |
| PHY-36 | The user shall be able to roll back to any point or suppress one change. The application shall then replay the later changes on top of it. | P0 | When the user suppresses change 3 of 10, changes 1, 2, and 4 to 10 stay applied. The result equals a case that is built by hand with those 9 changes. |
| PHY-37 | The application shall find conflicts during a replay. When a later change depends on a suppressed change, the application shall show a flag. The user shall then decide what to do. | P0 | The suppression of a patch creation flags a later boundary condition that refers to the patch. The application does not drop anything without a message. |
| PHY-38 | The application shall record each rollback in the history. The user shall be able to undo a rollback. | P0 | A rollback and then an undo of the rollback gives the exact first state (a state comparison finds zero differences). |
| PHY-39 | The application shall link each run to the exact history state that made it. The user shall then be able to trace the results to their inputs. | P0 | For any run, the application can make the exact input case again. The new case gives identical files. |
| PHY-40 | The user shall be able to compare any two history states or any two runs. The application shall show the differences of the settings side by side. | P1 | A comparison between two states lists exactly the changed fields. A file-level comparison confirms this. |
| PHY-41 | The user shall be able to add a comment to any change. The user shall be able to add a bookmark to a named milestone. | P2 | The comments and bookmarks stay after a restart and show in the history view. |
| PHY-42 | The history shall stay after crash recovery. The application shall store the history in a text format that people can read and that version control can use. | P1 | After a forced stop and a recovery, the history is complete up to the last autosave. The file is plain text that a standard comparison tool can read. |

## 9. Run Control (RUN)

Run control starts OpenFOAM and keeps it active. Run control gives the user full control of OpenFOAM. The solver shall always run as its own process. The GUI can then close, stop, or connect again with no effect on the solver (see REL-11).

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| RUN-01 | The application shall run the full pipeline with one button: mesh, check, decompose, solve, and reconstruct. | P0 | A press of the Run button on the pitzDaily template completes all stages with no manual step. The application writes the final results. |
| RUN-02 | The user shall be able to run each stage alone: mesh only, check only, solve only, and post only. | P0 | Each stage runs alone. Each stage leaves the case in a valid state for the next stage. |
| RUN-03 | The application shall run through WSL2. The application shall find the distribution, the OpenFOAM install path, and the OpenFOAM version automatically. | P0 | On a machine with OpenFOAM v2406 and on a machine with OpenFOAM 11, the application finds each version and writes dictionaries that are compatible. |
| RUN-04 | The application shall support both major OpenFOAM lines (openfoam.com and openfoam.org). The application shall handle the syntax of each version automatically. | P1 | The same case definition gives a valid case for each line. Both cases run the pitzDaily tutorial to the end. |
| RUN-05 | The application shall run in parallel. The application shall decompose the case automatically with the simple, scotch, or hierarchical method. The default core count shall be the number of physical cores minus one. | P0 | A run on 4 cores decomposes into 4 processors. The reconstructed results equal the serial run within the solver tolerance. |
| RUN-06 | The application shall show a preview of the decomposition quality. The preview shall show the cell balance and the number of faces at processor boundaries. | P1 | The load imbalance in the report equals the value from an independent calculation on the decomposed mesh within 1 percent. |
| RUN-07 | The user shall be able to start, pause, resume, stop with a final write, and stop immediately. | P0 | A stop with a final write gives a time directory that can restart in less than 10 s. An immediate stop ends all solver processes in less than 3 s. No orphan process remains. |
| RUN-08 | The user shall be able to change run parameters during a run: the end time, the write interval, and the time step. The application shall use the controlDict re-read function. | P0 | A change of the end time during a run takes effect within one write interval. The application records the new value in the change history. |
| RUN-09 | The user shall be able to restart from the latest time, from a time that the user selects, or from the start. The user shall be able to keep or clear the previous results. | P0 | Each restart option starts from the stated time directory. The first line of the solver log shows this. |
| RUN-10 | The application shall have a run queue. The user shall be able to queue multiple cases, set a priority, change the order, and cancel. | P0 | Eight queued cases run in the set order. A cancelled case does not start. |
| RUN-11 | The user shall be able to set limits for each run: the core count, the memory cap, and the maximum wall time. | P1 | A run that goes above its wall-time limit stops with a final write. The log gives a clear reason. |
| RUN-12 | The application shall find and report solver failures. The failures are: a floating point exception, diverged residuals, a negative volume, and out of memory. The report shall give the cause in plain words and a suggested fix. | P0 | For 6 injected failure types, the report gives the correct cause for each type. |
| RUN-13 | The application shall have an optional divergence guard. The guard shall stop the run and write the results when the residuals go above a threshold or when a field is not finite. | P1 | A case that is unstable on purpose stops before it writes NaN output. The application saves the last good time. |
| RUN-14 | The application shall support remote execution on a Linux machine or a cluster over SSH. The application shall support the Slurm job scheduler. | P2 | A case that is sent to a test Slurm cluster runs. Live residuals come back to the GUI. |
| RUN-15 | The application shall give GPU-accelerated solver options when the installed OpenFOAM supports them. The application shall show these options only when they are available. | P2 | The option shows only on a machine with a supported build. A test case runs with the option. |
| RUN-16 | The application shall show a notification when a run finishes, fails, or converges. The application shall use Windows notifications. The user shall be able to turn on a sound. | P1 | Each of the 3 events causes one notification in less than 2 s. |
| RUN-17 | The application shall save the full solver log in the case folder. The user shall be able to see the log in the application with search and filter. | P0 | The log in the application equals the file on disk, line for line. A search of a log of 1 million lines gives results in less than 500 ms. |
| RUN-18 | The application shall show the estimated time remaining. The estimate shall use the recent iteration speed. The application shall show the accuracy of the estimate. | P1 | In a steady run of 2,000 iterations, the estimate is within 15 percent of the actual time remaining after the 10 percent mark. |

## 10. Live Monitoring (MON)

The monitoring views show the solver state while the solver runs. The views shall be light. They shall not slow the solver. The user shall choose which variables to show.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MON-01 | The application shall show a live iteration panel with the current iteration or time, the time step, the Courant number, the clock time, and the run state. | P0 | The panel values equal the last values in the solver log. The panel updates less than 1 second after each log line. |
| MON-02 | The application shall plot the residual of each solved field against iteration. The plot shall use a logarithmic vertical axis. | P0 | The plotted points equal the values in the solver log. No point is missing in a 10,000-iteration run. |
| MON-03 | The user shall choose which variables to show in the residual plot. The choice shall include all fields that the solver solves. | P0 | When the user clears a variable, its line disappears in less than 0.5 seconds. The choice stays after restart. |
| MON-04 | The application shall show the initial residual and the final residual for each field. The user shall switch between the two. | P1 | Both values equal the values in the solver log for 100 sampled iterations. |
| MON-05 | The application shall plot force and moment coefficients against iteration. | P0 | The final plotted value equals the value in the postProcessing output file. |
| MON-06 | The application shall plot probe values and surface-averaged values against iteration. The user shall add and remove probes while the solver runs. | P1 | A probe that the user adds during a run shows data from the next write step. |
| MON-07 | The application shall plot continuity errors, the minimum and maximum of each field, and the cell count. | P1 | The minimum and maximum values equal the values in the solver log. |
| MON-08 | The user shall set a convergence criterion for each plotted value. The application shall show the state as converged, not converged, or diverging. | P0 | A run that reaches the set residual target shows converged in the same iteration. A run with growing residuals shows diverging within 20 iterations. |
| MON-09 | The monitoring view shall use less than 5 percent of one CPU core and less than 200 MB of memory while it plots 20 variables. | P0 | A profiler measures the CPU and memory during a 1-hour run. The values stay below the limits. |
| MON-10 | The application shall thin out old plot data when the history is long. The plot shall keep the first point, the last point, and all peaks. | P1 | A 5-million-point history plots at 60 frames per second. The maximum and minimum values stay visible. |
| MON-11 | The user shall zoom, pan, and reset each plot. The user shall read exact values with a cursor. | P0 | The cursor value equals the stored value at that iteration. |
| MON-12 | The user shall export each plot as an image and each data series as a CSV file. | P1 | The CSV file has the same number of rows as the plot has points. |
| MON-13 | The application shall show live field views while the solver runs. The views shall include cut planes, volume views, and surface views. | P0 | A cut plane updates within 5 seconds after each solver write. The view shows the data of the latest time directory. |
| MON-14 | The user shall choose the variable for each live field view. The choice shall include pressure, velocity, temperature, density, turbulence quantities, and vorticity. | P0 | Each variable that the solver writes appears in the list. A variable that the solver does not write does not appear. |
| MON-15 | The user shall set the position and the direction of each cut plane with numbers or with a mouse drag. | P0 | A plane set to x equal 1.0 m cuts the model at x equal 1.0 m, with an error less than 0.01 percent. |
| MON-16 | The application shall give a set of colour maps for the field views. The set shall include a map that people with colour blindness can read. The set shall include a rainbow map, a cool-to-warm map, a grey map, and a heat map. | P0 | Each map is available for each variable. A test with a colour-blindness simulator shows the colour-blind-safe map as readable. |
| MON-17 | The user shall set the minimum and maximum of the colour range. The user shall also choose automatic range, fixed range, or range from the latest data. | P0 | A fixed range of 0 to 100 shows a value of 100 in the top colour. |
| MON-18 | The application shall show a colour bar with the variable name and the unit. | P0 | Each live view shows a colour bar with a label and a unit. |
| MON-19 | The application shall show iso-surfaces, streamlines, and vector arrows in the live views. | P1 | An iso-surface of a set pressure value touches only cells that cross that value. |
| MON-20 | The user shall change the live view quality. A low-quality mode shall use fewer cells to keep the solver fast. | P1 | In low-quality mode, the view uses at most 25 percent of the cells and keeps 30 frames per second on a 10-million-cell case. |
| MON-21 | The application shall read the solver output in a way that does not lock the solver files. | P0 | The solver writes all time directories without error while the application reads them. |
| MON-22 | The application shall show warnings in the monitoring view when the run has a problem. The problems shall include residual growth, a high Courant number, and negative values of a variable that shall be positive. | P1 | Each of the 3 injected problems causes a warning in less than 10 iterations. |
| MON-23 | The user shall save a set of monitoring views as a layout. The user shall load a layout for a new run. | P2 | A saved layout loads to the same views, variables, and colour maps. |

## 11. Post-Processing (PST)

Post-processing starts when a run ends or when the user opens a past run. The user shall see and measure the final results.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| PST-01 | The application shall open the results of any completed run, including runs that the application did not start. | P0 | The application opens the motorBike tutorial results and shows the pressure field. |
| PST-02 | The user shall step through time directories with a slider and with play, pause, and step buttons. | P0 | The shown time equals the selected time directory. |
| PST-03 | The application shall give slices, clips, contours, iso-surfaces, streamlines, vectors, and volume rendering. | P0 | Each tool creates a view of a reference case. The view data equals the values that an independent ParaView calculation gives, within 0.1 percent. |
| PST-04 | The application shall show surface plots on the model, such as pressure, skin friction, and heat flux. | P0 | The area-integrated pressure on a surface equals the value in the forces output within 0.5 percent. |
| PST-05 | The user shall plot a variable along a line, with a start point and an end point. | P0 | The line plot of a reference profile equals the sampled values at 100 points. |
| PST-06 | The application shall calculate derived quantities. The set shall include Mach number, total pressure, vorticity, Q-criterion, wall shear stress, and y-plus. | P0 | Each derived quantity equals a hand calculation on a 10-cell test case within 0.1 percent. |
| PST-07 | The application shall show the y-plus distribution on each wall and compare it with the target. | P0 | The maximum y-plus equals the value from the yPlus utility. |
| PST-08 | The application shall calculate the force and moment totals for each named patch and for the whole model. The user shall choose the axes and the moment centre. | P0 | Totals for a flat plate equal the analytic values within 1 percent. |
| PST-09 | The application shall calculate time averages and root-mean-square values for transient runs. The user shall choose the start time of the averaging. | P1 | For a sine wave test signal, the average and root-mean-square values equal the exact values within 0.1 percent. |
| PST-10 | The application shall calculate frequency spectra of probe signals. | P1 | A test signal at 50 Hz shows its largest peak at 50 Hz, within 1 percent. |
| PST-11 | The user shall compare two runs in one view. The views shall be side by side or as a difference field. | P1 | The difference field of two identical runs is zero in all cells. |
| PST-12 | The application shall make animations of time-dependent results and of parameter studies. The output shall be a video file or an image sequence. | P2 | A 100-frame animation exports with all 100 frames in the correct order. |
| PST-13 | The application shall export results to VTK, CSV, and images. The application shall also export a report. | P0 | The exported VTK file opens in ParaView with the same cell count as the case. |
| PST-14 | The application shall make a report with the setup, the mesh statistics, the convergence history, the key results, and the history state of the run. The report format shall be PDF. | P1 | The report values equal the values in the case files. The report states the history state of the run. |
| PST-15 | The application shall show a table of all runs in a parameter study and sort the table by any value. | P0 | Sorting by lift gives the correct order for 24 cases. |
| PST-16 | The application shall read very large results without loading all data into memory. | P1 | A 50 GB case opens in less than 30 seconds and uses less than 4 GB of memory. |

## 12. User Interface, Navigation, and Help (UIX)

The user interface shall let the user know what each control does in less than 3 seconds. Each icon shall have a text label. Each hard option shall have a help button.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| UIX-01 | The application shall show each icon with a text label. The user shall be able to hide the labels, but the labels shall be on by default. | P0 | An audit of all toolbar and tree icons shows a label on each icon in the default setting. |
| UIX-02 | The application shall have a workflow bar with these steps in order: Geometry, Mesh, Setup, Run, Results. The bar shall show the state of each step as not started, in progress, complete, or has errors. | P0 | Each step shows the correct state in 10 scripted project conditions. |
| UIX-03 | The application shall show only the controls for the chosen solver family. The application shall hide all other controls. | P0 | A control audit for each solver family shows no control from another family. |
| UIX-04 | The application shall have a help button next to each option that is hard to understand. The help button shall open a short text that says what the option is, what it does, what values are normal, and what is the risk of a wrong value. | P0 | A list of 100 marked hard options shows a help button on each. Each help text has the 4 parts. |
| UIX-05 | The application shall have a help page that the user can search. The help page shall have a topic for each module in this document. | P0 | A search for 10 sample terms finds the correct topic in each case in less than 200 ms. |
| UIX-06 | The application shall show a tooltip on each control after the pointer stays on it for 0.5 seconds. | P0 | A scripted test shows a tooltip on all controls. |
| UIX-07 | The application shall show a short guided tour on the first start. The user shall skip the tour at any time. | P1 | The tour shows on the first start only. The skip button ends the tour in less than 1 second. |
| UIX-08 | The application shall have a tutorial case for each solver family. Each tutorial shall go from import to results with instructions on screen. | P1 | A new user completes the tutorial for a steady RANS case in less than 30 minutes in a usability test of 5 users. |
| UIX-09 | The application shall show the effect of each setting in the viewport when this is possible. An example is a refinement zone or a rotating zone. | P0 | Each zone type shows in the viewport with the correct size and position. |
| UIX-10 | The application shall use the same words and the same icons for the same action in all modules. | P1 | A terminology audit finds no two terms for one action. |
| UIX-11 | The application shall show the change history in a panel with icons and labels. The user shall roll back from this panel. | P0 | The panel lists all changes. A rollback from the panel gives the same result as the rollback in PHY-36. |
| UIX-12 | The application shall show a status bar with the solver state, the mesh size, the unit system, and the autosave state. | P1 | Each item on the status bar shows the correct value in 10 scripted states. |
| UIX-13 | The application shall let the user search all commands with one keyboard shortcut. | P1 | A command search finds the correct command for 20 sample words. |
| UIX-14 | All text in the application shall use the same plain, short sentence style as this document. | P2 | A review of all messages by a technical writer finds no sentence of more than 25 words. |
| UIX-15 | The user shall be able to use all functions of the application with the keyboard only. The focus order shall follow the visual order. The focus shall always be visible. | P1 | A scripted test completes the pitzDaily workflow with no mouse input. An audit of 100 screens finds a visible focus mark on each control. |
| UIX-16 | The application shall support text scaling from 100 percent to 200 percent with no clipped text and no overlapping controls. | P1 | A screenshot test of the 20 main screens at 200 percent text scaling finds zero clipped labels. |
| UIX-17 | The application shall expose the name, role, and state of each control to the Windows screen reader interface. | P2 | An automated accessibility scan of the 20 main screens finds a name and a role on 100 percent of the controls. |
| UIX-18 | The application shall not use colour alone to show a state. Each state shall also have a text label or a shape. | P1 | A grey-scale screenshot test of the workflow bar, the mesh check report, and the residual plot lets a reviewer identify every state in all 3. |
| UIX-19 | The application shall include a help wiki. The wiki shall be a set of HTML pages that opens in a browser with no network connection and ships with the installer. The wiki shall have one page for each module and one page for each defined term. The wiki shall be read-only: users shall not edit its pages. | P1 | With the network off, the wiki opens in under 2 s. A page count check finds one page for each module and each term on the master list. A search for each of 20 listed terms finds the correct page in under 200 ms. A scan of all pages finds 0 edit controls. |
| UIX-20 | Each term, cross-reference, and citation in the wiki shall show a preview box when the pointer rests on it. The preview box shall show a summary of 40 words or fewer. | P1 | A scripted hover test on 200 randomly chosen links shows the preview box in under 300 ms for each link. A link check finds 0 cross-references or citations with no summary and 0 summaries over 40 words. |
| UIX-21 | The project shall release at least 2 basic example cases for each solver type and for each application. The example cases shall be a separate pack from the wiki. The installer shall offer the pack as an optional component and shall place it on the local disk, from a pack file that ships beside the installer. The wiki shall link to the pack. A basic example has one goal, a simple shape, a run time under 10 minutes on the reference machine, and no advanced options. | P1 | A manifest check finds 2 or more examples for each solver type and each application. Each example has 1 goal, runs in under 10 minutes on the reference machine, and uses 0 options from the advanced option list. After an install with the examples component selected, 0 listed examples are missing from the disk, and the application opens each with the network off. |
| UIX-22 | Each example case shall have a step-by-step guide in the wiki that goes from import to a result the user can check. Each guide shall open its example case in the application. Each help button in the application shall open its matching wiki page, and the wiki shall link back to the guides. | P1 | Each guide ends with an expected result and a tolerance. A tester follows 10 randomly chosen guides and reaches the expected result within the tolerance with 0 manual file edits. A test of 100 help buttons opens the matching wiki page for all 100. |
| UIX-23 | The application shall have a dark theme and a light theme. The user shall switch between them, or set the theme to follow the operating system, with no restart. | P0 | A switch from dark to light and back completes in under 1 s with no restart. With the Windows theme changed 10 times, the application in follow-system mode follows the change 10 of 10 times. |
| UIX-24 | In both themes, text shall have a contrast ratio of at least 4.5 to 1 against its background. Icons and control borders shall have a contrast ratio of at least 3 to 1. | P1 | An automated contrast scan of 20 main screens in each theme finds 0 text pairs under 4.5 to 1 and 0 icon or border pairs under 3 to 1. |
| UIX-25 | The user shall create, edit, import, and export a theme as a text file. The theme file shall set colours by named token. The application shall have at least 100 named tokens. | P1 | A theme file that changes 10 tokens shows all 10 changes in under 1 s with no restart. 20 invalid theme files are each rejected with a message that names the line, and 0 of them crash the application. An exported theme imports back with 0 colour differences. |
| UIX-26 | The user shall dock, resize, tab, split, float, and hide each panel. The application shall save the layout and restore it on the next start. The user shall save and recall named layouts. The application shall have at least 3 built-in layouts for setup, meshing, and monitoring. | P0 | After 10 scripted panel moves and a restart, every panel is within 1 pixel of its saved position. 10 saved named layouts each recall with every panel within 1 pixel of its saved position. The 3 built-in layouts exist. |
| UIX-27 | The application shall have a searchable settings screen and a settings text file that hold the same values. Every command shall have a shortcut that the user can change. The application shall warn the user when 2 commands share a shortcut. | P1 | A change made in the settings screen shows in the file, and a change made in the file shows in the screen, for each of 20 settings. 20 rebound commands each work after a restart. 10 deliberate shortcut conflicts each show a warning. |
| UIX-28 | The application shall have a command palette. The user shall open it with one shortcut and run any menu command from it by name. | P1 | The palette opens in under 100 ms. A search for each of 50 menu commands shows the command in the first 3 results in under 100 ms. |
| UIX-29 | The default layout shall have 4 regions: a model and step tree on the left, a 3D view in the centre, a properties panel on the right, and a bottom panel for the log and plots. The style shall be flat with few borders, and each tool shall have an icon and a text label. The application shall not use the name, logo, or icon artwork of any other product. | P0 | At 1920 by 1080 pixels, a screenshot test finds all 4 regions, and the 3D view uses at least 50 percent of the window area. A scan of all text, icons, and installer files finds 0 third-party brand names, logos, or icon sets without a licence in the licence list. |
| UIX-30 | The 3D view, the plots, and the help wiki shall follow the selected theme. Colour maps shall stay valid in both themes. | P1 | After a theme switch, the 3D view background, the plot background, and the wiki each change in under 1 s. A screenshot scan of 20 screens finds 0 elements that keep the old theme. Each colour map legend keeps a contrast ratio of at least 4.5 to 1 in both themes. |
| UIX-31 | The application shall use one icon set with one style for all icons. All icons shall be vector images with the same stroke width on the same grid. The 12 common actions (new, open, save, undo, redo, run, pause, stop, delete, search, settings, and help) shall use the standard symbol for that action, as listed in the style guide. Icon colours shall come from the theme tokens. | P1 | An audit of all icons finds 1 icon set, 0 icons with a different stroke width, and 0 raster icons. A check of the 12 common actions finds 0 non-standard symbols. In a test with 5 new users, at least 4 users name each of the 12 icons correctly. A theme switch recolours 100 percent of the icons. |
| UIX-32 | Each button shall show a text label next to its icon. The user may switch to a compact mode that shows icons only. In compact mode, each button shall show a tooltip with its label and its shortcut. A label shall have 3 words or fewer. | P0 | An audit of all buttons finds 0 buttons with no label in the default mode and 0 buttons with no tooltip in compact mode. Each tooltip shows in under 500 ms and shows the command name and the shortcut. 0 labels have more than 3 words. |
| UIX-33 | The application shall group all commands by workflow stage (geometry, mesh, physics, run, and results) in nested menus and tree groups. A command shall be reachable in 3 clicks or fewer from the main window. Menus and trees shall nest no more than 3 levels. The user shall collapse and expand each group, and the application shall keep the state after a restart. | P0 | An audit of all commands finds 0 commands in no workflow group, 0 commands that need more than 3 clicks, and 0 menu or tree levels deeper than 3. 20 groups that the user collapses stay collapsed after a restart. |
| UIX-34 | A right-click on an object in the 3D view or in the model tree shall open a context menu. The menu shall list only the commands that are valid for that object. | P1 | For each of 20 object types, the menu opens in under 100 ms and lists at least 1 command. 0 listed commands fail when run on that object. |
| UIX-35 | A click on a point, face, cell, or part in the 3D view shall open a query panel. For a cell, the panel shall show 6 items: the ID, the coordinates, the part or patch name, the size, the mesh quality, and the field value at the click. | P1 | On 10 known points, the coordinates differ from the reference by less than 0.001 mm and the field values differ from the case file by less than 0.01 percent. For a cell, the panel shows all 6 items. The panel updates in under 200 ms on a mesh of 10 million cells. |
| UIX-36 | The user shall pick in the 3D view in 6 modes: point, edge, face, cell, part, and box region. Each command input that needs an entity shall have a pick-from-view button. The application shall highlight the selection. | P0 | In each of the 6 modes, 20 scripted clicks select the correct entity in 20 of 20 clicks. A box select of a known region returns the reference cell count. 0 command inputs that need an entity lack a pick button. The highlight shows in under 100 ms. |
| UIX-37 | A panel with more than 12 options shall group them in collapsible sections. Advanced options shall stay hidden until the user turns on an advanced toggle for that panel. Each panel shall have a search box that finds an option by name. | P1 | An audit of all panels finds 0 panels with more than 12 ungrouped options and 0 advanced options shown by default. A search for each of 20 options finds the option in 20 of 20 searches. |
| UIX-38 | The wiki, the hover summaries, the icons, and the fonts shall together take no more than 60 MB of the installed size. The installed application shall stay under the 300 MB limit in ARC-02. | P1 | A size script measures these files on a clean install. The total is 60 MB or less, and the whole install is under 300 MB. |
| UIX-39 | Each example case shall have a manifest that names the application version range and the OpenFOAM line (v2406, 11, or both). The wiki and the examples shall be local files, with no online site and no download step. The application shall make no network request when it opens the wiki or an example. | P1 | A manifest check finds 0 examples without both fields. A network trace of a full session that opens the wiki and 10 examples shows 0 requests. |
| UIX-40 | Floating panels shall open on any connected monitor and shall remember their monitor and position. When a monitor is removed, its panels shall move to a visible monitor. The application shall scale text and icons for the display scale of each monitor, from 100 to 200 percent. | P1 | After a scripted removal of 1 of 2 monitors, 0 panels are outside the visible area. After a move between a 100 percent monitor and a 150 percent monitor, the icon size is within 1 pixel of the expected size, with no restart. |
| UIX-41 | The application shall keep all user-visible text in resource files, so that a language can be added without a code change. The shipped language is English. The application shall handle non-ASCII characters in project names and folder paths. | P1 | A source scan finds 0 user-visible string literals outside the resource files. A test language 40 percent longer than English shows 0 truncated labels on 20 listed screens. A project in a folder with 10 non-ASCII characters in its name opens and runs with 0 failures. |

## 13. Advanced Physics and Application Coverage (ADV)

This section covers the physics that a working CFD analyst needs across the speed range, from pipe flow to hypersonic flight. Each requirement shall use OpenFOAM or another open-source tool. Where OpenFOAM has no native solver, the application shall say so in the interface and shall name the open-source option.

### 13.1 Hypersonic and High-Speed Flow

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| ADV-01 | The application shall support a real-gas model for hypersonic flow. The model shall include a variable specific heat that changes with temperature. | P1 | For a Mach 10 blunt-body case, the shock stand-off distance differs from the perfect-gas result in the direction that published data shows. |
| ADV-02 | The application shall give a warning when the flow conditions need chemistry or thermal nonequilibrium. The warning shall appear when the total enthalpy or the stagnation temperature is above a limit that the user can see. | P1 | A case at Mach 12 and 30 km altitude shows the warning. A case at Mach 2 does not. |
| ADV-03 | The application shall support a Sutherland or a polynomial viscosity law and a temperature-dependent conductivity. | P0 | The calculated viscosity at 300 K and at 1000 K is within 0.5 percent of the published values for air. |
| ADV-04 | The application shall calculate wall heat flux and the Stanton number on each wall patch. The application shall show them in the viewport. | P0 | For a flat plate at Mach 6, the heat flux is within 15 percent of the Eckert reference temperature method. |
| ADV-05 | The application shall let the user set an isothermal wall, an adiabatic wall, or a radiative-equilibrium wall. | P1 | Each wall type writes the correct boundary condition. The radiative-equilibrium wall reaches a steady temperature that agrees with a hand calculation within 2 percent. |
| ADV-06 | The application shall detect shock position and shock strength. The application shall show the shock as a surface in the viewport. | P1 | For a wedge at Mach 3, the detected shock angle is within 1 degree of the oblique shock theory value. |
| ADV-07 | The application shall give a shock-fitting aid that aligns mesh refinement to the detected shock. | P2 | After the aid is used, the cell count in the shock region falls by at least 30 percent for the same shock thickness. |
| ADV-08 | The application shall warn the user about the carbuncle effect and shall suggest a flux scheme that reduces it. | P1 | A blunt-body case with a known carbuncle triggers the warning. The suggested scheme removes the carbuncle in the test case. |
| ADV-09 | The application shall support inlet and outlet conditions for supersonic and subsonic boundaries, including non-reflecting outlets. | P0 | A pressure pulse leaves the domain with a reflected amplitude of less than 5 percent. |
| ADV-10 | The application shall give a supersonic inlet analysis tool. The tool shall report total pressure recovery, distortion, and the mass flow ratio at a user-set plane. | P1 | For a reference ramp inlet, the pressure recovery is within 2 percent of the published value. |
| ADV-11 | The application shall give a nozzle and plume setup template with the nozzle pressure ratio and the ambient conditions as inputs. | P1 | A reference nozzle case at a stated pressure ratio gives a thrust within 3 percent of the isentropic calculation. |

### 13.2 Subsonic, Transonic, and Low-Speed Flow

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| ADV-12 | The application shall give a transonic setup with a density-based or a pressure-based solver choice. The application shall explain the choice in the help text. | P0 | Both choices run a reference transonic airfoil case. The shock position agrees within 2 percent chord. |
| ADV-13 | The application shall give low-Mach preconditioning guidance. The application shall warn when a compressible solver runs at a Mach number below 0.3. | P1 | A case at Mach 0.1 with a compressible solver shows the warning and offers an incompressible solver. |
| ADV-14 | The application shall support transition modelling. The user shall be able to select a transition model and enter the freestream turbulence level. | P1 | A flat plate case with the selected model moves the transition point to within 15 percent of the empirical correlation. |
| ADV-15 | The application shall support separated flow and high angle of attack with a time-accurate option. The application shall warn that a steady solver may not converge. | P1 | A stalled airfoil case shows the warning. The transient option gives a lift history with a mean value. |
| ADV-16 | The application shall support ground effect and moving ground. | P2 | A case with a moving ground wall gives zero relative velocity between the ground and the freestream in the test check. |
| ADV-17 | The application shall support atmospheric boundary layer inflow profiles for external flow. | P1 | The inlet velocity profile follows the log law within 1 percent at 10 heights. |

### 13.3 Rotors, Propellers, Wind Turbines, and Fans

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| ADV-18 | The application shall give a rotor performance output. The output shall show thrust, torque, power, power coefficient, thrust coefficient, and figure of merit. | P0 | For a reference propeller, the thrust and torque are within the published tolerance. |
| ADV-19 | The application shall give an actuator disk and an actuator line model as a lower-cost option for rotors. | P1 | An actuator disk case gives a thrust that equals the set value within 2 percent. |
| ADV-20 | The application shall support a wind turbine wake study. The user shall set the wind speed, the turbulence intensity, and the yaw angle. | P1 | The wake velocity deficit at 5 rotor diameters is within 15 percent of the published reference. |
| ADV-21 | The application shall support multiple rotors in one case, with different speeds and directions. | P1 | Two rotors at two speeds run for one revolution. Each rotor reports its own thrust. |
| ADV-22 | The application shall support a collective pitch or blade pitch parameter in the parametric model. | P1 | A change of pitch angle by 2 degrees rotates each blade by 2 degrees about its pitch axis. |
| ADV-23 | The application shall give a rotor sweep over tip speed ratio or advance ratio. | P1 | A sweep of 8 values makes 8 cases. The power coefficient curve is plotted. |
| ADV-24 | The application shall give a fan or pump curve output. The output shall show total pressure rise against flow rate. | P1 | For a reference fan, the curve matches the published data within 5 percent. |

### 13.4 Moving Bodies and Coupled Physics

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| ADV-25 | The application shall support rigid body motion with six degrees of freedom. The application shall support prescribed motion and free motion from the forces. | P1 | A sphere that falls in still air reaches a terminal velocity within 3 percent of the drag balance. |
| ADV-26 | The application shall support store separation or body release with overset or dynamic mesh. | P2 | A reference store separation case runs and the store path agrees with the published path within 10 percent. |
| ADV-27 | The application shall support a one-way coupling to a structure. The application shall export surface pressure loads in a format that a structural tool can read. | P1 | The exported load integrates to the same force as the CFD output within 0.5 percent. |
| ADV-28 | The application shall support a two-way fluid-structure interaction through an open-source coupling tool such as preCICE. | P2 | A flexible flap test case runs and the tip displacement agrees with the reference within 5 percent. |
| ADV-29 | The application shall support conjugate heat transfer with a solid region. | P1 | A heated plate case gives a surface temperature within 3 percent of the analytic result. |
| ADV-30 | The application shall support porous media and screens. | P1 | A porous zone gives a pressure drop within 5 percent of the Darcy-Forchheimer value. |

### 13.5 Acoustics, Icing, Combustion, and Particles

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| ADV-31 | The application shall support far-field noise prediction from surface data with an open-source acoustic analogy tool. | P2 | A pulsating sphere test gives a far-field pressure within 5 percent of the analytic result. |
| ADV-32 | The application shall support droplet tracking and ice accretion preparation. The user shall set the droplet size, the liquid water content, and the temperature. | P1 | A cylinder collection efficiency is within 10 percent of the published data. |
| ADV-33 | The application shall support Lagrangian particle tracking for dust, sprays, and sand. | P1 | A particle in a uniform flow reaches the flow velocity with the correct relaxation time within 5 percent. |
| ADV-34 | The application shall support combustion and reacting flow setups with a chemistry file import. | P2 | A reference flame case runs to the end and the flame speed is within 10 percent of the published value. |
| ADV-35 | The application shall support species transport and passive scalars. | P1 | A scalar released in a pipe has a mass balance error of less than 0.1 percent. |

### 13.6 Internal Flow and Pipes

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| ADV-36 | The application shall give a pipe flow template. The user shall enter diameter, length, flow rate or pressure drop, and fluid. | P0 | A template for water at a stated Reynolds number gives the friction factor within 3 percent of the Moody chart value. |
| ADV-37 | The application shall calculate pressure drop, loss coefficients, and the mass flow balance across inlets and outlets. | P0 | The mass flow balance error is less than 0.1 percent. The pressure drop for a 90 degree bend is within 10 percent of the handbook value. |
| ADV-38 | The application shall support non-Newtonian fluids, a fluid property library, and user-defined fluids. | P1 | A power-law fluid in a pipe gives a velocity profile within 2 percent of the analytic result. |
| ADV-39 | The application shall support a fully developed inlet profile as a mapped or a periodic condition. | P1 | The profile at the pipe exit differs from the inlet profile by less than 1 percent. |
| ADV-40 | The application shall support cavitation and two-phase pipe flow when the user selects it. | P2 | A reference venturi case shows a vapour region where the pressure is below the vapour pressure. |

## 14. Numerical Quality, Uncertainty, and Validation Tools (NUM)

A CFD result without an error estimate is only a picture. This section gives the user the tools to judge how much to trust a result. The tools shall use open-source methods.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| NUM-01 | The application shall show a convergence report at the end of each run. The report shall give the final residuals, the change of the force coefficients over the last 10 percent of iterations, and a pass or fail verdict. | P0 | A converged run shows pass. A run that still drifts by more than the user tolerance shows fail. |
| NUM-02 | The application shall estimate the iterative error of each coefficient from the oscillation and drift in the last iterations. | P1 | For a synthetic signal with a known drift, the estimated error is within 20 percent of the true error. |
| NUM-03 | The application shall check the mass, momentum, and energy balance across the domain boundaries. The report shall show the imbalance as a percentage. | P0 | For a closed-form duct case, the mass imbalance is less than 0.1 percent. The report equals an independent calculation. |
| NUM-04 | The application shall check the wall treatment. The application shall compare the y-plus on each wall with the range that the selected wall model needs. The application shall show the percentage of wall faces out of range. | P0 | A mesh with a known out-of-range region shows the correct percentage within 1 percent. |
| NUM-05 | The application shall check the time step of transient runs. The application shall report the maximum and mean Courant number, and the time step against the smallest physical time scale. | P0 | The reported Courant number equals the value in the solver log. A case with a time step that is too large shows a warning. |
| NUM-06 | The application shall give a time-step convergence study that is like the mesh convergence study in Section 7.6. | P1 | Three time steps with a ratio of 2 give an observed order of convergence within 10 percent of the scheme order. |
| NUM-07 | The application shall check that a transient run has passed its start-up transient before averaging starts. The application shall suggest a start time for averaging. | P1 | For a synthetic signal with a known transient of 2 seconds, the suggested start time is between 2 and 3 seconds. |
| NUM-08 | The application shall give a discretization scheme comparison. The user shall run the same case with first-order, second-order, and limited schemes. The application shall show the effect on the results. | P1 | A study of 3 schemes makes 3 cases and plots the coefficients of each. |
| NUM-09 | The application shall report a numerical uncertainty for each coefficient from the mesh, the iteration, and the time step. The report shall show how the application combined the parts. | P1 | For a reference case with known errors, the combined uncertainty equals a hand calculation within 1 percent. |
| NUM-10 | The application shall give a sensitivity study of a result to the inputs, such as the turbulence model, the inlet turbulence level, and the wall model. | P1 | A study of 3 turbulence models makes 3 cases. The spread of the results is shown as a table and a plot. |
| NUM-11 | The application shall give a simple uncertainty propagation method. The method shall use a Latin hypercube or a similar sampling over parameters that the user sets. | P2 | For a linear test function, the estimated output mean and variance are within 2 percent of the analytic values. |
| NUM-12 | The application shall import wind tunnel data, flight test data, or other measured data. The application shall show the CFD result and the measured data in one plot with the difference. | P0 | A CSV file of 100 measured points loads. The plot shows both data sets. The difference table equals a hand calculation. |
| NUM-13 | The application shall give a validation library of reference cases with published data. The user shall be able to run a case and compare the result with the published data in one step. | P1 | Each case in the library runs and shows a comparison with the published data. |
| NUM-14 | The application shall show the physics and mesh limits of each solver and each model in the help text. The help text shall say where a model is known to be weak. | P1 | Each turbulence model and each solver has a help entry with a limits section. |
| NUM-15 | The application shall keep a simulation credibility record for each run. The record shall show the mesh checks, the convergence report, the uncertainty, and any validation comparison. | P1 | The record for a run lists all four items. A missing item is marked as not done. |
| NUM-16 | The application shall calculate integrated quantities with the method that the user selects. The user shall be able to compare pressure force, viscous force, and the total with a momentum balance. | P2 | For a flat plate, the momentum-balance drag is within 3 percent of the surface-integrated drag. |
| NUM-17 | The application shall give a check for non-physical results. The check shall find negative temperature, negative density, and a Mach number above a limit. | P0 | A field with an injected negative value is found and its cells are shown in the viewport. |
| NUM-18 | The application shall give a symmetry and periodicity check. The check shall find a case where a symmetric setup gives an asymmetric result. | P2 | A symmetric cylinder case at low Reynolds number gives a left-right force ratio within 0.5 percent of 1. |
| NUM-19 | Each validation library case shall name its published data source, its tolerance, and the basis of that tolerance. The data shall come from open sources. | P0 | A script checks the library. It finds no case with a missing source, tolerance, or basis. |
| NUM-20 | Before a phase starts, every reference case that the phase uses shall have a written definition. The definition shall name an open data source, the citation, the quantity compared, the tolerance with its unit, and the basis of the tolerance. This includes the propeller, ramp inlet, nozzle, store separation, and flexible flap cases of Section 13. | P0 | A script reads the definition of each reference case of the phase on the day before the phase starts. All 5 fields are filled for 100 percent of the cases. |

## 15. Data, Integration, and Open-Source Toolchain (INT)

The application shall use open-source tools and shall fit into the workflow that an analyst already has. The application shall not lock the user in. The user shall always be able to leave with all data in open formats.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| INT-01 | The application shall use only open-source tools for the core workflow. The core tools are OpenFOAM, OpenCASCADE, Gmsh, VTK, and ParaView-compatible output. | P0 | A bill of materials lists each tool with its licence. No closed-source tool is needed to complete the pitzDaily workflow. |
| INT-02 | The application shall give a scripting interface. The interface shall let the user automate import, meshing, setup, run, and post-processing. | P0 | A script makes a project, meshes, runs, and exports results with no GUI input. The results equal a GUI run of the same case. |
| INT-03 | The application shall give a command-line mode with no GUI for batch runs and servers. | P0 | A command-line run on a machine with no display completes the pitzDaily case. |
| INT-04 | The application shall record each GUI action as a script. The user shall be able to replay the script. | P1 | A recorded session of 50 actions replays and gives the same final case files. |
| INT-05 | The application shall give a plugin interface. A plugin shall be able to add a solver template, a mesh recipe, a post-processing tool, or a report. | P1 | A sample plugin adds a new solver template. The template shows in the wizard and makes a valid case. |
| INT-06 | The application shall export and import case setups in an open text format. The format shall be easy to compare with a text tool. | P0 | Two case setups that differ in one value give a text difference of one line. |
| INT-07 | The application shall import CAD directly from common open formats and shall link to the CAD file. When the CAD file changes, the application shall offer to update the geometry. | P1 | A change of one dimension in the CAD file updates the geometry. The history shows the change. |
| INT-08 | The application shall import a parametric CAD model through an open-source CAD kernel. The user shall be able to drive the named dimensions of the model as parameters. | P1 | A change of a named dimension by 10 percent changes the measured size of the geometry by 10 percent. |
| INT-09 | The application shall import and export meshes in common formats: OpenFOAM, Gmsh, CGNS, VTK, and Fluent mesh. | P1 | A mesh makes a round trip through each format. The cell count and the patch names stay the same. |
| INT-10 | The application shall export results to CGNS and to VTK for other tools. | P1 | The files open in ParaView with the same cell count. |
| INT-11 | The application shall give an interface to other open-source solvers, such as SU2 for compressible flow. The application shall tell the user which solver is used. | P2 | A reference compressible case runs in SU2 from the same project. The force coefficients are within 5 percent of the OpenFOAM result. |
| INT-12 | The application shall give an interface to open-source optimization and design-of-experiments tools. The interface shall pass parameters and receive results. | P2 | An optimizer runs 20 evaluations on a reference case and finds the known minimum within the set tolerance. |
| INT-13 | The application shall give a database output of the force and moment results of a study. The format shall be open. The user shall be able to merge studies. | P1 | Two studies merge into one table with no duplicate rows. |
| INT-14 | The application shall build reduced-order models and surrogate tables from study results. The application shall show the model error. | P2 | A table of lift against alpha and flap angle interpolates a held-out case within 2 percent. |
| INT-15 | The application shall support HPC clusters. The application shall give job templates for Slurm and PBS. The application shall copy cases to the cluster and bring results back. | P1 | A case runs on a test cluster. The copy back gives files equal to the cluster files. |
| INT-16 | The application shall support cloud and container execution. The application shall give a container image of the OpenFOAM environment. | P2 | A case runs inside the container image with the same results as the WSL2 run. |
| INT-17 | The application shall support in-situ extraction. The solver shall write only the data that the user chooses, so that large cases do not fill the disk. | P1 | A case with in-situ slices uses at least 80 percent less disk than full-field writing. |
| INT-18 | The application shall store large field data in a compressed format and shall delete unneeded data only with user consent. | P1 | The compressed case uses less disk than the plain case. Nothing is deleted without a prompt. |
| INT-19 | The application shall use only libraries with licences that allow the planned use. The application shall show all licences in the About window. | P0 | The About window lists every library and licence. A reviewer approves the list. |
| INT-20 | The application shall show the OpenFOAM licence and a notice that the application is not endorsed by the OpenFOAM Foundation or by OpenCFD. | P0 | The notice is in the About window and in the installer. |
| INT-21 | The application shall support multiple OpenFOAM installations. The user shall select the installation for each project. | P1 | Two installations are found. The project uses the one that the user selects. |
| INT-22 | The application shall give an offline mode. All core functions shall work with no internet connection. | P0 | With the network off, the pitzDaily workflow completes. |
| INT-23 | The application shall protect the data of the user. The application shall not send project data out of the machine without consent. This is important for defense and export-controlled work. | P0 | A network monitor shows no outgoing project data during a full workflow. |
| INT-24 | The application shall give an access log and an option to lock the application to an approved network or to no network. | P2 | In locked mode, the application does not open any network connection. |

## 16. Performance, Verification, and Release (VER)

These requirements prove that the application as a whole is correct, fast, and safe to release. The application shall pass all P0 requirements before release 1.0.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| VER-01 | The application shall give the same results as a manual OpenFOAM run of the same case. | P0 | For 10 tutorial cases, the final residuals and force coefficients of the application run equal those of the manual run within solver tolerance. |
| VER-02 | The project shall have an automated regression suite. The suite shall run on each code change. | P0 | The suite has at least 1 test for each P0 requirement. The suite runs in less than 60 minutes on the build server. |
| VER-03 | The project shall have a validation case set with known published results. The set shall include a flat plate, a cylinder in cross flow, an airfoil, a backward-facing step, and a supersonic wedge. | P0 | Each case result is within the published tolerance of the reference data. |
| VER-04 | The application shall not lose data in a crash test. The test shall kill the application at 1,000 random times during editing, meshing, and solving. | P0 | In all 1,000 trials, the recovered project opens and loses no more than the limits in REL-01 and REL-12. |
| VER-05 | The application shall run for 72 hours with a solver running and the monitoring views open. | P0 | Memory use grows by less than 5 percent. The application has no crash and no freeze. |
| VER-06 | The application shall pass a performance test on the reference hardware. | P0 | The results meet ARC-03, ARC-09, BAS-08, MON-09, and GEO-16. |
| VER-07 | The application shall work on a clean Windows 10 machine and a clean Windows 11 machine. | P0 | The installer completes. The first-run check in BAS-16 completes. The tutorial case runs on both machines. |
| VER-08 | The application shall have an installer and an uninstaller. The uninstaller shall not delete user projects. | P0 | After uninstall, all test projects remain on the disk. No application files remain except the user data. |
| VER-09 | The application shall check each setting with a range test. The test shall use values at the limits and outside the limits. | P1 | All out-of-range values are rejected. All limit values are accepted. |
| VER-10 | The application shall have a usability test with at least 5 users who are new to the application. | P1 | At least 4 of 5 users complete a mesh and a run without help from a person. |
| VER-11 | Each requirement in this document shall have a unique ID, a priority, and a test. | P0 | A script checks the document. It finds no duplicate ID, no missing priority, and no missing pass criterion. |
| VER-12 | The project shall keep a traceability table from each requirement to its test and its code module. | P1 | The table has no requirement without a test. |
| VER-13 | The application shall have written release notes and a known-issues list for each release. | P1 | Each release has both documents before it is published. |
| VER-14 | The application shall write a crash report with the log and the state, only after the user agrees to send it. | P2 | A forced crash shows the consent prompt. No data leaves the machine without consent. |
| VER-15 | The licence of each third-party library shall be recorded. The application shall use only libraries with a licence that permits the planned use. | P0 | A licence scan lists all libraries. A reviewer approves each licence. |
| VER-16 | The installer and the executable shall have a digital signature from a trusted certificate. The application shall not cause a Windows SmartScreen block on a clean machine. | P0 | The Windows signature check shows a valid signature on the installer and on each executable. The installer runs on a clean machine with no block. |
| VER-17 | The application shall check for updates only when the user agrees. The application shall verify the signature of an update before it installs the update. The application shall keep the previous version so that the user can go back. | P1 | An update with a bad signature is rejected and not installed. After an update, the rollback command restores the previous version and its projects open. |
| VER-18 | An update shall not change the project file format without a migration step. The application shall make a backup of a project before it migrates the project. | P0 | A project from each earlier released version opens in the new version. A backup file exists before each migration. |
| VER-19 | The project shall build the same executable from the same source. The build shall be reproducible. | P1 | Two builds from the same source on two machines give executables with the same checksum. |
| VER-20 | The release process shall not release a solver type or an application unless its example cases pass on the validation run. | P1 | The release check lists each solver type and each application with its example results. All examples pass, and 0 solver types or applications have fewer than 2 passing examples. |
| VER-21 | The project shall publish each release from a tagged source version with a script. A release shall have an installer, an update package, and a signed manifest. The manifest shall list the version, the release notes, and the SHA-256 hash of each file. | P1 | The release script builds all 3 items from one tag with 0 manual steps. The hash in the manifest equals the hash of the file for 100 percent of the files. |
| VER-22 | The user shall choose the update source in the settings: none, a local folder or network share, or a URL. The default shall be none. A newer signed update package at the chosen source shall be offered to the user. A check shall send no project data and no personal data. | P1 | With the source set to none, a 24-hour network trace shows 0 requests. With a local folder that holds a newer signed package, the update is offered and the trace shows 0 requests. With a URL, each check makes 1 request and sends 0 bytes of project data. |
| VER-23 | The application shall show the release notes before it installs an update. The application shall warn the user when a solver run is active, and shall not stop the run. The application shall install the update only after the user confirms. | P1 | In 10 of 10 trials, the release notes show before the install and no install starts without a confirmation. With a run active, the warning shows in 10 of 10 trials and the run continues to its end. |
| VER-24 | The release manifest shall carry a channel, stable or preview. The user shall choose the channel in the settings. The default shall be stable. | P2 | With the stable channel chosen, a feed with 5 preview releases and 5 stable releases offers 0 preview releases. |

## 17. Military Standards Alignment (MIL)

ORION is a ground-based design and analysis tool. It is not airborne software and it does not certify anything by itself. A defense program that uses an ORION result in an airworthiness case, a flight-loads analysis, or a model and simulation accreditation still needs evidence that the result is credible and that the tool is under control. The requirements in this section make ORION produce that evidence in the form that the cited military standards and handbooks ask for. They extend the numerical-trust tools of Section 14 and do not replace them. The source of each requirement, and the reason it was added, is in the table that follows the requirements. ORION stays a standalone application, and none of these requirements needs a link to another tool.

| ID | Requirement | Pri | Pass criterion |
| --- | --- | --- | --- |
| MIL-01 | The application shall export a verification and validation report for a run or a study. The report shall follow the V&V Report template of MIL-STD-3022. The report shall contain each item that DoDI 5000.61 Section 3.1 lists: the date and author of each activity, the application and model versions, the intended use, the acceptability criteria, the activities done, the data sources with their dates, the results, and the limitations, risks, and assumptions. | P1 | For the pitzDaily mesh study, the exported report has a filled section for each of the items. An item with no data is marked as not provided, and 0 items are silently left out. |
| MIL-02 | The user shall record the intended use of a study and its acceptability criteria. A criterion is a quantity, a tolerance, and a unit, for example drag coefficient within 2 percent of a reference. The credibility record (NUM-15) shall show pass or fail for each criterion. | P1 | A study with 3 criteria, of which 1 is set to fail, shows 2 pass and 1 fail. The record names the failed criterion and its measured value. |
| MIL-03 | Each exported report, plot image, data table, and credibility record shall carry the identity of the configuration that made it: the ORION version and build identifier, the OpenFOAM distribution and version, the WSL2 distribution, and a SHA-256 hash of the case input files. | P1 | For one exported report, one plot image, and one data table, all 4 identity fields are present. A one-character change in a case input file changes the hash. |
| MIL-04 | Each imported measured or reference data set (NUM-12) shall carry its pedigree: the source, the citation, the date, the measurement uncertainty, the test conditions, and the distribution statement. A data set with missing pedigree shall be marked as such in every plot and report that uses it. | P1 | A CSV file with full pedigree shows no mark. The same file with the uncertainty removed shows the missing-pedigree mark in the comparison plot and in the report. |
| MIL-05 | The application shall keep a register of the assumptions and limitations of each run. The application shall fill the register from the setup: for example steady or transient, incompressible or compressible, the turbulence model, the wall treatment, and the symmetry planes. The user shall be able to add entries. The register shall appear in the V&V report and in the credibility record. | P1 | A steady incompressible RANS run with a symmetry plane lists at least those 3 assumptions with no user input. An entry that the user adds appears in both outputs. |
| MIL-06 | The application shall export an evidence package for a run or a study. The package shall hold the geometry, the mesh inputs, the case files, the change history, the solver logs, the credibility record, and a manifest with the SHA-256 hash of each file. The application shall import the package and run it again. | P1 | The pitzDaily evidence package, imported on a second machine and run again, gives force coefficients within solver tolerance of the original run. Every hash in the manifest equals the hash of its file. |
| MIL-07 | The user shall set a handling marking for a project: a DoD distribution statement from A to F, an export-control notice, and a controlled-unclassified-information banner, each optional. The application shall show the marking in the main window and shall put it on every exported report, plot image, and data file. | P1 | With Distribution Statement D and an export-control notice set, 100 percent of the exported files of a test project carry both markings. With no marking set, no marking text appears. |
| MIL-08 | The application shall compute static stability and control derivatives from a study over angle of attack, sideslip, or control deflection. The derivatives shall include at least CL-alpha, Cm-alpha, Cn-beta, Cl-beta, and CY-beta, in the stability axes and in the body axes. The application shall state the sign convention and the reference values used. | P1 | For a synthetic study with known linear coefficients, each derivative equals the known value within 1 percent. The output names the axis system and the moment reference point. |
| MIL-09 | The application shall report forces and moments in the body, stability, and wind axis systems. The user shall choose the axis system. The output shall state the axis system, the reference area, the reference lengths, and the moment reference point. | P1 | A known force vector at alpha 10 degrees and beta 5 degrees transforms between the 3 axis systems to within 1e-9 of a hand calculation. |
| MIL-10 | The flow-condition calculator (PHY-15) shall name the atmosphere model it uses. The user shall also be able to choose the hot, cold, tropical, and polar non-standard atmospheres of MIL-HDBK-310. | P2 | The calculator shows the model name. For the hot atmosphere at 5,000 m, the temperature equals the MIL-HDBK-310 table value within 0.5 K. |
| MIL-11 | The surface-load export (ADV-27) shall also give the sectional loads along a span or a body axis, in the body axes, with a load-case label and the flight condition of the case. The sum of the sectional loads shall equal the integrated surface load. | P1 | For a reference wing, the sum of 20 spanwise sections equals the total lift within 0.5 percent. Each exported file carries its load-case label and flight condition. |
| MIL-12 | The study database export (INT-13) shall give each coefficient with its numerical uncertainty (NUM-09) and its validation comparison error (NUM-12) where they exist. A coefficient with no uncertainty estimate shall be marked as unquantified, not left blank. | P1 | An exported study table has an uncertainty column for each coefficient. A row with no estimate reads unquantified. |
| MIL-13 | The project shall keep a hazard log for the result-integrity hazards of the application, following the hazard analysis of MIL-STD-882E. A result-integrity hazard is a way that the application can give a wrong result that looks credible, for example a unit error, a wrong reference value, a stale result shown after a change, or a silent solver failure. Each hazard shall have a severity, a likelihood, a software criticality index, and at least one mitigating requirement with a test. | P1 | A review of the hazard log finds 0 hazards without a severity, a likelihood, a criticality index, or a mitigating requirement. Each mitigating requirement exists in this specification and has a test in the traceability table. |
| MIL-14 | Each release shall have a software version description. The description shall list the version, the build identifier, the content of the release, the changes from the previous release, the known problems, the build environment, and the SHA-256 hash of each delivered file. | P1 | The release package of each release holds the description. Each listed hash equals the hash of the delivered file. |
| MIL-15 | The application shall install and run under a standard Windows user account with no administrator rights after installation. The application shall write only to the user profile, the project folders, and its own installation folder. | P2 | On a clean machine, a standard user runs the pitzDaily workflow with no elevation prompt. A file-system monitor records 0 writes outside the allowed folders. |

### 17.1 Sources and Reasons for the MIL Requirements

Each requirement below was added on 13 December 2026 to align ORION with the cited military source. The revision is the one current on that date. The column Why added states the reason. MIL-HDBK-516D was published on 29 May 2026 and renumbers the criteria of revision C. The clause numbers below are from MIL-HDBK-516C, because the text of revision D could not be read when this section was written. Check the revision D numbers before an airworthiness program cites them.

| ID | Source | Why added |
| --- | --- | --- |
| MIL-01 | MIL-STD-3022 with Change 1 (5 April 2012), V&V Report template (DID DI-MSSM-81752); DoDI 5000.61 (17 September 2024), Section 3.1 | DoDI 5000.61 sets the minimum content of VV&A documentation for a model or simulation used by DoD, and points to the MIL-STD-3022 templates. ORION results go into DoD programs only if this report can be made without manual assembly. |
| MIL-02 | DoDI 5000.61 (2024), Section 3.1, intended use and accreditation criteria; MIL-STD-3022, Accreditation Plan template (DI-MSSM-81750) | Accreditation is always for a stated intended use against stated criteria. The credibility record of NUM-15 has neither, so an accreditor cannot judge an ORION result against its use. |
| MIL-03 | DoDI 5000.61 (2024), Section 3.1, version of the model and its data; MIL-HDBK-61B (2020), configuration identification and status accounting; MIL-HDBK-516C, 4.6 and 4.7 (configuration identification and status accounting) | An output that cannot be tied to the exact tool and input configuration cannot be used as evidence. Today a plot image or a CSV file leaves ORION with no identity. |
| MIL-04 | DoDI 5000.61 (2024), Section 3.1, data sources with date stamps and metadata, and Section 2.7, data quality information | Validation is only as good as the reference data. The DoD instruction requires the pedigree of the data to be recorded, and NUM-12 imports data with no pedigree. |
| MIL-05 | DoDI 5000.61 (2024), Section 3.1, summary of limitations, risks, and assumptions; MIL-STD-3022, V&V Report template | The instruction requires the assumptions and limitations to be stated. ORION already knows most of them from the setup, so it can fill them in without user effort. |
| MIL-06 | DoDI 5000.61 (2024), Section 1.2, VV&A results documented, accessible, and retained; MIL-HDBK-516C, 4.2.1 (tools, methods, and databases validated) | A reviewer or a second analyst shall be able to repeat a result. A self-contained package with hashes is the practical form of that evidence. |
| MIL-07 | DoDI 5230.24, distribution statements on DoD technical information; DoDI 5200.48 (2020), controlled unclassified information; ITAR (22 CFR 120 to 130) and EAR (15 CFR 730 to 774) export-control notices | Aerodynamic data for a defense program is often distribution-limited or export-controlled. INT-23 keeps the data on the machine, but nothing marks the exported files, so a marked input can leave as an unmarked report. |
| MIL-08 | MIL-STD-1797A and MIL-HDBK-1797B, flying-qualities criteria expressed with stability-axis derivatives; MIL-HDBK-516C, 6.1 (stability and control) | Flying-qualities and stability-and-control analyses use these derivatives as their input. A CFD design tool for aerospace shall give them directly from a sweep study. |
| MIL-09 | MIL-HDBK-1797B axis conventions; ANSI/AIAA R-004-1992, atmospheric and space flight vehicle coordinate systems | Aerodynamic databases are exchanged in body, stability, and wind axes. A coefficient with no stated axis system is a known cause of sign and transformation errors. |
| MIL-10 | MIL-HDBK-310 (1997), global climatic data for developing military products | Military performance and loads cases are run at hot, cold, tropical, and polar days, not only at the standard atmosphere that PHY-15 gives. |
| MIL-11 | MIL-HDBK-516C, 5.1 (loads); MIL-STD-1530D (2016), aircraft structural integrity program, loads analysis tasks | Structural loads analysis needs the aerodynamic load distribution by section and by load case, not only the total surface load of ADV-27. |
| MIL-12 | MIL-HDBK-516C, 4.2.1 (databases validated) and 6.3 (aerodynamics and performance data); DoDI 5000.61 (2024), Section 3.1, V&V results | A design database entry without its uncertainty cannot be used to set margins. NUM-09 makes the estimate but INT-13 does not carry it. |
| MIL-13 | MIL-STD-882E with Change 1 (2023), Section 4.4 (software contribution to system risk) and Task 202 (preliminary hazard analysis); MIL-HDBK-516C, Section 14 (system safety) | A wrong result that looks credible is the main way that an analysis tool contributes to system risk. The standard asks for these hazards to be identified, assessed, and mitigated, with traceable verification. |
| MIL-14 | MIL-STD-498 Software Version Description (DID DI-IPSC-81442), which ISO/IEC/IEEE 12207:2017 replaced but which defense programs still call up | A program that accepts ORION into its tool set needs a formal description of the delivered version. VER-13 and VER-21 give release notes and hashes but not this record. |
| MIL-15 | DISA Application Security and Development STIG, least privilege and file-system access | Defense workstations do not give users administrator rights. An analysis tool that needs elevation to run cannot be deployed on them. |

### 17.2 Assumptions Made for the MIL Requirements

1. ORION is treated as a ground-based engineering tool whose results support a certification or accreditation decision. It is not treated as airborne software, so MIL-HDBK-516 Section 15 (computer systems and software) and airborne software assurance do not apply to it.
2. All new requirements are P1 or P2. None is P0, so the MVP scope and the release 1.0 gate do not change.
3. The new requirements build on existing ones (NUM-09, NUM-12, NUM-15, PHY-15, ADV-27, INT-13, INT-23, VER-13, VER-21). Where a requirement extends another, the pass criterion tests only the new part.
4. The DoD documents that are distribution-limited were not read. Only the public documents and their public summaries were used.

## 18. Development Roadmap

The roadmap puts the requirements in a build order. The table below shows the first grouping. The Implementation Plan is the authoritative build order: it has 11 phases (0 to 7, 8a, 8b, and 9), and the Traceability Table gives the phase of each requirement. If the two differ, use the plan. Each phase has a gate. The gate is a test that shall pass before the next phase starts.

| Phase | Content | Main requirement groups | Gate |
| --- | --- | --- | --- |
| 0 and 1. Toolchain and foundation | Toolchain proof, native shell, viewport, project files, autosave, undo, WSL link, themes, layout, icons, button labels | ARC, BAS, REL-01 to REL-06, PRJ-01 | A user creates, saves, and recovers a project after a forced kill. Cold start is under 2 seconds. |
| 2. First run | STL import, patch naming, domain, blockMesh and snappyHexMesh, checkMesh gate, one steady incompressible case, live residuals | GEO P0, MSH-01 to MSH-14, MSH-31 to MSH-36, PHY-01, PHY-05, PHY-07, RUN-01 to RUN-09, MON-01 to MON-03 | The motorBike-style case runs from import to results with no manual file edit. |
| 3. Reliability | Solver survives GUI crash, resume from time directory, change history and rollback, run queue | REL-11 to REL-17, PHY-35 to PHY-42, RUN-10 to RUN-13 | A killed and resumed run matches an uninterrupted run within 0.1 percent. A rollback test passes. |
| 4. Solver families | Session wizard, Help Me Choose, LES, DES, transient, compressible, hypersonic, solver-aware mesh guidance | PHY-01 to PHY-13, MSH-19 to MSH-25 | Each solver family runs its reference tutorial from an application-made case. |
| 5. Advanced meshing | Refinement zones, per-zone fidelity, boundary layers, 2D and wedge, polyhedral, rotary zones, adaptive refinement | MSH-04 to MSH-18, MSH-26 to MSH-30 | The validation cases pass. A rotor case runs with MRF and with AMI. |
| 6. Studies | Parametric model, study matrix, mesh reuse, warm start, convergence study menu | PHY-24 to PHY-34, MSH-37 to MSH-44, PST-15 | A 24-case study runs unattended. The GCI test matches the published example. |
| 7. Numerical trust and visualization | Live cut planes, volume views, colour maps, full post-processing, reports, convergence report, balance checks, y-plus and Courant checks, uncertainty, credibility record, themes and command palette | MON-04 to MON-23, PST, NUM | The monitoring view meets MON-09. Post-processing matches the ParaView check. Every run gives a credibility record. The validation library cases run and compare with published data. |
| 8a. Internal flow, subsonic, rotors, and integration | Pipe flow templates, subsonic and transonic options, rotor and wind turbine outputs, scripting interface, command-line mode, plugins, open formats, HPC job templates, offline mode, licence notices | ADV (pipe, subsonic, rotor groups), INT | All P0 and P1 requirements in Phase 8a pass on the nightly validation run. A script runs the full workflow with no GUI and with the network off. |
| 8b. Hypersonic, moving bodies, coupling, and specialist physics | Hypersonic heat flux and real gas, transition options, moving bodies, coupled physics, specialist physics | ADV (hypersonic, moving body, coupling, specialist groups) | All P0 and P1 requirements in Phase 8b pass on the weekly validation run. Each failing P2 requirement has a record in the known-issues list. |
| 9. Release hardening | Help wiki, example cases, installer, soak test, validation set, usability test, signed build | UIX-19 to UIX-22, VER | All P0 requirements pass. VER-04, VER-05 and VER-20 pass. The usability test passes. The licence list is approved. The signature check passes on a clean machine. |

## 19. Appendix: Definitions and Catalogues

This appendix defines the lists that other requirements point to. If a requirement and this appendix disagree, correct this appendix first, then the requirement. The product owner confirmed the solver and application catalogue in A.1 on 12 November 2026.

### A.1 Catalogue of solver types and applications (UIX-21, VER-20)

| Entry | Kind | Source in this specification | Minimum examples |
| --- | --- | --- | --- |
| icoFoam | Solver type | PHY-10 | 2 |
| simpleFoam | Solver type | PHY-10 | 2 |
| pimpleFoam | Solver type | PHY-10 | 2 |
| rhoPimpleFoam | Solver type | PHY-10 | 2 |
| rhoCentralFoam | Solver type | PHY-10 | 2 |
| buoyantFoam | Solver type | PHY-10 | 2 |
| interFoam | Solver type | PHY-10 | 2 |
| reactingFoam | Solver type | PHY-10 | 2 |
| Hypersonic and high-speed flow | Application | 13.1 | 2 |
| Subsonic, transonic, and low-speed flow | Application | 13.2 | 2 |
| Rotors, propellers, wind turbines, and fans | Application | 13.3 | 2 |
| Moving bodies and coupled physics | Application | 13.4 | 2 |
| Acoustics, icing, combustion, and particles | Application | 13.5 | 2 |
| Internal flow and pipes | Application | 13.6 | 2 |

The catalogue has 14 entries, so the example download holds at least 28 examples. A new solver type or application is added here first.

### A.2 Master list of modules and terms (UIX-19)

The master list has one entry for each functional section of this specification (Sections 2 to 15, which is 14 entries; Section 17 aligns the application with external standards and has no module entry) and one entry for each row of the file glossary.csv in the repository. The file glossary.csv is the only source for the wiki term pages and the hover summaries. Each row has a term, a summary of 40 words or fewer, and a link target.

### A.3 Advanced option list (UIX-21, UIX-37)

The file options.csv lists every option that the application shows. Each row has a flag, advanced or basic. An option is advanced when it is in one of these groups: custom scheme dictionaries, user-written expressions and function objects, per-zone solver overrides, dynamic mesh motion settings, scripting hooks, and manual dictionary edits. A check fails when an option has no flag.

### A.4 Style guide and standard icon symbols (UIX-29, UIX-31)

The application uses one open-source icon set whose licence is on the approved list (INT). The icons use one stroke width of 1.5 pixels on a 24-pixel grid. The 12 standard actions are: open, save, undo, redo, run, stop, settings, search, zoom to fit, delete, import, and export. Each of the 12 uses one symbol in every panel.

### A.5 Rules that join the sections

1. UIX-26 extends BAS-12 (layout restore). UIX-27 extends BAS-05 (shortcuts) and BAS-11 (settings persist). UIX-28 adds to BAS-05. Where both a BAS test and a UIX test apply, the UIX test includes the BAS test and the run happens once.
2. The installer holds an offline copy of the wiki. The installer also offers the example pack as an optional component and puts it on the local disk. The installer reads the pack from a file that ships beside it. The wiki is a set of local HTML files that open without a server. There is no online site and no download step. The application makes 0 network requests (locked mode).
3. Each example has a manifest. The manifest names the application version range and the OpenFOAM line (openfoam.com v2406, openfoam.org 11, or both). An example that runs on only one line shall say so in its title.
4. The wiki, the hover summaries, the icons, and the fonts count against the 300 MB installed-size limit in ARC-02 (see UIX-38).
