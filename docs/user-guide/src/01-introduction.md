---
title: Introduction
---

# Introduction

This guide describes ORION version 0.1.0 as it is built today. Version 0.1.0 is still in development. Where a feature exists only on the command line, or only partly, the text says so. Features that are not built are listed in one place, @sec:limits, and never appear inside a step-by-step procedure.

## What ORION is

ORION is a Windows desktop application that takes an [OpenFOAM]{.idx} simulation from a geometry file to a checked result without hand-edited dictionaries. You import a surface, mesh it, describe the flow, run the solver, inspect the result, and keep a record of every change and of how far the result can be trusted. Every step is a screen in the application, and the application writes the OpenFOAM case files for you.

ORION does not contain a solver. It drives an OpenFOAM installation that you install separately inside [WSL2]{.idx} (Windows Subsystem for Linux, version 2). Two OpenFOAM releases are supported:

- OpenFOAM v2406 (the ESI/OpenCFD release), driven through programs such as `simpleFoam` and `pimpleFoam`.
- OpenFOAM 11 (the OpenFOAM Foundation release), driven through `foamRun -solver ...`.

The application is a native Windows program written in Rust. It runs the meshing and solver programs inside your WSL2 distribution and reads their output back. It does not send data over the network, it has no telemetry and it makes no update check. You can use it with the network disconnected once OpenFOAM is installed.

## Who it is for

This guide is written for engineers and students who understand the physical problem they want to simulate but do not want to learn the OpenFOAM file layout first. You should be comfortable with:

- the idea of a computational mesh, and of cell quality measures such as non-orthogonality and skewness;
- basic flow quantities: freestream velocity, kinematic viscosity, turbulence intensity, lift and drag coefficients;
- installing software on Windows and using a command prompt for a few one-line commands.

You do not need to know Linux, the OpenFOAM dictionary syntax, or `snappyHexMesh` settings.

## What it can do today

- **Geometry.** Import ASCII and binary STL, and STEP files (AP203, AP214, AP242), with a unit choice. Check that the surface is watertight, repair or wrap it, transform it, detect feature edges, and name patches (wall, inlet, outlet, symmetry).
- **Meshing.** A `blockMesh` background mesh and `snappyHexMesh` with surface refinement, refinement zones, distance shells, boundary layers and an optional polyhedral conversion. Structured O-grid, airfoil and axisymmetric pipe meshes from the command line. Gmsh and Fluent `.msh` meshes can be imported. A mesh quality gate runs `checkMesh`, lists each failed check with its values and blocks the solve until you fix the mesh or record a justified override.
- **Case setup.** A four-step wizard writes a complete case for five solver families: steady and transient incompressible RANS, steady and transient compressible RANS, and transient incompressible laminar flow. Turbulence models are `kEpsilon`, `kOmegaSST` and `SpalartAllmaras`. A Physics section maps other combinations of physics, time treatment and turbulence approach to the right OpenFOAM solver and says whether ORION writes that case yet.
- **Studies and templates.** Parametric studies on the Case Setup tab, and application templates (pipe flow, gas properties, acoustic pulse, atmospheric boundary layer, heated plate, porous media, venturi cavitation, droplet tracking).
- **Run control.** Start, pause, stop, resume and queue runs, in parallel if you ask for it, with live residuals, force coefficients and probes, divergence and resource guards, and run notifications.
- **Post-processing.** Cut planes, vectors, contours, iso-surfaces, streamlines, force breakdown, y+ checks, time stepping, and exports to VTK, CSV, PNG and PDF.
- **History and trust.** Every change is logged and can be suppressed or rolled back. Mesh-convergence studies give a Grid Convergence Index, and each run has a credibility record.
- **Automation.** A headless mode runs sweeps from a script, and a set of `orion` subcommands writes cases, exports and reports (@sec:headless).

## What it is not

Read this list before you invest time in a project.

- **It is not a general-purpose OpenFOAM front end yet.** Case Setup writes RANS and laminar cases. LES, DES, multiphase and reacting setups, rotor performance outputs and hypersonic real-gas models are not built (@sec:limits).
- **It reads STL, STEP and Gmsh or Fluent meshes only.** IGES, OBJ and PLY are not supported, and there is no link back to the CAD file.
- **The zero-angle flow direction is +X.** The free stream enters through the domain face at the minimum X and leaves through the face at the maximum X. Orient the geometry so that its flow direction is +X, then turn the flow with the angle of attack and sideslip on Case Setup.
- **It does not replace engineering judgement.** The mesh-quality gate, the convergence study and the credibility record help you document how far to trust a result. They do not prove that a result is right.
- **It is not code-signed yet.** There is a per-user Windows installer, but it is unsigned, so Windows SmartScreen may warn (@sec:installation).

## How the pieces fit

Three layers cooperate.

1. **The ORION window.** A Windows program with a workflow bar of six screens. It holds your project, validates your input, and writes the OpenFOAM case.
2. **WSL2 and OpenFOAM.** `blockMesh`, `snappyHexMesh`, `checkMesh`, `decomposePar`, the solver and the reconstruct tools run in a WSL2 distribution (for example Ubuntu). ORION starts them through `wsl.exe` with argument lists, never through a shell string, and follows their log output.
3. **Files on disk.** Your project is a small JSON file with companion files beside it (@sec:projects). The OpenFOAM case itself is a normal OpenFOAM case folder next to it, `<project>.case`, so you can open it in any other OpenFOAM tool.

