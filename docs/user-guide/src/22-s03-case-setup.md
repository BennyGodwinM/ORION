---
title: "S-03 Case Setup"
---

# S-03 Case Setup {#sec:s03}

The **Case Setup** tab (page heading `Case Setup`) is a four-step wizard. You say what each mesh patch is, give the flow conditions and the turbulence model, choose the numerical schemes, and click **Write case**. **Write case** writes the OpenFOAM case files. You never edit a dictionary by hand, though you can preview and edit the generated files on the Review step.

## Purpose

- Assign a role to each boundary patch of the mesh.
- Choose the solver family from the physics of the problem.
- Enter the inflow speed and direction, turbulence quantities and fluid properties, or fill them from an altitude and speed.
- Optionally switch on force and moment monitoring and other function objects.
- Choose the turbulence model, the numerical schemes, the solver controls, the linear solvers and how the fields start.
- Export the whole setup as a text file, or import one.
- Write a complete case: `controlDict`, `fvSchemes`, `fvSolution`, the field files in `0/`, the fluid and turbulence property files, and the force function objects.

## When the tab is available

The **Case Setup** tab stays greyed out until the mesh passes the quality gate or you record an override on the Mesh screen. It never opens while a named patch has 0 faces in the mesh (Chapter 21).

The screen is built from the actual patches found in `constant/polyMesh/boundary` of the case folder. If you re-mesh, the wizard keeps your values but **Run & Monitor** locks until you click **Write case** again, because meshing rewrote the case files.

## Anatomy

