---
title: "Advanced physics templates"
summary: "Ready-made check cases for wind over ground, porous zones, conjugate heat transfer, acoustic pulses, cavitation, pipe flow and droplet tracking: what theory predicts, how to write and run each case, and how far each was checked on OpenFOAM v2406."
status: DRAFT
---

# Advanced physics templates {#sec:advanced-templates}

Each template here writes a small, complete OpenFOAM case for a physics model where a published or hand-calculable answer exists. You see that answer before anything is written, run the case in OpenFOAM, and compare. They are meant for two jobs: learning what a model does, and checking that your setup of the same model behaves the way theory says.

Most templates live in the **Study** panel, in the **Advanced physics templates** section and the **Pipe flow** and **Droplet tracking** sections. Every one also has a command (`orion <name> ...`), and the command is the only route for a few of them (see each section).

## How the templates work

* **A template never touches your project's case.** The folder you choose must be new, empty, or an earlier case of the same template (ORION leaves a marker file `orion-template.txt`, or `pipe-template.json` for pipes). Choosing the project's own case gives: "That is the project's own case. Writing a template there would replace its files. Choose a new or empty folder." A folder holding other files is refused too.
* **The prediction comes first.** Under the inputs, the heading **What theory predicts** (**What the Moody chart predicts** for pipes) shows the numbers. If an input is invalid it shows the problem in red instead, and **Write template case** writes nothing.
* **You run OpenFOAM yourself.** The note after the write names the commands to run in the folder (for example `blockMesh, then simpleFoam`). Run them in WSL2 or from a terminal in that folder.
* **Read the result.** **Read result** reads the solved folder with the same reader as the command's `--report` and prints the measured value next to the prediction.

To use the Study panel route: open **Study**, expand **Advanced physics templates**, pick a **Template**, set the inputs, click **Choose template folder…** (or type the path into **Template folder**), then click **Write template case**.

::: warning
These cases check a model on a simple geometry. A match tells you the model, the dictionaries ORION writes and OpenFOAM v2406 agree for that case. It does not validate your own geometry, mesh or solver settings. Each section ends with what was and was not checked.
:::

## Wind over flat ground (ABL inlet) {#sec:adv-abl}

**For.** An atmospheric boundary layer inflow, a log-law profile (Richards and Hoxey 1993), over rough flat terrain. Template label: **Wind over flat ground (ABL inlet)**; command `orion abl-case`.

| Input (label) | Default | Command flag |
| --- | --- | --- |
| **Reference speed (m/s)** | 10 | `--u-ref` |
| **at height (m)** | 20 | `--z-ref` |
| **Roughness length z0 (m)** | 0.1 | `--z0` |
| Displacement height (command only) | 0 | `--displacement` |

**Theory shown.** The friction velocity and turbulent kinetic energy, then the speed at 2, 10, 50, 100 and 250 m: `u* = kappa Uref / ln((Zref + z0) / z0)` and `U(z) = (u*/kappa) ln((z - d + z0)/z0)`.

**What is written.** A 2 km by 500 m 2D case, 100 x 50 cells graded toward the ground, slip top, `simpleFoam` with k-epsilon, 300 iterations. The inlet uses `atmBoundaryLayerInletVelocity`, `...InletK` and `...InletEpsilon`; the ground uses `atmNutkWallFunction` with the same z0. Run `blockMesh`, then `simpleFoam`.

**Reading it.** There is no **Read result** for this template. Open the solved case in post-processing and compare the profile on a vertical line with the printed speeds. The inlet reproduces the log law exactly; downstream it drifts a little (see below), which is normal for a rough wall with wall functions.

**Checked on v2406.** The inlet speed at 10 heights equals the log law to 0.0000 percent. Halfway down the domain after 300 iterations the profile is within 1.4 percent of it. Not checked: stable or unstable stratification, a shear-driven top, real terrain.

## Porous zone or screen {#sec:adv-porous}

**For.** A Darcy-Forchheimer porous zone (filter, honeycomb) or a thin screen (wire mesh, perforated plate) of known loss coefficient, in a 1 m laminar air channel with probes before and after. Command `orion porous-case`.

| Input (label) | Default | Command flag |
| --- | --- | --- |
| **Darcy d (1/m2)** | 1e6 | `--darcy` |
| **Forchheimer f (1/m)** | 100 | `--forchheimer` |
| **Thin screen (loss coefficient only)** checkbox, then **Loss coefficient K** | off, 2 | `--screen-k` |
| **Zone length (m)** | 0.2 | `--zone-length` |
| **Velocity (m/s)** | 1 | `--velocity` |