Because the case is a normal OpenFOAM case, nothing the application does is hidden from you. The application only automates the writing and the launching.

## The six screens

The workflow bar at the top of the window has six tabs. They are meant to be used from left to right, and the application locks later steps until the earlier ones are done. Ctrl+1 to Ctrl+6 open them.

| Tab on the bar | Screen | What you do there |
|---|---|---|
| Geometry | S-01 | Import an STL or STEP surface, check it is watertight, name the patches, define the flow domain and refinement boxes. |
| Mesh | S-02 | Set mesh resolution and boundary layers, generate the mesh, read the quality check. |
| Case Setup | S-03 | Choose physics and solver family, assign patch roles, set flow conditions and turbulence model, choose numerical schemes, click Solve to write the case. Studies and templates live here too. |
| Run & Monitor | S-04 | Start, pause, stop, resume and re-run the solver; watch residuals and force coefficients; manage run history and the run queue. |
| Post-Processing | S-05 | Inspect fields on cut planes, probe values, read force breakdowns, export results and a report. |
| History & Trust | S-06 | Review every recorded change, suppress or roll back edits, run a mesh-convergence study, view the credibility record. |

: The six screens. {#tbl:01-1-the-six-screens}

The "S-nn" numbers come from the product's screen inventory and are used in some on-screen messages. They are not shown on the tabs themselves. Under the tabs, one line states each step in words: `Geometry: complete  ·  Mesh: in progress  ·  ...`.

## One-page workflow map

![The main window with the workflow bar. The six tabs run left to right.](img/screens/main-window-dark.png){#fig:main-window width=90%}

@fig:main-window shows the workflow bar. The numbered path below is the shortest route from nothing to a result. Chapter 3 walks through it click by click.

1. **Start a project.** Click **New Project** on the Geometry tab (or press Ctrl+N), give it a name and a unit.
2. **Choose OpenFOAM.** On the first start ORION looks for OpenFOAM in WSL2 and, if there is exactly one installation, chooses it. Otherwise open **File > Settings…** and pick one.
3. **Import geometry.** Click **Import Geometry…** and choose a closed STL or STEP file. Fix open edges with **Repair** if the application reports loops.
4. **Name the surface.** Select faces and use **Name selection as patch…**. Every surface you want to treat as a wall, or to refine, needs a patch name.
5. **Define the domain.** Accept the default domain (10 chords upstream, 20 downstream) or change it. Check that the **Material point** is in the air, not inside the body.
6. **Mesh.** On the Mesh tab, click **Mesh**. Read the Mesh Check table. If a check fails, use **Apply and Re-mesh** or **Override…** with a justification.
7. **Set up the case.** On Case Setup, choose a solver family, walk through the four steps and click **Solve**. This writes the case files.
8. **Run.** On Run & Monitor, click **Run**. Watch the residual plot. When the run converges, Post-Processing opens.
9. **Inspect.** Add a cut plane, pick values, read the force breakdown, and click **Export Report…**.
10. **Record trust.** On History & Trust, review the change history. Optionally run a mesh-convergence study and attach the credibility record to the report.

## Conventions used in this guide

- Names of buttons, tabs, menu items and fields appear in **bold** exactly as they appear on screen, including the trailing ellipsis (**Import Geometry…**). Messages shown by the application are quoted in full in `code font`.
- Keyboard shortcuts are written as Ctrl+O, Shift+F5.
- `Code font` is used for file names, folder names, OpenFOAM keywords and command lines.
- Callout boxes:

::: note
A note adds a fact you may need.
:::

::: tip
A tip saves time or avoids a common mistake.
:::

::: warning
A warning marks an action that can lose data or produce a misleading result.
:::

- Figures are screenshots. The application has a dark and a light theme (**Settings > General**); screens look the same apart from colour.

## How this guide is organised

Part 1, Getting started, covers installation, a 15-minute guided run and a tour of the window. Part 2 explains the concepts behind the settings. Part 3 has one chapter for each of the six screens, followed by chapters on projects and files, settings, keyboard use and accessibility, and ParaView. Part 4 has worked examples. Part 5 is reference: troubleshooting entries built from the program's real messages, frequently asked questions, a settings reference, file format descriptions, and a chapter on what is still open.

If you only have time for one chapter, read Chapter 3 and then keep Chapter 50 (Troubleshooting) open while you work.

## Licensing and trademarks

ORION is released under the MIT licence. OpenFOAM is licensed under the GNU General Public License, version 3 or later. ORION runs OpenFOAM as a separate program and does not link to it. This offering is not approved or endorsed by OpenCFD Ltd, the producer of the OpenFOAM software and owner of the OpenFOAM trademark, or by the OpenFOAM Foundation. OpenFOAM is a registered trademark of OpenCFD Ltd. The same notice appears in the **About ORION** dialog and in the installer.