![Step 2 of the Case Setup wizard, Boundary Conditions.](img/screens/s03-case-setup-step2-dark.png){#fig:s03-step2 width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

Every step has the same layout.

1. A heading line: `Step N of 4 · <step name> · <solver family>`, for example `Steady incompressible RANS (simpleFoam)`.
2. The step's fields, each with its label, its unit in the label, and its error message directly beneath it.
3. The navigation buttons at the bottom: **Back** (from step 2 on) and **Next**. On step 4 the buttons are **Write case** and **Back**.

The four steps are **Patch Roles**, **Boundary Conditions**, **Numerics** and **Review**.

## The states

| State | What you see | How you leave it |
|---|---|---|
| **Empty** | The **Physics** section, then `Choose a solver family to begin.` and a list **Solver family** showing `Select a solver family`. | Choose a family from the list. Only families that fit the Physics answers are offered. |
| **Populated** (steps 1 to 4) | The wizard. | Fill each step and click **Write case**. |
| **Populated, solved** | Only the line `Case written — no manual dictionary edit required.` | See "After Write case". |
| **Error** | `Could not set up the case.`, one or more messages, and **Retry**. | Fix the cause and click **Retry**. |

: The states. {#tbl:22-1-the-states}

### Physics and the solver family

The **Physics** section has three lists: **Physics type** (Incompressible, Compressible, Hypersonic, Multiphase, Heat transfer, Combustion, Particles), **Time treatment** (Steady, Transient) and **Turbulence** (Laminar, RANS, LES, DES). Under them the screen names the solver for every combination, in both OpenFOAM lines: `Solver: <application> (OpenFOAM v2406), foamRun -solver <module> (OpenFOAM 11); simulationType <type>.` The same case runs on both lines.

**Help Me Choose** asks five questions (flow speed, flow geometry, steady or unsteady, what you want to learn, compute available). **Recommend** gives a physics type, time treatment and turbulence approach with the reason for each part, and **Accept recommendation** fills in the Physics lists.

ORION writes five solver families:

| Physics, time, turbulence | Solver family |
|---|---|
| Incompressible, steady, RANS | `Steady incompressible RANS (simpleFoam)` |
| Incompressible, transient, RANS | `Transient incompressible RANS (pimpleFoam)` |
| Compressible, steady, RANS | `Steady compressible RANS (rhoSimpleFoam)` |
| Compressible, transient, RANS | `Transient compressible RANS (rhoPimpleFoam)` |
| Incompressible, transient, laminar | `Transient incompressible laminar (icoFoam)` |

: Solver families. {#tbl:s03-families}

For any other combination (LES, DES, multiphase and so on) the screen says `The Case Setup wizard has no solver family for <answers> yet. Choose Incompressible or Compressible, and RANS, under Physics to set up a case here.` and offers no family, so no control of another family can appear.

![The Empty state: choose a solver family to begin.](img/screens/s03-case-setup-empty-dark.png){#fig:s03-empty width=90% fig-alt="The Case Setup screen before a solver family is chosen: the heading Choose a solver family to begin, a short explanation, and the Solver family list showing Select a solver family."}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

Choosing the family reads the patch list from the mesh and starts the wizard on step 1 with one row per patch. A patch you gave a type on the Geometry screen (wall, inlet, outlet) starts with that role; the six faces of the domain box start as inlet (upstream), outlet (downstream) and freestream (the sides); anything else is unassigned. You can change every one. The wizard prefills only values that have a declared default: the kinematic viscosity, the turbulence length scale, and for a compressible family the freestream temperature. It never prefills the inlet velocity or the turbulence intensity.

### The Error state

If the patch list cannot be read: `The mesh's patch list (constant/polyMesh/boundary) could not be read. Re-run meshing on the Mesh Workspace, then click Retry.` Go to the Mesh screen, click **Re-mesh**, and come back.

If **Write case** fails while writing files, the Error state lists the first problem. Click **Retry** to return to the Review step.

## Step 1: Patch Roles

![Step 1, Patch Roles.](img/screens/s03-case-setup-step1-dark.png){#fig:s03-step1 width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

The step shows a table with columns **Patch**, **Role**, **Velocity (U)** and **Pressure (p)**, one row per patch of the mesh. The last two columns hold the boundary-condition type of each field on that patch; leave them at `Default (<keyword>)` to use the role's default, or choose another type from the list valid for that field and solver family.

| Role | What it means | Typical patch |
|---|---|---|
| **Inlet** | Fixed inflow velocity and turbulence values, zero-gradient pressure. | A far-field face the flow enters |
| **Outlet** | Fixed pressure of 0, zero-gradient velocity. | A far-field face the flow leaves |
| **Wall** | No-slip wall with wall functions. | The body |
| **Freestream** | A far-field boundary that switches between inflow and outflow. | The single `domain` patch that the mesh step creates around the whole domain |

: Step 1: Patch Roles. {#tbl:22-2-step-1-patch-roles}

A mesh made from the Geometry screen has your named surfaces (type `wall`) and the outer box, whose six faces are named patches of type `patch`. Give the outer faces Inlet, Outlet or Freestream and your surfaces Wall.

Patches that the mesh itself constrains (`empty`, `symmetry`, `symmetryPlane`, `wedge`, `cyclic`, `cyclicAMI`) have no choice. They show `<type> (set by the mesh)`.

| Message | Cause | Fix |
|---|---|---|
| `Patch '<p>' is missing a required field: Role. Choose Inlet, Outlet, Wall, or Freestream.` | A role is not assigned. | Choose one. |
| `Patch '<p>' is a '<t>' patch in the mesh, so it cannot use the Wall role (wall functions need a wall patch). Choose Inlet, Outlet, or Freestream.` | You gave Wall to a patch whose mesh type is not `wall`, for example the far-field `domain` patch. | Choose another role. |
| `Patch '<p>' is not a valid OpenFOAM name. Rename it on the Geometry Workspace using letters, digits, and underscores.` | The patch name contains other characters. | Use Ctrl+Z on the Geometry screen to remove the name and name the faces again, then re-mesh. |

: Step 1: Patch Roles. {#tbl:22-3-step-1-patch-roles}

The role cell is also the patch's boundary-condition field. When the roles are written, the case gets these boundary conditions.

| Role | Velocity `U` | Pressure `p` | `k`, `epsilon` or `omega` | `nut` |
|---|---|---|---|---|
| **Inlet** | `fixedValue` at the inflow | `zeroGradient` | `fixedValue` at the inflow value | `calculated` |
| **Outlet** | `zeroGradient` | `fixedValue 0` | `inletOutlet` | `calculated` |
| **Wall** | `noSlip` | `zeroGradient` | wall function (`kqRWallFunction`, `epsilonWallFunction` or `omegaWallFunction`) | `nutkWallFunction` |
| **Freestream** | `freestreamVelocity` | `freestreamPressure` (value 0) | `inletOutlet` | `calculated` |

: Step 1: Patch Roles. {#tbl:22-4-step-1-patch-roles}

The inflow direction follows the angle of attack and the sideslip angle of step 2; with both 0 the inflow is along +X.

## Step 2: Boundary Conditions

This step has the physical inputs, the optional force monitoring and the turbulence model.

### Flow inputs

| Field | Unit | Default | Range | Effect |
|---|---|---|---|---|
| **Inlet velocity (m/s)** | m/s | none (required) | greater than 0 | Freestream speed along +X. |
| **Turbulence intensity (%)** | % | none (required) | greater than 0 and at most 100 | Sets the inflow turbulent kinetic energy. |
| **Turbulence length scale (m)** | m | `0.07 × chord` (shown as `Default: 0.07 × chord (X m)` while unchanged) | greater than 0 | Sets the inflow dissipation. |
| **Kinematic viscosity (m^2/s)** | m^2/s | `1.5e-5` (shown as `Default: air at 20 °C` while unchanged) | greater than 0 | The fluid's viscosity ν. |
| **Freestream temperature (K)** | K | `Default: ISA sea level` | greater than 0 | Compressible families only. |
| **Freestream pressure, absolute (<unit>)** | Pa | none (required) | greater than 0 | Compressible families only. |
| **Angle of attack (deg)** | degrees | 0 | a number | Turns the inflow vector in the x-z plane. |
| **Sideslip angle (deg)** | degrees | 0 | a number | Turns the inflow vector in the x-y plane. |

: Flow inputs. {#tbl:22-5-flow-inputs}

The chord is the X extent of the geometry, converted to metres through the project's unit. The **Unit system** switch at the top of the step (`SI` or `Imperial`) shows and accepts the flow values in SI units or in ft/s, ft, ft^2/s, lb/ft^3 and psi; the case is always written in SI. A laminar family (`icoFoam`) has no turbulence inputs.

A compressible family below Mach 0.3 shows `Low Mach number: …` and a button **Use <solver> instead** that switches the case to the incompressible family.

### Flow condition calculator

The folded **Flow condition calculator** fills the flow values from flight conditions. Choose an **Atmosphere model** (`1976 US Standard Atmosphere`, `MIL-HDBK-310 hot atmosphere (1-percent high temperature)` or `MIL-HDBK-310 cold atmosphere (1-percent low temperature)`), enter the **Altitude**, choose **Speed given as** (`Velocity`, `Mach number` or `Reynolds number`), enter the value and the **Reynolds reference length**, and read the temperature, pressure, density, kinematic viscosity, velocity, Mach number and Reynolds number. A Mach number above 0.3 under an incompressible family shows a warning. **Use these values** copies the speed, viscosity and density into the setup.

The inflow turbulence values are computed from the inputs: with inlet speed $U$, intensity $I$ (a fraction) and length scale $L$,

$$k = \tfrac{3}{2}\,(U I)^2,\qquad \varepsilon = C_\mu^{3/4}\,\frac{k^{3/2}}{L},\qquad \omega = \frac{\sqrt{k}}{C_\mu^{1/4}\,L},\qquad C_\mu = 0.09 .$$

### Messages for the flow inputs

| Message | Cause |
|---|---|
| `<name> is required. Enter a value in <unit>.` | The field is empty. |
| `<name> must be a number. Enter a number in <unit>, e.g. <example>.` | Not a number. The examples are `10` for velocity, `5` for intensity, `0.01` for length scale, `1.5e-5` for viscosity. |
| `<name> must be greater than 0. Enter a positive value in <unit>, e.g. <example>.` | Zero or negative. |
| `Turbulence intensity must be at most 100 %. Enter a value between 0 and 100, e.g. 5.` | Over 100. |

: Messages for the flow inputs. {#tbl:22-6-messages-for-the-flow-inputs}

Errors for fields that you left empty show only after a blocked **Next**. Errors for text you typed show at once.

### Monitor forces and moments

The checkbox **Monitor forces and moments** is off by default. When on, it writes `forces` and `forceCoeffs` function objects, and it requires every one of the following fields. None is prefilled.

| Field | Unit | Range | Effect |
|---|---|---|---|
| **Moment centre X** (and **Y**, **Z**) | project unit | any number | Point about which moments are taken. |
| **Freestream density (kg/m^3)** | kg/m^3 | greater than 0 | Reference density for coefficients (for example 1.225 for air at sea level). |
| **Reference length (<unit>)** | project unit | greater than 0 | Length for the moment coefficient. |
| **Reference area (<unit>^2)** | project unit squared | greater than 0 | Area for the force coefficients. |
| **Reference pressure** | pressure unit | blank = 0 | a number | Pressure subtracted before the forces are integrated. |
| **Drag direction (x, y, z)** | none | three numbers, not zero | Direction in which drag acts. Scaled to unit length. |
| **Lift direction (x, y, z)** | none | three numbers, not zero, perpendicular to drag | Direction in which lift acts. |

: Monitor forces and moments. {#tbl:22-7-monitor-forces-and-moments}

The checkbox **Force axes follow the inflow (alpha, beta)** takes the drag and lift directions from the inflow direction instead of the fields (the resulting directions are shown). A read-only line `Pitch axis (lift x drag): (x, y, z)` shows the axis about which the moment coefficient is taken. It shows a dash until both directions are valid.

Vectors can be typed as `1 0 0`, `1, 0, 0` or `(1, 0, 0)`.

| Message | Cause |
|---|---|
| `Force and moment monitoring needs a Wall patch to integrate over. Give a patch the Wall role on the Patch Roles step, or switch monitoring off.` | No patch has the Wall role. |
| `Moment centre X is required. Enter a value in <unit>.` | Empty. |
| `Freestream density is required. Enter a value in kg/m^3.` / `...must be a number. Enter a value in kg/m^3, e.g. 1.225.` / `...must be greater than 0...` | Missing or bad density. |
| `Drag direction is required. Enter three numbers (x, y, z), e.g. (1, 0, 0).` | Empty. |
| `Drag direction must be three numbers (x, y, z). Enter it like (1, 0, 0).` | Wrong count or non-numbers. |
| `Drag direction cannot be zero. Enter the direction of the freestream flow.` | All zeros. |
| `Lift direction cannot be zero. Enter a direction at 90 degrees to the drag direction.` | All zeros. |
| `Lift direction must be perpendicular to the drag direction. Enter a direction at 90 degrees to it.` | Not at 90 degrees. |
| `The project has no length unit, so the moment centre and reference lengths cannot be converted to metres. Create a project ...` | No project is open. |

: Monitor forces and moments. {#tbl:22-8-monitor-forces-and-moments}

For flow along +X, use drag `1 0 0`. Choose the lift direction from your body's own geometry: `0 0 1` or `0 1 0` are the usual choices.

### Function objects

Under **Function objects**, tick what the solver should write while it runs: **Probes (p and U at points, every iteration)** (with **Probe locations**, points separated by `;`), **Residuals (written every iteration)**, and, under **Show advanced options (more function objects)**, **Field averaging (mean U and p)**, **Surface sampling (p and U on Wall patches, VTK)**, **Field minimum and maximum (plotted while running)** and **Surface averages (p and U on Inlet and Outlet patches)**. Forces and force coefficients follow **Monitor forces and moments**. The line `Function objects: …` lists what is on. Run & Monitor plots these while the solver runs (Chapter 23).

### Turbulence model and wall treatment

The list **Turbulence model** offers `kEpsilon` (the default), `kOmegaSST` and `SpalartAllmaras`. The choice decides which turbulence fields the case carries (`k` and `epsilon`, `k` and `omega`, or `nuTilda`) and which wall function is used. **Wall treatment** chooses `Wall functions (first cell y+ 30 or more)` or `Resolve the wall (first cell y+ about 1)`; a model that cannot resolve the wall shows an error beside the field. A laminar family shows `Laminar flow: no turbulence model is used.` instead.

### Chemistry (reacting family) {#sec:s03-chemistry}

A reacting case (`reactingFoam`) shows a **Chemistry** section under the flow inputs. It starts with the built-in one-step methane and air chemistry. To use your own, click **Import OpenFOAM chemistry...** and choose the `reactions` file and then the thermo file (`thermo.compressibleGas`), or click **Import CHEMKIN mechanism...** and choose the CHEMKIN mechanism, its thermodynamics file and a transport file in OpenFOAM's dictionary format; ORION converts them with the installation's `chemkinToFoam`. ORION checks the files before it takes them: every species needs a thermo entry, and the mechanism must hold `O2` and `N2`, because the inflow is the fuel mixed with air. An error is shown under the buttons and names the file, the problem and the fix; the chemistry stays as it was. After an import, **Fuel species** picks the fuel (methane when present, else hydrogen and other common fuels), the fuel mass fraction applies to it, and the case gets one mass-fraction file per species. **Reference flame chemistry** loads the one-step methane chemistry tuned to the published flame speed of 0.36 m/s; **Built-in chemistry** goes back to the start. Each change is one entry in the change history, and the case is written again by the next **Write case**.

## Step 3: Numerics

![Step 3, Numerics.](img/screens/s03-case-setup-step3-dark.png){#fig:s03-step3 width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

| Field | Default | Effect |
|---|---|---|
| **Scheme preset** | `Robust` | `Robust` (first-order upwind: converges on poor meshes, most numerical diffusion), `Balanced` (second-order `linearUpwind`, limited gradient) or `Accurate` (second-order `limitedLinear 1`, needs a good mesh); `Custom` once you edit a scheme. |
| **Divergence scheme**, **Gradient scheme**, **Laplacian scheme** | `Gauss upwind`, `Gauss linear`, `Gauss linear corrected` | Shown under **Show advanced options (custom schemes)**. The divergence scheme is written as `bounded Gauss upwind` (steady-state form); a leading `bounded` you type is not doubled. |
| **Number of iterations**, **Residual target, p / U / turbulence fields**, **Relaxation factor, p / U / turbulence fields** | steady families | The solver controls. **SIMPLEC** switches on consistent pressure-velocity coupling. |
| **End time (s)**, **Time step (s)**, **Maximum Courant number**, **Write interval (s)** | transient families | The time controls. **Adjust the time step to the maximum Courant number** lets the solver adapt the step. |
| **Linear solvers** | `Standard (GAMG and smoothSolver)` | Also `Krylov (PCG and PBiCGStab)` and `Tight tolerances`. |
| **Initial conditions** | `Uniform (the inflow values everywhere)` | Also `Potential flow (potentialFoam before the solver)` and `Map from a previous solution (mapFields)`; the latter needs **Choose previous case…**, and the line `Map from: <case>` names it. |

: Step 3: Numerics. {#tbl:22-9-step-3-numerics}

**Reset solver controls** restores the controls above. **Reset to defaults** restores the schemes to the preset's defaults.

| Message | Cause |
|---|---|
| `<name> is required. Enter a scheme such as '<example>'.` | Empty. |
| `<name> contains characters OpenFOAM cannot read. Use letters, digits, spaces, and . _ - ( ) , only, e.g. '<example>'.` | Disallowed characters such as `;`, braces or quotes. |

: Step 3: Numerics. {#tbl:22-10-step-3-numerics}

::: note
`Gauss upwind` is robust but first-order accurate. For production accuracy consider a second-order convection scheme such as `Gauss linearUpwind grad(U)`. ORION accepts any text with the allowed characters and does not check that OpenFOAM knows the scheme; a mistake appears as a solver error in the run log.
:::

## Step 4: Review

![Step 4, Review, with the Write case button.](img/screens/s03-case-setup-step4-dark.png){#fig:s03-step4 width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

The Review step lists, for checking:

- one line per patch (`<patch> — <role>`, or `not assigned`),
- the flow inputs with their units,
- the turbulence model,
- either `Force and moment monitoring: off`, or the monitoring lines (moment centre, density, reference length and area, freestream speed, reference pressure, drag, lift, pitch axis),
- the line `Function objects: …`,
- the solver controls (or time controls) and `SIMPLEC` or `Adjustable time step`: on or off.

Under **Show advanced options (manual dictionary edits)** the step previews every file Write case will write. Choose a file, change its text under `Raw text of <file>` and click **Save edit**; the OpenFOAM dictionary syntax is checked first, and an error names the line (`Line 4: …`) and blocks the save. A saved edit replaces the generated file whenever the case is written, until you click **Revert to generated**. Edits are recorded in the change history and survive in the project.

If any field in any step is invalid, the text `Write case is unavailable until every step is valid. Go Back and fix:` is shown with every error, and **Write case** is greyed out. Otherwise **Write case** is active.

### Procedure: write the case

1. Click **Write case**.

**Expected result.** The screen is replaced by `Case written — no manual dictionary edit required.` The **Run & Monitor** tab becomes available.

## What Write case writes

**Write case** writes into the case folder (Chapter 26). The same case runs under both OpenFOAM releases, because the case carries both sets of files and each release ignores the other's. The same inputs always give byte-identical files. If you edited a case file outside ORION since the last Solve, the dialog **Overwrite edited case files?** names the files and asks first; **Cancel** is the default.

The table shows the steady incompressible case with the **Standard** linear solvers and the **Robust** preset; other families, presets and controls change the values written.

| File | Content |
|---|---|
| `system/controlDict` | Written by the meshing step: `endTime 1000`, `deltaT 1`, `writeInterval 1`, `stopAt endTime`. Write case adds the solver entry and the function objects. |
| `system/fvSchemes` | Steady state; your gradient, divergence and Laplacian schemes. |
| `system/fvSolution` | `GAMG` for `p` (tolerance 1e-6, relTol 0.1); `smoothSolver` for the other fields; both `SIMPLE` (v2406) and `PIMPLE` (OpenFOAM 11) blocks with `residualControl` from the residual targets of the Numerics step (defaults `p 1e-4`, `U 1e-5`, turbulence 1e-5) and the relaxation factors you set (defaults 0.3 for `p`, 0.7 for the equations). |
| `0/U`, `0/p`, `0/k`, `0/epsilon` or `0/omega`, `0/nut` | Initial and boundary conditions from the roles and inputs. |
| `constant/transportProperties` and `constant/physicalProperties` | `nu` (v2406 and OpenFOAM 11 respectively). |
| `constant/turbulenceProperties` and `constant/momentumTransport` | The RAS model. |
| function objects in `controlDict` | `forces` and `forceCoeffs` when monitoring is on, plus the probes, residuals and other function objects you ticked. |

: What Write case writes. {#tbl:22-11-what-solve-writes}

Before every solver start, a preflight check reads the case as it is on disk, raw edits included. It refuses to start when a field the solver needs is missing from the start folder or has no `internalField`, a mesh patch has no `boundaryField` entry in a field, or `fvSchemes` lacks a section; the banner `The case cannot run yet: <problem>` names the field and patch and says `Fix it, then click Run again.`

## After Write case

Once the case is written, the Case Setup screen shows the confirmation line and an **Edit setup** button. To change a value after Write case:

- Click **Edit setup**. The wizard opens again at the Review step with your values; the case files stay as they are until you click **Write case** again.
- Or press Ctrl+Z. Undo steps back through the project's recorded steps, and the Write case step is one of them. When you land on a state before Write case, the wizard is open again. Undo is refused while a run or the mesher is using the files (Chapter 4).
- Or re-mesh on the Mesh screen. That also resets Write case and reopens the wizard with your values in place.

::: note
The History & Trust screen can also change Case Setup values, by suppressing a recorded edit (Chapter 25). It rewrites the case files from the rebuilt values.
:::

## History: every edit is recorded

Every completed edit to a Case Setup field is recorded in the change history as a field edit: the field name, the old value and the new value, with a UTC timestamp. The field names follow the labels on screen, for example `Patch role (<patch>)`, `Inlet velocity (m/s)`, `Turbulence intensity (%)`, `Turbulence length scale (m)`, `Kinematic viscosity (m^2/s)`, `Moment centre X` (and Y, Z), `Freestream density (kg/m^3)`, `Reference length`, `Reference area`, `Drag direction`, `Lift direction`, `Monitor forces and moments`, `Turbulence model`, the scheme and solver-control fields, and each raw dictionary edit. An edit is recorded when you finish editing a field (leave it, click **Next**/**Back**, or press **Write case**), not on every keystroke. Chapter 25 shows how to read and suppress these entries.

## Setup file and design-point file

Below the wizard, **Export setup (text)…** saves every Case Setup input as a text file (TOML, one setting per line, `case-setup.toml` by default) and **Import setup (text)…** loads one, so a setup can be diffed, kept under version control and reused. An import that cannot be applied says why and changes nothing.

**Import design point…** reads an `orion-design-point/1` file written by another tool (for example `model.design-point.json` next to the geometry). It fills the reference area, reference length (chord), moment centre, freestream density, inlet velocity, kinematic viscosity, angle of attack and sideslip, lists each value with the file key it came from, and keeps that source as the justification of the change-history entry. Force monitoring is switched on when a reference value is set. Its format is described in `docs/contracts/design-point-format.md`.

## Parametric studies

Under the wizard, the Case Setup tab also holds the study panels, each in collapsible sections under a search box (`Search Study options`) and **Show advanced options**:

- **Parameters**: **Add parameter** adds a named parameter of a kind (velocity, Mach number, altitude, alpha, beta, gamma, aileron, flap, elevator, rudder or gear) with a unit, range and optional expression. A control-surface parameter is bound to a hinged patch with **Set hinge**. Alpha and beta turn the inflow vector and the force axes together.
- **Study matrix**: full factorial, one factor at a time, or an explicit list of cases (**Add factor**, **Add case**), previewed before use. **Export cases (CSV)…** writes the list. **Run study** makes one case folder per case and queues them for the run queue; flow-only studies share one mesh, and running a study again makes only new or out-of-date cases. **Warm start** starts each case from the nearest finished one.
- **Study results**: the table and plot of the finished cases, **Export results (CSV)…**, **Load measured data…** with the difference table, **Merge another study…**, and **Remake out-of-date cases…** (deletes and remakes with confirmation, **Cancel** being the default).
- **Stability and control derivatives**: **Compute derivatives** from a study that varies a parameter, in body, stability or wind axes (the export has a fit residual), and **Export derivatives (CSV)…**.
- **Envelope load cases**: **Make load cases** builds a flight-envelope matrix.

The Run & Monitor screen runs the queued cases (Chapter 23). Parameter and matrix edits are recorded in the change history.

## Tips

- Assign the roles first, then go on. The force-monitoring check needs a Wall patch.
- Keep the project unit in mind. Moment centre, reference length and reference area are in the project unit; the flow values are in SI.
- For a first run, leave the schemes and turbulence model alone.
- Enter the freestream density yourself even for air, or let the flow condition calculator fill it. The program has no default for it.

## Common mistakes

- Giving **Wall** to the `domain` patch (refused) or **Freestream** to the body (the flow would pass through it).
- A reference area in m^2 when the project is in mm. Use mm^2: a 1 m^2 area is `1000000` mm^2.
- A lift direction that is not perpendicular to drag.
- Turning the flow with the drag direction. The inflow direction comes from the angle of attack and sideslip fields; the drag direction only affects the force coefficients (unless **Force axes follow the inflow** is on).
- Expecting to edit the wizard after **Write case** without undoing.

## Reference: all fields

| Step | Field | Default | Range |
|---|---|---|---|
| Family | Solver family | none | the five families in @tbl:s03-families |
| 1 | Role (per patch) | unassigned | Inlet, Outlet, Wall, Freestream |
| 2 | Inlet velocity (m/s) | none | greater than 0 |
| 2 | Turbulence intensity (%) | none | greater than 0, at most 100 |
| 2 | Turbulence length scale (m) | 0.07 × chord | greater than 0 |
| 2 | Kinematic viscosity (m^2/s) | 1.5e-5 | greater than 0 |
| 2 | Monitor forces and moments | off | on or off |
| 2 | Moment centre X, Y, Z | none | any number |
| 2 | Freestream density (kg/m^3) | none | greater than 0 |
| 2 | Reference length | none | greater than 0 |
| 2 | Reference area | none | greater than 0 |
| 2 | Drag direction | none | three numbers, not zero |
| 2 | Lift direction | none | three numbers, not zero, perpendicular to drag |
| 2 | Angle of attack, Sideslip angle (deg) | 0 | numbers |
| 2 | Freestream temperature, pressure (compressible) | ISA sea level, none | greater than 0 |
| 2 | Turbulence model | kEpsilon | kEpsilon, kOmegaSST, SpalartAllmaras |
| 2 | Wall treatment | Wall functions | Wall functions, Resolve the wall |
| 3 | Scheme preset | Robust | Robust, Balanced, Accurate |
| 3 | Linear solvers | Standard | Standard, Krylov, Tight |
| 3 | Initial conditions | Uniform | Uniform, Potential flow, Map from a previous solution |
| 3 | Divergence scheme | Gauss upwind | allowed characters only |
| 3 | Gradient scheme | Gauss linear | allowed characters only |
| 3 | Laplacian scheme | Gauss linear corrected | allowed characters only |

: Reference: all fields. {#tbl:22-12-reference-all-fields}
