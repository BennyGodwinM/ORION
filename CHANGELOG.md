# Changelog

All notable changes to this project are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/).

---

## [Unreleased]

### Added
- Languages (UIX-41): all on-screen text, messages and command-line help are in language files (`crates/ui-text/lang`). A new language is a folder of those files, picked with `ORION_LANG`; `ORION_LANG=longer` shows a test language 40 percent longer than English (see `docs/ui-text.md`).

### Fixed
- Full-app test, third round: a steady run is judged only on the fields its `residualControl` names (the water-pipe example now ends Converged; a field the block leaves out is "not judged", and a block ORION cannot fully read keeps every default target). A multi-region case with empty top-level `ddtSchemes` is judged steady or transient by its regions' schemes, and a residual that only moves inside its earlier noise band is no longer warned about as growing. A solver that reports no residuals (rhoCentralFoam) says so instead of showing an empty plot. Run & Monitor shows the newest Run queue or sweep result when the case was never run here. Run History and Run queue status columns keep their width. A steady run with residual targets says its time left is at most the time to the end time. The archive note for a parallel run with no results says mesh folders were moved. Mesh checks read "1 named, all with faces". The face list names each face's patch and shows more rows. A headless sweep run in a terminal prints each case once. Post-Processing is no longer shown as open when the case has only its start time.
- Full-app test, second round: **Solve** on Case Setup is now **Write case** (it writes the case; Run & Monitor runs it), in the app, the tour, help and the user guide. A new geometry moves the material point out of the body, upstream inside the domain, so the first Mesh no longer fails on the 0 0 0 default. The divergence guard also watches the continuity error, so it stops a blowing-up run before the solver crashes (it stopped the test case at step 8; the solver alone crashed at step 13). A transient run's convergence report reads "not judged (transient run)" and its start-up residual climbs are no longer warned about or called diverging. After a crash the residual plot, warnings and log stay on screen under the error, with Retry. Import OpenFOAM Case asks to save the open project first. Cases run from the run queue go into Run History. The Mesh view draws an imported case's mesh (it was blank) and keeps its zoom (it reset every frame). A parallel transient run rebuilds every written time, not only the last. The PDF report lists the forces, drag, lift and the last force coefficients, with no empty residual rows, and reads the current run's coefficients, not an older run's. A parallel run of a project whose path has a space now starts; the "floating point exception trapping enabled" banner is no longer taken for the cause of a failure.
- Found in a full-app test with real OpenFOAM: a reopened project shows its last run ("Last run: converged at iteration 89") instead of "not started"; Post-Processing opens transient runs and steady runs that used all their iterations (they end Finished, not Converged); the study results table shows every row; the run summary names the solver, not `decomposePar`; `export-polar` records the OpenFOAM version after a headless sweep; a new or opened project no longer shows the previous project's failed run or Case Setup notes; importing a folder `x.case` makes project `x`, not `x.case.case`; the next-step button no longer sends an imported-mesh project to Geometry.
- Case Setup has an **Edit setup** button once the case is written (there was no way back into the setup). Name as patch names the problem with an empty, invalid or duplicate name; New Project puts the cursor in the name field.
- ORION starts about a second sooner: preparing the command-line help no longer takes most of the time before the window opens (ARC-03).
- Opening a large project no longer freezes the window (5 s with 5 million triangles): it is read in the background behind an "Opening project" box (BAS-08).
- The first visit to the Mesh tab with a large surface no longer pauses the window for over a second (BAS-08).
- Only looking at the Mesh tab no longer marks a saved project as having unsaved changes (BAS-02).
- A locked workflow tab says why when hovered; two log messages are plain words; the top-view selection square shows a dot grid instead of solid white for a dense surface.
- The "Set up OpenFOAM" guide no longer takes the keyboard after a project opens: it waits for the first try to mesh or run, and **Help > Set Up OpenFOAM…** opens it at any time (BAS-16).
- The window no longer pauses after an import while the link to the CAD file is written to a busy disk (BAS-08).
- Importing a 10-million-triangle surface no longer freezes the window while the 3D view is prepared (BAS-08).
- ORION starts sooner on Windows: it asks for Direct3D 12 only, and falls back to Vulkan or OpenGL if a computer has none (ARC-03). `WGPU_BACKEND` still chooses.
- Clicking a cell of a very large mesh took about half a second to answer; it now takes under 0.2 s at 10 million cells (UIX-35).
- ORION ended without a message when the 3D view drew a surface of more than about 2.4 million triangles. The graphics device now allows the adapter's largest buffer, and a card too small for a model draws an even sample of it (ARC-04, found by the Windows acceptance run).
- Cluster runs (INT-15): files the job removed on the cluster stayed in the local case after the copy back (they are now set aside as `<case>.removed-by-job-<id>`); an unreachable scheduler read as a finished job and reported success; a missing cluster folder was taken as the case itself; cluster folders under `~/` failed.
- Imported and Case Setup cases now run their own solver: a case naming icoFoam, interFoam, buoyant solvers, scalarTransportFoam and others was run with simpleFoam. The pre-run check no longer refuses valid interFoam, scalarTransportFoam or rhoCentralFoam cases (found by VER-01).
- Autosave no longer waits for a long edit (typing or dragging) to pause, so a crash during one loses no more than the autosave interval (found by VER-04, REL-01).
- The Mesh Workspace's Rotating zones (AMI) and Adaptive refinement sections were never drawn, because the options list had no entry for them. They now show under Show advanced options, and a test fails for any drawn section the list leaves out.
- Hover text on every control the audit reaches: result, History & Trust and tool screens, drop-down options, menu items and dialogs, disabled controls included. The Tolerance (%) field no longer covers its help button.
- BAS-09: numeric fields that showed no unit now show one, among them the study parameter rows, the live run parameters, geometry transform and material point fields, mesh guidance lengths, branch and pipe flow values; a dimensionless number says so with "(-)" or "(count)". A test audits the screens.
- Opening a project saved by a newer ORION (a project format above this build's) read it and ignored the settings it did not know, so the next save dropped them. Such a file is now refused with a banner that names its format and says to open it in the newer ORION; nothing is read or written. Recovery files and kept versions get the same check.
- A new project's file held only its name and unit (no format version, no checksum) until the first save, so a project made by a script, or one left by a crash before that save, read as an older format and was not covered by the damage check. New Project now writes the full project file with the current format version and checksum.
- The code comment, architecture notes, design notes and user guide said autosave runs every 30 seconds; REL-01 sets 60 seconds as the default, which the app uses. They now say 60 seconds (1 to 60 in Settings > General).



### Added
- VER-17: `orion rollback` goes back to the version the last in-app update replaced; the update dialog names the command after an install. The installer workflow refuses a badly signed update, installs a signed one, rolls it back and reopens a project made before it.
- ARC-01, ARC-02, UIX-38, VER-08 and VER-17 (Passing): the installer workflow on Windows shows no Python, .NET, Java or Electron file, an install of 66 MB, an uninstall that keeps projects, and a working update roll-back.
- INT-19 and VER-15 (Passing): the third-party licence list was reviewed and approved.
- UIX-30 (Passing): the help wiki is dark like the application, whatever the browser prefers; a test draws every screen with changed theme colours and finds none left behind.
- UIX-17 (still In progress): the screen reader now gets a role and a name for the 3D view, the mesh preview, every plot and every panel tab and its close button.
- INT-15 (Passing): a case run on a real Slurm cluster comes back file for file equal to the cluster's copy (SHA-256 both ways, serial and 4 ranks).
- UIX-31: one vector icon set throughout (24-unit grid, 1.5 pt stroke, theme colours); New, Open, Save, Undo, Redo, Pause, Stop, Delete, Search, Settings, Help and Close have standard symbols, and no emoji or font glyph is used as an icon. The naming test with 5 users is still to do.
- BAS-08 (Passing): in a release build the slowest UI frame is 28 ms during a 1-million-triangle import, 2 ms during meshing and 15 ms during solving (limit 50 ms); `ORION_BAS08_RELEASE=1` applies the release limit to the audit.
- ARC-10 (Passing): the log parser is its own crate, `log-parser`, and CI builds and tests geometry, meshing, case-writer, run-control, log-parser and post-processing each alone.
### Added
- VER-01 (Passing): ten OpenFOAM v2406 tutorials run by ORION and by hand give identical final residuals and force coefficients (`real_ver_01_tutorials`, docs/verification/ver-01-tutorials.md).
- VER-04 (Passing): 1,194 random kills (editing, the real GUI, simpleFoam, blockMesh and snappyHexMesh) with no loss over the limits (docs/verification/ver-04-kill-trials.md).
- VER-13 (Passing): KNOWN-ISSUES.md, and `cargo run -p spec-check -- release-docs <version> --release`; the installer workflow refuses a tag without release notes and known issues for its version, and ships both.
- UIX-39 (Passing): a network trace of the real app opening 10 examples, and of the 304 wiki pages in a browser, finds no network request (docs/verification/uix-39-network-trace.md).
- UIX-06, INT-20 and UIX-14 Passing; VER-12 and VER-02: tests and modules now name the requirements they meet (Passing rows waived for a missing citation 38 to 4, uncited P0 rows 26 to 4).
### Added
- ADV-26 (Passing): store separation on a moving mesh. `orion store-separation` writes the Eglin wing, pylon and finned store, settles the flow with the store held, releases it from its published end-of-stroke state (six-degree-of-freedom motion, `rhoPimpleFoam` on a moving mesh) and compares its path with the published captive trajectory: 2.68 percent of the travel on real OpenFOAM v2406 (limit 10). See `docs/store-separation.md`.
- ADV-07 (Passing): a shock-fitting aid. `orion blunt-body CASE --shock-fit-from SOLVED` reads the bow shock of a solved blunt-body case and writes a three-block mesh fitted to it, with cells split only across the shock; `--report --compare REFINED` checks it. On OpenFOAM v2406 at Mach 10: 51.0 percent fewer cells in the shock region than the same case refined both ways, at the same shock thickness (+0.1 percent). `docs/blunt-body.md`.
- ADV-31 (Passing): far-field noise from surface data. `post_processing::fwh` is a Ffowcs Williams-Hawkings integral (Farassat 1A, fixed surface) over the surface data OpenFOAM's `surfaces` function object writes; `orion pulsating-sphere` writes and reports the reference case. On OpenFOAM v2406 the far-field pressure 100 radii out is within 0.48 percent of the analytic wave. `docs/pulsating-sphere.md`.
- ADV-28 (Passing): two-way fluid-structure interaction through preCICE. `orion fsi-flap` writes the flexible-flap case (preCICE configuration, an OpenFOAM moving-mesh fluid case for the OpenFOAM adapter, a CalculiX flap for the CalculiX adapter) and reports the flap tip's swing: -0.40 percent against the published preCICE reference. `docs/fsi-flap.md` says what to install.
- VER-12: `cargo run -p spec-check -- traceability --out docs/traceability-tests.md` lists, for each requirement of the traceability table, the tests and code modules that name it, with the rows that lack either; `--check` lists Passing rows with a gap. `docs/traceability-tests.md` is the first output (390 rows; 79 still lack a test or a code module, 31 of them Not started, so VER-12 stays In progress).

- Run & Monitor with the test backend (`--backend stub`): a run on more than one core (the default is 3) showed an empty residual plot and "Finished (not converged)", because the parallel run's `decomposePar` took the test solver's output. The test backend now gives it to the solver only (`StubBackend::with_solver_output_per_poll`), and its four residual fields fall at different levels so the plot shows four lines.
- UIX-18: the residual plot had no key: the lines were named only in the hover text. Each field's checkbox now has its line's sample beside it, and the first four lines carry different marker shapes (circle, square, diamond, triangle), so a grey-scale copy still tells them apart (the colours differ in lightness, but three of them were close in a grey copy).
- A project from before per-patch refinement levels lost its surface level pair if it was saved before the Mesh tab was shown. The pair is now kept until it is carried over to the patches.
- A roll-back or change suppression wrote the project file without its format version and checksum, so the next open made a needless migration backup and the file was not protected by the damage check.

### Added
- NUM-13 and VER-03 (Passing): a validation library of five reference cases with published data. `orion validate <case-id>`, `--all` or `--list` writes, meshes, solves and compares in one step on OpenFOAM v2406. `docs/validation-library.md`.
- Offline help wiki (UIX-19, UIX-20 Passing; UIX-22 help buttons and guide links): one page for each of the 14 modules, 114 glossary terms (`docs/wiki/glossary.csv`), 28 example guides and each option with a help button, with search and a preview of every link. Built by `cargo run -p wiki -- build target/help`; the installer puts it in the `help` folder. Each help popup and each F1 help topic has an "Open in wiki" button that opens the matching page in the browser.
- ADV-02 (Passing): a chemistry and thermal nonequilibrium warning above a stagnation temperature of 2000 K, shown with the limit in the flow calculator and on a compressible case. `docs/nonequilibrium.md`.
- ADV-05 (Passing): adiabatic, isothermal or radiative-equilibrium walls for compressible cases; the radiative wall is within 0.001 percent of the hand calculation on OpenFOAM v2406. `docs/wall-thermal.md`.
- ADV-15 (Passing): a steady solver at an angle of attack of 12 degrees or more warns and offers the time-accurate family. `docs/separated-flow.md`.
- ADV-16 (Passing): a `movingGround` velocity type for Wall patches. `docs/moving-ground.md`.
- Help > About > Check for Updates: a signed update from a folder, network share or `http://` URL set in Settings > All settings > Updates (default: none), with release notes and confirmation before install, a warning while a solver runs, and stable or preview channel (VER-22..24).
- After a crash, ORION asks at the next start whether to save or delete the report it wrote on this computer; it is never sent (VER-14).
- Example pack (UIX-21): 28 small examples in `docs/examples/pack/`, two for every solver type and application, each with a manifest (goal, version range, OpenFOAM line, expected result and tolerance), a step-by-step guide in the user guide, and a recorded run on OpenFOAM v2406. The installer offers them as the optional component "Example cases", read from `orion-examples-<version>.7z` beside the setup program. A tagged release is refused if any example has no passing run (`cargo run -p example-pack -- release-check`).
- VER-09 (Passing): a range test of the application, Case Setup, mesh, run and study settings at and beyond their limits. Settings now refuses a wall-time limit above 525600 minutes and a memory cap outside 0.1 to 100000 GB, which Run & Monitor already refused. Run & Monitor now refuses a convergence window above 1000000, as Settings does.
- ARC-09 (In progress): idle memory measured on Linux, 175 MB with a small project and 514 MB with a 358,800-triangle surface (limit 250 MB; not yet measured on Windows).

### Changed
- INT-11 (Passing): the real 800 x 400 Mach 2 laminar plate run to the full end time at `maxCo` 0.2 gives OpenFOAM v2406 Cd 2.1886e-3 against SU2 v8.1.0 2.0991e-3, 4.09 percent apart (limit 5; 5.87 percent at 400 x 200).
- ADV-36 (Passing): a smooth turbulent pipe (`orion pipe-case`, the Study panel's Pipe flow, the Internal flow template) is now k-omega SST resolved to the wall (first cell 0.5 wall units high) instead of k-epsilon with wall functions, which stayed 2 to 3.4 percent below the Moody chart. On real OpenFOAM v2406 the friction factor is 0.09 percent off at Re 50000 and 1.06 percent at Re 500000, and the real test's turbulent limit is back to the requirement's 3 percent. A rough pipe and the 90 degree bend keep k-epsilon with wall functions. `docs/pipe-flow.md` has the wall cell study (0.1 to 1 wall units all within 3 percent).
- Case Setup (AVIDES-style redesign): a numbered step bar (1 Patch Roles, 2 Boundary Conditions, 3 Numerics, 4 Review) with each step marked done, current or to do in words; each step's form and the Physics and Solver family choices sit in cards; Next is the accent button; the page is at most 1100 px wide on large windows. The "Step 1 of 4" line is gone (the step bar says it, and the screen reader reads "Step 1 of 4: Patch Roles, current"). Nothing removed. Checked in the real app at 1024 by 768 and 1920 by 1080.
- Geometry screen (AVIDES-style redesign): once a model is imported, the 3D view takes the left of its panel and the tools (summary, repair, wrap, transform, clip, edit, measure, patches, domain, material point) stand in a column on its right, each scrolling on its own, instead of one long form with the view in the middle of it. Rows of choices (Pick modes, Face selection, Scale/Move/Rotate/Mirror) move down whole when they do not fit; the New / Open / Save buttons stay on the start page only (they remain in the Project menu). Checked in the real app at 1024 by 768 and 1920 by 1080.
- Case Setup Review, Mesh and Run & Monitor (AVIDES-style redesign): the Review step groups what it will write into cards (Patches, Flow conditions, Model and outputs, Solver controls) and Solve is the accent button (a plain button while the setup is invalid). On Mesh, every settings section, the mesh checks, the statistics, the meshing guidance and the y-plus calculator are cards; Mesh is the accent button and Import mesh / Template sit on its row; the page is at most 1200 px wide. On Run & Monitor, the run status, residuals, force coefficients, other plots, probes, layouts, surface averages, solver log, Run History and the queue are cards (at most 1300 px wide); Run is the accent button; the twelve-column Run History table scrolls sideways inside its card instead of widening the whole screen and clipping the queue text; the continuity plot's axis reads "Continuity error" so it fits the plot. Nothing removed. Checked in the real app at 1024 by 768 and 1920 by 1080.
- Post-Processing (AVIDES-style redesign): on windows 1100 px wide or more the field view stands on the left and the Colour, Cut plane, Iso-surface, Volume rendering and Streamlines cards on its right; on narrower windows they stack (colour, view, tools). The nine export and cut-plane buttons wrap onto a second row instead of being clipped at 1024 px; the field table, report preview, force breakdown, comparison, wall check, surface pressure and line plot are cards; the empty state is a card with a "Go to Run" button (was the link "Go to Run & Monitor", renamed so the button label stays within three words). Nothing removed. Checked in the real app at 1024 by 768 and 1920 by 1080.
- Settings (AVIDES-style redesign): the five Settings pages (OpenFOAM, General, Shortcuts, All settings, Theme) share one tab strip under their heading with the current page marked, instead of General holding four extra link buttons beside Save and Close and OpenFOAM holding a General button. Every page is reachable from every other page, with keyboard focus handed back to the control that opened Settings. The tabs read OpenFOAM, General, Shortcuts, All settings, Theme (were "OpenFOAM settings…", "General settings…", "Keyboard shortcuts…", "All settings…", "Theme file…"). Nothing removed. Checked in the real app at 1024 by 768.
- Fonts (AVIDES-style redesign): the interface text is Inter and logs, numbers and shortcut fields are JetBrains Mono (both SIL Open Font License 1.1, bundled in `assets/brand/fonts`, listed in Help > About and `THIRD-PARTY-ASSETS.txt`, licence files installed beside orion.exe). egui's built-in fonts stay behind them for emoji and symbols. Because Inter is wider, the option search box, the shortcut fields, the three "none" limit fields and the default text field were widened so nothing is cut at 200 percent text. `brand_scan` now also checks that every bundled font file is listed with an OFL licence that the installer installs.

### Added
- **Import OpenFOAM case** (PRJ-06): File > Import OpenFOAM Case…, the command palette and `orion import-case` make a project from a case folder. Surfaces, mesh, settings and boundary roles are read, the files are kept as they were, and the report says what was found. The pre-run check now follows `#include` files in field files. See [docs/case-import.md](docs/case-import.md).
- INT-21 (Passing): each project keeps its own OpenFOAM installation. The installation saved in Settings > OpenFOAM while a project is open is kept with that project (`<name>.openfoam.json`), and opening the project makes it the one meshing, runs and studies use.
- ARC-08 (Passing): the project file format is published in `docs/project-file-format.md`, and a test opens every version 0 golden project file, saves it with this build and checks that no value is lost.
- INT-10 (Passing): Post-Processing has **Export CGNS…**: the mesh and the shown time's cell fields as a CGNS file, on a background thread with progress and Cancel, carrying the project's marking and the configuration identity as `Descriptor_t` nodes under `OrionExportStamp` (MIL-03 / MIL-07), like the other result exports.
- `orion hover-rotor CASE --althoff` writes the Althoff NACA 0012 rotor (NASA TP-2832: R 0.8255 m, four tapered and twisted blades, 2000 rpm) and `--report` compares its torque coefficient with the measured curve at the same thrust (5 percent tolerance); `--edge-levels` now refines the blade's leading and trailing edges from a feature-edge file. Result on v2406: +44 to +49 percent, not met (`docs/hover-rotor.md`).
- `orion actuator-disk --wind-tunnel --blade-element` (with `--cell-size`, `--pitch`) runs the NTNU model turbine as a blade-element rotor (`rotorDisk` with the published chord, twist and S826 polars, thrust-trimmed) in the real tunnel box; the wake deficit at 6 diameters is +3.8 to +6.9 percent from the measured one on coarse meshes but +15.4 percent on 25 mm cells, so ADV-20 is not met (`docs/wind-turbine-wake.md`).
- ADV-25 (Passing): `orion falling-sphere --spin` writes a 3D sphere spinning down in still air (six-block O-grid of 96 000 cells, `pimpleFoam` with `sixDoFRigidBodyMotion` turning the mesh) and `--report` fits the spin's decay time against Stokes's `I / (8 pi mu a^3)`: 23.19 ms against 23.145 ms (+0.19 percent, limit 3). The case refuses a turn above 0.6 radians (a run that turned 0.83 went unstable). See `docs/falling-sphere.md`.
- ADV-20 (In progress): `orion actuator-disk --wind-tunnel` writes the NTNU model wind turbine's actuator disk in its tunnel (`kOmegaSST`, 13 percent blockage, `Ct` 0.87) and `--report` compares the mean velocity over the rotor disk 6 diameters behind it with the open laser measurements (Zenodo 10.5281/zenodo.1193656): deficit 41.0 percent against 31.9, +28.7 percent (limit 15), not met. `--refine N` multiplies the cells. See `docs/wind-turbine-wake.md`.
- ADV-18 (still In progress): `orion hover-rotor --layers N --edge-levels N` adds prism layers and a finer trailing edge; neither changes the torque (FM 0.37 to 0.38), so wall functions and edge bluntness are ruled out as its cause; the Caradonna-Tung report has no torque to compare with. See `docs/hover-rotor.md`.
- INT-11: `orion su2-case --first-order` writes first-order Roe fluxes, the form that converges to residual 1e-11. Real 400 x 200 Mach 2 plate: OpenFOAM Cd 2.1956e-3, SU2 2.0667e-3, 5.87 percent apart (10.0 percent at 200 x 100); INT-11 stays In progress.
- ADV-19 (Passing): `orion actuator-line` writes a stationary elliptically loaded lifting line (20 column sources) in a box and `--report` compares the downwash at the line with Prandtl's 2L/(pi rho U s^2): +0.96 percent at 0.55 m from the line, spread over the span 2.2 percent (real v2406); the far wake rolls up and is lower, as documented in `docs/actuator-line.md`.
- ADV-10 (Passing): `orion ramp-inlet` writes a Mach 3 two-ramp external compression inlet (`rhoCentralFoam`) and `orion inlet-analysis` reads total-pressure recovery, distortion and mass-flow ratio from any case; recovery 0.9027 against 0.9056 from the NACA 1135 oblique-shock relations (-0.32 percent, real v2406). See `docs/ramp-inlet.md`.
- ADV-18 (In progress): `orion hover-rotor` writes the Caradonna-Tung hovering rotor (NASA TM 81232, steady MRF `simpleFoam`); thrust coefficient 0.004639 against 0.00459 (+1.07 percent, limit 2.5). Torque is overpredicted (figure of merit 0.37) and the report publishes none, so ADV-18.2 stays open. The reference choice is flagged for review. See `docs/hover-rotor.md`.
- ADV-25 (In progress): `orion falling-sphere --prescribed-speed` moves the whole mesh at a given speed (`solidBody` `linearMotion`) and reads the drag: Cd 111.49 against Schiller-Naumann 111.61 (-0.11 percent) at Re 0.23.
- INT-09 (Passing): a mesh makes a round trip through all five formats with its cell count and patch names. New: VTK and CGNS. `orion export-mesh CASE --format vtk --out FOLDER` writes `internal.vtu` and `boundary/<patch>.vtp` (the `foamToVTK` layout, empty patches too) and `--format cgns --out FILE.cgns` writes a CGNS (HDF5) file of polyhedra with one boundary condition per patch; `orion import-mesh CASE --format vtk|cgns --from PATH` reads either back (and the folder `foamToVTK -ascii` writes) into `constant/polyMesh`. Real OpenFOAM v2406 test (`real_int_09_mesh_round_trips_through_vtk_with_patch_names` and `..._cgns_...`, opt-in): pitzDaily (12225 cells, 5 patches, 2D with its `empty` patch) and TJunction (3875 cells) keep cells, patch names and total volume (1.4516e-5 and 2.48e-4), and `checkMesh` passes on the imported mesh. The Mesh screen's **Export mesh…** now also writes `.cgns`. Scope, for review: importing VTK and CGNS is a command only; binary VTK data and CGNS element types other than polyhedra are refused with the way out; a 2D mesh read from `foamToVTK` puts the faces of its `empty` patch in `defaultFaces`. New libraries: `hdf5-writer` and `hdf5-reader` (pure Rust, MIT or Apache-2.0) and their dependencies, in the About licence list.
- INT-10 (still In progress): the CGNS file is read by `vtkCGNSReader` (the CGNS library ParaView uses) with the same cell count as the case, 12225 for pitzDaily and 3875 for TJunction (`ORION_REAL_VTK_PYTHON`); with `--results` (or `--time NAME`) the newest time folder's fields are written as cell-centred solution data (a vector `U` as `UX`, `UY`, `UZ`; the reader shows `U` as one vector array). Results to CGNS have no button and no export stamp yet.
- INT-11 (In progress): `orion su2-case CASE` reads a meshed 2D OpenFOAM case (mesh, patch types, freestream, gas with constant viscosity) and writes `CASE/su2/mesh.su2` and `su2.cfg`; `orion su2-run CASE` runs `SU2_CFD` there (found on the PATH or in `ORION_SU2`, an argument list, log in `log.SU2_CFD`) and prints the drag and lift coefficients and the solver version; `orion su2-compare CASE` prints the OpenFOAM and SU2 drag coefficients and the difference, exit 1 above `--limit` (5 percent). The reference case is `orion hypersonic-plate --constant-properties --mach 2` (the plate now also writes a `forces` function object and accepts constant viscosity, Mach 1.5 and up). OpenFOAM v2406 side checked: Mach 2 plate, 8400 cells, drag 3.56e-3 N, Cd about 2.3e-3. Unit-tested: the mesh writer (counter-clockwise quadrilaterals, marker per patch), the configuration, the history reader and the refusal of Sutherland cases. Real SU2 v8.1.0 run (approved by Benny): on the 200 x 100 mesh the drag coefficients are OpenFOAM 2.245e-3 and SU2 2.022e-3 (first order, converged), 10.0 percent apart, so the 5 percent limit is NOT met yet; second-order SU2 gives 1.92e-3 but does not converge. SU2's version now reads from its banner.
- RUN-15 (In progress): `orion gpu-options [--distribution NAME] [--prefix FOLDER]` says whether a GPU solver option is available: an NVIDIA GPU answers `nvidia-smi` and the installation has `libamgx*.so`. On this CPU-only machine it says none (RUN-15.1). Not done: the option in the Run screen, and a case run with a GPU.
- ADV-04 (Passing), ADV-06 (Passing), ADV-11 (Passing): the three display halves. Post-Processing > "Wall heat flux and Stanton number" paints every wall patch by the `wallHeatFlux` the solver wrote (or by the Stanton number worked out from the case's own reference state), with min / mean / max per patch, a colour bar, and for 2D cases a coloured line along the wall; and "Show shock surface" finds the shock in any compressible result with the Mach-normal sensor (`post_processing::shock_surface`) and draws it yellow to magenta by pressure ratio, with its position, angle to the flow and pressure ratio in a line. Real v2406 wedge (Mach 3, 15 degrees): angle 32.7 degrees against theory 32.24 (limit 1), pressure ratio 2.85 against 2.82; real Mach 6 plate: Stanton 3.2e-4 at the plate end against Eckert 3.6e-4. `orion nozzle-case --plume-length N` adds the free jet and the ambient air after the nozzle exit (non-reflecting far boundaries), so the plume shows in the viewport. FINDINGS: (1) the viewport's camera never went closer than one unit, so any case in metres smaller than half a unit (the wedge, the plate, the nozzle) drew as a dot; fixed in `fit_camera`. (2) A central-difference pressure gradient across a shock layer three cells thick is biased toward the grid axes (34.5 degrees at 32.2), so the shock angle comes from a plane fitted to the sheet instead. `PolyMesh` now keeps each patch's boundary-face range (`patches`). Grid check (220 x 140, real v2406): the plate's mean heat-flux error falls from 6.5 to 2.7 percent. `docs/hypersonic-plate.md`, `docs/wedge-shock.md`, `docs/nozzle-thrust.md`.
- ADV-25 (In progress): `orion falling-sphere` writes a 0.1 mm, 120 kg/m3 sphere falling from rest in still air (axisymmetric wedge, laminar `pimpleFoam` with OpenFOAM's `sixDoFRigidBodyMotion`, held on the axis); `--report` compares the terminal speed with the drag balance: 0.03426 m/s against 0.03412 with Schiller-Naumann (+0.41 percent, limit 3; Oseen -0.65 percent), remaining acceleration 0.14 percent of gravity (real v2406 test `real_adv_25_falling_sphere`, 8 minutes). FINDINGS: the motion solver's `rhoInf` must be the air density (with 1 the sphere ended 20 percent too fast), and three outer PIMPLE correctors without relaxation blew up the wake flow even on a static mesh. Prescribed motion, free rotation and a GUI are not done. `docs/falling-sphere.md`.
- ADV-14 (Passing) and ADV-19 (In progress): `orion flat-plate` writes the ERCOFTAC T3A flat plate (`simpleFoam`, `kOmegaSSTLM`) from the freestream turbulence level; `--report` reads the skin-friction minimum as the transition point and compares it with the Mayle (1991) bypass-transition correlation, evaluated with the solution's own momentum-thickness Reynolds number and local turbulence: transition at 0.346 m against 0.380 m (-9 percent, limit 15; the T3A experiment's 0.395 m is -12 percent; the other two correlations are printed too and differ by up to 45 percent from each other). Doubling the grid moves it +4.2 percent. Real v2406 tests `real_adv_14_transition` (1 and 5 minutes). `orion actuator-disk` writes an actuator disk (OpenFOAM's `actuationDiskSource`, axisymmetric wedge, `Ct` 0.75) and `--report` reads the thrust from a momentum balance on the solution: within 0.28 percent of the set value (limit 2) with planes 0.5 to 4 radii away agreeing to 0.1 percent; the velocity through the disk is 0.96 of momentum theory (real test `real_adv_19_actuator_disk`, 1 minute). FINDING: the first run put the cell zone on the outer blocks too, which spread the force over the whole cross-section; the thrust balance still matched exactly, only the unchanged disk velocity (1.33 of theory) showed it. The actuator line model, a GUI for either and OpenFOAM 11 runs are not done. `docs/flat-plate-transition.md`, `docs/actuator-disk.md`.
- RUN-14 (In progress, CLI + library, real one-node Slurm over ssh): `orion cluster-run CASE --to HOST:FOLDER --scheduler slurm|pbs [--ranks N --nodes N --wall-time ...]` writes the job script, copies the case to the cluster, submits it, follows the job and prints one `residual iteration=N Ux=... p=...` line per iteration as the solver log grows on the cluster (the log is mirrored to the case's own `log.<solver>`), then copies the case back (`run_control::cluster_run`, `app::cluster_cli::run`). The job script now sources OpenFOAM's bashrc before `set -e` (the bashrc fails under `-e`). Real test `real_run_14_slurm` (ignored; Slurm 23.11 + OpenFOAM v2406, pitzDaily, serial and 4 ranks by hand): 281 residual lines spread over the run, copied-back files equal the cluster's byte for byte, same p and U as a local run. Not done: a GUI view of the remote run, PBS against a real PBS.
- INT-24 (Passing): locked mode is checked on the whole GUI, and the access log has lines for what the user starts. `tests/real_int_24_gui_locked.rs` starts the real `orion` binary in a network namespace with no interface, on a virtual display, under `strace -f`, with Network access = No network and an earlier project as the last project: over a 12 second session (start, project open, Run & Monitor tab drawn) no `AF_INET` or `AF_INET6` socket is made and nothing listens (the same test with the setting on Open sees the loopback listener, so it can fail). `access.log` now also gets `local project-open`, `local run-start`, `local export-case` and `local export-mesh` lines (no path and no project name). Scope, for review: the strace session is start, project open and a screen, not a run or an export through the buttons; those paths use no socket because the only network code in the source is the single-instance hand-off (the source scan `only_the_single_instance_socket_uses_the_network_api`), and the cluster commands are refused in locked mode (tested earlier). The test skips itself where `unshare`, `xvfb-run` or `strace` is missing; it is Linux only, so Windows is not checked.
- INT-09 / INT-10 (still In progress): the Mesh screen has **Export mesh…** (a native Save dialog with the Gmsh `.msh` and VTK `.vtu` file types; the extension chooses the format; the work is on its own thread and the banner says \"Exporting the mesh to file…\" at once and the cell and patch counts when done). Tested through the buttons with a real one-cell hexahedron mesh (the written Gmsh file has the patch names, the `.vtu` has the cell, no folder path in the note). Not done: CGNS, and importing a VTK mesh with its patch names.
- INT-18 (GUI): the Run & Monitor screen has a **Disk use** section: **Check disk use** says how many stored-time files (and how many MB or GB) can be compressed, **Compress stored times** asks first (inline, with **Keep files as they are** as the default and Escape) and then compresses on its own thread with a spinner, and **Expand compressed files** turns them back into plain files byte for byte; the first and latest times are never touched. The result readers still read plain files only, so their \"is compressed (.gz)\" refusal now names this button (Run & Monitor, Disk use) and `orion compress-case --restore --apply`. Tested through the section's own state machine on a case with four times (check, compress to `.gz`, expand: bytes equal) and the confirmation's focus and Escape; looked at in the real app at 1024 x 768. Not done: reading `.gz` fields directly in post-processing.
- RUN-14 (Passing, GUI): the Run & Monitor screen has a **Cluster run** section (cluster folder `USER@HOST:FOLDER`, scheduler Slurm or PBS, ranks, wall time, OpenFOAM bashrc on the cluster, **Run on cluster**, **Cancel cluster run**). It runs the same engine as `orion cluster-run` on its own thread: the case is copied out, the job is submitted and followed, the residuals are drawn as the solver log grows on the cluster, and the case is copied back; Cancel asks the scheduler to cancel the job and the case still comes back. A missing value is refused with the fix named next to the fields; the network setting (INT-24) applies as it does on the command line. Tested with the whole path in one process (`tests/cluster_panel_fake_scheduler.rs`: `ssh`, `scp`, `sbatch`, `scontrol` and `scancel` are small scripts first on the PATH, so job script, copy, polling, log parsing and copy back are the program's own code; 12 residual samples arrive while the job runs, the case and its log come back, Cancel ends the job as CANCELLED), and looked at in the real app at 1024 x 768 (empty, refusal, running with the residual plot, finished). Scope, for review: the engine itself was checked against a real one-node Slurm with OpenFOAM v2406 (`real_run_14_slurm`, part of this requirement's earlier work); the GUI section was not re-run against that real Slurm, and PBS is not checked against a real PBS.
- INT-08 (Passing, GUI): a parametric model imports through an open-source CAD kernel. An OpenSCAD file (`.scad`, in the import dialog's filter) is built by running `openscad -D name=value -o out.stl model.scad` as its own process (every value one argument; `ORION_OPENSCAD` names the program; a missing OpenSCAD says so and names the fix). Its named dimensions (numeric assignments at the top of the file) are listed in the Geometry screen's **Model dimensions** section with a field each and **Rebuild geometry**; the values are saved with the CAD link. Real test (OpenSCAD 2021.01): a block's chord 100 to 110 changes the measured size from 100 to 110 mm, the other sides unchanged (error well below 0.01 percent). Checked on screen at 1024 x 768. Not done: STEP parameters (STEP files carry none), a CLI command for it.
- INT-07 (Passing, GUI): the imported geometry is linked to its CAD file (`app::cad_link`; the place, size, time and SHA-256 are saved beside the project as `<name>.cad-link.json`, not in the project format). When the file's content changes, the Geometry screen shows \"The CAD file has changed\" with **Update geometry** (the same import runs again; Undo brings back the old patches and boxes) and **Keep current geometry**; a moved or deleted file shows \"The CAD file cannot be found\". The change history's Geometry entry now includes the size (`extent X x Y x Z`), so a changed dimension with the same triangle count shows as a change. Tested with an STL whose x extent grows by 10 percent (`gui::tests::cad_link`); the STEP path goes through the same import. Checked on screen at 1024 x 768. Not done: a parametric kernel (INT-08), a live CAD application link.\n- RUN-14 (In progress, CLI + library, real one-node Slurm over ssh): `orion cluster-run CASE --to HOST:FOLDER --scheduler slurm|pbs [--ranks N --nodes N --wall-time ...]` writes the job script, copies the case to the cluster, submits it, follows the job and prints one `residual iteration=N Ux=... p=...` line per iteration as the solver log grows on the cluster (the log is mirrored to the case's own `log.<solver>`), then copies the case back (`run_control::cluster_run`, `app::cluster_cli::run`). The job script now sources OpenFOAM's bashrc before `set -e` (the bashrc fails under `-e`). Real test `real_run_14_slurm` (ignored; Slurm 23.11 + OpenFOAM v2406, pitzDaily, serial and 4 ranks by hand): 281 residual lines spread over the run, copied-back files equal the cluster's byte for byte, same p and U as a local run. Not done: a GUI view of the remote run, PBS against a real PBS.
- INT-24 (In progress): locked mode and the access log. The new setting "Network access" (Settings > All settings: Open, Approved hosts only, No network; default Open) decides what ORION may do on a network. In Approved hosts only, `orion cluster-push`, `cluster-pull` and `cluster-submit` run only for a host listed in `approved-hosts.txt` beside the settings; in No network they do not run at all, and the first window opens no loopback listener (no socket, no port file), so a second launch cannot hand over to it and says to switch to the running window. A refusal comes before `scp` or `ssh` starts. `access.log` beside the settings gets one line per start and per cluster command (UTC time, allowed or refused, command, host name; no path or project data), and `orion access-log --lines N` prints the end of it. Still open for Passing: the check that a full GUI session in locked mode makes no connection (the INT-22 network-namespace test covers the CLI workflow only), and access-log lines for project open, run start and export.
- INT-15 (In progress): job scripts for Slurm and PBS, and the copy of a case to a cluster and back. `orion cluster-job CASE --scheduler slurm|pbs --ranks 16 --nodes 2 --wall-time 04:00:00 [--queue Q] [--account A] [--solver simpleFoam] [--bashrc PATH]` writes `job.slurm` or `job.pbs` into the case (decompose, `mpirun -np N solver -parallel`, reconstruct; the ranks must divide over the nodes). `orion cluster-push CASE --to USER@HOST:FOLDER`, `orion cluster-pull USER@HOST:FOLDER/case --into DIR` and `orion cluster-submit USER@HOST:FOLDER/case --scheduler slurm|pbs` run `scp` and `ssh` as separate arguments (no shell string; every name, queue, account, solver, path and host is checked against a short list of allowed characters, so `a;rm -rf ~`, `-oProxyCommand=...` and backticks are refused with exit 2 before anything runs). A copy out to a folder and back is checked byte for byte (`scp` between two local folders, since this build has no cluster). Still open for Passing: a run on a real test cluster, and the same check over `ssh`.
- INT-17 (Passing, CLI + library, OpenFOAM v2406): `orion in-situ-case CASE --slice mid=0.05,0.05,0.005:1,0,0 --field p,U --every 50 [--full-every M]` makes a case write only the data you choose: a `surfaces` function object `inSituSlices` (cutting planes, VTK in `postProcessing/inSituSlices/<time>/<slice>.vtp`) every `--every` steps, and the full fields once at the end of the run (or every `--full-every` steps). The write settings it replaces are kept in the entry, and `--off` puts them back and removes it; an entry of the same name the user wrote is refused. Real v2406 check (`real_int_17_in_situ_slices_use_80_percent_less_disk_than_full_fields`, icoFoam cavity on 150 x 150 cells, 500 steps, writes every 50 steps): the results (time folders and `postProcessing`) take 13,532,587 bytes with full-field writing and 1,514,177 bytes in situ, 89 % less (limit 80 %), with 10 slice files each carrying p and U. The slice is written with `pointAndNormalDict` (the form v2406 reads); OpenFOAM 11 is not checked. Not in Case Setup yet: Case Setup rewrites `controlDict` on Solve, so apply it to the case after the last Solve.
- INT-18 (Passing, CLI + library): `orion compress-case CASE` compresses the stored time folders of a case with gzip, the form OpenFOAM reads (`run_control::compression`). The first time (the initial conditions) and the latest valid time (where a resume starts), files under 4 KB and files already compressed stay as they are, in the case and every `processor<N>` folder. Without `--apply` the command only reports what it would compress and how much disk it takes now: nothing is changed or removed without that consent. A plain file is removed only after its `.gz` has been written whole and read back to the same bytes, so a full disk or a crash leaves the plain file; a plan entry that leaves the case folder is refused. `--restore --apply` expands the files again byte for byte. Real v2406 check (`real_int_18_compressed_case_is_smaller_and_icofoam_restarts_from_it`, cavity tutorial on 100 x 100 cells, 6 times): the 12 field files that qualify go from 2,402,583 to 822,702 bytes (the whole case from 5,045,206 to 3,465,325 bytes, the mesh and `0` staying plain), `icoFoam` restarts from the compressed 0.04 and writes the same 0.06 as a restart from the plain 0.04 (U, p and phi byte for byte), and expanding gives back every byte. ORION's own post-processing readers still refuse `.gz` fields (issue #153), so compress finished runs after post-processing, or expand first; no GUI button yet.
- INT-16 (Passing): a container image of the OpenFOAM environment and `orion run-container CASE [--image NAME] [--engine docker|podman]` (`run_control::container`). `docker/openfoam-v2406/Dockerfile` builds Ubuntu 24.04 with OpenFOAM v2406 from the OpenFOAM project's package repository and a `foam-run` command that loads the environment; its README gives the build, also behind a TLS-inspecting proxy. The command runs `blockMesh` (when the case has no mesh), `checkMesh` and the solver named by `application` in `system/controlDict`, each as one container with the case mounted at `/case` and its output in `log.<step>`; every command is an argument list, and the solver and image names are checked character by character. A missing engine or image, a case that cannot run, and a step that fails are each named with the fix. Real run (image built in this session, Docker 29, `test_int_16_real_a_case_in_the_container_equals_the_host_run`, opt-in): the sample cavity case run in the container and on a host with the same OpenFOAM v2406 gives byte-identical `U`, `p` and `phi` at all five written times (15 files); the real `orion run-container` took blockMesh 1.0 s, checkMesh 0.5 s and icoFoam 0.5 s. Scope, for review: the comparison is with a Linux host running OpenFOAM v2406, standing in for WSL2 (the same Ubuntu 24.04 and package); it was not run on Windows with Docker Desktop, and the image holds v2406 only (no OpenFOAM 11).
- INT-05 (Passing): a plugin interface (`app::plugins`). A plugin is a folder of plain files with a `plugin.toml` in `%APPDATA%\ORION\plugins` (or `ORION_PLUGINS`, or `--plugins`); it holds no code, so installing one runs nothing, and a link inside a plugin is refused. A plugin adds solver templates (a whole case folder) and mesh recipes (files copied into a case's `system` folder). A solver template is in the New Project dialog's "Start from" list (named with its plugin) and in `orion new-case --template plugin:<plugin>/<template>`; what it writes is checked to be a valid case (controlDict, fvSchemes, fvSolution and a blockMeshDict or mesh) and a template that is not is refused naming each missing file. New commands `orion plugins` (lists parts and problems) and `orion apply-mesh-recipe CASE <plugin>/<recipe> [--replace]`. A broken plugin is a line naming the fix and never stops the others; a post-processing tool or report kind is listed as not read by this version. `docs/examples/sample-plugin` adds a lid-driven cavity (icoFoam) template and a 40 x 40 mesh recipe. Real OpenFOAM v2406 (`test_int_05_real_the_sample_template_meshes_and_runs`, skipped where it is not installed): the case the sample template writes meshes to 400 cells, passes checkMesh ("Mesh OK") and icoFoam runs it to 0.5 s. The New Project dialog was looked at in the real GUI under xvfb: the plugin's template is in the list and its description fits with no cut-off text. Scope, for review: only solver templates and mesh recipes are read; a post-processing tool or a report plugin (the other two kinds of INT-05) is not, and a mesh recipe has no GUI control yet (command line only).
- ADV-18 (In progress) and ADV-23 (Passing): `orion rotor-performance` prints thrust, torque, power, thrust and power coefficients and figure of merit from the blade patches' forces (`post_processing::rotor_performance`): on the real v2406 MRF mixer, torque x3.89 for twice the speed and CP within 2.7 percent (real test `real_adv_18_rotor`). `orion rotor-sweep` makes one case per value (tip speed ratio, advance ratio or rotation rate; 8 values make 8 cases) and, after the run, the power coefficient table and SVG plot; real v2406 sweep of 8 rotation rates gives 8 points within 8 percent of the mean (real test `real_adv_23_rotor_sweep`). The propeller against published data, two rotors, blade pitch, fan curve and a GUI are not done. `docs/rotor-performance.md`.
- ADV-01 (Passing) and ADV-08 (In progress): `orion blunt-body` writes a Mach 10 half cylinder (inviscid rhoCentralFoam, perfect gas or JANAF air with a specific heat that rises with temperature, `GasModel::air_janaf`) and, with `--report`, reads the shock stand-off on the stagnation line: perfect gas 0.4036 radii against Billig 0.4045, variable Cp 0.3227 (-20 %, the published direction), density ratio 5.74 against 7.19 (real v2406 test `real_adv_01_blunt_body`, 10 minutes). The report counts carbuncles and warns (Kurganov to Tadmor); FINDING: none appeared with either flux, three limiters, Mach 10 and 20, 120 x 80 and 240 x 160, so ADV-08 has no known case yet. No dissociation. `docs/blunt-body.md`.
- ADV-06 (In progress) and ADV-11 (In progress): `orion wedge-shock` writes a Mach 3, 15 degree ramp (inviscid rhoCentralFoam) and, with `--report`, detects the oblique shock in the pressure field: 32.27 degrees against theory 32.24 (limit 1), pressure ratio 2.8218 against 2.8216 (real v2406 test `real_adv_06_wedge`, 4.4 minutes); the viewport shock surface is not done. `orion nozzle-case` writes a converging-diverging half-nozzle from the nozzle pressure ratio and ambient pressure; its exit-plane thrust is within 1.1 percent of the isentropic calculation at pressure ratios 6, 10.65 and 20 (real test `real_adv_11_nozzle`, 3 minutes; limit 3). FINDING: a sharp throat corner cut the nozzle's mass flow 3.7 percent and the thrust 4.2 percent, so the throat is rounded. The plume and a GUI are not done. `docs/wedge-shock.md`, `docs/nozzle-thrust.md`.
- Finite-wing example (`orion-example-finite-wing.zip`, docs/examples/finite-wing) with sectional loads (`orion export-loads`), a Gmsh mesh imported through **Import mesh**, an angle-of-attack study of 0/4/8 degrees run from the app, and a verified result (CL 0.0008, 0.257, 0.503; 20 strips that sum to the total force). Unzipped and re-run with real OpenFOAM v2406 it gave identical numbers. Opt-in test `example_finite_wing` in `app/tests/real_examples.rs`.
- Tutorial videos for the quick start, the finite wing and the airfoil polar (recorded with the scripts in docs/examples/videos, honestly labelled as the Linux build in a virtual display). The quick-start video was re-recorded: its title and end cards had text cut off at the frame edges.
- Mesh import: a patch named `symmetry`, `symmetryPlane`, `empty` or `wedge` gets that type after `gmshToFoam` or `fluentMeshToFoam` (the converters write every patch as `patch`), and `wall`, `walls`, `wall_*`, `*_wall` become walls, so Case Setup can use them.
- INT-04 (Passing): `orion record-actions PROJECT_DIR NAME --out FILE` writes the actions made in a project as one plain-text JSON script, and `orion replay-actions FILE PROJECT_DIR NEWNAME [--write-case CASE]` replays it into a new project (`app::action_script`). The recording is the change history the GUI already keeps: for each change, its history entry, the writes it made to the case inputs (found by comparing the snapshot after it with the one before), and a SHA-256 of the case inputs after it. A replay applies the writes in order, stops at the first action whose result differs from the recorded one (an edited or damaged script), records the same history entries with snapshots of their own, saves the project, and with `--write-case` writes Case Setup's files into a meshed case folder as the Solve button does. An imported surface goes in a folder named like the script with `.objects` added. A test drives a session of 50 actions the way the GUI does (geometry import, 14 domain, 14 mesh-setting and 21 Case Setup edits), records and replays it: the case inputs are equal part by part, the Case Setup files are byte-equal (0 differences), and the 50 history entries match field, values, snapshot and touched parts. The real binary was run on that session (50 recorded, 50 replayed, a second replay under the same name refused with exit 2). Scope, for review: an action here is a change to the case (geometry, domain, mesh settings, patches, study, Case Setup values); starting a mesh or a run is not replayed (`run-script` does that), and a project that has a change made before snapshots were kept is refused with the fix named.
- ADV-12 (Passing) and ADV-04 (In progress): `orion transonic-airfoil` writes the reference NACA 0012 Mach 0.8 case for rhoCentralFoam (24 576 cells) or rhoPimpleFoam transonic (73 728 cells, which it needs: on 24 576 its upper shock sits 0.035 chord upstream); `--report` prints the shocks, Cl and Cd. Real v2406 tests (`real_adv_12_transonic`, about 27 and 45 minutes): upper shock 0.6231 (density-based) and 0.6014 (pressure-based) against the assumed reference 0.62, both within 2 percent of the chord. `orion hypersonic-plate` writes a laminar Mach 6 isothermal flat plate (rhoCentralFoam, `wallHeatFlux`); `--report` compares heat flux and Stanton number with Eckert's reference-temperature method: 6.5 percent mean error over the last 70 percent of the plate (real test `real_adv_04_hypersonic_plate`, about 7 minutes); the viewport display is not done. `docs/transonic-airfoil.md`, `docs/hypersonic-plate.md`. FLAGGED for review: the reference upper shock position 0.62 is the commonly reported Euler value, no citation located.
- Study design and optimization buttons go through `widgets::skippable::add_enabled_skippable`, so a disabled one is not a Tab stop (fixes `no_raw_add_enabled` from PR 593).

- ADV-34 (Passing, OpenFOAM v2406): a reacting case takes the user's own chemistry. Case Setup's new **Chemistry** section imports OpenFOAM `reactions` and `thermo.compressibleGas` files (checked first: every species needs a thermo entry, `O2` and `N2` must be present, and an error names the file, the problem and the fix), or a CHEMKIN mechanism converted by the installation's `chemkinToFoam` on a worker thread. The species list, the fuel (picked from the species, methane or hydrogen by default) and one `0/<species>` file per species follow the imported mechanism; the project file keeps it and the change history records each change. **Reference flame chemistry** loads the tutorial's one-step methane chemistry with its rate tuned (A 3e14; the tutorial's 5.2e16 gives a free flame about seven times too fast). Real v2406 (`real_adv_34_methane_air_flame_speed`, opt-in): a stoichiometric methane/air flame in a 1D tube written by ORION with the imported chemistry burns at 0.358 m/s against the published 0.36 m/s (FFCM-1 target, -0.6 percent; 0.383/0.371/0.358/0.349 on 400/800/1600/3200 cells, so the converged value is about 5 percent under). `real_adv_34_chemkin_hydrogen_mechanism_burns`: OpenFOAM's hydrogen CHEMKIN tutorial converts, imports and lights (T max 2942 K); its flame speed was not compared to anything. Looked at in the real app (Linux, xvfb, 1024 x 768, a stub-meshed project): the section with the built-in chemistry, with the reference flame imported, and with a long import error shows no cut-off or overlapping text; a layout test covers the same states. See the traceability table 7.4 for the decision on the published value.
- NUM-16 (GUI view): Post-Processing has a **Force Comparison** section beside the Force Breakdown. The user types a direction, picks the surface integral or the momentum balance (and, for a kinematic pressure, the fluid density), and clicks Compare forces; the section shows the pressure, viscous and total wall force by the surface integral, the momentum balance's force, how far apart the two totals are, and the selected method's number. The work runs on its own thread with a spinner and Cancel. Bad input is named next to the field with the fix and the first invalid field takes focus. Real OpenFOAM v2406 (`test_num_16_real_gui_force_comparison_on_pitz_daily`, opt-in): the pitzDaily template solved by one press of Run, wallShearStress written, gives surface 4.3195e-4 and momentum 4.2825e-4 m4/s2, 0.86 percent apart, identical to the library the CLI uses. Looked at on a real launch under xvfb at 1024 x 768 with no cut-off text.
- INT-09 (partly, stays In progress): `orion export-mesh CASE --out FILE.msh` and `meshing::mesh_formats` write a case's OpenFOAM mesh as a Gmsh 2.2 ASCII file (tetrahedra, hexahedra, prisms, pyramids; one physical surface per patch with the patch's name, one physical volume; a polyhedral cell is refused with the way out). `MeshSummary` compares cell counts and patch names with face counts. Real OpenFOAM v2406 round trips (`real_int_09_mesh_round_trips_through_openfoam_gmsh_and_fluent`, opt-in): the pitzDaily blockMesh mesh (12225 hexahedra, 5 patches) keeps its cell count and patch names through an OpenFOAM folder copy, through ORION's Gmsh file read back by `gmshToFoam` (total volume 1.4516e-5 before and after), and through `foamMeshToFluent` read back by `fluentMeshToFoam`; with a Python that has gmsh, the 13724-tetrahedron and 7052-prism cylinder meshes keep cells, patches and total volume through the Gmsh route too. Pyramids are covered only by an ordering unit test. A Gmsh file carries no patch type, so a 2D mesh read back has `patch` where it had `empty` (checkMesh then fails the determinant check although the cells are the same). NOT DONE: the CGNS and VTK round trips (no CGNS reader or writer exists in OpenFOAM v2406 or ORION; VTK has no importer that keeps patch names) and a GUI control; flagged for the next thread.
- INT-10 (VTK half, stays In progress): a VTK reader (the `vtk` Python module, the library ParaView reads with) finds 12225 cells in both ORION's own VTK export and the `foamToVTK` internal mesh of the pitzDaily mesh (`real_int_10_vtk_files_hold_the_same_cell_count_in_a_vtk_reader`, opt-in, `ORION_REAL_VTK_PYTHON`). ParaView itself was not run, and CGNS export does not exist yet.
- NUM-18 (periodicity half): `orion periodicity-check CASE [--tolerance 0.5] [--density 1]` and `post_processing::periodicity_check`. For each `cyclic` pair it compares the face count, the face area vectors (translational pairs), the net flux, and, when the result writes face values, the pressure force and the momentum flux; a pair outside the tolerance is reported `NOT PERIODIC` with the usual causes (exit 1). A rotational pair is checked for flux only; a `cyclicAMI` pair is listed as not checked. OpenFOAM v2406 writes no `p` or `U` values on cyclic patches, so on a real result the pressure force and momentum flux are reported as not checked rather than compared from the owner cells (which differ by the real gradient). Real v2406 (`real_num_18_periodic_channel_cyclic_pair_is_periodic_and_faults_are_found`, opt-in): a laminar periodic channel with a step, driven by meanVelocityForce, is periodic (flux -9.329744e-2 and 9.329744e-2, mismatch 0.0000 percent); a 3 percent leak in one patch's flux is found (2.91 percent) and a moved vertex on the right patch is found (10 percent face-area mismatch). Both faults are injected into copies of the written result. NUM-18 now covers both halves of its text.

### Fixed
- File > New project (Ctrl+N) did nothing on any tab but Geometry, because the New Project dialog is drawn by the Geometry screen. It now brings the Geometry tab forward first.
- The 3D view drew nothing for a model larger than about 400 units (any part in millimetres): the camera's far plane was fixed at 1000 units, so the model lay beyond it and was clipped away. The near and far planes now follow the distance to the model, and a test keeps a model of any size from 0.001 to 1,000,000 units inside the depth range. Found with the 3D view showing an empty dark area in the real GUI.
- Importing a geometry closed the whole app: the GEO-14 clip plane made the 3D viewport's fragment shader read the camera uniform, but the bind group only exposed it to the vertex stage, so wgpu's validation panicked (`mesh_viewport_pipeline ... Visibility flags don't include the shader stage`) the first time the Geometry screen drew a model. The uniform is now visible to both stages. Found while taking screenshots of a loaded project for the AVIDES-style redesign; verified by importing the quick-start box in the real GUI.

### Added

- VER-17/VER-21: `release-update` crate and `orion-release` tool: signed release manifest (Ed25519, SHA-256 per file), update package check, install with the previous version kept, rollback; installer workflow builds the update package and manifest.
- PHY-10 (Passing, OpenFOAM v2406): the last solver family, `reactingFoam` (Transient reacting laminar; OpenFOAM 11 `multicomponentFluid`), is in Case Setup, chosen by the Combustion / Transient / Laminar physics answers. ORION writes premixed methane and air at the inlets (new input Fuel mass fraction, default 0.05) into hot nitrogen (new input Ignition temperature, default 1500 K), one-step Arrhenius methane chemistry over five species with JANAF thermodynamics and Sutherland transport (data of OpenFOAM's counterFlowFlame2D), laminar finite-rate combustion, one mass-fraction file per species, and `maxCo` at half the user's limit (the flame's expansion overshoots it by 40 percent). Real run on the ORION-written pitzDaily case: the flame lights (T max 2175 K, CO2 0.1372 = what 0.05 methane burns to) and the Courant number stays at 0.72 (limit 1). All nine Case Setup families (the eight listed solvers) now run unedited; see the traceability table 7.4 for what that does not cover. FIXED, found by running every family with every time scheme: `rhoCentralFoam` crashed with Backward or Crank-Nicolson ("Negative initial temperature"), so it and the reacting family always write Euler; `interFoam` stops at once with Backward ("Only Euler and CrankNicolson ddt schemes are supported"), so a Backward choice is written as Euler there.

- PHY-40 and PHY-41 (Passing): two new folded sections of History & Trust. "Compare two states or runs" compares two history states (any two changes that kept a snapshot) or two runs (any two runs that stored their inputs): a state comparison lists each setting that differs with its value in each state, a run comparison lists each input file that was added, removed or changed and, for a text file, the changed lines side by side (`app::state_compare`, `run_control::run_inputs::compare`). A test compares every pair of 10 stored states (55 pairs) with a comparison of the two snapshot files read as text: the listed settings are exactly the ones the files show changed (0 missed, 0 added); another proves the run comparison equals a byte comparison of the two rebuilt input folders. "Comments and bookmarks" adds a comment to any change or names the state after a change; each is one more line of the project's history file (new entry kinds `comment` and `bookmark`, never replayed, never suppressible, and shown as rows of the history table), so all of them are there after a restart (tested by reading the file with a fresh panel). A bookmark name is unique ignoring case, a comment is at most 2000 characters, and a refusal names the fix. Bookmarked states carry their name in the comparison pickers. Checked in the running app (Linux, stub backend). Not done: a bookmark or comment cannot be edited or removed (the history is append-only); runs are compared by input files, not by results.
- MON-01, MON-02, MON-21 (Passing): a real 10,000-iteration pitzDaily run through ORION's own
  `RunSession` (OpenFOAM v2406, `writeInterval 1`, `purgeWrite 5`, a field reader running the
  whole time): 0 of 123,962 panel values differed from the log, 0 of 10,000 points missing, no
  solver write error, 54,782 whole field reads and 0 wrong; a log line reached the session in a
  median 48 ms (worst 611 ms). Opt-in test `real_mon_10000_iterations` (`ORION_REAL_MON=1`).
- MON-20 (Passing, substitute): the low-quality 3D view of a 10-million-cell block draws 57
  frames per second (limit 30) through ORION's mesh pipeline on a software wgpu device
  (lavapipe; full quality 15). MON-10.2 (no peak hidden by thinning) has a 5-million-point test;
  MON-10.1 stays In progress (ORION's share of a frame is about 1 ms, the fill needs a GPU).
  New `gpu_probe` test helper; opt-in with `ORION_REAL_GPU=1`.
  `docs/verification/monitoring-measurements-2026-12-22.md`.
- MON-09 (Passing, substitute): a one-hour run of the monitoring view with 20 variables and about
  5 iterations a second used 3.25 percent of one core (limit 5) and 140 MB at the end (limit 200),
  measured from `/proc/self` without a GPU. Memory grows about 9 KB an iteration, so the limit
  holds up to roughly 22,000 iterations in the hour. Opt-in test
  `test_mon_09_one_hour_run_with_20_variables_cpu_and_memory`; `StubBackend::with_output_generator`. Release builds of the app's tests compile
  again (the audits that need egui's debug-only `style.debug` are debug-build only).
- User guide chapter 40 (studies) now describes the Study design and optimization group, and chapter 20 the New Project "Start from" list; both said these were command-line only. The Branch folder hint no longer shows a half-built name before a value is typed. Checked on screen at 1024 x 768 under a virtual display: the New Project dialog with its template list, the template note, and all five parts of the group open, with no cut-off or overlapping text.
- Bug fixes from the critical review: (1) `orion.exe` is a Windows GUI-subsystem program, so a double-click opens no console window; started from a terminal it attaches to that console and still prints (`console_attach`; a Windows test reads the PE subsystem field and checks that piped output still works). (2) `orion --help` lists the commands in six groups with one plain line each, and no help page, of the program or of a command, shows a requirement or test code (`cli_help`; tests enforce both). (3) README: the "tests fail by design on Linux" sentence is replaced by what is true (0 failures; two offline-only checks named).
- PHY-02 (Passing) and PHY-09 (Passing): `gui/tests/family_audit.rs` reads every Case Setup step (advanced options, force monitoring and probes on) of each of the 10 solver families and finds no control of another family: an LES case shows the SGS model, filter width, inflow turbulence and averaging start and no other family does; a DES case shows the variant and the separated-region inputs; steady and transient RANS, laminar, LES and DES (single-phase incompressible) show no phase-fraction, solid-region, surface-tension, gravity or wall-temperature control, which only the buoyant and free-surface families show. ORION writes no solid-region (conjugate heat transfer) case, so no family shows a solid-region control.
- NUM-11, INT-12, INT-14, PRJ-03, NUM-08, NUM-10 (GUI): the Study panel has one new collapsed group, "Study design and optimization", with five parts that were command-line only: Latin hypercube design (make it, "Use in study" puts the cases into the study matrix as a list of cases, export), Uncertainty and surrogate (mean and variance, surrogate with its leave-one-out error and a prediction at a point, export of the table), Optimization (a program, bounds and a number of evaluations, run on a background thread with progress and Stop, export), Branch a case (one parameter changed, mesh linked, on a background thread) and Compare numerical settings (makes the schemes or turbulence-model cases and queues them; Read comparison writes the table and plot after they run). Each calls the function its command calls (`study_design::search` is now shared by `orion optimize` and the panel). Tests: 11 unit tests (a real evaluator program found the minimum of (x - 3)^2 in 30 evaluations; Stop ends a search; a branch changes one value and links the mesh) and two window tests that press the buttons. Not done: the two-parameter real surrogate check (needs a flapped airfoil mesh), and the GUI picker runs the template files only, not OpenFOAM 11.
- PHY-04 (Passing, OpenFOAM v2406): a new solver family, Transient incompressible DES (`pimpleFoam`), chosen by the Physics answers Incompressible, Transient, DES. The base is the case's turbulence model, restricted to SpalartAllmaras and kOmegaSST (kEpsilon has no DES form: an error names the fix and the model list shows only the two); the variant is DES, DDES (delayed, shielded) or IDDES. It writes the model as `SpalartAllmarasDDES`, `kOmegaSSTIDDES` and so on in `momentumTransport` and v2406's `turbulenceProperties` (`simulationType LES`) with `maxDeltaxyz` (IDDES: `IDDESDelta`), the RANS model's own `nut`, `k`/`omega` or `nuTilda`, `Gauss LUST grad(U)` momentum convection (a chosen first-order upwind is replaced), backward time, a Courant target of 1 or less and a required averaging start time, as LES. Two optional inputs, the separated-region cell size and the shear-layer thickness, give a grey-area warning (never an error) when the cell is over a twentieth of the layer. Real check (`real_phy_04_every_des_variant_runs_and_averages_from_the_chosen_time`, opt-in): SpalartAllmaras and kOmegaSST x DES, DDES, IDDES (6 cases) run unedited on the pitzDaily mesh, the model is read, `UMean` starts at the averaging time, Courant holds the 0.5 target (peak 0.41). Limits help topic for the family; help for the three new inputs. Flagged for review: the 1/20 grey-area ratio is a rule of thumb chosen here; the tutorial's `DEShybrid` convection blend and `DeltaOmegaTilde` delta are not offered (edit the raw dictionaries for them).
- INT-02 (Passing on OpenFOAM v2406): the scripted workflow equals the GUI workflow. Real tests (`--ignored`): `gui::tests::run_pipeline_tests::test_int_02_real_script_run_equals_the_gui_run` runs the pitzDaily template by one press of Run in the app and by `run-script` with no GUI, and every p and U value at the final time (281) is identical (difference 0; `orion compare` prints `max_abs 0e0` for p, U, k, epsilon and nut); `app/tests/real_int_02_no_display.rs` runs `orion run-script --headless` with DISPLAY and WAYLAND_DISPLAY removed and no stdin on the shipped tutorial: it meshes, solves, records the run in the project (`P.runs.json`), then `export-case` and `compare` run with no display too. No requirement change to the script format.
- GEO-15 (Passing): the Geometry screen has an "Edit geometry" section below the 3D view: offset the whole surface by a distance (positive grows the body, negative shrinks it), or add or cut away a tool body (a block, a cylinder or an N-sided prism, set by centre, size, diameter, length and axis) with "Union tool body" and "Subtract tool body". The new `geometry::edit` module builds the shapes, extrudes a profile along an axis, offsets a surface (refused when the result would cross itself or turn inside out) and runs the booleans on a BSP tree on a large-stack thread, welding the result and closing T-junctions so it is one closed surface; bodies over 60,000 triangles are refused with the fix. A cylinder subtracted from a block leaves a hole whose diameter, measured between opposite rim vertices, equals the cylinder's within float rounding (limit 0.01 percent). The edit runs in the background with Cancel, replaces the surface (clearing patch names with a notice) and is undone by Edit > Undo.
- RUN-01 (Passing on OpenFOAM v2406; the OpenFOAM 11 template copy is unit-tested only, because 11 is not installed in the build container): one Run button. The Mesh screen has a "Copy pitzDaily template" button that copies the chosen OpenFOAM's own pitzDaily tutorial (v2406 `incompressible/simpleFoam/pitzDaily`, OpenFOAM 11 `incompressibleFluid/pitzDailySteady`) into an empty case folder through the backend (`cp -r`, nothing shipped with ORION, a folder that holds a case is refused) and opens the Run tab. A press of Run (button, F5, Re-run, Clear and restart) on a case that has a `system/blockMeshDict`, no mesh and no `snappyHexMeshDict` first meshes it with blockMesh and checkMesh on a background thread (the Run screen says so, shows progress and Cancel), then starts the solver by itself when the mesh passes the quality gate; the solver session decomposes, solves and reconstructs. A failed mesh stops the run with the reason and an "Open Mesh" action. Real v2406 tests (`gui::tests::run_pipeline_tests`, `--ignored`): the pitzDaily template on 1 core (7.6 s) and 4 cores (5.5 s) meshes, passes every check, decomposes (4 cores), converges, reconstructs and writes `p` and `U` in the final time with no second click. New `crates/app/src/run_pipeline.rs`.
- PHY-03 (Passing, OpenFOAM v2406) and PHY-13 (Passing): a new solver family, Transient incompressible LES (`pimpleFoam`; OpenFOAM 11 `incompressibleFluid`), chosen by the Physics answers Incompressible, Transient, LES. Case Setup asks for the SGS model (Smagorinsky, WALE, kEqn, dynamicKEqn), the filter width (cubeRootVol, vanDriest), the inflow turbulence (none, or random fluctuations: the inlet `turbulentInlet` scaled by the turbulence intensity) and the averaging start time, which has no default: a blank, non-numeric, negative or not-before-the-end-time value is an error naming the field and the fix, and so is a Courant target above 1 (the time step always follows the Courant target in LES). It writes `momentumTransport` and v2406's `turbulenceProperties` (`simulationType LES`, model, delta with its coefficient blocks), `0/U p nut` (and `0/k` for the one-equation models), central `Gauss linear` momentum convection (a chosen first-order `Gauss upwind` is replaced; `k` uses `limitedLinear 1`), `backward` time by default, and a `fieldAverage` object with `timeStart` = the averaging start and the velocity fluctuations (`prime2Mean`). Real check (`real_phy_03_every_sgs_model_runs_and_averages_from_the_chosen_time`, opt-in): all 4 SGS models x 2 deltas, plus inflow turbulence, run unedited on the pitzDaily mesh; the model is read, `UMean` equals `U` at the averaging start time (so averaging began there), and the Courant number holds the 0.5 target (peak 0.43, except one start-up step of the dynamic model at 1.13 from the uniform start's pressure projection). `dynamicKEqn` needs `filter simple` (found by the real run). The RANS-to-LES change in Change solver family lists what goes (RANS model, wall treatment, iterations, residual targets, relaxation, SIMPLEC, and the turbulence intensity and length scale an LES case does not use) and what comes (SGS model, filter width, inflow, averaging start, time controls); cancelling changes nothing. Five new Limits help topics (the family and the four SGS models). Flagged for review: a Courant target of 1 is allowed as the limit, written as 0.8 times it (PHY-06); random-fluctuation inflow is uncorrelated, so it decays quickly (said in its help).
- PRJ-02 (GUI): the New Project dialog has a "Start from" list (Empty project, External aerodynamics, Internal flow, External flow for icing preparation). A project started from a template has the same case `orion new-case` writes put into its own case folder, and a note under the project buttons names the commands to run (`test_prj_02_new_project_from_a_template_writes_the_case_folder`). No new control on Case Setup. Also split four help-topic sentences over 25 words that failed the UIX-14 scan on develop.
- Case Setup clarity (no feature removed): the workflow bar now ends with a bold "Next: …" line that says what to do next (create a project, import a surface, name the patches, press Mesh, choose the solver family, finish the four steps and press Solve, press Run, look at the result, save). The Study, droplet tracking, pipe flow and advanced physics template tools moved under one closed group, "Studies and add-on tools (optional)", so the wizard no longer scrolls through them; the group remembers its open state. Group headers are now in the keyboard audit (two Settings dialogs could not Tab to theirs; fixed). UIX-41 stays In progress: all screen text is still inline in the code (about 460 widget literals, 530 text constants), so the "outside resource files" check cannot pass yet.
- UIX-15, UIX-16, UIX-10 (Passing): `gui/tests/keyboard_audit.rs` audits Tab reach and the focus mark on 101 screen states (the hover audit's 33 plus every Case Setup step of the 8 solver families with advanced options off and on, and the tour cards) and walks the whole workflow with key events only (face list, naming dialog, Mesh, solver family drop-down, typed values, Solve, F5, Ctrl+1 to Ctrl+5, Ctrl+S; 0 pointer events). That test found that face rows below the first seven could not be reached by keyboard (the list draws only the rows in view): Up and Down now walk the list and scroll it. The 200 percent text scan now covers the 101 states and, unlike before, applies the app's style and the text size to the dialogs and run screens too; that found the plots' x axis title overlapping tick labels at larger text (the axis height now follows the text size, and iteration axes show whole numbers only, which also removed a clipped "3.1" tick at 100 percent) and the All settings value field clipping "Follow system". Looking at the running app also showed the turned y axis title ("Initial residual (log scale)") printed over the tick labels ("1e-3") at 100 percent, which the scan cannot see because it skips turned text: the y axis is now wide enough for both. `gui/tests/terminology_audit.rs` checks one word per action across the native menus, the palette, the Model Tree and 3D view menus, every icon label and every button, checkbox and link of the 101 states (20 verb pairs; one icon, one label).
- BAS-08 (In progress): `gui/tests/frame_time_audit.rs` times every frame of the whole window (with tessellation) during a 1,000,000-triangle STL import, a mesh run and a 10,000-sample monitored solve. On develop with the GEO-16 background pick scene the slowest frame is 77 ms for the import (the first one after it), 9 ms for meshing and 46 ms for solving, in a debug build; before GEO-16 the first frame after the import took 9.4 s (pick scene, measurements and preview box on the UI thread). The test's limit is 250 ms in a debug build and the required 50 ms in a release build; the app crate's tests cannot be built in release (egui's `Style::debug` is debug-only), so the 50 ms check has not run, and no GPU is available. Stays In progress until it does (flagged for review)
- GEO-14 (Passing, GPU frame rate for review): the Geometry screen's 3D view has a "Clip plane" section: show the plane, choose its axis (X, Y or Z), slide its position, and cut away either side. The viewport shader drops every fragment on the cut side (`ClipPlane`), and the model's section by the plane is drawn as an outline: a plane through the middle of a sphere shows one closed circle of the sphere's radius (`test_geo_14_plane_through_a_spheres_centre_is_a_circle`, `test_geo_14_clip_plane_through_a_sphere_shows_a_circle`). `geometry::section::SectionIndex` lists the triangles by slab along the axis so a plane move looks at one slab: on a 5,242,880-triangle sphere a move costs 1.4 ms on average (`geo_14_section_speed`, ignored, release), and the index takes 0.28 s once per axis. The viewport shader is checked as valid WGSL with naga (new dev-dependency `naga 0.20`, already in the build through wgpu). Not done: a cap over the cut (the inside shows through) and clipping in the Post-Processing views.
- UIX-03 (Passing): `gui/tests/family_audit.rs` now checks, for each of the 8 solver families on all four Case Setup steps (advanced options, force monitoring and probes on, tall window), that the family shows the controls that are its own (iteration targets and relaxation for steady, end time and write interval for transient, turbulence inputs unless laminar, freestream gas state for compressible, gravity for buoyant and free-surface, wall temperature for buoyant only) and none that belong to another family (15 control words, 50+ shown and 40+ absent).
- UIX-05 (Passing): five help topics for the modules that had none: "How ORION works with OpenFOAM", "Everyday behaviour", "Projects, cases and export", "Advanced physics templates", "Exchanging data with other tools". `test_uix_05_a_topic_for_each_of_the_14_spec_modules` maps the 14 modules of spec A.2 (Sections 2 to 15) to a topic and finds each by a term in under 200 ms.
- PRJ-02: case templates. `orion new-case <case> --template external-aero|internal-flow|icing-prep` writes a complete, runnable case (mesh, fields, schemes, solver settings; the icing template also writes `droplets.json`). Each meshes and runs to the end on OpenFOAM v2406 with no edit (`real_case_templates`; `docs/case-templates.md`). `orion droplet-case` on a copy of a solved `simpleFoam` case now makes the copy a transient tracking case (controlDict, Euler schemes, `T`), which it did not before, so a steady flow case could not be tracked without editing.
- UIX-41.3 (UIX-41 stays In progress): real test `test_uix_41_real_run_in_a_folder_with_non_ascii_characters` meshes, solves (30 iterations) and restarts the steady pitzDaily in folders named `ÄÖÜäöüéèçñ日本語Ω` and `ÄÖÜäöüéèçñ 日本語Ω` (10 or more non-ASCII characters, once with a space) on OpenFOAM v2406 and 11: 0 failures. Still open: UIX-41.1 (no user-visible string literal outside resource files) and UIX-41.2 (test language 40 percent longer).
- REL-11 and REL-17 (Passing): real-solver tests (`test_rel_11_real_solver_survives_the_app_and_reattach_has_no_gap`, `test_rel_17_real_each_close_choice_leaves_a_restartable_case` in `run-control/tests/real_solvers.rs`, both versions; `ORION_REAL_ONLY=2406` or `11` limits a run to one). REL-11: pitzDaily started detached, the app side of the connection killed at once, the solver keeps writing, `RunSession::reattach` shows residuals again after 0.02 s (limit 5 s) and the 700 residual points equal the 700 iterations in the solver log. REL-17: keep running (reconnects, still running), stop with a final write (the time directory is the last iteration reached) and stop now (newest time is the last regular write) each leave a case that restarts and runs on, on OpenFOAM v2406 and 11. Measured on Linux with a `wsl.exe` stand-in; the Windows/WSL2 timing is for the nightly run.
- REL-06 (In progress): when Windows ends the session, ORION agrees but holds the shutdown with a block reason ("ORION is saving a recovery copy of your project."), writes the recovery copy of the open project's unsaved changes at once (ignoring the autosave interval), finishes the pending writes, and lets Windows go on (`session_end.rs`). The lock file stays, so the next launch offers the recovery copy as after any forced stop. Tested on Linux through the frame path and on Windows with a real `WM_QUERYENDSESSION`; a real forced shutdown with a solve is not run yet.
- NUM-18 (Passing for its pass criterion): `orion symmetry-check CASE [--normal y] [--point 0,0,0] [--tolerance 0.5] [--patches a,b]` splits the wall faces by a mirror plane, adds up the pressure and viscous force on each half, and prints the two forces, the ratio of their magnitudes, the difference between one force and the mirror image of the other, and the area ratio. A result inside the tolerance on both the ratio and the mirrored difference is symmetric (exit 0); anything else reports `ASYMMETRIC: ... A symmetric setup gave an asymmetric result` with the usual causes (exit 1). The mirrored difference counts as well as the ratio because a force that has only turned (a 3 degree inflow angle) keeps a ratio of 0.995 but differs from its mirror image by 2.9 percent. Real OpenFOAM v2406 check (`real_num_18_symmetric_cylinder_has_a_left_right_force_ratio_of_one`, opt-in): a steady laminar cylinder at Re 20 on a mesh symmetric about y = 0 (Cd 2.079, published 2.05 to 2.09) gives an upper to lower force ratio of 1.000000 and a mirrored difference of 0.0000 percent (limit 0.5); the same case at a 3 degree inflow angle is found asymmetric (ratio 0.99506, mirrored difference 2.86 percent). NOT DONE: the periodicity half of the requirement text (a check of cyclic patch pairs); flagged for Benny's review. OpenFOAM 11 not run here.
- UIX-27 (Passing): `gui/tests/rebind_audit.rs` rebinds 20 commands (workflow tabs, view, theme, toggles) through the keymap, restarts the app, and presses each new shortcut: each runs exactly its own command and the old default no longer does (20 of 20).
- UIX-24 (Passing): `gui/tests/graphics_contrast_scan.rs` scans every icon stroke of every walked screen state in both themes against the fill behind it (3:1) and every plot line colour against the plot background; with the existing text, border, focus ring and 3D viewport token checks the 20-screen scope is covered. UIX-25 (Passing): the 100-token, 10-token-change, under-1-second, 20-invalid-file and round-trip tests already met every row; the status was stale.
- Downloadable examples and a quick-start video (docs/examples, user guide chapter "Downloadable examples and video tutorials"): `orion-example-airfoil-polar.zip` (2D NACA 0012, 14,000-cell mesh, a 0 to 8 degree sweep run headless, verified polar CL 0.0000 / 0.2041 / 0.4054 / 0.5959 / 0.7629; unzipped and re-run with real OpenFOAM v2406 it gave the same CL, CD and Cm to every digit), `orion-example-quickstart.zip` (the box STL, settings and expected results) and `orion-quickstart.mp4` (about 3.5 minutes; a real screen recording of the Linux build in a virtual display, so window chrome differs from Windows). `docs/examples/package.py` rebuilds the ZIPs; the opt-in test `real_examples` rebuilds the airfoil example. Found while making them: `orion --headless sweep.toml` with a bare file name and the project beside it failed ("the project folder 'the folder' does not exist", FIXED), and a 2D airfoil mesh in the x-y plane gives CL 0 at every angle because ORION turns the inflow in the x-z plane, so `orion airfoil-grid` has a new `--plane xz` option. The GUI cannot build a 2D x-z airfoil or an angle sweep by itself yet.
- GEO-16 (Passing, GPU frame rate for review): a 10,008,338-triangle binary STL imports (read plus the watertight, non-manifold and self-intersection checks) in 7.4 s using 2.0 GB at the peak (limits 20 s and 3 GB); the read alone is 2.6 s. Measured by `geometry/tests/geo_16_ten_million_triangles.rs` and `test_geo_16_ten_million_triangles_import_within_limits_and_frames_stay_at_30_fps` (both ignored by default; release build, Linux). What changed to get there: the watertight report counts edges by sorting integers instead of hashing them and spreads the self-intersection cells over the cores (14 s -> 3.6 s); the Geometry screen no longer measures the model's bounding box on every frame (60 ms -> 2.6 ms a frame); the picking data, the 3D view's vertex data and the measurements of a model over 200,000 triangles are built on a background thread (the UI froze for 34 s before), and the picking data uses sorted edges instead of a map of vectors (33 s -> 5 s); the viewport draws at most 5 million triangles of a bigger model, as an even sample. The 30 frames per second figure is the app's own work per frame (no GPU here): see section 7.4 of the traceability table. Known gap: picking a face by ray still tests every triangle, about a second on 10 million.
- VER-04 (In progress): `app/tests/ver_04_kill_trials.rs` kills a child process with SIGKILL at random moments and checks what it left. Editing (1,000 kills, `--ignored`; 60 by default): a child edits a project state every millisecond, autosaves through ORION's own `BackgroundWriter` and saves the project file; every time `autosave::recover` returns a whole project with no damage note and every edit older than the autosave interval (scaled from 60 s to 30 ms, plus 250 ms of slack) is in it (worst loss 46 ms). Solving (60 kills of a real v2406 `simpleFoam` on ORION's pitzDaily, write interval 20): the newest whole written time is never more than one write interval behind the last logged iteration (worst 20), and Resume (`set_aside_incomplete_times`, `apply_restart` Latest) continues from it to `End`. The first run found that a kill during a write leaves a cut-off time (U partly written, p, k, epsilon missing) that OpenFOAM cannot start from; Resume already sets such a time aside (REL-14), so the test does the same first. Meshing (30 kills of `blockMesh`, 512,000 cells): a project file stays byte-identical and the same command always makes a mesh that passes `checkMesh`. Still open: killing the real GUI executable, and snappyHexMesh kills. Flagged for review: VER-04 stays In progress until Benny accepts the scaled autosave interval
- NUM-16 (Passing): `orion flow-balance CASE --force-direction x|y|z|dx,dy,dz [--force-method surface|momentum]` compares the force on the walls along a direction by both methods: the pressure part and the viscous part of the surface integral, their total, the total by the momentum balance (minus the momentum flux out and the pressure force of the open and symmetry patches), the difference in percent, and the total by the method you select (`post_processing::domain_balance::MomentumBalance::force_comparison`). Real OpenFOAM v2406 check (`real_num_16_flat_plate_momentum_balance_drag_equals_the_surface_drag`, opt-in): a laminar flat plate at Re_L 1e4 (13,000 cells, 2D, symmetry top) converged with `simpleFoam`: drag by surface integral 7.2100e-4 N (per 0.1 m width), by momentum balance 7.2100e-4 N, difference 0.000 percent (limit 3); Blasius gives 6.64e-4 N, so the surface drag is 8.6 percent above it (blockage by the symmetry top and the leading edge; shown for information). The two methods agree to the solver's convergence because a finite-volume solution conserves momentum exactly: the check proves the force path (area vectors, wall shear sign, open-patch fluxes), not the physics of the model. OpenFOAM 11 not run here. The GUI has no force-comparison view yet.
- PRJ-10 and PRJ-11 (Passing): notes and tags on a project, on a study case and on a run (`NAME.notes.json` beside the project file, copied by Save As and carried by a zip; a note up to 20,000 characters, a tag up to 40 without commas, 50 per item), and a search over a folder's projects, cases and runs by words (name, label, id, tags and notes), tag, solver (the `application` of the item's `controlDict`), day range (the project file's last save, the case record, the run's start) and kind. `orion note DIR NAME [--on project|case:case-004|run:run-1] [--text T] [--add-tag T] [--remove-tag T]` and `orion search DIR [--text W] [--tag T] [--solver S] [--since D] [--until D] [--kind K]` (separate processes: the notes are still there), and History & Trust > "Notes, tags and search" (a "Note on" picker listing the project, its cases and its runs, the tag chips, and a search form with its result list). A search over 100 cases with its index built from the files takes a few milliseconds (test limit 200 ms).
- UIX-23 (Passing; real Windows unverified, see traceability 7.4): `gui/tests/theme_switch_audit.rs` makes 20 dark/light switches (10 through Settings, 10 through the command palette) and 10 simulated Windows theme changes in follow-system mode; each draws the new colours on the next frame, in under 10 ms, with the open tab unchanged.
- UIX-32 (Passing): `gui/tests/button_audit.rs` reads every button of the 30+ walked screen states (about 420) and checks each has a text label of 3 words or fewer, shows a tooltip in under 500 ms in compact mode, and that no button literal or label constant in the source has more than 3 words. Labels shortened to fit: "Export residual plot…", "Export coefficients (CSV)…", "Export coefficient plot…", "Export continuity (CSV)…", "Export continuity plot…", "Export range (CSV)…", "Export range plot…", "Export animation…", "Export study animation…", "Export cell values…", "Export FAA report…", "Import design point…", "Load measured data…", "Merge another study…", "Use measured data", "Add AMI zone", "Name as patch…", "Apply to solver", "Link to claim", "Reset solver controls", "Pick plane centre", "Use setup values", "Apply axes", "Roll back here", "Set first layer", "Relative layer size", "Re-run same dictionaries", "Open Settings", "Open Mesh Workspace". The "?" help buttons are named "Help on <option>" and sit beside that option's own label. File types and longer explanations stay in the tooltips.
- UIX-37 (Passing): `gui/tests/panel_options_audit.rs` reads each walked screen: at most 12 settings sit outside an open collapsible section (Case Setup's boundary-conditions step had 19 and its numerics step 18, Settings > Shortcuts had 18; they are now grouped: Inflow and fluid, Force monitoring, Function objects, Turbulence model, Numerical schemes, Solver controls, Linear solvers, Initial conditions, and the shortcuts by menu), no advanced option of `options.csv` is painted by default, and 20 or more options painted on screen are still found by typing their names in the panel search.
- RUN-06 (Passing): decomposition quality preview. Run & Monitor > Parallel run has a "Preview decomposition" button that splits a scratch copy of the mesh with the chosen method and core count (the case is not touched) and shows the cells on each processor, the load imbalance (busiest processor above the average, in percent; over 10 percent adds a warning), and the faces at processor boundaries; a case that is already decomposed shows the same from its `processorN` folders. `orion decomposition-preview CASE --cores N [--method scotch|simple|hierarchical]` prints the same on stdout. Real check on OpenFOAM v2406 (`real_run_06_decomposition_preview`, opt-in): pitzDaily with every method on 2, 3, 4 and 8 cores; the preview's imbalance equals the independent count from `constant/cellDecomposition` (written by `decomposePar -cellDist`) and the value `decomposePar` prints itself, largest difference 0.00015 points (limit 1). The simple method on 8 cores gives 102 percent imbalance (one processor has 1 cell), which the preview now makes visible before a run. The OpenFOAM 11 half runs only in the Windows nightly.
- ARC-07 (Passing, OpenFOAM v2406): real test `real_arc07_an_orion_made_case_runs_unedited_from_a_plain_terminal` has Case Setup write the pitzDaily case (steady incompressible RANS) over blockMesh's mesh, exports it with `export_case` (what `orion export-case` does), checks that no exported file is hidden, a lock file or read-only and that the control, scheme, solution and field files are plain OpenFOAM dictionaries, then runs `simpleFoam` unedited from a bare shell that only sources OpenFOAM's bashrc (it ends with `End`, no `FOAM FATAL`) and the exported `Allrun` unedited on a second export. 12.7 s on 4 cores
- ARC-05 (Passing): `test_arc_05_gui_input_delay_stays_under_100_ms_and_a_stopped_solver_shows_a_failure_state` handles an input event in every frame of a 60-poll run and measures each frame (slowest 6.4 ms against the 100 ms limit), then the solver process ends with code 139: the failure banner and Retry show, and the next input frame takes 2.5 ms. The solver is the stub backend; the same check with a real solver on Windows is not run (flagged for review)
- VER-02 (In progress): `cargo run -p spec-check -- p0-coverage` (the traceability script) lists the P0 requirements that no test cites by ID in a test name, doc comment or test-file header (29 of 190 now); `spec-check/tests/p0_coverage.rs` fails when a P0 requirement outside its documented waiver list has no citing test. Each waiver names its reason (reference machine, Windows only, or tests that cite only their TOR id). The 60-minute CI run time is not measured yet
- PHY-13 (In progress): Case Setup's first step has a "Change solver family" control. Picking a family changes nothing: a panel lists the settings the new family removes, the settings it adds (with their starting value), the settings whose value changes, and the case files that would be removed and added (once the case validates); Apply makes the change (family and Physics answers; the user's values for shared settings, such as viscosity and length scale, are kept, and only the gas and gravity inputs a new family needs are filled with their declared defaults), Cancel or Escape leaves the case exactly as it was (tests compare the whole wizard state). Still open: the RANS to LES example needs the LES family (PHY-03).
- NUM-15 (Passing): the credibility record of a run now lists the mesh checks (the mesh's checkMesh rows: how many passed and which failed), the mesh and iterative convergence (the convergence report), the uncertainty (coefficients with a combined numerical uncertainty), the code verification basis and the validation basis, and the validation comparison (a measured-data set loaded in Study Results), seven items in all. A missing item reads `Not Done` with the next action, and fills in when its evidence arrives (a re-mesh, a study, a loaded CSV) without reopening the record. Library: `credibility::build_record_with` and `RunEvidence`.
- PHY-14 (Passing): real test `real_phy_14_the_solver_accepts_every_offered_condition_type` writes every velocity and pressure boundary-condition type Case Setup offers, chosen for the outlet, for each non-density-based solver family (simpleFoam, pimpleFoam, rhoSimpleFoam, rhoPimpleFoam, icoFoam, buoyantPimpleFoam; 57 combinations) and runs OpenFOAM v2406 unedited. It found two bugs in the compressible families, both fixed: with no patch fixing the pressure (zeroGradient everywhere) rhoSimpleFoam stopped with "Unable to set reference cell for field p" (now `pRefCell 0; pRefValue <freestream p>` is written), and rhoPimpleFoam stopped on `pMaxFactor` ("reference pressure cannot be evaluated from the boundary conditions"; now absolute `pMin`/`pMax` of 0.1 and 2 times the freestream pressure, the same values `pMinFactor`/`pMaxFactor` gave in the usual case).
- PHY-35 (Passing): `phy_35_history` runs 200 scripted edits (domain, base cell size, mesh stage switches, polyhedral cells, material point, and Case Setup inlet-velocity entries, chosen by a seeded generator) through `state_history::changes` and the history file, then reads the file back as a restart would: all 200 entries are there, in order, each with the field, the old value and the new value the script set, and its time. Edits made within one unsaved interaction still merge into one entry, as before.
- PRJ-01 (Passing): FIXED a defect found by the new zip test: the Run History keeps each run's case folder and log as absolute paths, so a project folder that was zipped and opened elsewhere lost its run records' links (the logs and case folders named the old machine). Opening a project now points records that name the project's own `<name>.case` or `<name>.study` folder (written with either path separator) at the folder it is open in, and saves the run history that way (`save_as::relocate_run_history`). Test `test_prj_01_a_zipped_project_folder_opens_complete_in_another_place`: a project with a case, a converged run, a saved edit and its change history and snapshots is zipped (`zip`/`unzip`), the original folder deleted, the zip unpacked elsewhere and opened: 0 files missing, state, change history, snapshots and run record all as before, and no file names the old folder. A project is its files in one folder (`<name>.orion.json`, `<name>.case`, history, snapshots, versions, studies): zip that folder, which also carries any other project saved in it.
- PRJ-07 (Passing, OpenFOAM v2406): real tests `real_prj_07_pitzdaily_exported_runs_from_a_plain_terminal_with_the_same_residuals` (OpenFOAM's pitzDaily tutorial, 1,405 residual lines) and `real_prj_07_exported_case_runs_from_a_plain_terminal_with_the_same_residuals` (laminar NACA 0012, 339): the case is solved through the GUI's run queue (one core), exported with `case_export::export_case`, and the exported folder is run by `./Allrun` in a plain bash with only OpenFOAM's bashrc sourced: every `Solving for` line (initial and final residual and iteration count of every field at every iteration) of the two logs is identical. Not repeated on OpenFOAM 11.
- PHY-17 (Passing): real test `real_phy_17_mapped_start_has_lower_initial_residuals_than_uniform` solves pitzDaily (12,225 cells) with ORION's case, refines the mesh once in x and y (48,900 cells) and starts the fine case twice from ORION's writer: uniform, and mapped from the coarse solution with the same `mapFields` command the run uses. On OpenFOAM v2406 the first iteration's summed Ux+Uy+p initial residual is 3.0 uniform and 0.85 mapped, and mapped stays lower over the first five iterations (sum 3.5 vs 7.1).
- PHY-20 and PHY-21 (Passing): two real-solver checks on OpenFOAM v2406. `real_phy_20_flat_plate_force_coefficients_equal_the_analytic_values` writes the force coefficients with ORION's own `append_force_coeffs_function_object` for a plane Couette flat plate (reference area 2, length 2, moment centre (0.5, 0, 0.25), freestream speed, density, reference pressure) and gets Cd, Cl and CmPitch equal to the analytic `rho nu U / h`, gauge-pressure and moment values to 1e-9 percent (limit 1). `real_phy_21_every_function_object_gives_output` writes forces, force coefficients, probes, residuals, field averaging, surface sampling, field min/max and surface averages through Case Setup for pimpleFoam and simpleFoam on pitzDaily: each object is in controlDict and leaves output (`postProcessing/...`, and `UMean` in the last time folder).
- PHY-18 and PHY-19 (Passing): real test `real_phy_18_19_every_preset_runs_on_every_family` writes each scheme preset (Robust, Balanced, Accurate) and each linear-solver preset (Standard, Krylov, Tight) of Case Setup for every solver family (simpleFoam, pimpleFoam, rhoSimpleFoam, rhoPimpleFoam, icoFoam; 25 combinations) on the blockMesh'd pitzDaily and runs OpenFOAM v2406 unedited: every run reaches its end with no fatal error and no NaN in the log (about 12 minutes, opt-in with `ORION_PHY10_BASE`). The pitzDaily tutorial's `#includeFunc streamlines` must be removed from the base case's controlDict for the laminar family (it names `k`).
- NUM-11 (Passing): `orion lhs-design --var alpha=-2:8 --var speed=normal:40:2 --samples 100 --seed 1 --out design.csv` writes a Latin hypercube design (uniform or normal parameters; every probability stratum used once, columns decorrelated, the sample has exactly each parameter's mean and variance, same seed same file; `study::sampling`, also as an explicit-list `StudyMatrix`). `orion propagate-uncertainty STUDY --coefficient Cd` gives the mean, variance and standard deviation of a coefficient over the study's finished cases. Linear test function (y = 3 + 2 x1 - 4 x2 + x3): mean and variance within 2 % of the analytic values for 50 seeds at 100 samples. Real v2406 check (`real_num_11_int_14_lhs_study_propagates_and_a_surrogate_predicts_held_out_cases`, laminar NACA 0012, 12 LHS angles 0-4 degrees through the study runner, against Simpson's rule over a 41-angle dense sweep): mean Cl 0.093960 vs 0.093696 (0.28 %), variance 0.002618 vs 0.002611 (0.28 %). No Study-panel "Latin hypercube" option yet.
- INT-12 (Passing, CLI + library): `orion optimize --var alpha=-5:5 --evaluator PROGRAM [--evaluator-arg A] --evals 20 [--tolerance T] [--tool PROGRAM [--tool-arg A]] [--out FILE]` runs the evaluator (parameters as `NAME=VALUE` arguments, objective as the last output line) at the points a search proposes and prints every evaluation and the best as CSV. The search is ORION's bounded Nelder-Mead, or any external optimizer or design-of-experiments program that talks JSON lines on its standard input and output (`study::optimize` documents the protocol; no shell is involved). Reference function with known minimum: found within 0.15 of each parameter in 20 evaluations. Real v2406 check (`real_int_12_optimizer_finds_the_known_minimum_on_the_real_solver_in_20_evaluations`): 20 real simpleFoam runs to find the angle at which the laminar NACA 0012 has Cl 0.10; known minimum 2.0654 degrees (from a dense sweep), built-in search 2.0656, an external golden-section script 2.0588, both within 0.05 degree. Not wired to the Study panel; the evaluator is a program the user supplies (a script around `orion branch-case` and `run-script` makes a case evaluator).
- INT-14 (Passing, CLI + library): `orion surrogate STUDY --coefficient Cl [--params alpha,flap] [--at alpha=3,flap=7] [--table FILE]` builds a surrogate table of a coefficient over the study's varied parameters (`study::surrogate`: cubic radial basis interpolation with a linear trend, exact for linear data, any layout of cases) and prints its model error (leave one out, as a percent of the coefficient's range and of the case's own value, exact closed form checked against refitting) and the value at a point (an extrapolation is labelled as one). Analytic lift table over angle of attack and flap angle: held-out cases within 2 %. Real v2406 check (same test as NUM-11): a surrogate of the 12 LHS cases predicts the 33 dense-sweep cases inside its range (none in the fit) to within 0.03 %, its leave-one-out error being 0.29 % of range. The real check is lift against angle of attack only; a flap needs a flapped-airfoil mesh, so the two-parameter table is checked on the analytic function.
- UIX-09 (Passing): the rotating (MRF) zone is now drawn in the 3D view as its cylinder (axis through the origin, centred, radius and extent as typed), and a closed-surface refinement zone is drawn as its file's bounds; `gui/tests/zone_display_audit.rs` measures each zone type's drawn size and position against what was typed (within 0.01 percent).
- UIX-34 (Passing): `gui/tests/menu_audit.rs` opens the right-click menu of every Model Tree object type plus the 3D view's 7 objects (22 types) in under 100 ms, each listing a command; a run row's menu now also has "Open Run & Monitor" (it had only the solver-log entry, disabled when no log exists).
- UIX-35 (still In progress: no real 10-million-cell motorBike result here): `gui/tests/query_audit.rs` picks 10 known points of a solved case and checks the coordinates (within 0.001 mm) and the p and U cell values (within 0.01 percent of the case file).
- UIX-18 (still In progress: no real grey-scale screenshot review): residual lines now differ in lightness (and, past 4 lines, in dashed or dotted style) in both themes (`plot_series::residual_line`), audited in `gui/tests/greyscale_audit.rs`.
- GEO-01, GEO-03, GEO-07, GEO-08, GEO-09, GEO-11, GEO-12, GEO-17 (Passing): geometry import and repair land together. GEO-01: a 1,002,528-triangle binary STL loads in 0.19 s (optimised build, limit 3 s) with the header's exact triangle count (`geometry/tests/geo_01_million_triangles.rs`). GEO-03: OBJ and PLY (ASCII and binary) read natively, IGES through the `orion-step` helper; the import dialog and routing list all formats. GEO-07: repair also welds vertices, removes degenerate and duplicate triangles and fixes winding, and the report counts each. GEO-11: Geometry screen "Measure" section (size, surface area, enclosed volume, distance A-B and angle A-B-C from picked points). GEO-09: "Face selection" mode (one face, connected surface, or by feature angle). GEO-12: domain shape Box, Cylinder (O-grid) or Half-space (symmetry plane); real blockMesh and checkMesh pass for all three on OpenFOAM v2406. GEO-08: ten named face groups export as ten `solid` regions in `geometry.stl` and ten `patchInfo` entries in `snappyHexMeshDict` (`meshing/tests/geo_08_ten_face_groups.rs`). GEO-17: 50 chained geometry edits undone and redone give zero project-state mismatches (`test_geo_17_fifty_chained_edits_undo_and_redo_with_no_state_mismatch`). The Measure section and Face selection control sit below the preview so the preview stays inside the viewport panel.
- VER-18 (Passing): project files now carry `"format_version"` (1; files without it count as version 0, which covers every earlier released format). Opening a project whose file is older than the current format, or still has the StokesFOAM name, first copies the file byte for byte to `<project folder>/backups/<file name>.v<old version>-<UTC YYYYMMDDTHHMMSSZ>.bak` (an existing backup is never overwritten) and only then renames/migrates it. If the backup cannot be written the project is not opened or migrated, and the banner says to free disk space or make the folder writable. Tests `test_ver_18_*` open the golden project of each earlier format (7c0afdb, e6505f1), check the backup is identical before the migrated file exists, and cover the current-format, no-overwrite and backup-failure cases.
- VER-19 (In progress): reproducible build recipe `scripts/reproducible-build.ps1` / `.sh` (path remapping for source, cargo and toolchain directories, commit-derived `ORION_BUILD_ID` and `SOURCE_DATE_EPOCH`, MSVC `/Brepro` and `/PDBALTPATH`, `--locked`) and the on-demand workflow `.github/workflows/reproducible.yml` that builds `orion.exe` on two Windows machines from different directories and fails if the SHA-256 differs. Two Linux builds from different directories give the same hash (`docs/reproducible-build.md`). The Windows two-machine run has not been done yet.
- MSH-34 (In progress, 5 patterns): the Mesh Workspace's Suggested Fix rule table grows from one documented failure pattern to five, each with a remedy that "Apply and Re-mesh" writes to `snappyHexMeshDict` (new `MeshSettings::tuning`, older projects load ORION's old values): (1) non-orthogonality at a sharp feature -> one more feature level; (2) skewed cells at the surface -> more patch smoothing (`nSmoothPatch`); (3) "Did not successfully snap mesh" -> more snap iterations (`nSolveIter`/`nRelaxIter`/`nFeatureSnapIter`, at least 60/10/20); (4) layer coverage under 95 % with layers removed by the layer quality check -> relaxed quality controls for layers (`nRelaxedIter 0` and a `relaxed` block that relaxes only twist, determinant, interpolation weight and concavity, never the gate's non-orthogonality, skewness or volume ratio); (5) faces already left out in the first layer iteration -> layer relaxation (`featureAngle` 60 -> 130 -> 180, `nRelaxIter` + 2). The log-based rules now apply even when every quality check passed. Real test `real_msh34_suggested_fix` (`ORION_REAL_MSH34=1`, about 70 s on v2406) reproduces patterns 1, 3, 4 and 5 and re-meshes with the remedy: non-orthogonal cells 8 -> 0, snap warning gone, layer coverage 88.3 % -> 94.9 % and 91.4 % -> 93.4 %, quality gate still passing. FINDING: the OpenFOAM tutorials' `nRelaxedIter 20` never takes effect in these runs (v2406 stops adding layers after 4 to 6 iterations), and raising the layer `featureAngle` lowered the coverage on a star-shaped body (94.9 % -> 93.7 %) where the faces were lost to quality, not to corners; the rules tell the two apart from the first iteration's extruded share. Pattern 2 is not yet reproduced on a real mesh.
- MIL-14 / FAA-09 (Passing): the installer workflow now makes the tool qualification kit from the release's own `cargo test` run (`ORION-<v>-tool-qualification-kit.md`, `ORION-<v>-test-results.txt`) before the MIL-14 release package, and the version description lists both with their SHA-256. Checked here on a real Linux release build: `orion version-description` over the binary, the kit made from a whole-workspace test run (2554 results; 4 functions, 15/10/12/15 test cases, 0 failed) and the results file gives hashes equal to `sha256sum` of each file. The Windows workflow itself has not been dispatched from here: run Actions > Windows installer once to see the release package on a runner.
- MIL-06 (Passing): a real pitzDaily evidence package is imported into a clean folder and run again by a separate process with a scrubbed environment (`env -i`, another HOME and TMPDIR): the 29 manifest hashes match, the imported inputs hash equals the original's, `blockMesh` makes the same mesh again, and Cd 0.2150644, Cl -0.4012898, CmPitch 7.737672 are identical after 281 iterations in both runs (limit 1e-6 relative). Test `real_mil06_second_machine` (opt-in). A second physical machine was not available: same container, solver build and CPU, so this shows the package is self-contained, not cross-hardware equality. Flagged for review.
- MSH-08 (Passing): a test sets a base cell size that gives a 10-million-cell background grid (296 x 192 x 193 = 10,968,576 cells, 104.7 mm, within 1 % of the setting on every axis) and measures the whole preview (grid text, grid lines, one drawn frame of the Mesh Workspace) at 13 ms, against the 5 s limit; the grid is counted, not built. Decisions taken for MSH-17.1 and the y-plus convention are listed for Benny's review in `docs/traceability-table.md` 7.4.
- MIL-10 (Passing): the flow-condition calculator offers a tropical and a polar atmosphere beside the standard, hot and cold ones. MIL-HDBK-310 has no tropical or polar profile, so they are the AFGL reference atmospheres 1 (tropical, 15 N annual) and 5 (subarctic winter, 60 N January) of AFGL-TR-86-0110, 0 to 50 km, named as substitutes in the model name. Flagged for Benny's review in `docs/atmospheres.md`.
- MIL-03 / MIL-07 (Passing): every exported plot image and data table carries the configuration identity (ORION version and build, OpenFOAM, WSL2 distribution, SHA-256 of the case inputs) and the project's handling marking. New `export_stamp` module: CSV tables get `# ` lines at the top (and the CUI banner at the bottom); PNG images get a text strip under the picture and `ORION-identity` / `ORION-marking` text chunks; VTK files get an XML comment. Covers the run-monitoring plots, line plot, 3D view and animation frames, cell values and VTK, the study cases, results, derivatives, differences and merged tables, and `orion export-loads` / `export-alder`. A study's inputs hash covers every case folder, so one changed character in any case changes it. The study merge still reads stamped tables.
- FAA-08 (Passing): the evidence package is readable without ORION. `evidence_package::scan_open_formats` checks that every file is in an open, documented format (text, JSON, CSV, VTK legacy ASCII, PNG, PDF, gzip, binary STL, OpenFOAM binary) and that `README.txt` lists each file with its format; the export now writes that per-file listing, the run's force coefficient table (`results/force-coefficients/`) and `case/case.foam` (the file ParaView opens). Real test on pitzDaily (v2406): 30 files, 0 closed; the force coefficients (Cd 0.2151, Cl -0.4013, CmPitch 7.738 at iteration 281), the 12225-cell mesh (also through `checkMesh` and `foamToVTK -legacy -ascii`) and the solver settings are read from the package with `std` only. `ORION_OPENFOAM_BASHRC=… cargo test -p app --test real_faa08_evidence_package -- --ignored --nocapture`.
- MIL-01 (Passing): a real pitzDaily mesh study (3 meshes: 12225, 24250 and 48900 cells; GCI of Cd 1.65 %, Cl 12.5 %, Cm 7.1 %) gives a V&V report with a section for each of the 8 DoDI 5000.61 items: 7 filled, 1 (acceptability criteria) marked `Not provided.`, 0 left out. `ORION_OPENFOAM_BASHRC=… cargo test -p app --test real_mil01_mesh_study -- --ignored --nocapture`.
- PHY-06 (Passing): Case Setup asks for the time scheme of a transient family (Euler, Backward, Crank-Nicolson 0.9) and writes it as `ddtSchemes default`; it is recorded in the change history, saved with the project (older projects load Euler) and listed in the review. Real v2406 pitzDaily runs of pimpleFoam and rhoPimpleFoam with each scheme end at the end time and stay under the Courant limit 1 (0.76 to 0.85). FINDING: with Backward, rhoPimpleFoam's start-up pressure wave made a step jump to 2.2 times `maxCo` (1.78 at `maxCo` 0.8), so a second-order scheme on the compressible family writes half the usual `maxCo` share (0.82). PHY-06.1 (Courant limit holds on the real solver): the wizard's transient families (pimpleFoam, rhoPimpleFoam) now write `maxCo` as 80 percent of the user's Courant limit and, with an adjustable step, start `deltaT` at a fifth of the user's step. On OpenFOAM v2406 pitzDaily the largest Courant number was 1.04 (pimpleFoam) and 1.12 (rhoPimpleFoam) at limit 1, and the first step alone (a uniform start projected to a pressure-consistent field, 4 to 5 times the peak velocity the step size was based on) was the overshoot; now 0.81 and 0.85 at limit 1, 0.40 and 0.42 at limit 0.5. Extended real test `real_phy_10_every_family_runs_unedited` asserts the limit for both.
- UIX-26 (Passing): any panel of the Geometry Workspace can be floated, docked back or hidden, from its tab's right-click menu or the Layouts window's new Panels list (a tab's close button hides it too). A hidden panel is simply missing from the saved layout, so it stays hidden after a restart; a floating panel's window position and size are saved too (`floating_panels` in the state file). `gui/tests/panel_layout_audit.rs` runs 10 scripted moves (resize, tab, float, hide, show, split) and a restart.
- UIX-33 (Passing): every collapsible group in the screens (30 of them, e.g. the Study matrix, Post-Processing blocks, Meshing guidance) keeps the state the user left it across restarts (`widgets::group`, `group_states` in the state file); a source scan fails any new group that forgets. `gui/tests/command_audit.rs` audits every palette and menu command for a workflow group, 3 clicks and 3 menu levels. Palette groups now include "Help".
- MSH-34 (Passing): pattern 2 (skewed cells at the surface -> more `nSmoothPatch`) is reproduced on a real v2406 mesh: a thin wedge turned 11 degrees off the grid, snapped with one smoothing-free pass and snappyHexMesh's own skewness limits off, keeps 4 cells at skewness 4.5 (with other failures, so the rule is given the Skewness row alone); `nSmoothPatch` 0 -> 3 takes it to 0 skewed cells (`ORION_REAL_MSH34=1 ORION_REAL_MSH34_ONLY=skew`). FINDING: snappyHexMesh enforces the same skewness limits the gate uses (4 internal, 20 boundary), so no default mesh fails the Skewness row by itself; the pattern appears only with those limits loosened, and then usually with non-orthogonality, which ranks first.
- MSH-03 (Passing): the OpenFOAM v2406 motorBike tutorial geometry, meshed through ORION's own pipeline with the tutorial's settings (base 1 m, surface level 5 6, feature level 6, box zone level 4, one layer), makes 372,534 cells against the tutorial's 353,734 (+5.3 %, limit 10 %) in 95 s on 4 cores, and passes ORION's mesh quality gate. Real test `real_msh03_motorbike` (`ORION_REAL_MSH03=1`, builds the STL from the tutorial's `motorBike.obj.gz` with `surfaceConvert`). FINDINGS: (1) the tutorial's own mesh does not pass plain `checkMesh` ("Failed 1 mesh checks": 14 boundary faces with skewness up to 8.8), because `checkMesh` flags every face above 4 while the tutorial's `meshQualityDict` accepts boundary faces up to 20; the quality gate now does the same (a Skewness failure whose faces are all boundary faces, none above 20, passes, with "max 4 internal, 20 boundary" in its Limit column; an internal face above 4 still fails). (2) `blockMesh` rounds the cell count up, so a domain whose sides are not whole base cells has smaller base cells and every refinement level smaller with them: the 2.3-chord default domain made 21 x 11 x 11 cells of 0.92 to 0.98 m and +11.8 % cells; the test uses chord multiples that give whole base cells (20 x 10 x 11). Open for review: ORION's domain has no ground plane, where the tutorial has one at z = 0 (about 160 layer faces).
- PRJ-03 (Passing, CLI + library; no GUI action yet): `orion branch-case <CASE> --out <DIR> --set speed=40` copies a case and changes one parameter in the copy (record `branch_case.json` names the parent case and the change). The mesh (`constant/polyMesh`, `constant/triSurface`) is hard-linked, falling back to a copy; a 2 GB case branches in about 15 ms here (`project_store::case_copy`). `break_mesh_links` makes a shared mesh private before a mesh run or a moving-mesh solver run writes into it.
- NUM-08 and NUM-10 (Passing): `orion compare-study CASE --setup FILE --vary schemes|turbulence [--length-unit u] [--parallel n] [--openfoam D:V]` makes one case per option in `compare-<setting>-<n>.study` beside a written, meshed CASE (mesh kept, each case rewritten from the Case Setup file by the Case Setup writer with that one setting changed: the PHY-18 presets first-order upwind / second-order linearUpwind / limited limitedLinear, or kEpsilon / kOmegaSST / SpalartAllmaras with their own `0/` fields), solves them through the run queue, and prints each case's final force coefficients as CSV with the `max-min` and `percent-of-mean` spread rows (also `comparison-table.csv` and a per-coefficient `comparison-plot.pdf` in the study folder; each case records its option in `study_case.json`, so Study results reads the folder too). Real test `real_compare_study` (`--ignored`, v2406, NACA 0012 O-grid, 300 iterations): Cd 0.02927 / 0.03826 / 0.02706 for the three schemes (spread 35.5 % of the mean), 0.02927 / 0.02742 / 0.03539 for the three models (spread 26.0 %). No Study-panel button yet.
- ADV-35 (GUI): the Pipe flow section has a "Add a passive scalar" box with the fraction of the radius it is released on. Write pipe case then also writes the scalar files of `orion pipe-case --tracer-core` (a test checks they are identical; a fraction outside 0 to 1 is refused with nothing written), and Read flow balance adds the scalar's in/out balance when the case has a scalar.
- ADV-03 / ADV-09 / ADV-17 / ADV-29 / ADV-30 / ADV-40 (GUI): the Study panel gets an "Advanced physics templates" section so the six command-line templates (`gas-properties`, `pulse-case`, `abl-case`, `heated-plate`, `porous-case`, `venturi-case`) no longer need a terminal. Pick a template, set its main inputs, see what theory predicts before anything is written, write the case into a new or empty folder (never the project's own case) and read a solved case against the prediction with the same reader as `--report`. Write uses the same `case_writer` functions as the commands; tests check the files are byte-identical to the commands' output. Six new help buttons (UIX-04) and options rows. Linux check only: the writers were validated against real OpenFOAM v2406 in the command-line PRs; no new solver run for the GUI.

- RUN-02: real-solver test that mesh only, check only, solve only and post only each leave a valid case for the next stage (OpenFOAM v2406; OpenFOAM 11 runs in the nightly).
- NUM-14: a help topic "Limits: <name>" (a "Where it is weak:" paragraph) for each turbulence model and each solver family, and a test that fails when a model or family is added without one. The NUM-03 report lines are split into short sentences (the 25-word scan).
- NUM-19: each credibility-library case now names the basis of its tolerance (shown in the record next to the source and tolerance), and a library script test checks the library and all 30 reference case definitions for a missing source, tolerance or basis.
- NUM-03: `orion flow-balance` also prints the momentum balance (open-patch momentum flux and pressure force against the wall force, with the imbalance in percent) and, with `--compressible`, the energy balance of an adiabatic perfect-gas case; a new `post_processing::domain_balance` module. Real laminar pipe (OpenFOAM v2406): mass imbalance 0.0000 percent, momentum imbalance 0.001 percent, axial wall force within 0.15 percent of an independent pressure-drop calculation.
- RUN-08: real-solver test that an end-time change made during a 2-core run takes effect (the run ends exactly at the new end time on OpenFOAM v2406) and comes back as an old-to-new change entry for the change history.
- RUN-07: Pause and Continue buttons (SIGSTOP and SIGCONT to the solver session; a paused run does not count against the wall-time limit; Stop and Stop now resume it first). Real-solver check: paused solver processes are all stopped and log nothing, a stop with a final write is restartable in 0.12 s, Stop now ends every process in 1.4 s (OpenFOAM v2406).
- RUN-02: real-solver test that mesh only, check only, solve only and post only each leave a valid case for the next stage (OpenFOAM v2406; OpenFOAM 11 runs in the nightly).
- INT-22, INT-23: dependency lock and source scans prove the build has no network client and only a loopback single-instance socket; an opt-in Linux test runs the pitzDaily workflow in an empty network namespace under strace and finds no socket call that leaves the machine.
- RUN-05: real-solver test that a 4-core run with each decomposition method (simple, scotch, hierarchical) reconstructs to the serial result within 1 percent (OpenFOAM v2406; OpenFOAM 11 runs in the nightly).
- PHY-06.1 (Courant limit holds on the real solver): the wizard's transient families (pimpleFoam, rhoPimpleFoam) now write `maxCo` as 80 percent of the user's Courant limit and, with an adjustable step, start `deltaT` at a fifth of the user's step. On OpenFOAM v2406 pitzDaily the largest Courant number was 1.04 (pimpleFoam) and 1.12 (rhoPimpleFoam) at limit 1, and the first step alone (a uniform start projected to a pressure-consistent field, 4 to 5 times the peak velocity the step size was based on) was the overshoot; now 0.81 and 0.85 at limit 1, 0.40 and 0.42 at limit 0.5. Extended real test `real_phy_10_every_family_runs_unedited` asserts the limit for both. The time scheme is still not a Case Setup input (Euler), so PHY-06 stays In progress.
- MSH-34 (In progress, 5 patterns): the Mesh Workspace's Suggested Fix rule table grows from one documented failure pattern to five, each with a remedy that "Apply and Re-mesh" writes to `snappyHexMeshDict` (new `MeshSettings::tuning`, older projects load ORION's old values): (1) non-orthogonality at a sharp feature -> one more feature level; (2) skewed cells at the surface -> more patch smoothing (`nSmoothPatch`); (3) "Did not successfully snap mesh" -> more snap iterations (`nSolveIter`/`nRelaxIter`/`nFeatureSnapIter`, at least 60/10/20); (4) layer coverage under 95 % with layers removed by the layer quality check -> relaxed quality controls for layers (`nRelaxedIter 0` and a `relaxed` block that relaxes only twist, determinant, interpolation weight and concavity, never the gate's non-orthogonality, skewness or volume ratio); (5) faces already left out in the first layer iteration -> layer relaxation (`featureAngle` 60 -> 130 -> 180, `nRelaxIter` + 2). The log-based rules now apply even when every quality check passed. Real test `real_msh34_suggested_fix` (`ORION_REAL_MSH34=1`, about 70 s on v2406) reproduces patterns 1, 3, 4 and 5 and re-meshes with the remedy: non-orthogonal cells 8 -> 0, snap warning gone, layer coverage 88.3 % -> 94.9 % and 91.4 % -> 93.4 %, quality gate still passing. FINDING: the OpenFOAM tutorials' `nRelaxedIter 20` never takes effect in these runs (v2406 stops adding layers after 4 to 6 iterations), and raising the layer `featureAngle` lowered the coverage on a star-shaped body (94.9 % -> 93.7 %) where the faces were lost to quality, not to corners; the rules tell the two apart from the first iteration's extruded share. Pattern 2 (skewness at the surface) is reproduced on a real mesh since the MSH-34 follow-up below.
- MSH-35 (Passing): "Write the mesh for ParaView (foamToVTK)" on the Mesh Workspace runs `foamToVTK -time constant -no-fields` after checkMesh (`MeshStage::FoamToVtk`), and the report shows the `.vtm` file and whether its cell count equals the mesh's. Meshing again deletes the old `VTK` folder. Real test `real_msh35_vtk_export` (`ORION_REAL_MSH35=1`): a snappyHexMesh mesh with layers (87,923 cells, 7,803 of them polyhedra) and its polyDualMesh version (102,720) have exactly checkMesh's and ORION's cell count in the `.vtu`, and VTK 9.7.2's own XML multiblock reader (the reader ParaView uses) reads the same counts.
- ADV-13 (Passing): Case Setup warns when a compressible family (rhoSimpleFoam, rhoPimpleFoam)
  is set up below Mach 0.3, shows the low-Mach preconditioning guidance and offers the
  incompressible family with the same time treatment ("Use simpleFoam instead" switches the
  family and the Physics answer). `docs/low-mach.md`.
- REL-04 (Passing): a measurement shows that autosave of a 500 MB project does not freeze the UI. A new test builds a project with
  a 13-million-triangle surface (752 MB as a file) and autosaves it while frames keep running. In
  an optimized build on a 4-core Linux container, the slowest of 252 frames took 38 ms, under the
  50 ms limit. The test is ignored by default; run it with
  `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo test -p app --release --lib -- --ignored test_rel_04`.
- ORN-C-003 (ORION side): a STEP file with several solids (or shells), such as an OpenVSP
  export with one per component, imports with one wall patch per body, named as the file names
  it (made a valid, unique OpenFOAM word). The `orion-step` report lists the bodies in triangle
  order (`bodies`).
- ADV-03 / ADV-09 follow-up: one gas model for every compressible writer. The forward-step case
  (`case_writer::compressible`, PHY-08), the acoustic pulse and Case Setup's compressible
  families now all write `thermophysicalProperties` from `case_writer::gas_properties::GasModel`
  (the separate Sutherland-only `GasProperties` is gone; air is 28.96586 kg/kmol everywhere).
  `orion forward-step-case --gas air-sutherland|air-sutherland-fitted|air-constant` uses the
  presets of `orion gas-properties`; the polynomial preset is refused with the reason
  (rhoCentralFoam needs internal energy). The forward step now takes an outlet choice
  (`--outlet auto|supersonic|non-reflecting|fixed-pressure`; a supersonic outlet below Mach 1 is
  refused) and, below Mach 1, a total-pressure/total-temperature inlet. Real v2406: Mach 3
  unchanged (peak 13.3 p_inf, Courant below 0.2); Mach 0.5 with the non-reflecting outlet runs
  two flow-throughs with the step face at the total pressure within 1.7 percent (a fixed p, U and
  T inlet had reached 45 p_inf).
- UIX-14 (In progress): no sentence in the app's text has more than 25 words. A new scan
  (`app/tests/sentence_length.rs`) reads every shipped string in every crate, plus the help files,
  and lists each prose sentence over 25 words. It found 47; each was split into shorter sentences
  with the same meaning. The scan skips dictionaries and code. It also skips the export-control
  statements, which must be quoted exactly. Two messages also showed long runs of spaces in the
  middle of a sentence (a missing line continuation); both are fixed. The technical writer's
  review is still to do.
- UIX-28 (Passing): the command palette now runs every menu-bar command. Added are File > New
  Project… (Ctrl+N, now in the File menu too), ORION Help, Minimize Window and Close Window. A test
  reads the real menu bar and checks that a search for each item's label shows its command in the
  first 3 results in under 100 ms. Cut, Copy, Paste and Select All are left out on purpose: they act
  on the focused text field, and the palette takes focus. A second test checks that the palette
  opens in under 100 ms.
- REL-02 (Passing): autosave now writes its recovery copies into a separate `recovery` folder
  beside the project file, never beside or over the saved project. Copies left beside the project
  file by older versions are still found for recovery and removed on a clean open. Tests change a
  recovery file by hand to make it bad, then check that the saved project stays byte-identical
  and opens, both in the store and through a crash and relaunch of the app.
- GEO-02: STEP import (AP203, AP214, AP242) through OpenCASCADE 7.8.1. The Geometry Workspace
  reads `.step`/`.stp` files with a user-set "STEP tolerance" (default 0.1 mm), converts the
  file's own length unit to the project's, and reports the schema, CAD face count, solids and the
  largest measured deviation from the CAD surfaces. OpenCASCADE runs in a separate helper,
  `orion-step.exe` (crate `step-import`, `--features occt`), so a crash on a bad file cannot take
  the GUI down, Cancel kills it at once, and the CAD kernel stays out of the GUI's start path. The
  About window carries the OpenCASCADE LGPL-2.1 notice. The unsupported-format message names STEP
  again (TOR-01-UcNx2Rb supersedes TOR-01-fYqRRO5); new TOR-01-Hq4vS8e. CI builds and tests the
  helper only when started by hand (workflow_dispatch), because OpenCASCADE takes long to compile.
- BAS-05 (Passing): the seven standard shortcuts all work. Ctrl+N now opens New Project and
  Ctrl+Y redoes (Ctrl+Shift+Z still redoes too). The Delete key asks to delete the focused Run
  History run, and removes a focused probe or queued case in the Model Tree. A scripted test
  presses Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+O, Ctrl+N, Delete and Esc and checks each one's action.
- MSH-18 (Passing): the cell count the Mesh Workspace estimates before meshing is within 25 percent of the real count on 5 reference geometries, checked on OpenFOAM v2406 (`real_msh18_estimate`, `ORION_REAL_MSH18=1`): cube +3.7 %, sphere +6.4 %, cylinder +19.1 %, NACA 0012 wing +6.2 %, elongated body +6.9 %. The first run found the estimate 43 percent too low on the wing (and it had been documented as erring high): snappyHexMesh keeps 3 cells of each level between levels, so each refinement band reaches further than the two cells the automatic bands ask for. `estimate_cells` now takes the larger of the two distances.
- ADV-29 (Passing, command line only): conjugate heat transfer with a solid region
  (`case_writer::heated_plate`: a heated plate under still air for `chtMultiRegionSimpleFoam`,
  coupled interface, heat-flux bottom), `orion heated-plate [--heat-flux --solid-thickness
  --solid-conductivity --fluid-thickness --report]`. Real v2406: plate surface temperature 0.26
  percent of the rise (0.05 percent absolute) below the analytic conduction value (limit 3).
  `docs/conjugate-heat-transfer.md`.
- ADV-17 (Passing, command line only): atmospheric boundary layer inflow
  (`case_writer::abl`: log-law U, k and epsilon as `atmBoundaryLayerInlet*`, rough ground with
  `atmNutkWallFunction`) and `orion abl-case [--u-ref --z-ref --z0 --displacement]`, a 2D
  flat-terrain case. Real v2406: inlet speed at 10 heights equals the log law (0.0000 percent,
  limit 1); mid-domain after the solve within 1.4 percent. `docs/atmospheric-boundary-layer.md`.
- ADV-30 (Passing, command line only): porous media and screens as Darcy-Forchheimer
  `explicitPorositySource` fvOptions (`case_writer::porous`; a screen is a thin zone with
  `f = K / t`), `orion porous-case [--darcy --forchheimer --zone-length --screen-k --velocity
  --report]`. Real v2406 `simpleFoam` channel: a porous zone is 0.39 percent and a 3-cell screen
  2.3 percent below the analytic drop (limit 5); a 1-cell zone is 36 percent low, so zones under 3
  cells are refused. `docs/porous-media.md`.
- UIX-03 (In progress): Case Setup offers a solver family only when the Physics answers call for
  it. Before, the "Solver family" selector always offered steady incompressible RANS, so answering
  Compressible or Transient still led to the incompressible steady controls. Now other answers show
  "The Case Setup wizard has no solver family for ... yet" and what to choose instead. An audit
  covers all 56 Physics answers and, for each wizard family, every Case Setup step with every
  option shown, and finds no control of another family. The wizard has one family so far; the
  audit grows with each family added.
- ORN-C-013 (contracts ORN-C-002/004, ORION side): the design-point file
  (`orion-design-point/1`, docs/contracts/design-point-format.md). A `<stem>.design-point.json`
  next to an STL sets its length unit and turns it into ORION's axes on import; with none,
  ORION assumes no axes and asks the user to check the orientation. Case Setup > Import design
  point (JSON) fills the reference area, chord, moment centre, density, speed (or Mach at an
  altitude, via the standard atmosphere), viscosity and angles, listing the file key each
  value came from and keeping it as the change-history justification.
- MSH-20 (Passing, command line only): the coarse-shock-zone warning. `meshing::shock_zone` finds
  the shock faces of a solved compressible case (neighbouring pressures differing by more than 50
  percent) and compares the spacing across them with the recommended size, Billig's bow-shock
  standoff distance (cylinder or sphere) over 10. `orion shock-check <case> --mach --nose-radius
  [--body cylinder|sphere]` prints the result and the warning with its fix. Opt-in
  `real_shock_zone` (v2406, about 1 minute): a Mach 6 inviscid cylinder (radius 0.1 m) on a coarse
  O-grid gives exactly one warning (spacing 0.0177 m vs 0.0044 m); refined to 16,000 cells the
  warning is gone (0.0033 m). FINDING: `refineMesh` of the shock cells on this O-grid (global
  tan1/tan2 directions) made 70 degree non-orthogonal cells and the Mach 6 start failed; the test
  refines globally. Guidance text for compressible/hypersonic meshing already existed
  (`guidance::solver_family_guidance`). Not covered: a GUI panel, wall-normal grading for heat flux.
- UIX-01 (Passing): icon label audit. Every icon the app draws goes through the tool-button
  widget, which records whether its text label is shown; a GUI walk of every main screen, Case
  Setup step, dialog and run state finds a label beside every icon in the default setting. A fresh
  install starts with labels on, View > Compact toolbar hides them, and the choice survives a
  restart. A source scan keeps icons from being drawn anywhere else (the project tree has none).
- ADV-09 (Passing, command line only): compressible inlets and outlets
  (`case_writer::compressible_bc`: supersonic and subsonic total-pressure inlets; supersonic,
  fixed-pressure and non-reflecting outlets, the last `waveTransmissive` on p, U and T) and a 1D
  acoustic pulse check (`case_writer::acoustic_pulse`, `orion pulse-case [--outlet --report]`).
  Real v2406 `rhoCentralFoam`: the non-reflecting outlet reflects 0.10 percent of a 100 Pa pulse
  (limit 5), a fixed-pressure outlet 102 percent. `docs/compressible-boundaries.md`.
- UIX-04 (Passing): a help button ("?") beside each of 100 hard options on the Geometry, Mesh,
  Case Setup, Run & Monitor, Post-Processing and Study screens. It opens a short text in four
  parts: what the option is, what it does, normal values, and the risk of a wrong value. The
  texts live in `crates/app/option_help.txt` (the list of marked hard options); a GUI audit drives
  every screen state and finds all 100 buttons, and a source scan keeps the list and the screens
  in step.
- MSH-41 (Passing): the mesh statistics now equal OpenFOAM's own per-cell values. On real v2406
  meshes they disagreed with `checkMesh -writeFields`: non-orthogonality counted boundary faces
  (checkMesh counts internal faces only; 61.6 vs 60.3 degrees), skewness used another formula
  (P95 0.947 vs 0.548) and aspect ratio used the area sum only (P50 1.07 vs 1.68). `quality_stats`
  now follows `polyMeshTools::faceOrthogonality`, `primitiveMeshTools::faceSkewness` /
  `boundaryFaceSkewness` and `cellClosedness` (component aspect ratio, 2D meshes leave their
  `empty` direction out: `geometric_directions`, `analyse_in`, `analyse_case`; `BoundaryPatch` now
  carries `patch_type`). Opt-in `real_mesh_statistics`: a skewed curved 3D block, the 2D pitzDaily
  mesh and the snappyHexMesh motorBike mesh (354,100 cells) give every percentile within 0.0005
  percent of checkMesh's fields (limit 0.1 percent) and histograms that add up to the cell count.
- MSH-31 / MSH-33 (Passing): opt-in `real_mesh_report` on real v2406: a skewed mesh, a distorted
  mesh failing 6 checks and a good mesh. ORION's failed rows equal checkMesh's own failures (with
  ORION's two documented differences: the 4 advisory `-allGeometry` checks never fail and severe
  non-orthogonality above 70 degrees does), the good mesh has none, and the highlighted cells of
  every failed check equal the cell set `topoSet` (`faceToCell any`) makes from checkMesh's set.
- ADV-03 (Passing, command line only): gas viscosity and conductivity laws for compressible cases.
  `case_writer::gas_properties::GasModel` holds constant, Sutherland or polynomial viscosity with
  temperature-dependent conductivity (Eucken for Sutherland, a polynomial otherwise) and writes the
  matching `constant/thermophysicalProperties` (`hePsiThermo`). Presets: air polynomial (fitted to
  Lemmon and Jacobsen 2004 from 200 to 2000 K, within 0.2 percent; OpenFOAM builds it only with
  Peng-Robinson and sensible enthalpy), air Sutherland fitted to the same data from 300 to 1000 K
  (within 0.47 percent, for internal energy), air Sutherland with OpenFOAM's usual constants (4
  percent low at 1000 K) and constant air. `orion gas-properties [--model --temperature --energy
  --write CASE]` prints the values against the published ones and writes the file. Real v2406
  `rhoCentralFoam` (opt-in `tests/real_adv_03_gas_properties.rs`): the solver's `thermo:mu` equals
  ORION's value, and is 0.10 percent (300 K) and 0.05 percent (1000 K) from the published viscosity
  for the polynomial model (limit 0.5). `docs/gas-properties.md`.
- VER-08 (In progress): Windows installer. `installer/orion.iss` (Inno Setup 6) builds a
  per-user `orion-<version>-setup.exe` that needs no administrator rights (MIL-15), shows and
  installs the OpenFOAM licence and non-endorsement notice (INT-20), and whose uninstaller
  removes only program files, keeping projects and `%APPDATA%\ORION`. The new "Windows installer"
  workflow builds it on `windows-latest` (on demand, for `v*` tags, and for PRs that change
  `installer/`), installs and uninstalls it silently with a real case in Documents, runs the
  ARC-01 dependency scan and the UIX-38 size check on the installed folder, and uploads the
  installer with its MIL-14 version description and `SHA256SUMS.txt`. Signing (VER-16) runs
  when a certificate secret is set. See `docs/installer.md`.
- ARC-01: `spec-check dependency-scan <folder>` reports Python, .NET, Java and Electron files by
  name, and reads the PE headers of every executable and DLL for a .NET runtime header or an
  import of a runtime DLL.
- PHY-08 (Passing, command line only) and PHY-06 (In progress): compressible, transient
  `rhoCentralFoam` cases. `orion forward-step-case <case> [--mach --pressure --temperature
  --step-height --cells-per-step --flux kurganov|tadmor --limiter van-leer|van-albada|minmod
  --mol-weight --cp --mu | --sutherland-as --sutherland-ts --prandtl --end-time --max-co | --delta-t
  --write-interval --time-scheme euler|backward]` writes the OpenFOAM forward-facing step, scaled to
  the step height, with the gas (`hePsiThermo`, `hConst`, `perfectGas`, const or Sutherland
  transport), flux scheme, limiters and time controls entered (`case_writer::compressible`). On real
  OpenFOAM v2406 the Mach 3 air case (16,128 cells, two flow-throughs, about a minute) runs to the
  end, `thermophysicalProperties` has the values entered, no time step runs over the Courant limit
  0.2 (largest 0.191) and the pressure peak at the step is 13.3 p_inf (opt-in test
  `real_phy_08_forward_step`). FINDING: `rhoCentralFoam` sets each time step from the previous
  step's Courant number, so steps ran up to 6.8 percent over `maxCo`; ORION writes `maxCo` as 90
  percent of the user's limit (`COURANT_MARGIN`, stated in a controlDict comment). Also fixed:
  the live panel and run warnings now read `rhoCentralFoam`'s "Mean and max Courant Numbers ="
  line. PHY-06 stays In progress: its reference case (cylinder in cross flow) and the Case Setup
  inputs are not done.
- PST-12 (Passing): `test_pst_12_1_a_100_frame_animation_has_every_frame_in_time_order` exports
  the time animation of a case with 100 stored times named 10 to 1000 (2, 3 and 4 digits, so
  text order is not time order) and checks 100 PNG frames, none missing, with `frames.csv` rows
  in frame and time order.
- PST-03 (Passing): every view tool now has an opt-in check against an independent VTK
  calculation on the real v2406 pitzDaily result. New `post-processing --test real_iso_surface`
  (iso-surface areas at 5 levels vs `vtkContourFilter`: largest difference 0.022 percent) and
  `--test real_streamlines` (forward streamlines from 10 inlet seeds, crossing heights at 4
  stations vs `vtkStreamTracer` RK45: largest difference 0.0016 percent of the channel height);
  `real_volume` now compares every voxel of the 96-voxel grid with a `vtkProbeFilter` (0 of
  1416 differ). Clip, slice and vectors re-checked or already matched to 1e-7 or better.
  Contours still differ from VTK on planes that cut cells obliquely (VTK triangulates the cut
  polygons its own way); along the extrusion they match exactly.
- PST-08 (Passing): real flat-plate check of the Force Breakdown totals. Opt-in
  `case-writer --test real_pst_08_flat_plate_totals` solves plane Couette flow over a flat plate
  with OpenFOAM v2406 `simpleFoam`, with the `<patch>_forces` objects ORION's Solve step writes
  (density 1.2, pRef 0.6 Pa), loads it with the Post-Processing loader, moves it to a user moment
  centre and axes rotated 30 degrees, and compares plate, lid and Total forces, pressure/viscous
  parts, moments, drag, lift and pitching moment with the exact solution: largest error 3e-11
  percent (limit 1 percent). Traceability rows for MON-04/07/19 now read Passing and
  MON-06/12/20, PST-12/14 In progress (they were built but still read Not started).
- ADV-40 (Passing, command line only): cavitation in a venturi. `orion venturi-case <case>
  [--inlet-diameter --throat-diameter --converging-length --diverging-length --inlet-velocity
  --outlet-pressure]` writes an axisymmetric (5 degree wedge) `interPhaseChangeFoam` case of water at
  20 degC (vapour pressure 2339 Pa) with the Schnerr-Sauer phase change model, laminar flow
  (`case_writer::venturi`), and prints the Bernoulli throat pressure and whether vapour is expected.
  On real OpenFOAM v2406 (2420 cells, about 110 s) the 4.5 m/s tube (Bernoulli throat pressure
  -51.6 kPa) makes 45 vapour cells (water fraction below 0.99, least water 0.077), and ADV-40.1 holds:
  27 cells are below the vapour pressure and none of them carries no vapour (0 above a water fraction
  of 0.999, 0 at exactly 1). The 1.5 m/s tube (throat 83 kPa) has no vapour and no cell below the
  vapour pressure (opt-in tests in `real_adv_40_venturi`). Not covered: turbulence, a mesh study,
  other phase change models, a GUI panel.
- ADV-35 (Passing, command line only): a passive scalar in the pipe template. `orion pipe-case ...
  --tracer-core F` adds a scalar released on the inner fraction F of the inlet radius (field, scheme,
  solver and an OpenFOAM `scalarTransport` function object, `case_writer::passive_scalar`);
  `orion scalar-balance <case>` prints the scalar flow in and out and the balance error. On real
  OpenFOAM v2406 the error is 0.0004 percent (Re 1000) and 0.0000 percent (Re 50000) against the 0.1
  percent limit (opt-in test `real_adv_35_scalar_released_in_a_pipe_has_a_mass_balance_error_below_0_1_percent`).
- UIX-24 (In progress), borders and focus ring: a scan reads, in both themes and over every screen
  state of the hover audit (about 400 buttons, text fields, lists, number fields and sliders
  that draw an edge), the fill and the border painted at each control's own rectangle and
  requires the better of the two to be at least 3:1 against what is behind it (WCAG 1.4.11);
  none fall short. A second test requires the focus ring to clear 3:1 on the panel, window,
  text-field and button fills. Controls under a dimmed modal are not scanned, and the command
  palette's rows (list items marked by text and a highlight) are left out. Icons and the 3D view
  and plots are not scanned yet.
- ADV-39 (Passing): a fully developed inlet for the pipe template: `orion pipe-case ... --developed-inlet`
  (and the Fully developed inlet box in the Pipe flow section) makes the inlet an OpenFOAM mapped patch that
  copies the velocity (at the mean velocity), `k` and `epsilon` from the section 90 percent along the pipe.
  On real OpenFOAM v2406 the exit profile differs from the inlet profile by 0.001 percent (laminar, Re 1000)
  and 0.000 percent (turbulent, Re 50000) of the peak velocity (limit 1 percent); the laminar profile is the
  parabola within 0.16 percent (opt-in test
  `real_adv_39_developed_inlet_gives_an_exit_profile_equal_to_the_inlet_profile`).
- UIX-07 (In progress): a five-card guided tour (`tour.rs`) shows on the first start (a launch
  that keeps a state file, where `tour_done` is saved): welcome, the six steps, start a project,
  the command palette, and saving and help. Next and Back move between cards, "Skip tour" or
  Escape ends it at once (a test times it under one second), and Done ends it on the last card.
  After it ends it does not show again; a relaunch from the saved state does not show it. The
  state file gains `tour_done` (older files read as "not shown", so an upgrade shows it once).
  The tour card is in every audit (hover, keyboard, contrast, text size, screen reader). Not yet
  checked: a real first start on Windows.
- FAA-11 (Passing): the analytical rime ice shape. The droplet case can record the droplets that stick
  on chosen wall patches (`ice_patches`, OpenFOAM `particlePostProcessing`); after the solver has run,
  `orion ice-shape <case> --patch P [--ice-density D] --out DIR` (and Export ice shape in the Study
  panel's Droplet tracking section) writes `ice-shape.csv`, `ice-shape.stl` and `ice-shape.json`
  (`case_writer::ice_shape`). Every file carries the analytical-ice-shape mark; the CSV and JSON carry
  the 5 condition fields. Real OpenFOAM v2406 check (opt-in test
  `real_faa_11_cylinder_ice_shape_follows_the_stuck_droplets`): the hits are the 292 parcels the solver
  reports stuck, their water equals the solver's stuck mass, the ice is thickest at the stagnation
  point and absent behind the cylinder. Rime only: no runback, splash, glaze or flow re-solve
  (`docs/droplet-tracking.md`).
- UIX-05 (In progress): a searchable help window. F1, Help > ORION Help (Windows menu) and a new
  Help button next to the version button open it. Its 19 topics (`crates/app/help_topics.txt`, one
  or more for each module: Overview, Geometry, Meshing, Case Setup, Run Control, Monitoring,
  Post-Processing, Study, History, Trust, Reliability, Settings, Headless) are listed on the left
  with the topic text on the right; typing words lists the topics that match every word, best
  first (title, then keywords, then text). A test searches 10 sample terms (watertight,
  snappyHexMesh, checkMesh, atmosphere, moment centre, resume, residual, iso-surface, GCI,
  autosave): each finds its topic first, well under the 200 ms limit. The window is in every
  audit (hover, keyboard, contrast, text size, screen reader). Not yet done: the 100 help
  buttons with four-part option texts (UIX-04), the link to the wiki (UIX-22), and a topic for
  each module of the specification that has no screen yet.
- UIX-10 (In progress): a test reads the first word of every button in the 33 screen states and
  fails if both words of a pair meet (remove/delete, cancel/abort, close/dismiss, open/load,
  save/store, browse/choose, create/make, apply/confirm, stop/halt, run/execute). It finds none.
  Menus, icons and tree items are not read yet.
- UIX-41 (test-language part) and BAS-15 (In progress): the text-size scan now also runs with every
  font 1.4 times larger (stand-in for a language 40 percent longer) in the 1280 x 900 window and at
  the 1024 x 768 minimum, and at 100 percent on 1920 x 1080 and 1024 x 768, over 33 screen states:
  0 text cut at a side, elided or overlapped. It found one fault at 1.4 times on the Mesh
  Workspace, now fixed: the "Derived from the geometry" note and the blade-preset explanation ran
  past the edge of their row; the first now wraps, the second sits under its button. Not yet
  checked: a real second language file (the source scan for strings outside resource files is
  still to do) and a 4K screen at 200 percent on Windows.
- UIX-17 (In progress): a scan (`gui/tests/accessibility_scan.rs`) turns AccessKit on, walks the
  same 30+ screen states as the hover audit and reads the tree egui builds for the Windows screen
  reader interface: 943 controls (buttons, checkboxes, radio buttons, combo boxes, text fields,
  sliders, spin buttons, links, tabs) each carry a role, and each must carry a name. It found three
  unnamed: the New Project name field and unit list and the Material point X, Y, Z fields; all
  now labelled. Not yet checked: the real Windows screen reader (Narrator), custom-painted
  controls (the 3D view, plots) that egui does not describe, and the state of each control.
- ADV-36 / ADV-37 / ADV-38: the Study panel has a Pipe flow section (`crates/app/src/screens/pipe_flow.rs`):
  straight pipe or 90 degree bend, water, air, own or power-law fluid, diameter, length or bend radius,
  roughness, and a flow rate or pressure drop. It shows the Reynolds number, regime, Moody friction factor
  and mesh before anything is written, writes the same case `orion pipe-case` / `orion bend-case` write
  into a new or empty folder (never the project's own case), and Read flow balance shows the mass flow of
  each patch, the balance error and the pressure drop and loss coefficient between two patches
  (`orion flow-balance`). Status of the three rows is unchanged.
- UIX-16 (In progress): a scan (`gui/tests/tooltip_audit.rs`) multiplies every font size by 2 and
  walks all screen states on the 1920 x 1080 window (6 tabs with advanced options on and off,
  populated Geometry and Case Setup steps, 9 dialogs, a running and a converged run, 30+ states).
  It finds no text cut at a side, no ellipsis and no two overlapping texts. A second test shows
  the scan does catch such faults (at 600 percent it finds many). Not yet checked: the real
  Windows text-size setting, and screens that need a real mesh or solver result.
- UIX-15 (In progress): a scripted Tab walk (`gui/tests/tooltip_audit.rs`) over every screen state
  checks that Tab reaches each control, each shows a focus mark, and the order runs top to bottom.
  It found and fixed two gaps: a link (Post-Processing "Go to Run & Monitor") and the Theme file
  editor showed no focus mark, and the Theme editor trapped Tab (it inserted a tab character). The
  walk is not yet the full 100-screen pitzDaily run by keyboard alone.
- MON-21 (In progress): a test reads `U` and `p` (3,000 cells) as fast as it can while a writer
  rewrites them 40 times, truncating and writing 700 bytes at a time. Every read is either an
  error naming an incomplete file or holds every cell's true value (about half of the reads each
  way); none panics, none returns a half-read list, and the writer sees no error. The reader
  needed no change.
- MON-21 (In progress): the probes and surface-values readers skip a last row that has no newline
  yet (`foam_files::complete_lines`). A read that caught a one-value row cut off inside its
  number (`0.12` of `0.1234`) took it as a complete row and plotted a wrong point until the next
  read; the force-coefficient and field min/max tails already worked this way. A file whose last
  row has no newline loses that row (OpenFOAM ends every row with one). Tests for both readers.
- MON-18 (In progress): an audit test goes through every field the Post-Processing view can colour
  by (p, U, k, nut, a dimensionless field, a field with no `dimensions` entry) and checks that
  each has a colour bar whose title names the variable and a short unit and whose two ends carry
  numbers. It found one fault, now fixed: a field with no `dimensions` entry put the whole
  sentence about missing units in the bar's title. The bar now says "units unknown" and the long
  explanation stays in the field list and the field summary.
- MON-10 (In progress): a test draws a plot of a 5-million-point history for 120 frames from
  the cached thinned line, laying it out and tessellating it as the painter does: 6.2 ms a frame
  of CPU in a debug build (no GPU here, so the 60 frames per second check itself is still to do
  on the reference machine). In a release build the test holds it under 16.7 ms.
- MON-09 (In progress): the surface-averages plot no longer copies and thins its whole history
  on every frame. The output is read, finite-filtered and thinned once per read (at most once a
  second during a run) and drawn from that; 120 frames over 50,000 rows read the output once, at
  0.7 ms a frame. A live run now repaints at a pace set by what a frame costs
  (`live_repaint_interval`: 100 ms, or 30 times the last frame's measured CPU time up to one
  second), so the window stays near 3 percent of one core. Measured headless (release, 4 shared
  cores, no GPU) on the Run & Monitoring screen with 20 residual variables and 10,000
  iterations: 1.4 ms to build a frame, 6.4 ms with egui's tessellation (5 ms of it the plot
  lines), so a flat 100 ms repaint would have been 6.4 percent; at the new pace it is 3.3 percent
  (191 ms). A real 1-hour run with a profiler on the reference machine is still to be done.
- MSH-15 (Passing) on real OpenFOAM v2406: the Sod shock tube (400 cells, `rhoCentralFoam`, 0.007 s) run
  with the `dynamicMeshDict` that `meshing::adaptive` writes (driver field `p` refined between
  1.5e4 and 2.5e4 Pa, the middle of the shock's rise, two levels, limit 100,000 cells). The mesh
  grows from 400 to 10,396 cells and never passes the limit, and the shock's 10 to 90 percent
  density rise is 0.05 m against 0.20 m on the fixed mesh (75 percent thinner, criterion 50
  percent). `meshing/tests/real_shock_refinement.rs`. Finding: a gradient driver cannot be made
  with function objects in `controlDict` (`grad(p)` then `mag`): `dynamicRefineFvMesh` looks the
  field up at the first time step, before the function objects have run, and OpenFOAM stops
  with "failed lookup of magGradP". The driver field must already exist in the solver, such as
  `p`, `T` or `rho`, so a value range of it marks the shock.
- UIX-06 and BAS-13 (In progress): a scripted hover test (`gui/tests/tooltip_audit.rs`) lists every
  control egui drew, moves the pointer onto each, waits past the tooltip delay and fails the build
  for any that shows no tooltip (or that the pointer cannot reach on a main screen). It covers the
  six tabs (advanced options off and on), a project with geometry imported and Case Setup started
  (each step), a run in progress, a converged run with its result, and the nine dialogs: more than 500
  controls. It found over 100 controls with no tooltip; each now has one that says what the
  control does. Not covered yet: states that need a real solver or mesh result (mesh check
  table, field views), disabled controls, and the compact toolbar (UIX-32 keeps its own test).
  The workflow tabs now show their name and shortcut in the normal mode too, not only compact.
- UIX-24 (In progress): the contrast scan now also paints the populated screens in both themes:
  geometry imported, Case Setup started (each step), a run under way and a converged run with its
  result. No pair is under 4.5:1. Icons and control borders (3:1) are still not scanned.
- MSH-01 (Passing) on real OpenFOAM v2406: one body, a circular cylinder (radius 0.5 m, span
  0.25 m) in a round domain of radius 5 m, is meshed five ways, and each passes plain
  `checkMesh` ("Mesh OK") and ORION's quality gate: structured multi-block (the O-grid through
  blockMesh, 1,920 hexahedra), hex-dominant (the cylinder STL through ORION's case writer and mesh
  runner, snappyHexMesh with snapping and layers: 3,016 hexahedra and 688 polyhedra),
  tetrahedral (Gmsh, 14,912 tets), prismatic (Gmsh, 7,052 prisms) and polyhedral (that tet mesh
  through `polyDualMesh`, 4,889 polyhedra). Each cylinder wall area is within 4 percent of the
  analytic value (`meshing/tests/real_five_mesh_types.rs`, needs a Python with `gmsh`;
  the script is `tests/fixtures/msh01_gmsh.py`). Findings: `checkMesh -allGeometry` always flags
  concave cells on the snappyHexMesh and polyDualMesh meshes (advisory in ORION since issue
  81); a Gmsh tet mesh needs Netgen optimisation and a prism mesh needs 2 layers or `checkMesh`
  reports small cell determinants.
- Fix: a polyhedral mesh could not be read by ORION. OpenFOAM writes a face of more than 10
  points over several lines (`11` / `(` / one label a line / `)`), and the ascii `faces` reader
  stopped at the first `)`. Mesh statistics, the viewport and post-processing now read such meshes
  (`post-processing` `poly_mesh::parse_faces` and `compact_mesh::fast_faces`).
- ADV-37 (Passing, command line only): `orion bend-case ...` writes a 90 degree pipe bend (O-grid `blockMesh`,
  `case_writer::pipe_bend`); on real OpenFOAM v2406 water at Re 100000, r/D 1.5, gives a bend loss
  coefficient 0.237 (with the bend's friction) against the handbook 0.225 (Rennels), 0.245 (Miller) and
  0.227 (Ito), within 5.1 percent (opt-in test `real_adv_37_90_degree_bend_loss_coefficient`). Also
  `orion flow-balance <case> --density D [--from P --to Q]`
  (`post_processing::flow_balance`) prints the mass flow of each inlet and outlet patch, the mass flow
  balance error, and the static and total pressure drop and loss coefficient between two patches. The
  pipe template now also writes the `surfaceAverage_inlet/outlet` function objects it reads. On real
  OpenFOAM v2406 the balance error of the pipe cases is 0.000 percent and the laminar pipe's static
  pressure drop is within 0.15 percent of `f L / D` plus the 1.28 dynamic heads of the entrance
  (opt-in test `real_adv_37_pipe_balances_mass_and_gives_the_pressure_drop`). (`docs/pipe-flow.md`).
- MSH-13 (Passing) on real OpenFOAM v2406: a turbulent flat plate (Re 1e6, kOmegaSST) meshed with
  the first-layer height from the y-plus calculator for y+ 1 solves to y+ 0.96 at the trailing
  edge and 1.03 over the plate (from the solver's wall shear stress, `u_tau h / nu`), both
  within 10 percent (`meshing/tests/real_flat_plate_yplus.rs`, the case is hand-written).
  FINDING for review: the calculator's thickness is y+ at the OUTER face of the first layer.
  OpenFOAM's own `yPlus` is read at the cell centre and shows half (0.48 here). The Mesh
  Workspace now says so next to the calculator (the 7.69e-6 m acceptance value is unchanged).
- MSH-11 (Passing): Mesh statistics now has "Cell size groups": the cells grouped by size
  (cube root of the cell volume; a new group starts at 1.4 times the smallest of the group, so
  each refinement level is its own group), with the cell count and mean size per group.
  `quality_stats::size_groups`. Real v2406 test (`real_size_groups.rs`): three slab zones at levels
  1, 2 and 3 over the wing-box domain give exactly three groups (500, 4,400 and 35,200 cells),
  equal to the `cellLevel` counts, with the edge of each level within 1 percent.
- MSH-39 (Passing): the Roache/Celik 2008 worked example test (order 1.53, extrapolated value
  6.1685, GCI 2.2 percent, each within 1 percent) already existed; the row is now marked Passing.
- ADV-38 (Passing, command line only): a power-law (shear-thinning or shear-thickening) fluid in the
  pipe template: `orion pipe-case ... --density D --power-law-consistency K --power-law-index N`
  (laminar flow only; the command refuses a generalised Reynolds number of 2300 or more). On real
  OpenFOAM v2406 the developed velocity profile of n = 0.6 and n = 1.4 pipes is within 0.18 and 0.16
  percent of the analytic profile (opt-in test `real_adv_38_power_law_pipe_profile_is_within_2_percent_of_the_analytic_result`;
  `docs/pipe-flow.md`). The fluid library is water, air and user-defined fluids.
- ADV-36 (In progress): the pipe flow template. `orion pipe-case <case> --diameter --length
  (--flow-rate | --pressure-drop) [--fluid water|air]` (`case_writer::pipe`) gives the Reynolds
  number, the Moody chart friction factor (laminar `64 / Re`, turbulent Colebrook-White) and the
  pressure drop, and writes an axisymmetric `simpleFoam` case (laminar, or k-epsilon with wall
  functions). On real OpenFOAM v2406 water in a 50 mm pipe gave a friction factor within 0.14
  percent at Re 1000 and 3.2 and 2.3 percent below the chart at Re 50000 and 500000 (opt-in test
  `real_adv_36_pipe`; `docs/pipe-flow.md`). No GUI panel yet.
- MON-10 and MON-09 (In progress): the monitoring plots no longer read a whole history on each
  frame. Force coefficients, the continuity and bounding quantities and each probe's line are
  thinned once (`plot_series::DecimationCache`, keyed by the series' length, first and last
  points and the file read) and drawn from the cached 2,000 points until the series changes; the
  probes output is held as one shared read instead of being copied for every frame. A test thins a
  5-million-point history once and then serves 120 frames from the cache. No frame rate was
  measured (no GPU here), and the surface averages (a point per write) are still rebuilt per frame.
- MSH-09 / MSH-10 / MSH-12 checked on real OpenFOAM v2406 and OpenFOAM 11 (the existing
  `real_solver_wing_box` suite, run on Linux with a `wsl.exe` shim): wing surface cells at
  level 5 are base/32 within 1 percent, box and sphere zones refine to their own levels,
  and distance shells set the levels at 0.1, 0.5 and 1.0 chord. 12 of the 13 tests pass on both
  versions; the one that fails (`kill_now` of a parallel mesher, issue 101) leaves
  `snappyHexMesh -parallel` processes running under the Linux shim, which has no process
  tree of its own, and needs a run on Windows. MSH-09, MSH-10 and MSH-12 are now Passing.
- UIX-13 (Passing): a test types 20 sample words a user would use ("open", "report", "repair",
  "zoom fit", "dark", "import" and so on) into the command search and checks that the right
  command is in the first 3 results each time. The search itself (Ctrl+Shift+P) was UIX-28.
- UIX-02 and UIX-18 (In progress): the workflow bar has a second line that says, in words, how
  each of the five steps stands: Geometry, Mesh, Case Setup, Run & Monitor and Post-Processing
  are each "not started", "in progress", "complete" or "has errors" (never colour alone).
  Geometry has errors when the imported surface has open edges; Mesh when its last stage failed;
  Run when the solver failed (a stopped run stays in progress). `app::workflow_state` holds the
  rule with a 10-condition test, and a window test checks the line. History & Trust has no
  state. The tab names are the app's own, not the spec's Setup, Run and Results.
- UIX-24 (In progress): an automated contrast scan. It paints the six workflow tabs (advanced
  options off and on) and nine dialogs (OpenFOAM settings, General settings, Shortcuts, All
  settings, Theme, the command palette, About, Layouts, New project) in each theme, reads every
  text and the opaque fill under it, and fails any pair under 4.5:1 (3:1 for large text). Text on
  a disabled control's fill and text behind a modal backdrop are exempt (inactive components).
  It found one real fault, which is fixed: egui's weak text (helper notes, hints, "Default: ..."
  lines) was 3.3 to 3.5:1 on the light theme; the fade colour is now set so weak text is the
  `mid` token, 4.5:1 or more on every fill (new theme test). Not yet scanned: icons and control
  borders (3:1), plots and populated states of each screen.
- PST-16 (In progress): a mesh opens without holding its `faces` list. `foam_files::stream_faces`
  hands out whole faces in runs of about a million labels (only the 4-byte face offsets stay in
  memory); `poly_mesh::load_poly_mesh` takes each face's centre into its cells, keeps the boundary
  faces and just the faces the wall computations need (`compact_mesh::SparseFaces`), and divides
  the centre sums into the centres in place. The cell adjacency has 32-bit offsets. The y+ and
  wall-treatment readers read a big field file's header and `boundaryField` block only
  (`foam_files::read_boundary_field_text`) instead of the whole file written out as text, and
  field checks borrow (`ResultFields::vector_slice`/`scalar_slice`) instead of copying. Real
  OpenFOAM v2406 binary mesh, 15.6 million cells, with a kinematic viscosity: open 20.1 s and
  3.85 GB peak before, 7.3 s and 1.85 GB after. A 50 GB case of that mesh (55 time directories of
  U, p, k, epsilon and nut, hard-linked by `ORION_LARGE_TIMES=54` in the opt-in
  `real_large_case` test; 28.4 s and 4.34 GB before) opens in 6.1 s with a 2.2 GB peak, so both
  PST-16 limits hold for that shape. Stays In progress: no real 50 GB run (motorBike) has been
  opened, and the 4 GB limit holds to about 30 million cells at the open.
- MON-02: a transient run's residual plot is labelled "Time step" (its samples are numbered by
  time step) and the plots read at the solver's time (force coefficients, continuity and
  bounding quantities) are labelled "Time (s)", with the time shown as stored in the hover
  read-out (it was rounded to a whole number).
- UIX-28 (In progress): the command palette lists 50 commands (was 29). New: New Project, Import
  Geometry, Zoom to Fit, Zoom to Selection, Reset View, Clear Selection, Copy Coordinates (the
  open tab's 3D view), Use Dark Theme, Use Light Theme, Follow System Theme, General Settings,
  Re-run Interrupted Mesh, Cancel Mesh Run, Export Study Results, Open Latest Run Log, Toggle
  Notification Sound, Toggle Advanced Options (the open tab's), Next and Previous Workflow Tab,
  Reload Settings File and Reload Theme File. A command that cannot run now says what is missing
  inside the palette. Every command is also in Settings > Shortcuts for rebinding. Also: a
  `path-ok` mark on the droplet target folder field that the no-absolute-paths test flagged.
- UIX-37 (In progress): Case Setup marks its advanced options (A.3). The three custom scheme
  entries (divergence, gradient, laplacian) on the Numerics step and the function objects beyond
  forces, probes and residuals (field averaging, surface sampling, field minimum and maximum,
  surface averages) are hidden until the user turns on "Show advanced options", with the toggle
  on each step. Schemes that are already custom, a scheme with a problem, and a function object
  that is already checked stay in view so they cannot be forgotten. options.csv lists 9 more
  Case Setup rows, 5 of them advanced.
- UIX-30 (In progress): the 3D view's canvas now follows the theme. The light theme has a light
  canvas (the dark theme keeps its dark one) with its own text, cut-plane, pick-marker, vector
  arrow and contour-line colours, and the mesh surface and failed-check colours are one set that
  clears 3:1 on both canvases. Plots already use the theme's panel colours, and the colour bar's
  text and outline use the theme's ink. Tests check the canvas colour on each theme switch and
  the legend text contrast. Still open: the help wiki (does not exist yet) and the 20-screen scan.
- ADV-32 and ADV-33 (both Passing): the Study panel has a Droplet tracking section (`crates/app/src/screens/droplet_tracking.rs`).
  The user sets the icing envelope, liquid water content, median volume diameter, temperature and
  exposure time, the free-stream speed, direction and pressure, the release window, and the droplet
  density and release velocity (dust, sand and spray particles). Write droplet files writes the
  same cloud files and `icing-condition.json` as `orion droplet-case`, into a copy of the solved
  case the user chooses (the project's own case and a folder without a mesh are refused). The
  section shows the 5 FAA-11 condition fields and the analytical-ice mark before anything is
  written. FAA-11 stays In progress: no ice shape is grown or exported yet.
- UIX-12 (In progress): a status bar along the bottom of the window with four items: the solver
  state (not started, running with its iteration, converged, finished, failed, stopped), the mesh
  size (cells counted from the `checkMesh` report, or not generated / last attempt failed), the
  unit system (SI or Imperial, with the geometry's length unit) and the autosave state (no
  project, nothing to save, unsaved changes with the copy interval, recovery copy current,
  paused for the Recover Project? question). `app::status_bar` builds the texts from state;
  a test checks 10 scripted states. Not looked at on Windows yet.
- UIX-25 (In progress): a theme is a text file. Settings > Theme (also Settings > General >
  "Theme file…" and the command palette) shows every colour as a `token = #RRGGBB` line, applies
  the text with no restart, imports and exports a theme file, and puts the built-in colours
  back. 121 named tokens: `dark.*` and `light.*` (50 each: the palette, every widget state's fill,
  border and text, selection, links, window and panel colours), `failed_metric.1`-`6` and the
  stops of the five colour maps. A file with a problem is not used: each problem is listed with
  its line and the fix (a typo names the nearest token). The theme in force is kept in
  `theme.txt` beside `settings.txt`; a damaged file at start falls back to the built-in colours
  and shows its problems on the screen. Not done: the Windows timing and screenshot checks,
  and a way to edit a colour with a picker.
- MIL-13: the hazard log has a 15th hazard (HAZ-15) for a wrong water catch in droplet tracking, mitigated by
  ADV-32 and ADV-33.
- ADV-33 (In progress): the droplet tracking files also set up dust, sand and spray particles
  (`release_velocity_m_s` for particles that start at rest). On real OpenFOAM v2406 a particle
  released at rest into a uniform flow gave a relaxation time within 2.1 percent of the Stokes time
  (opt-in test `real_adv_33_particle_relaxation`). Particles stick at walls, no gravity settling
  or turbulent dispersion (`docs/droplet-tracking.md`).
- ADV-32 (In progress) and FAA-11 (In progress): `orion droplet-case <case> --conditions <json>` writes
  the OpenFOAM droplet tracking files (`case_writer::icing`) from the icing condition (envelope,
  liquid water content, median volume diameter, temperature, exposure time) and a release window,
  refuses parcels lighter than one droplet, and records the 5 condition fields with the
  analytical-ice-shape mark. On real OpenFOAM v2406 a cylinder in inviscid flow gave collection
  efficiencies within 1.7 to 4.3 percent of the published values at Stokes numbers 0.7, 2 and 5
  (opt-in test `real_adv_32_cylinder`). No ice shape is grown or exported, and
  real-water droplet Reynolds numbers (nonlinear drag) have no published reference here
  (`docs/droplet-tracking.md`).
- UIX-38 (In progress): `cargo run -p spec-check -- install-size <folder>` is the size script. It
  prints the size of the wiki, hover summaries (`glossary.csv`, `hover/`), icons and fonts, their
  sum (limit 60 MB) and the whole folder (under 300 MB, ARC-02), and exits 0 within the limits,
  1 over, 2 for a missing folder. No installer, wiki or fonts exist yet, so no clean-install
  measurement has been taken; the repository's icons alone are 0.14 MB.
- UIX-37 (Study panel): a search box and a "Show advanced options" toggle above the Study
  sections; each section (Parameters, Study matrix, Study results, Stability and control
  derivatives, Envelope load cases, Validation ranges) is hidden when a search matches none of
  its options. The parameter expression field (a user-written expression, A.3) is advanced: the
  Add row and the table show it only while the toggle is on. 20 Study rows in `options.csv`.
- MIL-15 (In progress): `docs/standard-user-install.md` lists where ORION writes (project folders,
  `%APPDATA%\ORION`, `%TEMP%`), and `cargo test -p app --test standard_user` fails when shipped
  source names a location or call that needs administrator rights, asks the system for a base
  folder outside the user profile, or a resource asks for elevation. The clean-machine run with a
  file-system monitor needs the installer and Windows and has not been run.
- MIL-13 (Passing): hazard log of the result-integrity hazards (`docs/hazard-log.md`, 15 hazards,
  each with severity, likelihood, MIL-STD-882E software criticality index and mitigating
  requirements). `cargo test -p spec-check` checks every row against the specification and the
  traceability table. The ratings are preliminary project judgement, not reviewed by a system
  safety engineer.
- FAA-09 (In progress): tool qualification kit. `cargo run -p spec-check -- qualification-kit
  --results <cargo test output> --out <file.md>` writes, for force and moment integration, the
  convergence report, the mesh convergence study and the validation comparison, the operational
  requirements, the test cases found in `crates/` and the result of each (`docs/tool-qualification.md`).
  No release process runs it yet, so it stays In progress.
- MIL-14 (In progress): `orion version-description <files…> --out <file>` writes the software
  version description of a build as Markdown: version, build identifier (`ORION_BUILD_ID` at
  build time, else named as not stamped), the delivered files, this version's release notes,
  the known problems, the build environment and the SHA-256 of each delivered file. No
  installer exists yet, so no release package holds it; the release process has to call it.
- MIL-12 (Passing): with measured data loaded (NUM-12), the Study results table export has a
  `<coefficient> comparison error` column for each coefficient the measured file has a column
  for: the case's value minus the measured value interpolated at the case's parameter, empty
  outside the measured range. The `<coefficient> uncertainty` columns carry the NUM-09 value
  (PR 415). The merged-table export keeps the comparison columns and adds no uncertainty column
  for them.
- UIX-27 (settings part): Settings > All settings (opened from Settings > General, "All settings…",
  or the command palette) lists 20 settings with a search box, one text field each, the values
  each accepts, and Save / Reset / Reset all / Reload from file. The same values are in
  `settings.txt` beside the app state (`Theme = Dark`, one line per setting, written on the first
  start and on every change). A change made in the screen is written to the file and used at
  once; a change made in the file shows in the screen when it is opened or reloaded; a line that
  cannot be used is named by number and ignored. The settings: theme, default unit, autosave
  interval, notification sound, compact toolbar (shared with Settings > General, which stays in
  step), and the values Run & Monitor and Post-Processing start with (divergence guard and limit,
  Courant warning, wall-time limit, memory cap, storage limit, stop on a monitored quantity with
  its quantity, tolerance and window, initial or final residuals, probe field, colour map and
  range, contour levels). The shortcut part of UIX-27 was already done (`shortcuts.txt`).
- UIX-37 (Run & Monitor, Post-Processing, Geometry): the run settings are grouped in four
  collapsible sections (Parallel run, Guards and warnings, Run limits, Convergence), the
  Post-Processing view controls in five (Colour, Cut plane, Iso-surface, Volume rendering,
  Streamlines) and the Geometry tools in six (Wrap surface, Transform, Patches, Patch types,
  Domain & Refinement, Material point), each with a search box that finds an option by name (42
  options listed in `options.csv`). Study is still to be grouped; the Settings screens hold fewer
  than 12 options each and stay as they are. No option on these panels is advanced yet.
- MIL-04 (Passing): a measured-data CSV gives its pedigree in `# source:`, `# citation:`,
  `# date:`, `# measurement uncertainty:`, `# test conditions:` and `# distribution:` comment lines.
  A file missing any of them is marked `Missing pedigree: <items>` in the comparison plot legend,
  under the on-screen note, and in the exported difference table, which now starts with the
  data set's name and pedigree as comment lines. The V&V report (data sources and risks), the
  validation and analysis report (validation part) and the record attached to the Post-Processing
  report now name the loaded measured data set with its pedigree items, and carry the same
  `Missing pedigree: <items>` mark when any is missing; a full pedigree shows no mark.
- MSH-17: the Run queue panel on Run & Monitoring has "Refine from result" with a "Cells to
  refine (percent)" field (default 20). It splits the cells where the velocity changes most in
  the case on the screen, maps that case's latest result onto the finer mesh with
  `mapFields -mapMethod cellPointInterpolate`, writes the new case beside the original
  (`<name>-refined`, never over an earlier one), queues it, and says "Refined the mesh from 100
  to 160 cells". It runs on its own thread with a spinner and a Cancel button; a case with no
  mesh or no result, or a mesh that is not hexahedral, gets the next action in words. Real
  OpenFOAM v2406 (lid-driven cavity): 100 to 160 cells, `checkMesh` passes. The smooth map cuts
  the second run's first Ux residual from 3.7e-1 to 4.3e-2, but MSH-17.1 (first residual below
  10 times the first run's last) is still not met: the ratio is about 1e6, because the coarse
  solution is not a solution on the finer mesh. MSH-17 stays In progress.
- FAA-07 (In progress): the release notes classify their changes. Each version section has a
  `### Result-affecting changes` part that names the functions a result-affecting change
  touches (`docs/release-notes-classification.md`), and `cargo test -p spec-check` fails when a
  section has none or an entry names no function. The classification of this release is a scan
  by Claude and still needs a maintainer's review.
- FAA-06 (Passing): the list of result-affecting problems (`docs/result-affecting-problems.md`,
  shipped as `crates/app/resources/result-affecting-problems.json`; each entry names the
  introduced and fixed versions, the affected functions and a workaround). A run now records
  the ORION version that ended it (`summary.orion_version` in `<project>.runs.json`); opening a
  project whose runs were made by an affected version shows a banner naming each problem.
  Runs made before the version was recorded are not judged. The shipped list is empty: no
  result-affecting problem is known.
- FAA-04 (Passing): `Export validation and analysis report…` on the credibility record writes a
  Markdown report (`numerical_trust::faa_report`) with the four parts of AC 20-146A: the model,
  the validation tests against the acceptance criteria (a run that cites no validation
  reference says so), the limits of the model, and the settled CL, CD and Cm with their
  combined numerical uncertainty (NUM-09: mesh part from the covering study, iteration part from
  the history, each part named). It also goes into the evidence package and its coefficient
  lines are the same as the V&V report's. A run with no compliance link says so.
- MIL-06 (In progress), FAA-01 (Passing), FAA-08 (In progress): the credibility record panel
  exports an evidence package folder (`Export evidence package…`): `case/` (the clean case
  export with mesh and geometry surfaces), `change-history/`, `logs/`, `credibility/` (the record
  with the compliance claim, and the V&V report), `README.txt` describing each file and its open
  format, and `manifest.json` with the SHA-256 and size of every file and the case-input hash.
  `orion import-evidence <package> <dest>` checks every hash and writes the case, ready for
  `./Allrun`; a changed, missing or unlisted file stops the import and is named. The second-
  machine rerun of MIL-06 and a ParaView reading for FAA-08 are not done yet.
- PHY-29 / PHY-30 / PHY-32 checked on the real solver (OpenFOAM v2406). Two opt-in tests drive
  the GUI's own study functions: `real_study_phy29` meshes a box wing with a hinged flap at
  0, 5, 10, 15 and 20 degrees with snappyHexMesh (settings identical byte for byte, each case
  folder records its angle, the flap's lowest point falls 0.026 to 0.097 m as the hinge
  geometry says); `real_study_phy32` runs a 24-case study (4 Mach x 2 altitudes x 3 sideslip
  angles, one shared mesh, two cases at once through the run queue) and checks the results
  table, the CSV export and 144 plotted points against each case's own `coefficient.dat`
  text. PHY-29 and PHY-32 are now Passing.
- MON-23: Run & Monitor has a Monitoring layouts section. Save layout stores the views as they
  are (residual fields cleared from the plot, initial or final residuals, the probe field, the
  criterion typed for each plotted value) under a name; Load layout shows them again, for a new
  run or after a restart. Saving under a used name asks before it replaces the layout. Delete
  layout asks first ("Delete the layout 'X'?"); Keep layout is focused and Escape keeps it.
- MIL-01 (In progress), FAA-01 (In progress): the credibility record panel exports a V&V report
  (`numerical_trust::vv_report`, Markdown in the MIL-STD-3022 V&V Report layout). It has a
  section for each item DoDI 5000.61 Section 3.1 lists (dates and authors, application and
  model versions, intended use, acceptability criteria, activities, data sources with dates,
  results, limitations/risks/assumptions); an item with no data reads `Not provided.` and none
  is left out. A new author field and a compliance claim form (14 CFR section, means, plan item,
  statement; `<project>.credibility.json`) link a run to its claim; the claim shows in the
  credibility record and the V&V report, and nowhere for a run with no link. The evidence
  package (MIL-06) is the third output and is not built yet; no real pitzDaily export was run.
- MON-06: surface-averaged values. Case Setup has "Surface averages (p and U on Inlet and Outlet
  patches)", which writes one `surfaceFieldValue` area-average function object per Inlet or
  Outlet patch; Run & Monitoring plots them (any `surfaceFieldValue` output in the case) with a
  p / U-magnitude choice. Checked on real OpenFOAM v2406 (pitzDaily outlet).
- MON-20: the live view on Run & Monitoring has a "Low-quality view (at most 25 percent of the
  cells)" checkbox. In low quality the surface and the cut plane use every fourth cell (never
  more than 25 percent; the view says "N of M cells"), and the iso-surface, volume and
  streamline views are off until it is switched back. The 30 frames per second on a 10-million
  cell case is not measured yet.
- PST-14: the PDF report now carries charts after its text, drawn as vector graphics (axes,
  ticks, legend; series differ by colour and dash so a black-and-white print still reads):
  the run's initial residuals by iteration (logarithmic) and each probe's pressure. A chart
  whose data is missing is left out. Checked on a real OpenFOAM v2406 pitzDaily run.

### Fixed
- Import mesh (and any converter run) failed silently when the project folder path contains a space: OpenFOAM drops the space from the mesh file path. The WSL bridge now rewrites every argument under the case path to the same space-free link it already used for `-case` (test `env_script_links_a_case_path_with_a_space_and_rewrites_paths_under_it`).
- MON-06: removing a probe while the solver runs no longer freezes the probe plot. The rows
  narrow with no note of which probe went, so the reader now matches each value to its probe
  by the case's current probe list: the removed probe's line ends (named "(removed)") and the
  others keep plotting. Checked on real OpenFOAM v2406 (pitzDaily, probe removed at step 246).

### Changed
- Renamed the app from StokesFOAM to ORION (OpenFOAM Research and Integrated Optimization
  Navigator): window and About titles, the `orion` binary and CLI, `<name>.orion.json` project
  files, the `%APPDATA%\ORION` settings folder, `ORION_*` environment variables, the markers it
  writes into case files, and the docs. Old projects, settings, case markers and `STOKESFOAM_*`
  variables are still read (a `<name>.stokesfoam.json` project is renamed on first open).

### Fixed
- A convergence study of a case with no `system/snappyHexMeshDict` (a blockMesh-only case such as
  an O-grid airfoil or pitzDaily) failed at its second mesh ("mesh-1: snappyHexMesh failed"):
  the study ran the full snappyHexMesh sequence on every refined copy. It now meshes such a
  case with blockMesh and checkMesh only, as the Mesh Workspace does. Found by the real
  airfoil study test below.

### Added
- UIX-34 (Model Tree): the study, each study case, the run queue, each queued case, and each
  probe have right-click menus (Add to run queue, Export study results…, Cancel, Remove probe,
  and the Open tab commands). With the 9 earlier tree objects and the 7 objects of the 3D view
  that makes 21 object types with a menu.
- PHY-31: the run queue on Run & Monitoring runs several cases at once. A "Cases at once" field
  (1 to 64, default 1; a bad value is refused next to the field with the fix) sets how many
  cases run together, one core each; the rest wait for a free slot, a case that fails does not
  stop the others, and cancelling one running case leaves the others running
  (`RunQueue::start_parallel`, `cases_at_once(core_limit, cores_per_case)`). Test with the stub
  backend: 8 cases, 2 at once, one failing on purpose: never more than 2 together, the other 7
  finish.
- NUM-09 (Passing), MIL-12: `numerical_trust::uncertainty` combines a coefficient's mesh part
  (the fine-mesh GCI of the latest completed mesh study times the value), iteration part (the
  NUM-02 history estimate) and time-step part as a root sum of squares, names every part that was
  not estimated and never counts it as 0. The Study results table export now carries that value
  in each `<coefficient> uncertainty` column (`unquantified` only when no part exists), and a
  "Numerical uncertainty (NUM-09)" section shows how each case's value was combined. The
  time-step part waits for the NUM-06 time-step study. The unit test gives the hand calculation
  (0.003, 0.004, 0.012 give 0.013) within 1 percent.
- UIX-27 (shortcuts part): every command, including Undo, Redo, and the command palette, has a
  shortcut the user can change. Settings > General > "Keyboard shortcuts…" (or the palette's
  "Keyboard Shortcuts…") opens Settings > Shortcuts: a search box, one labelled text field per
  command, Reset per command and for all, and a warning beside any shortcut two commands share
  (only the first runs). The bindings are kept in `%APPDATA%\ORION\shortcuts.txt` (one
  `Command name = Ctrl+Shift+K` line per change; an unusable line is named by number and
  skipped), read at launch and on opening the screen or pressing Reload from file. The menu
  accelerators, workflow-tab tooltips, palette rows, and undo messages show the shortcut in
  force. The searchable all-settings screen and its 20-setting file are not done.
- MSH-08: Mesh Workspace "Preview the base grid in the view". It shows the base grid the base
  cell size will give (cells along X, Y and Z, total cells, achieved cell size and how far it is
  below the setting, with a suggested size when it misses by more than 1 %), draws the grid
  lines on the three faces of the domain at its lowest corner (every k-th line for a fine
  grid), and lists each surface's cell size at its finest level. `meshing::preview` does the
  work from the domain and base size alone, so a 10-million-cell base grid previews in
  milliseconds (unit test: 215 x 215 x 215 = 9,938,375 cells, cell size within 1 %). MSH-08
  stays In progress until it is timed on a real 10 M-cell case on Windows.
- MSH-37, MSH-38: real OpenFOAM v2406 test of a convergence study
  (`crates/numerical-trust/tests/real_study_airfoil.rs`): a laminar NACA 0012 O-grid, ratio
  √2, three meshes made by the real `blockMesh` and solved by the real `simpleFoam` through
  `run_study`. Cell counts 1536, 3128, 6144 (achieved ratios 1.427 and 1.402 against 1.414, within
  5 %), and the Cd, Cl and Cm collected for each mesh equal the last row of that case's own
  `coefficient.dat` exactly. Both are now Passing (OpenFOAM 11 not run).
- MON-06: a probe added while a run goes on no longer stops the probe plot. Real OpenFOAM v2406
  widens each probes row from the next step on without rewriting the file's header; the rows
  were dropped, and now the new probe gets its own line (no value before it). A probe removed
  mid-run makes the solver's rows narrower with no note of which probe went, so the plot stops
  updating for the run; the next run's file is read as usual. Real v2406 does re-read
  controlDict for added probes (checked 9 s into a run; an edit in the first 2 to 3 s is missed).

### Added
- FAA-03: the measured-data comparison on Study results takes the numerical, input and measurement
  standard uncertainties (blank is 0) and applies ASME V&V 20: the validation uncertainty is
  their root sum of squares, and each row says whether the comparison error is within it or
  `no: larger than the validation uncertainty`. The differences CSV gets the two columns when
  uncertainties are entered. The numerical part is typed in for now; NUM-09 will supply it.
- MSH-17 (engine): `meshing::remesh` refines the mesh between two runs from the first run's
  result. It reads the gradient magnitude of a field (`postProcess`), picks the top fraction of
  cells with `topoSet` (`fieldToCell`), copies the case and splits those cells with
  `refineMesh`, and maps the solution with `mapFields -consistent`; `restart_checks` and
  `initial_over_final` compare the second run's first initial residuals with the first run's
  last final ones. Real v2406 test (`crates/meshing/tests/real_remesh.rs`): 100 cells to 160,
  `checkMesh` OK, and the second run settles to 1e-8, but its first residuals (3.7e-1) are
  about 1e6 times the first run's last final residuals (4e-8), so the "below 10 times"
  check (MSH-17.1) is not met: the mapped solution is piecewise constant in each split cell and
  `mapFields` does not map the flux `phi`. MSH-17 stays In progress; there is no screen for it
  yet.
- FAA-05: an opt-in test (`crates/case-writer/tests/real_faa05_pitzdaily.rs`) writes a real
  blockMesh'd OpenFOAM v2406 pitzDaily case through ORION's case writer ten times; all ten
  trees are byte-identical (same SHA-256 hashes). Running `simpleFoam` on two of them gives
  byte-identical force coefficients (Cd 3.471357000501e-02 at iteration 1000) and fields. Not yet
  run on OpenFOAM 11 or on Windows/WSL2.
- PST-14: File > Export Report… now offers PDF first (a name ending in .pdf writes a PDF; .txt
  still writes the text report). The report gains four sections read from the case files and
  the run's record: Setup (solver, time controls, turbulence model), Mesh statistics (cells,
  points, faces), Convergence history (status, final iteration, final residuals and the initial
  residuals at up to nine iterations of the solver log) and History state of the run (the
  change-history entry and input SHA-256 the run started from, or a plain statement that it was
  not recorded). The PDF is written by ORION itself (A4, fixed-pitch text, no library) and read
  back with pdftotext. Charts and figures are not in the report yet.
- UIX-41 (non-ASCII part): a test saves a project whose folder and name hold 10 non-ASCII
  characters (accents, Greek, Cyrillic, Han), runs it to convergence, and reopens it with its run
  history. The text-in-resource-files and 40 %-longer-language parts are not done.
- UIX-28: Ctrl+Shift+P opens a command palette. Typing part of a command's name lists the
  matching commands, best match first (name, workflow group, shortcut); Up/Down and Enter, or a
  click, runs one; Escape closes it and returns focus. A command that cannot run now (Stop with
  no solver running) stays listed, says "not available now" and gives the reason when chosen.
  It lists 24 commands (File, Geometry, Mesh, Run, Results, View, Help and the six workflow
  tabs); a search for each by its exact name puts it in the first 3 results. The target is 50
  menu commands, so UIX-28 stays in progress.
- FAA-02: the Study results section has a "Validation ranges" part. Record the Mach number,
  Reynolds number, angle of attack, sideslip and configuration each validation comparison covers
  (type them, or fill them from the loaded measured data's columns); the ranges are saved in
  `<project name>.validation.json`. Once a range exists the results table gets a Validation
  column: a case outside every range of the same configuration reads `extrapolated: Mach number
  outside` (naming each parameter outside), one inside reads `within the validated range`, and a
  configuration with no range reads `not validated`. A case's Mach and Reynolds numbers come from
  its speed or Mach parameter, altitude and reference length.
- MSH-16: an "Adaptive refinement" section in the Mesh Workspace sets `dynamicRefineFvMesh`
  for the solver run: the refinement field and its lower and upper level, the refine interval,
  the maximum cell count, the buffer layers, the most refinement levels and an unrefine option
  (with its level). Found on real OpenFOAM v2406: OpenFOAM only stops refining once the mesh
  already has `maxCells` cells, and one step can split every cell into 8 (a limit of 3000 on a
  100-cell mesh reached 6400 cells), so ORION writes `maxCells` as one eighth of the maximum cell
  count you set. In a 1000-step run that refines everywhere the mesh then never went above the
  limit (opt-in `real_adaptive` tests), and with the unrefine option on and nothing to refine,
  6400 cells fell to 100. Cannot be used together with rotating AMI zones (both write
  `constant/dynamicMeshDict`). Saved in the project and recorded in the change history.
- PST-12: Post-Processing has "Export animation (PNG sequence)…": pick a folder and every stored
  time is shown in turn and captured from the 3D view as `frame_00001.png`, `frame_00002.png`,
  … in time order, with a `frames.csv` naming each frame's time. A progress bar with Cancel
  shows while it runs (the frames already written stay), and the time shown before is shown
  again afterwards. A case with fewer than two stored times is refused in text. Animations of
  parameter studies and video files are not done yet.
- PHY-42: a test kills a process that is appending to a project's change history (12 rounds, 5 to
  161 entries written, no clean-up runs) and loads the log: every entry the process finished is
  there in order, the file is one JSON object per line of valid text, and no line is cut short.
- UIX-34 (3D view): a right-click in a 3D view picks the object under the pointer (a cell when
  the view has a mesh, else a face; the pick mode when one is on: point, edge, face, part) and
  opens a menu headed by what was met. It lists only the valid commands: Zoom to selection, Copy
  coordinates (to the clipboard), Clear selection, Zoom to fit and Reset view. A click on empty
  space lists Zoom to fit and Reset view. A right-click only selects: it fills no armed pick
  input and opens no query panel. With the model tree's nine object types that is 16 object
  types with a menu; the target is 20, so UIX-34 stays in progress.
- MON-06: Run & Monitoring has a Probes section: the probe points of the case (with a Remove
  button each), a field to add a point (x y z in metres, a bad point is explained in text), and
  a plot of p or the U magnitude at every probe against iteration, read from the solver's probes
  output while it runs. An add or remove is written to `system/controlDict` with
  `runTimeModifiable` on and recorded in the change history. The probes entry written this way
  ran in a real OpenFOAM v2406 pitzDaily run, but the real solver did not re-read controlDict
  mid-run in the cloud test container (not even a changed endTime), so a probe added during a
  run is unverified against a real solver on WSL2. Surface-averaged values are not plotted yet.
- FAA-10: the Study matrix (Explicit list of cases) has an "Envelope load cases" form. Enter the
  design speeds V_A, V_C and V_D (equivalent airspeed, m/s), the positive and negative limit load
  factors, gust points (`C 130 0.8`) and the altitudes; Make load cases fills the list with each
  corner point of the manoeuvre (A, D, E, F) and gust envelopes at each altitude, setting the Mach
  number and altitude parameters from the standard atmosphere. Each case carries its envelope
  point label (`A at 0 m, n = 2.5`) in the matrix, the study case record and the cases CSV
  (`point` column). With a wing loading and lift-curve slope, each case also sets the angle of
  attack its load factor needs. Same-flow cases at different load factors stay separate cases.
- MSH-28 / MSH-29: rotating zones with a sliding (AMI) interface for true transient rotor-stator
  runs. The Mesh Workspace has a "Rotating zones (AMI)" section: add up to 8 cylinders, each
  with its own origin, axis, radius, extent, rotation rate (rpm or rad/s, negative turns the
  other way) and interface refinement level. A mesh run writes each interface into
  `snappyHexMeshDict` (a smooth `searchableCylinder` with its own cell and face zone), runs
  `createBaffles` and `mergeOrSplitBaffles -split` to make the `<zone>_AMI1` / `<zone>_AMI2`
  `cyclicAMI` patch pair, and writes `constant/dynamicMeshDict` (`multiSolidBodyMotionSolver`)
  so each zone turns at its own rate. `meshing::ami::parse_ami_weights` and `weight_check` read the
  solver's `sum(weights)` lines against 1 ± 0.01. On real OpenFOAM v2406 (opt-in
  `real_ami` tests), one full revolution of one zone and of two counter-rotating zones kept every
  AMI weight sum between 1.00000 and 1.00026, and `checkMesh` passed at the start, at a quarter
  turn and at the end. Without splitting the shared interface points the mesh at a quarter turn
  is inside out, so the split stage always runs. An AMI zone cannot be used together with the
  steady MRF zone or polyhedral conversion; either is refused with the fix.
- UIX-37 (first part): `crates/app/options.csv` lists the options the app shows (id, panel,
  section, label, `basic` or `advanced` flag; a row without a flag fails a test). The Mesh
  Workspace settings are now in six collapsible sections (Parallel run, Mesh resolution,
  snappyHexMesh stages, Rotor zone, Boundary layers, Feature edges) under a search box that finds
  an option by name, shows only the sections that hold a match and says what it found. Case
  Setup's manual dictionary editor (an advanced option) is hidden until "Show advanced options
  (manual dictionary edits)" is on; it stays in view when edits are already saved. The other
  panels are not yet in the list.
- MIL-08 (GUI): the Study results section has a "Stability and control derivatives" part. Choose
  the swept parameter (alpha, beta or a control), the parameters that hold each case's alpha and
  beta, the reference alpha0 and beta0, and the body, stability or wind axes; press Compute
  derivatives to see every derivative per degree and per radian with its fit residual, and
  Export derivatives (CSV)… to write the same file `orion study-derivatives` writes.
- MIL-12: the study results table (and the merged table) has an `<coefficient> uncertainty`
  column for each coefficient. It reads `unquantified` until a numerical uncertainty (NUM-09)
  exists; it is never blank for a coefficient that has a value. MIL-12 stays In progress: no
  uncertainty or validation comparison error value is written yet.
- MON-07: a "Field minimum and maximum" choice in Case Setup's function objects writes a
  `fieldMinMax` function object for p, U and the turbulence fields, and the Run & Monitoring
  field-range plot shows the minimum and maximum of every one of them each iteration (not only
  fields the solver had to bound). Checked against a real OpenFOAM v2406 pitzDaily run.
- MSH-44: every mesh of a convergence study records its mesh version (a SHA-256 over the
  mesh's points, faces, owner and neighbour files) when its run starts. After the project is
  reopened the study shows all three meshes, each with its version and whether the mesh on disk
  still matches ("Matches", "Missing", "Changed since the run"), and all its results. A missing
  or changed mesh is named above the results with the fix (start a new study). Studies saved
  before this show "Not recorded".
- MIL-08: `orion study-derivatives <study> --out <file> --sweep alpha|beta|<control>` writes the
  static stability and control derivatives of a finished study (CX, CY, CZ, Cl, Cm, Cn, and CL in
  the lift axis, against the swept parameter, per degree and per radian) in the stability and
  body (or wind) axes fixed at a reference alpha and beta, with the sign convention, axis names,
  reference area and length and moment reference point in the header. Synthetic linear
  coefficients give the known derivatives to rounding.
- MSH-30: an "Apply blade preset" button under Surface refinement gives each surface named like
  a rotor blade (blade, rotor, propeller, fan, impeller or turbine) levels 4 to 5 and each tip
  (also named "tip") levels 5 to 6; other surfaces stay as they were. The levels appear per
  surface in `snappyHexMeshDict`.
- PHY-33: a warm-start switch for studies (Study matrix section). With it on, each case that
  shares the study's mesh maps the solution of the nearest completed case (nearest in the
  parameters, each scaled by its range; ties to the lower case) with `mapFields` before it runs,
  and starts cold, saying why in its `study_case.json`, when none has completed or the mesh is not
  shared. On real OpenFOAM v2406 (pitzDaily at inlet speeds 10 to 14 m/s, tutorial tolerances)
  the five cases took 1426 iterations cold and 319 warm.
- MIL-10: the Case Setup flow condition calculator names its atmosphere model and offers the
  MIL-HDBK-310 hot and cold atmospheres (1-percent high and low temperature values, 0 to 80 km)
  next to the 1976 standard atmosphere. The handbook has no tropical or polar atmosphere, so
  those two are not offered.
- MIL-09: the Force Breakdown reports forces and moments in body, stability or wind axes (an
  Axis system choice with the angle of attack and sideslip); the table names the axis system, the
  reference area and length and the moment point. A known vector at alpha 10 and beta 5 degrees
  matches a hand calculation to 1e-9.
- MSH-26 / MSH-27: the Mesh Workspace's stage settings have a "Rotating zone (MRF)" section: name,
  origin, axis, radius and extent in the project unit, the rotation rate in rpm or rad/s, and the
  patches that do not rotate. A bad field is named in text beside it and takes focus when Mesh is
  clicked. Mesh writes `topoSetDict` and `constant/MRFProperties` (in metres) and runs `topoSet`
  to make the cell zone; the zone is saved with the project and shown in the change history.
- MSH-26 / MSH-27 (engine, no screen yet): `meshing::rotor_zone` makes a rotating cell zone from
  an axis, origin, radius and extent (`topoSetDict` with `cylinderToCell` and `setToCellZone`)
  and writes the `constant/MRFProperties` entry with the same origin and axis and omega from rpm
  or rad/s, with non-rotating patches. A mesh run can run `topoSet` before `checkMesh`. On real
  OpenFOAM v2406 the zone of a blockMesh box held 2530 cells, the same as an independent count.
- MIL-11: the sectional loads are checked on a real finite wing (OpenFOAM v2406, 20 strips along
  the span add up to the `forces` lift and drag within 1e-5 %); opt-in test
  `real_mil_11_wing_sections_sum_to_the_forces_lift`.
- MSH-25: the Mesh Workspace guidance asks for the chord and gives the leading-edge surface cell
  size for icing and particle-tracking preparation (0.1 % of the chord), changing with the chord.
- MSH-19 / MSH-23 / MSH-24: the Mesh Workspace's meshing guidance starts with the solver family
  chosen in Case Setup's Physics questions: each of the seven families (incompressible,
  compressible, hypersonic, multiphase, heat transfer, combustion, particles) gives its own
  recommendations. For multiphase, a typed interface band thickness gives the cell size that
  puts at least 10 cells across it and the Courant limit; for heat transfer, typed fluid and
  solid cell sizes at the interface show their ratio and a warning, naming the side to change,
  when it is over 2.
- MSH-42: statistical convergence of a transient or LES run's coefficients: the running mean,
  the standard error and the effective sample size from the autocorrelation (Geyer's initial
  positive sequence). Time averages and spectrum on Run & Monitoring now also show each
  coefficient's standard error, its 95 % interval (two standard errors) and the number of
  independent samples. A synthetic AR(1) signal's true mean is inside the 95 % interval in at
  least 950 of 1,000 trials; one standard error alone holds about two trials in three.
- PHY-11 / PHY-12: Help Me Choose under the Physics questions: five questions (flow speed,
  geometry, steady or unsteady, what to learn, compute available) give a recommended physics
  type, time treatment and turbulence approach with a reason for each; Accept fills the Physics
  answers, which stay changeable, and changed questions can be run again.
- PHY-01: a Physics wizard at the start of Case Setup: physics type (incompressible,
  compressible, hypersonic, multiphase, heat transfer, combustion, particles), steady or
  transient, and laminar / RANS / LES / DES. Each answer names its solver in both OpenFOAM
  v2406 and OpenFOAM 11 (`foamRun -solver …`) and its simulationType, says whether ORION writes
  that case yet, or explains why a combination is not valid (steady LES, steady VoF) and what
  to choose instead.
- MON-08: a Convergence state section on Run & Monitoring: every plotted residual and Cl, Cd,
  Cm with its latest value, an editable criterion (a residual target, defaulting to the case's
  residualControl; a coefficient tolerance in percent) and its state: Converged, Not converged
  or Diverging (growing residuals are caught within 20 iterations). The folded heading counts
  the values in each state.
- PHY-34: Run study on a study that already exists updates it: only the matrix's cases that no
  existing case has (same parameter values) are made, numbered after the others, and queued;
  existing cases are not touched, cases no longer in the matrix are kept, and unfinished case
  folders are remade. A folder ORION did not make is still refused.
- PHY-30: when a study only changes the flow (no control surface turns), Run study copies the
  mesh once into `<project>.study/shared-polyMesh` and every case's `constant/polyMesh` refers
  to it through hard links (copied where links are not possible); each `study_case.json` names
  the shared mesh.
- Run study: Escape cancels the study copy; closing the window during the copy cancels it and
  closes once its folder is removed; a study folder left unfinished (ORION stopped mid-copy) is
  marked, reported in Study results, and remade by the next Run study.
- PHY-25 / PHY-29: control surface deflections turn geometry. A flap, aileron, elevator or
  rudder parameter gets Set hinge on its Parameters row (its surface patch, a hinge point in
  metres and a hinge axis). Run study turns that patch in each case's surface and feature-edge
  files about the hinge by the case's angle and removes the copied mesh, so the queue meshes
  each case again with the same meshing settings.
- PHY-32: a Study results section in Case Setup, under the Study matrix: a plot of any
  coefficient in the cases' force-coefficient files (CL, CD, CmRoll, …) against any study
  parameter, one line per setting of the other varied parameters; a table of every case's last
  complete row with the solver's own text; cases not run yet say so; Export results (CSV)….
- NUM-01 / NUM-02: a Convergence report on Run & Monitoring once a run ends: each field's
  final residual against its residualControl target, each force coefficient's variation over
  the last 10 % of iterations against the tolerance, an estimated iterative error per
  coefficient (Aitken extrapolation of the tail, plus oscillation), and a PASS/FAIL verdict
  that names what failed.
- MIL-03: exported reports and polar files carry the configuration identity: ORION version
  and build id (the source commit, embedded at build time), the OpenFOAM version (from the
  solver log, else the chosen installation), the WSL2 distribution and a SHA-256 of the case's
  `0/`, `constant/` and `system/` files. An attached credibility record rides in the report.
- PHY-15: a standard-atmosphere flow-condition calculator on the Case Setup Boundary
  Conditions step. Enter altitude plus velocity, Mach or Reynolds number to see temperature,
  pressure, density, viscosity, velocity, Mach and Reynolds, then "Use these values" to fill
  Inlet velocity, Kinematic viscosity and Freestream density. Warns above Mach 0.3. New
  `case_writer::atmosphere` (1976 US Standard Atmosphere to 86 km, Sutherland viscosity).
- PHY-18: scheme presets (Robust, Balanced, Accurate) on the Case Setup Numerics step. A preset
  fills the divergence, gradient and Laplacian fields, which stay editable (an edit shows
  Custom). Robust is the old default. snGradSchemes now follows the Laplacian's non-orthogonal
  correction. Each preset converges OpenFOAM 11's pitzDailySteady.
- `orion export-polar <cases> --out <dir>`: the CFD drag polar of a set of finished cases
  (one per angle of attack) as `polar.csv`, `polar.json` and `aero_cfd.toml`, the `[aero_cfd]`
  table AVIDES sizes with. Wind-axis CL/CD/Cm averaged over the last 50 samples, a settled
  flag per case, and AVIDES's polar fit (cd0, k1, CL slope). Format:
  `docs/contracts/polar-format.md` (ORN-C-005).
- UIX-36: pick in the Geometry and Mesh 3D views in six modes (point, edge, face, cell,
  part, box region), with the selection highlighted on the frame of the click; a "Pick"
  button beside every entity input (material point, refinement boxes, transform pivot and
  mirror plane, refinement zone coordinates, cell set).
- PHY-33 / PRJ-04 evidence (tests only, no behaviour change): `real_study_phy33` runs one
  sweep of 5 angles of attack cold and warm through the study and queue code the GUI uses and
  asserts warm iterations <= 0.7 x cold; `study_prj04` compares the files of a 5-angle study
  with its base case.

### Changed
### Fixed

### Result-affecting changes
A result-affecting change can change a computed result without an error message (FAA-07,
`docs/release-notes-classification.md`). Each entry names the functions it touches.
- None found in the changes above. Reviewed on 17 December 2026 by a scan of the entries for
  edits to what the solver is given or to how a coefficient, convergence verdict or study value
  is computed; a maintainer should confirm this review before the release is published.
- A case whose controlDict names icoFoam, interFoam, buoyantSimpleFoam, buoyantPimpleFoam,
  reactingFoam, scalarTransportFoam or another listed v2406 solver is now run with that solver;
  development builds before 24 December 2026 ran it with simpleFoam (on OpenFOAM 11, with the
  incompressible fluid module). No released version is affected (functions:
  `wsl2_bridge::installation::OpenFoamVersion::solver_command_for`,
  `wsl2_bridge::installation::SOLVER_APPLICATIONS`, `V2406_ONLY_APPLICATIONS`).

---

## [0.1.0] — UNDER DEVELOPMENT

Initial development.

### Result-affecting changes
- None: no release has been published, so there are no earlier results to affect.