**Theory shown.** The pressure drop across the zone: `dp = (mu d + rho |U| f / 2) U L`. For a screen, `dp = K rho U^2 / 2`, modelled as a zone with `f = K / thickness`.

**What is written.** A `simpleFoam` laminar case with an `explicitPorositySource` (Darcy-Forchheimer) in a cell zone. Run `blockMesh`, then `simpleFoam`.

**Reading it.** **Read result** prints "Measured pressure drop ... Pa, Darcy-Forchheimer ... Pa" with the difference in percent.

::: note
The zone must span at least 3 cells along the flow. The writer refuses thinner zones, because a 1-cell screen read 36 percent low.
:::

**Checked on v2406.** A 0.2 m zone (d 1e6, f 100, 1 m/s): 15.539 Pa against 15.600 Pa, -0.39 percent. A 15 mm screen of K 2 at 3 m/s: -2.3 percent. Not checked: `porousBafflePressure`, anisotropic or multi-dimensional zones.

## Heated plate with a solid region (CHT) {#sec:adv-cht}

**For.** Conjugate heat transfer: a solid plate under a layer of still air, two regions coupled through `turbulentTemperatureCoupledBaffleMixed`, solved by `chtMultiRegionSimpleFoam`. Command `orion heated-plate`.

| Input (label) | Default | Command flag |
| --- | --- | --- |
| **Plate thickness (m)** | 0.01 | `--solid-thickness` |
| **Plate conductivity (W/m K)** | 1 | `--solid-conductivity` |
| **Air gap (m)** | 0.002 | `--fluid-thickness` |
| **Heat flux (W/m2)** | 1000 | `--heat-flux` |
| **Cold temperature (K)** | 300 | (panel only; the command's default) |

**Theory shown.** With no flow, heat crosses both layers by conduction: plate surface `Tc + q tf / kf`, heated face `T_surface + q ts / ks`. The panel prints both temperatures.

**Run.** `blockMesh`, `splitMeshRegions -cellZones -overwrite`, then `chtMultiRegionSimpleFoam`.

**Reading it.** **Read result** prints the solved plate surface and heated-face temperatures with the error as a percentage of the temperature rise.

**Checked on v2406.** 1000 W/m2, 10 mm plate of 1 W/(m K), 2 mm of air: surface 375.851 K against 376.046 K, -0.26 percent of the rise. Not checked: a plate cooled by moving air (a Nusselt comparison), radiation, transient heating, more than one solid.

## Pressure pulse through an outlet {#sec:adv-pulse}

**For.** Seeing how a compressible outlet treats a wave. A 100 Pa Gaussian pulse travels down a 1 m tube of still air toward the outlet; a probe at 0.8 m records it and anything reflected. Template label **Pressure pulse through an outlet**; command `orion pulse-case`.

| Input (label) | Default | Command flag |
| --- | --- | --- |
| **Outlet** | Non-reflecting (waveTransmissive) | `--outlet non-reflecting`, `fixed-pressure`, `supersonic` |
| **Relaxation length (m)** (non-reflecting only) | 1 | `--relaxation-length` |
| **Amplitude (Pa)** | 100 | (panel only) |

**Theory shown.** The speed of sound, the time the pulse reaches the probe, the time a reflection would, and the run end time.

**The three outlets.**

| Outlet | p, U, T | Use |
| --- | --- | --- |
| Non-reflecting | `waveTransmissive` on all three | Waves must leave; subsonic outflow |
| Fixed pressure | p fixed, U zero gradient, T `inletOutlet` | You know the back pressure; expect reflections |
| Supersonic | all zero gradient | Every characteristic leaves |

Velocity and temperature must be wave-transmissive too: with it on pressure alone, `rhoCentralFoam` reflected 39 percent of a pulse.

**Run.** `blockMesh`, then `rhoCentralFoam` (inviscid, `maxCo` 0.1).

**Reading it.** **Read result** prints the outgoing amplitude, the reflected amplitude and the reflection percentage. A non-reflecting outlet should stay below 5 percent.

**Checked on v2406.** Non-reflecting: outgoing 100.03 Pa, reflected 0.104 Pa (0.10 percent). Fixed pressure: 102 percent reflected, as theory says for a closed-pressure end. At `maxCo` 0.2 this smooth pulse grew by 28 percent; 0.1 keeps it within 0.1 percent. Not checked: oblique waves (the outlet is one-dimensional).

## Cavitating venturi {#sec:adv-venturi}

**For.** Phase change by cavitation with `interPhaseChangeFoam` (Schnerr-Sauer, water at 20 degC): the pressure at a venturi throat falls below vapour pressure and vapour forms. Command `orion venturi-case`.

| Input (label) | Default | Command flag |
| --- | --- | --- |
| **Inlet diameter (m)** | 0.05 | `--inlet-diameter` |
| **Throat diameter (m)** | 0.025 | `--throat-diameter` |
| **Inlet velocity (m/s)** | 4.5 | `--inlet-velocity` |
| **Outlet pressure (Pa)** | 100000 | `--outlet-pressure` |
| Section lengths (command only) | 0.1 m each | `--converging-length`, `--diverging-length` |

**Theory shown.** Throat velocity, the Bernoulli throat pressure `p_out + rho (U1^2 - U2^2)/2`, the cavitation number, whether vapour is expected, and the cell count (2420 by default). A negative Bernoulli pressure means vapour is expected.

**Run.** `blockMesh`, then `interPhaseChangeFoam`. The case is axisymmetric (5 degree wedge) and laminar.

**Reading it.** **Read result** prints the time read, how many cells carry vapour, the lowest pressure, and how many cells fall below the vapour pressure with no vapour in them (which should be 0).

**Checked on v2406.** At 4.5 m/s (Bernoulli -51 602 Pa): 45 of 2420 cells carry vapour and the lowest pressure is 2323 Pa, just under the 2339 Pa vapour pressure. At 1.5 m/s (83 155 Pa): no vapour. The vapour sits behind the throat corner, not at the throat, because the laminar flow separates there. Checked at the final written time only. Not checked: turbulence, mesh convergence, other phase-change models.

## Gas properties of hot air {#sec:adv-gas}

**For.** The `constant/thermophysicalProperties` for a compressible case at high temperature, with viscosity and conductivity that follow the gas, and a table of what they are at the temperatures you list. Command `orion gas-properties`.

| Input (label) | Default | Command flag |
| --- | --- | --- |
| **Gas model** | Air, polynomial fit (200-2000 K) | `--model air-polynomial`, `air-sutherland-fitted`, `air-sutherland`, `air-constant` |
| **Internal energy (rhoCentralFoam) instead of enthalpy** | off | `--energy enthalpy` or `internal` |
| **Temperatures (K)** | 300, 1000 | `--temperature` (repeat) |
| Write the file (command only) | | `--write CASE` |

**Theory shown.** For each temperature: viscosity, conductivity and Cp, with the difference from published air data (Lemmon and Jacobsen 2004) in percent. A temperature outside 200-2000 K carries the warning that the value is extrapolated.

**What is written.** Only `constant/thermophysicalProperties`. Copy it into your compressible case. There is nothing to run and no **Read result**. The polynomial model works only with sensible enthalpy, and ORION refuses other combinations with the fix.

| Model | Difference from published air |
| --- | --- |
| Polynomial | within 0.2 percent, 200 to 2000 K |
| Sutherland fitted | within 0.47 percent, 300 to 1000 K |
| Sutherland (OpenFOAM constants) | -0.46 percent at 300 K, -4.1 percent at 1000 K |
| Constant | not compared |

**Checked on v2406.** Each model written into a still box at 300 K and 1000 K and run for 2 steps with `rhoCentralFoam`: the solver's viscosity equals ORION's to 0.0000 percent. Not checked: other gases, JANAF Cp. The forward-step case and Case Setup's compressible families write their thermophysical files through the same code.

## Compressible boundaries, low Mach and blunt bodies {#sec:adv-compressible}

**Boundary kinds.** ORION writes these combinations (pulse section above has the outlet check):

| Kind | p | U | T |
| --- | --- | --- | --- |
| Supersonic inlet | fixedValue | fixedValue | fixedValue |
| Subsonic inlet | totalPressure | pressureInletOutletVelocity | totalTemperature |
| Supersonic outlet | zeroGradient | zeroGradient | zeroGradient |
| Fixed-pressure outlet | fixedValue | zeroGradient | inletOutlet |
| Non-reflecting outlet | waveTransmissive | waveTransmissive | waveTransmissive |

**Forward-facing step (command line only).** `orion forward-step-case CASE` writes the classic Mach 3 step for `rhoCentralFoam`. Inputs include `--mach`, `--pressure`, `--temperature`, `--step-height`, `--cells-per-step`, `--flux kurganov|tadmor`, `--limiter van-leer|van-albada|minmod`, `--gas`, `--outlet auto|supersonic|non-reflecting|fixed-pressure`, `--end-time`, `--max-co` and `--time-scheme euler|backward`. It prints the freestream speed and the first time step. Below Mach 1 it uses the total-pressure inlet, because fixing p, U and T there trapped upstream waves on v2406. On v2406 the Mach 3 air case (16 128 cells) runs to the end with no step above the Courant limit and a pressure peak of 13.3 times the freestream pressure at the step. `rhoCentralFoam` sets each time step from the previous one, so ORION writes `maxCo` as 90 percent of your limit.

**Shock mesh check (command line only).** After a compressible blunt-body run, `orion shock-check CASE --mach M --nose-radius R [--body cylinder|sphere]` compares the cell spacing across the shock with one tenth of Billig's standoff distance and prints a warning and the fix if the mesh is too coarse. Checked on v2406: a Mach 6 cylinder on a coarse grid gives the warning; refined to 16 000 cells it clears.

**Low Mach guidance.** On the Boundary Conditions step of Case Setup, a compressible family (`rhoSimpleFoam`, `rhoPimpleFoam`) set up below Mach 0.3 shows a warning with the button **Use simpleFoam instead** (or the transient equivalent), which switches the family and the Physics answer; your patch conditions stay. Below Mach 0.3 density changes by under 5 percent, so an incompressible solver gives the same flow faster. Keep the compressible family for heat transfer or large temperature changes. `rhoCentralFoam` is density-based and has no low-Mach preconditioning: use it for transonic and faster flow only.

## Pipe flow {#sec:adv-pipe}

**For.** A straight pipe or a 90 degree bend at a stated flow, checked against the Moody chart or a handbook loss coefficient. Find it in the **Study** panel under **Pipe flow**; commands `orion pipe-case`, `bend-case`, `flow-balance`, `scalar-balance`.

| Input (label) | Notes |
| --- | --- |
| **Shape** | **Straight pipe** or **90 degree bend** |
| **Fluid** | **Water at 20 degC**, **Air at 15 degC, sea level**, **Own density and viscosity**, **Power-law fluid** (density, consistency and **Flow behaviour index n**) |
| **Diameter (m)**, **Roughness (m)** | Roughness 0 is smooth |
| **Length (m)** (straight) or **Inlet length (m)** and **Outlet length (m)** (bend) | A bend also has **Bend centre-line radius (m)** (default 0.075) |
| **Flow is set by** | **Flow rate (m3/s)** or **Pressure drop (Pa)**, with **Value**; a bend needs a flow rate and turbulent flow |
| **Fully developed inlet** (straight) | A mapped inlet that copies the profile 90 percent along the pipe; needs at least 4 diameters of length |
| **Add a passive scalar...** (straight), **Fraction of the radius** | Releases a scalar on the inner part of the inlet |

**Theory shown.** Reynolds number, regime, mean velocity, Darcy friction factor (`64/Re` below 2300, Colebrook-White above) and the pressure drop. Between Re 2300 and 4000 the flow is transitional and a warning says no steady calculation predicts it. A smooth turbulent pipe uses k-omega SST resolved down to the wall (first cell 0.5 wall units high), which came within 3 percent of the Moody chart on the real solver at Re 50 000 and 500 000. A rough pipe uses standard k-epsilon with wall functions and warns when y+ falls below 30 (Re below about 30 000 in small pipes). A power-law fluid is laminar only; if the generalised Reynolds number is 2300 or more, ORION says so and writes nothing.

**Write and run.** **Write pipe case** into a new, empty or earlier pipe folder. Run `blockMesh` and `simpleFoam` there. A uniform inlet means the solved pressure drop includes the entrance length; the **Fully developed inlet** box removes it.

**Read it.** In **Flow balance of a solved pipe case**, choose the solved folder and click **Read flow balance**. It gives the mass flow of each open patch, the balance error, and the static and total pressure drop and loss coefficient K between inlet and outlet. A wedge case reports its 5 degree sector. `orion scalar-balance CASE` checks that the scalar leaving equals the scalar entering.

**Checked on v2406 (water, 50 mm pipe).**

| Check | Result |
| --- | --- |
| Friction factor, Re 1000 | 0.14 percent from Moody |
| Friction factor, Re 50 000 and 500 000 | 3.2 and 2.3 percent below Moody |
| Power-law profile (n 0.6 and 1.4) | within 0.18 percent of the centreline velocity |
| Mass balance | 0.000 percent |
| Fully developed inlet, exit versus inlet profile | 0.001 percent (Re 1000), 0.000 percent (Re 50 000) |
| Passive scalar balance | 0.0004 and 0.0000 percent |
| 90 degree bend, r/D 1.5, Re 100 000 | K 0.237 with bend friction, against handbooks 0.225 to 0.245 (within 10 percent) |

The turbulent friction factor is 2 to 3 percent low for every mesh tried; other turbulence models were worse. Not checked: rough walls, pipes shorter than the entrance length, Re below 30 000, the transitional range, other bend radii, compressible flow, Herschel-Bulkley or Carreau fluids.

## Droplet tracking, particles and rime ice {#sec:adv-droplets}

**For.** Tracking supercooled droplets (or dust, sand, spray) through a flow you have already solved, and turning the droplets that hit a wall into a rime-ice shape. In the **Study** panel, section **Droplet tracking**; commands `orion droplet-case` and `orion ice-shape`.

| Input (label) | Notes |
| --- | --- |
| Icing envelope (list) | Appendix C continuous or intermittent maximum, Appendix O, or outside the envelopes |
| **Liquid water content (g/m3)**, **Median volume diameter (um)**, **Temperature (degC)**, **Exposure time (s)** | Defaults 0.5, 20, -10, 60 |
| **Free-stream speed (m/s)**, **Flow direction** | Defaults 50, `1 0 0` |
| Release window: origin, **First side (m)**, **Droplets along it**, second side (3D), **Case depth (m, 2D)** | The plane upstream of the body |
| **Time step (s)**, **End time (s)**, **Gravity (m/s2)** | 1e-4, 0.1, `0 0 0` |
| Droplet density, release velocity | Empty release velocity starts droplets at the free-stream speed; sand: density about 2650, release at rest |
| **Ice-shape wall patches**, **Ice density (kg/m3)** | Patch names from the mesh; 880 |
| **Case folder** | A copy of the solved flow case |

The panel lists the **Icing condition record** (the five condition fields) and the mark every ice shape carries: "Analytical ice shape: needs validation before it is used for compliance."

**Write and run.** **Choose case folder…** names a copy of the solved case. A folder without `constant/polyMesh` is refused, and so is the project's own case, because the files replace the case's turbulence settings. **Write droplet files** adds the cloud files and `icing-condition.json`. Run `uncoupledKinematicParcelFoam` in the copy. The solver log's "Parcel fate ... stick" line gives the parcels and the water mass that reached the wall. The command refuses a window whose parcels would each hold less than one droplet.

**Ice shape.** After the solver has run, **Export ice shape** (or `orion ice-shape CASE --patch NAME --out DIR`) writes `ice-shape.csv`, `ice-shape.stl` and `ice-shape.json`, into `ice-shape/<patch>/` of the case folder. The model is rime ice: all water that reaches a face freezes there, so thickness is `water / (ice density x face area)` along the normal. There is no runback, splash, bounce or heat balance, and no second flow solution on the iced surface.

**Checked on v2406.** A circular cylinder in inviscid flow gave collection efficiencies 0.284, 0.584 and 0.784 at Stokes numbers 0.7, 2 and 5, against 0.279, 0.560 and 0.761 published (errors 1.7, 4.3 and 3.0 percent), at droplet Reynolds number 0.05 (Stokes drag). The 292 parcels the solver reports stuck equal the 292 hits read back, and the ice holds all their water. A particle released at rest relaxes to within 2.1 percent of the Stokes relaxation time. Not checked: real icing Reynolds numbers (10 to 100), glaze ice, tunnel or flight comparison, sand settling, wall rebound, two-way coupling, turbulent dispersion.

::: warning
The ice shape is analytical and not validated against a tunnel or flight test. Do not use it for certification compliance without separate validation.
:::

## Summary of checks

| Template | Real-solver agreement with theory |
| --- | --- |
| Wind over flat ground | inlet exact; domain within 1.4 percent |
| Porous zone or screen | -0.39 and -2.3 percent |
| Heated plate | -0.26 percent of the rise |
| Pressure pulse | 0.10 percent reflection (non-reflecting) |
| Cavitating venturi | vapour where Bernoulli predicts it, none where it does not |
| Gas properties | solver equals ORION; models within 0.2 to 0.5 percent of published air (Sutherland constants, 4.1 percent at 1000 K) |
| Pipe flow | laminar 0.14 percent; turbulent 2 to 3 percent low; bend within 10 percent of handbooks |
| Droplets | collection efficiency within 4.3 percent of published |
