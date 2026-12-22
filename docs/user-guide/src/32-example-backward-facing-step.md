---
title: "Example 1: Backward-Facing Step (pitzDaily class)"
---

# Example 1: Backward-Facing Step (pitzDaily class)

The backward-facing step is the first case most CFD engineers run and the first case this guide runs. It is small (about twelve thousand cells), it converges in a few hundred iterations, and it has a published experiment to compare with [@driver1985]. It is also the case ORION itself uses as its walking-skeleton test: the OpenFOAM `pitzDaily` tutorial is run headless on OpenFOAM v2406 and OpenFOAM 11 on every release gate.

This chapter walks a complete project: the problem, hand estimates, the run, the convergence judgement, the comparison with the experiment, a three-mesh grid-convergence estimate, and the credibility record. It is also the chapter that is most candid about what the application does today and what it does not, because a step flow is not the kind of case ORION's geometry-to-mesh pipeline was built around.

::: warning
**Scope: read this first.** ORION builds a case from an STL or STEP body placed in a flow domain box (Geometry, Mesh, Case Setup). A backward-facing step is a *channel* with an inlet, an outlet, walls and a two-dimensional (one cell thick) mesh made by `blockMesh`. The Geometry Workspace does not produce that. So in this chapter ORION does the parts it can do for a case you bring from OpenFOAM: it **runs** the case headless (or from the Run queue), **records** the run in the project's Run History, **opens the results** in Post-Processing, and **audits** the result in History & Trust. There is no command that imports an OpenFOAM case into a project's Case Setup, so the step case is not set up in the wizard. The convergence study of History & Trust, which now handles a one-cell-thick (`empty` front and back) case, needs a case the application wrote and force coefficients, so for the step the grid-convergence arithmetic is done by hand.
:::

::: note
**Status tags.** `VERIFIED` marks a number taken from a repository verification document or test. `ARITHMETIC` marks a number computed here from stated inputs, with every step shown. `ILLUSTRATIVE` marks a value that does not come from a ORION run. Units are SI, with US customary in parentheses for key quantities.
:::

## Objectives

By the end of this chapter you will be able to:

1. Compute the Reynolds number, an inlet turbulence state and a wall-function first-cell height for a step flow by hand.
2. Run a tutorial case headless with `run-script`, read the three outputs (stdout line, stderr progress, exit code) and find the run in the Run History table.
3. Judge convergence from the residual plot rather than from the word "Converged".
4. Say honestly what a comparison with Driver and Seegmiller [@driver1985] can and cannot show for the geometry you ran.
5. Compute a Grid Convergence Index (GCI) with Richardson extrapolation from three meshes, with every intermediate number visible.
6. Read the four items of the credibility record and say which one you cannot yet claim.

## Prerequisites

- ORION installed, and WSL2 with OpenFOAM v2406 or OpenFOAM 11 chosen in File > Settings… > OpenFOAM ([Short Recipes](31-short-recipes.md), recipe on installations).
- A project created with New Project (any name; this chapter uses `PitzDaily`, unit mm). New Project writes `Documents\PitzDaily.orion.json`; the project's own OpenFOAM case folder is `Documents\PitzDaily.case`.
- About 200 MB of free disk. A tutorial case has its own write interval and is light.
- Time: 20 minutes of work plus a run of a few minutes.

## 1. The problem and the physical expectation

### 1.1 What a backward-facing step does

Flow in a channel meets a sudden expansion. The boundary layer separates at the step edge, a free shear layer rolls up, it spreads and curves back to the lower wall, and reattaches a few step heights downstream. Between the step and the reattachment point there is a recirculation bubble. The reattachment length $x_R$ is the number every comparison is made on, normally scaled by the step height $H$.

### 1.2 Two geometries, one name

Two different geometries are in play, and mixing them up is the commonest mistake in published comparisons.

| | OpenFOAM `pitzDaily` tutorial | Driver and Seegmiller experiment |
|---|---|---|
| Origin | Pitz and Daily combustion rig [@pitz1983] | NASA Ames wind tunnel [@driver1985] |
| Step height $H$ | 25.4 mm (1.0 in) | 12.7 mm (0.5 in) |
| Expansion ratio (outlet height / inlet height) | $(25.4 + 25.4)/25.4 = 2.0$ | 9/8 = 1.125 (step-to-exit-height ratio 1:9) |
| Reference speed | 10 m/s (32.8 ft/s), tutorial inlet value | 44.2 m/s (145 ft/s), measured immediately before the step |
| Fluid | kinematic viscosity $10^{-5}$ m²/s (tutorial value) | air |
| Reported reattachment | none in the tutorial | $x_R/H = 6.26$ [@nasa-tmr-bfs] |

: Tutorial geometry against the Driver and Seegmiller experiment {#tbl:bfs-geom}

*Source: [@pitz1983; @driver1985; @nasa-tmr-bfs]; the tutorial column is recalled from the OpenFOAM tutorial files and must be checked against your copy. $U = 44.2$ m/s = 145 ft/s; $H = 12.7$ mm = 0.5 in.*


::: note
The published reattachment length **belongs to the second column**. The tutorial geometry has an expansion ratio of 2.0, not 1.125. A reattachment length from the tutorial geometry cannot be tested against 6.26 for the same reason a lift coefficient of a wing cannot be tested against a different wing's. Section 6 shows how to build the experiment's geometry as a variation, and what the comparison then means.
:::

### 1.3 Hand estimates

**Reynolds number.** Based on the step height of the tutorial,

::: example
**CALC 32.1** · Step-height Reynolds number, tutorial `ARITHMETIC`

Definition:

$$
Re_H = \frac{U H}{\nu}
$$

Substitute $U = 10$ m/s, $H = 0.0254$ m, $\nu = 10^{-5}$ m²/s:

$$
Re_H = \frac{10\times0.0254}{1\times10^{-5}}
$$

Result:

$$
Re_H = 25\,400
$$

*Assumption: tutorial values as shipped with OpenFOAM; check your copy's `0/U` and `constant/transportProperties`.*
:::


For the experiment, with $\nu = 1.5\times10^{-5}$ m²/s (the ORION wizard default for air at 20 °C),

::: example
**CALC 32.2** · Step-height Reynolds number, experiment `ARITHMETIC`

Substitute $U = 44.2$ m/s (145 ft/s), $H = 0.0127$ m (0.5 in), $\nu = 1.5\times10^{-5}$ m²/s:

$$
Re_H = \frac{44.2\times0.0127}{1.5\times10^{-5}}
$$

Result:

$$
Re_H = 37\,423
$$

*Source: $U$ and $H$ from [@driver1985] via [@nasa-tmr-bfs]. Assumption: $\nu$ is the wizard default for air at 20 °C.*
:::


which agrees with the value of about 37,500 that wall-modelled LES papers quote for this experiment. Both flows are fully turbulent; both need a turbulence model.

**Expected reattachment.** For turbulent flow behind a step with a thin incoming boundary layer, $x_R$ is of the order of six step heights. For the tutorial geometry that is about $6 \times 25.4 = 152$ mm downstream of the step, well inside the 206 mm of lower channel before the outlet taper begins. This is an order-of-magnitude expectation, not a target, and it is the reason the case is so convenient: the bubble is entirely inside the domain.

**Inlet turbulence.** The ORION wizard writes inflow turbulence from an intensity $I$ and a length scale $\ell$:

$$
k = \tfrac{3}{2}(U I)^2, \qquad
\varepsilon = \frac{C_\mu^{3/4}\,k^{3/2}}{\ell}, \qquad
\omega = \frac{\sqrt{k}}{C_\mu^{1/4}\,\ell}, \qquad C_\mu = 0.09 .
$$

(These are the formulas of design note 60. The 0.07 × chord default for $\ell$ [@versteeg2007] applies to cases written by the wizard; a tutorial case brings its own values.) With $U = 10$ m/s and $I = 5\%$:

::: example
**CALC 32.3** · Inlet turbulent kinetic energy `ARITHMETIC`

Definition, $I = 0.05$, $U = 10$ m/s:

$$
k = 1.5\,(U I)^2
$$

Substitute:

$$
k = 1.5\,(10\times0.05)^2 = 1.5\times0.25
$$

Result:

$$
k = 0.375\ \text{m}^2/\text{s}^2
$$

*Formulas: $k = \tfrac32 (UI)^2$, $\varepsilon = C_\mu^{3/4}k^{3/2}/\ell$, $\omega = \sqrt{k}/(C_\mu^{1/4}\ell)$, $C_\mu = 0.09$ (design note 60). Assumption: $I = 5\,\%$.*
:::


Open `0/k` in the tutorial case and see what intensity its inlet value implies; the check is one line of arithmetic and it tells you whether the tutorial is a 5 % inlet.

**Wall-function first cell.** Planning the near-wall mesh uses the same calculator as the Mesh Workspace (y-plus calculator, flat-plate skin friction $C_f = 0.026\,Re^{-1/7}$). For a lower-wall development length $L = 0.2$ m, $\rho = 1$ (kinematic units), $\nu = 10^{-5}$ m²/s, $U = 10$ m/s:

::: example
**CALC 32.4** · Wall distance for $y^+ = 30$, tutorial `ARITHMETIC`

Reynolds number, $L = 0.2$ m:

$$
Re_L = \frac{10\times0.2}{10^{-5}} = 2.0\times10^{5}
$$

Skin friction:

$$
C_f = 0.026\,(2\times10^5)^{-1/7} = 4.55\times10^{-3}
$$

Friction velocity:

$$
u_\tau = 10\sqrt{4.55\times10^{-3}/2} = 0.477\ \text{m/s}
$$

Wall distance:

$$
y = \frac{30\times10^{-5}}{0.477} = 0.63\ \text{mm}\ (0.025\ \text{in})
$$

*Source: correlation of the Mesh screen y-plus calculator. Assumption: $L = 0.2$ m development length. Result is a first-cell-centre distance.*
:::


$$
u_\tau = U\sqrt{C_f/2} = 10\sqrt{2.273\times10^{-3}} = 0.477\ \text{m/s}, \quad
y = \frac{y^+\nu}{u_\tau} = \frac{30 \times 10^{-5}}{0.477} = 0.63\ \text{mm}.
$$

The same formula gives $y = 21\ \mu$m for $y^+ = 1$. A $k$–$\varepsilon$ model with wall functions wants the first cell centre in the log layer, $y^+$ of about 30 or more, so 0.63 mm is the planning number for the *first cell centre*. After the run you check the real $y^+$ in Post-Processing (field "y+") and do not trust the plan.

## 2. Set up the project and the case folder

### 2.1 Create the project

1. Launch ORION. The window opens on the Geometry Workspace.
2. Click **New Project** (or press Ctrl+N). In the dialog enter the name `PitzDaily`, choose the unit `mm`, click **Create**. A blank name shows "Enter a project name." beside the field and keeps the dialog open.
3. Close ORION (File > Close) or leave it open; the headless run in section 3 only needs the project file to exist.

The project file records run history in a sibling file `PitzDaily.runs.json`. You will not edit either by hand.

### 2.2 Copy the tutorial case

Open a WSL terminal (the distribution OpenFOAM is installed in). Source the installation's environment (`source /usr/lib/openfoam/openfoam2406/etc/bashrc` for v2406; `source /opt/openfoam11/etc/bashrc` for OpenFOAM 11). Then copy that version's own tutorial. The two versions name it differently, which is why the case is *copied from each installation*, never shared:

```bash
mkdir -p /mnt/c/cfd/bfs && cd /mnt/c/cfd/bfs

# OpenFOAM v2406
cp -r $FOAM_TUTORIALS/incompressible/simpleFoam/pitzDaily pitzDaily

# OpenFOAM 11 (instead of the line above)
cp -r $FOAM_TUTORIALS/incompressibleFluid/pitzDailySteady pitzDaily
# if the copy has no system/blockMeshDict:
cp $FOAM_TUTORIALS/resources/blockMesh/pitzDaily pitzDaily/system/blockMeshDict
```

Do **not** run `blockMesh` yourself. A headless run meshes a case that has no mesh yet but has a `system/blockMeshDict`: it runs `blockMesh` and `checkMesh` and refuses to solve if the mesh does not pass. A case that has only decomposed `processor*` folders is refused, not re-meshed.

### 2.3 Write the sweep script

A sweep script is a TOML file. For one case it needs three keys and one empty combination. Create `C:\cfd\bfs\sweep.toml`:

```toml
project     = 'C:\Users\you\Documents\PitzDaily.orion.json'
base_case   = "pitzDaily"
concurrency = 1

[[combinations]]
```

Single quotes make the project path a TOML *literal string*, so the backslashes need no escaping. `base_case` is relative to the sweep file's own folder. The empty `[[combinations]]` row sets no parameter: the case variant is the tutorial unchanged. This is exactly the script the repository's own real-solver test uses.

## 3. Run the case headless

From a Windows terminal in `C:\cfd\bfs`:

```text
orion run-script sweep.toml --headless --openfoam Ubuntu:v2406
```

Use `--openfoam Ubuntu:11` for OpenFOAM 11. Without `--openfoam` the installation chosen in Settings > OpenFOAM is used. Three outputs matter.

**stdout** carries one line per case and nothing else:

```text
case-0001: completed
```

**stderr** carries progress and diagnostics. You will see the chosen installation, `Starting sweep: 1 case(s), concurrency 1.`, `case-0001: started`, then `case-0001: completed (converged)` or `completed (not converged)`, and finally `Sweep finished: 1 completed, 1 converged, 0 failed, of 1 total.`

**The exit code** is 0 when every case ran to completion whether or not it converged, 1 when any case failed, timed out or was cancelled, 2 for an invalid invocation (a missing sweep file prints `sweep file not found. Check the path and try again.`).

The variants appear in `C:\cfd\bfs\sweep-variants\case-0001\` beside a `sweep_params.json` recording the combination (here `{}`). The folder `sweep-variants` must not exist when you start; a leftover one from an earlier sweep is refused with "the case variants folder … already exists from an earlier sweep. Move or delete it, then run the sweep again."

### 3.1 What the repository has recorded for this exact run

The repository's real-solver test runs the unmodified tutorials on both OpenFOAM lines, headless, through this path (`crates/app/tests/real_headless_pitzdaily.rs`, run nightly against WSL2). It asserts that each run exits 0, prints `case-0001: completed`, writes a solver log whose last line is `End`, and ends with p and U within 1e-6 relative L2 of the same tutorial run by hand with that version's own solver (a second test starts from the tutorial unmeshed and checks that `mesh.log` shows `blockMesh` then `checkMesh`, ending `Mesh OK.`). The v2406 tutorial's mesh has 12,225 cells (also the fixture of the Mesh statistics test, `real_mesh_statistics`). The test does not record an iteration count; the only count in the repository is a unit-test fixture taken from a v2406 run, whose residual criterion stopped it at iteration 281 (`VERIFIED` for v2406 only; no OpenFOAM 11 count is recorded).

So on v2406 you should expect 12,225 cells, a run that ends in a few hundred iterations (not thousands), a log that ends with `End`, and fields that agree with a hand run to well under a part in a million. If your cell count differs, your tutorial has been edited. An iteration count within a few percent of 281 on v2406 is normal; it depends on the installation's patch level.

::: tip
The mesh and solver logs are `mesh.log` and `run.log` inside the case variant. They are plain OpenFOAM output. If a case fails, the stderr line names the cause and says "fix the failed cases (their mesh.log and run.log are in each case folder), then run the sweep again."
:::

## 4. Look at the run in the application

### 4.1 Run History

1. Launch ORION and press Ctrl+O (File > Open Project…). In the native dialog choose `PitzDaily.orion.json`.
2. Click the **Run & Monitor** tab. With a headless run recorded the screen shows the Run History table with the columns Run ID, Started, Status, Source and three unlabelled action columns (Lock/Unlock, Re-run, Delete).

![Run & Monitor with the Run History table. A headless run is listed with Source "Headless" and, when it converged, Status "Converged".](img/screens/s04-run-converged-dark.png){#fig:bfs-history width=90%}

Look at @fig:bfs-history. The row's Source column reads **Headless**; hovering the word shows "Sweep: " followed by the sweep script's name. Click the Run ID in the first column (its hover text is "Open this run's solver log") to open that run's solver log in Notepad. The history table makes no difference between a run you watched and one that ran overnight (requirement TOR-04-5XAwmFI).

::: note
For a *live* interactive run (not this headless one) the status line reads `Iteration N · Status: Running`, then `Status: Converged`, or `Status: Finished (not converged)`; Stop and Resume work as described in [Short Recipes](31-short-recipes.md). For a headless run only the finished record is shown.

There is also a graphical route to the same run. On **Run & Monitor**, in the **Run queue** panel, click **Add case folder…**, choose the `pitzDaily` folder, and click **Run queue**. A queued case runs the way a sweep case does: it is meshed first if it has a `system/blockMeshDict` and no mesh, then solved, and its state reads Queued, Running, Converged or Finished (not converged). This chapter keeps to the headless run because it is scriptable ([Example 6](37-example-reproducible-study-headless.md)).
:::

### 4.2 Post-Processing

Post-Processing reads the project's own case folder, `PitzDaily.case` beside the project file, not the sweep variant. To look at the headless result in the application:

1. Close ORION.
2. Copy the contents of `sweep-variants\case-0001\` into `Documents\PitzDaily.case\` (create the folder if it does not exist; keep a copy of anything already there).
3. Launch ORION, open the project, click **Post-Processing**.

With no Run History record for that folder, the screen opens the results on disk ("a run from outside the application", requirement TOR-05-jOrfkkV). The header names it: `Run outside ORION (not in this project's Run History) · final time N` (N is your final iteration).

Fields are read from the final time directory, in ASCII or binary format. A case that the solver is still writing is read without half-written files; a file that is still incomplete gives the "Could not read the case" banner described under "What if it goes wrong".

![Post-Processing with a converged run loaded: the field selector, the cut-plane controls and the Report Preview.](img/screens/s05-post-populated-dark.png){#fig:bfs-post width=90%}

On @fig:bfs-post:

1. Use the **Colour by** list to colour the boundary by p or U.
2. Click **Add Cut Plane** and then click a point on it in the viewport, or click **Pick at Plane Centre**. The readout line gives the field value at the picked point. The plane is set by its normal and position.
3. Open the **Field** selector. The derived fields are Mach number, Total pressure, Vorticity, Q-criterion, Wall shear stress and y+. Select **y+** and compare the readout near the lower wall with your plan of $y^+ \approx 30$. The y+ is computed the way OpenFOAM's `yPlus` utility computes it for each wall function, and a wall-treatment check compares each wall's y+ with the range its wall model needs.

Post-Processing derived fields use divided differences on the cell centres and assume a no-slip linear near-wall profile (design notes 57 and 80). That is good enough for a sanity check of $y^+$ to within a factor, not for a publication-grade wall shear.

## 5. Judge convergence honestly

"Converged" on the Run & Monitor screen means the solver's residual criterion was met. It does not mean the answer is finished. Three checks, in order of cost:

1. **Residuals fell monotonically over several decades.** In a healthy step flow they fall from order one to the criterion with small shoulders where the recirculation bubble reorganises. A plateau at $10^{-3}$ that then "converges" because the criterion happens to be $10^{-3}$ is not convergence.
2. **A quantity you care about stopped moving.** For this case the quantity is the reattachment position. Run a second case with the `residualControl` targets in `system/fvSolution` tightened by a factor of ten, so the solver runs longer (the tutorial's `residualControl` ends the run, so a larger `end_time` alone changes nothing; sweep rows are described in section 2.1 of [Example 6](37-example-reproducible-study-headless.md)), and compare. If the reattachment point moves by more than your tolerance, the first run stopped on residuals, not on physics.
3. **The monitored-quantity criterion** (Run settings: **Stop on monitored quantity**, quantity Cl, Cd or Cm, **Tolerance (%)**, **Window (iterations)**) applies only to runs with force coefficients, which a step flow does not have. It is the right tool for an airfoil ([Example 2](33-example-airfoil-2d-naca0012.md)), not here.

::: warning
Do not report the iteration count at which the run "converged" as a property of the physics. It is a property of one OpenFOAM installation running one file.
:::

## 6. Compare with Driver and Seegmiller

### 6.1 What would a valid comparison need?

The experiment's geometry and flow: step height 12.7 mm, inlet channel height $8H = 101.6$ mm, exit height $9H = 114.3$ mm, speed 44.2 m/s [@nasa-tmr-bfs]. The tutorial can be changed into that case by editing `system/blockMeshDict` *outside ORION* (vertex coordinates scaled by 12.7/25.4 for the step and the channel heights recomputed for the 1.125 expansion), then running it exactly as in section 3. The reattachment length to compare against is $x_R = 6.26\,H = 6.26 \times 12.7 = 79.5$ mm.

Planning arithmetic for that case, with $\nu = 1.5\times10^{-5}$ m²/s, $\rho = 1.225$ kg/m³ and a lower-wall development length of 0.5 m (the same calculator inputs as section 1.3):

::: example
**CALC 32.5** · Wall distance for $y^+ = 30$, experiment `ARITHMETIC`

Reynolds number, $L = 0.5$ m:

$$
Re_L = \frac{44.2\times0.5}{1.5\times10^{-5}} = 1.47\times10^{6}
$$

Skin friction:

$$
C_f = 3.42\times10^{-3}
$$

Friction velocity:

$$
u_\tau = 1.83\ \text{m/s}
$$

Wall distance:

$$
y = \frac{30\times1.5\times10^{-5}}{1.83} = 0.25\ \text{mm}\ (0.010\ \text{in})
$$

*Assumption: $L = 0.5$ m development length.*
:::


$$
y(y^+=30) = \frac{30 \times 1.5\times10^{-5}}{1.83} = 0.25\ \text{mm}.
$$

So the experiment's mesh needs a first cell centre of about a quarter of a millimetre on the lower wall, not the tutorial's 0.63 mm.

### 6.2 How to read the result

Extract $x_R$ from the sign change of wall shear stress on the lower wall downstream of the step. In ORION you can see the wall shear field coloured on the boundary and read single values at picked points; locating a zero crossing to better than a cell width is more direct with OpenFOAM's own `wallShearStress` function run in WSL and a plot of the streamwise component.

What a standard two-equation RANS model does here is well known qualitatively: with a $k$–$\varepsilon$ model and wall functions the recirculation bubble is typically shorter than the experiment by a margin that depends on the model and the mesh. Quote your own number against 6.26 and report the *difference*, with the mesh-convergence uncertainty of section 7 next to it. If the difference is smaller than the GCI, you cannot say the model is right; you can say the discretization is not the explanation. If it is larger than the GCI, the discrepancy is model error plus whatever the comparison lacks (inlet profile, spanwise effects: the experiment has finite aspect ratio, the case is two-dimensional).

::: note
These are statements about method, not numbers recorded by ORION. No ORION run of the Driver and Seegmiller geometry is recorded in the repository; no result from one is claimed here.
:::

## 7. Mesh convergence and the GCI with three meshes

### 7.1 What the application does and does not do

History & Trust has a **New Convergence Study…** form (Refinement ratio √2 (1.41) or 2.0, output quantities Cd, Cl, Cm, GCI tolerance (%), default 3). It refines the *background* blockMesh by a ratio, re-meshes, and solves three meshes. A study started on a one-cell-thick case (`empty` or wedge front and back) uses the two-dimensional cell size $N^{-1/2}$ and refines in the plane only. Two limits matter here:

- The study's output quantities are the force coefficients Cd, Cl and Cm of the case's force monitors; a step flow has none, and a quantity such as a reattachment length is not one of them.
- The study starts from a case meshed in the Mesh Workspace and run once on Run & Monitor; pitzDaily is not set up in Case Setup.

So for the step we do the GCI by hand. The procedure is the one the application implements [@celik2008; @roache1994], so what you do here is exactly what a 3D study would show on screen.

### 7.2 The dataset (illustrative, not a ORION run)

The arithmetic below uses the published worked example in Celik et al. (2008), Table 1, first column: the dimensionless length of a recirculation zone on three two-dimensional meshes. It is the dataset the application's own GCI code is validated against (the test `test_tor_07_m4g4len_published_celik_2008_example_within_1_percent`), and the reference library offers it as the "Roache grid convergence data set". **It is not the pitzDaily result.** Replace the three values with your three reattachment lengths and the arithmetic is unchanged.

| Mesh | Cells $N$ | Quantity $\phi$ |
|---|---|---|
| 1 (fine) | 18,000 | 6.063 |
| 2 (medium) | 8,000 | 5.972 |
| 3 (coarse) | 4,500 | 5.863 |

: Three-mesh dataset used for the GCI arithmetic {#tbl:bfs-gci-data}

*Source: [@celik2008] Table 1, first column. Status: `VERIFIED` against the paper by the repository test; `ILLUSTRATIVE` for this case, because it is not a ORION run.*


### 7.3 Step-by-step arithmetic

**Representative cell size**, 2D: $h = N^{-1/2}$.

::: example
**CALC 32.6** · GCI step 1: representative cell size (2D) `ARITHMETIC`

Definition:

$$
h = N^{-1/2}
$$

Fine mesh, $N_1 = 18000$:

$$
h_1 = 18000^{-1/2} = 0.0074536
$$

Medium mesh, $N_2 = 8000$:

$$
h_2 = 8000^{-1/2} = 0.0111803
$$

Coarse mesh, $N_3 = 4500$:

$$
h_3 = 4500^{-1/2} = 0.0149071
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


**Refinement ratios** (from *measured* cell counts, as the application does, because snappyHexMesh and blockMesh never give exactly the requested ratio):

::: example
**CALC 32.7** · GCI step 2: refinement ratios `ARITHMETIC`

Medium over fine:

$$
r_{21} = h_2/h_1 = 1.5000
$$

Coarse over medium:

$$
r_{32} = h_3/h_2 = 1.3333
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


**Differences**:

::: example
**CALC 32.8** · GCI step 3: solution differences `ARITHMETIC`

Medium minus fine:

$$
\varepsilon_{21} = 5.972 - 6.063 = -0.091
$$

Coarse minus medium:

$$
\varepsilon_{32} = 5.863 - 5.972 = -0.109
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


Both are negative and $|\varepsilon_{32}| > |\varepsilon_{21}|$: monotonic convergence (no oscillation).

**Apparent order $p$.** Solve by fixed-point iteration

::: example
**CALC 32.9** · GCI step 4: apparent order `ARITHMETIC`

Fixed-point equation:

$$
p = \frac{1}{\ln r_{21}}\left|\ln\left|\frac{\varepsilon_{32}}{\varepsilon_{21}}\right| + q(p)\right|
$$

Correction term, $s = \operatorname{sign}(\varepsilon_{32}/\varepsilon_{21}) = +1$:

$$
q(p) = \ln\frac{r_{21}^{p} - s}{r_{32}^{p} - s}
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


Start from $q = 0$: $p_0 = |\ln(0.109/0.091)|/\ln 1.5 = 0.1801/0.4055 = 0.445$. Iterating gives $p = 1.534$ after the loop converges (to $10^{-12}$ in the application's code). The method is nominally second-order; an observed 1.5 means some part of the discretization (upwind convection, near-wall treatment) is behaving first-order-ish.

**Extrapolated value**:

::: example
**CALC 32.10** · GCI step 5: extrapolated value `ARITHMETIC`

Definition:

$$
\phi_{\text{ext}} = \frac{r_{21}^{p}\,\phi_1 - \phi_2}{r_{21}^{p} - 1}
$$

Substitute $p = 1.534$:

$$
\phi_{\text{ext}} = \frac{1.5^{1.534}\times 6.063 - 5.972}{1.5^{1.534} - 1}
$$

Result:

$$
\phi_{\text{ext}} = 6.1685
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


**Errors**:

::: example
**CALC 32.11** · GCI step 6: approximate and extrapolated error `ARITHMETIC`

Approximate relative error:

$$
e_a^{21} = \left|\frac{\phi_1 - \phi_2}{\phi_1}\right| = \frac{0.091}{6.063} = 1.50\%
$$

Extrapolated relative error:

$$
e_{\text{ext}}^{21} = \left|\frac{\phi_{\text{ext}} - \phi_1}{\phi_{\text{ext}}}\right| = 1.71\%
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


**Grid Convergence Index** with the safety factor $F_s = 1.25$ for three meshes:

::: example
**CALC 32.12** · GCI step 7: Grid Convergence Index `ARITHMETIC`

Definition, $F_s = 1.25$:

$$
\mathrm{GCI}_{\text{fine}}^{21} = \frac{F_s\,e_a^{21}}{r_{21}^{p} - 1}
$$

Substitute:

$$
\mathrm{GCI}_{\text{fine}}^{21} = \frac{1.25\times0.01501}{1.5^{1.534} - 1}
$$

Result:

$$
\mathrm{GCI}_{\text{fine}}^{21} = 2.17\%
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


(The paper prints 2.2 %; 2.17 % is the unrounded value of the same arithmetic.) The same formula on the medium–coarse pair gives $\mathrm{GCI}^{32} = 4.11\%$.

**Asymptotic-range check.** If the solutions are in the asymptotic range,

::: example
**CALC 32.13** · GCI step 8: asymptotic-range check `ARITHMETIC`

Condition:

$$
\frac{\mathrm{GCI}^{32}}{r_{21}^{p}\,\mathrm{GCI}^{21}} \approx 1
$$

Evaluate, $\mathrm{GCI}^{32} = 4.11\%$:

$$
\frac{4.11}{1.5^{1.534}\times2.17} = 1.015
$$

*Source: [@celik2008] Table 1, first column; arithmetic reproduced in the repository test of the application's GCI code (`VERIFIED` against the published 2.2 %). Not a pitzDaily result.*
:::


Here $4.11\% / (1.5^{1.534} \times 2.17\%) = 1.015$. The application accepts a ratio within ±10 % of 1 and shows the band next to the result, so this passes.

**Verdict.** Against a tolerance of 3 % (the form's default), $2.17\% \le 3\%$, so the verdict is Pass. Against 1 %, it would be Fail.

### 7.4 Reading the numbers like a reviewer

- The fine-mesh value 6.063 carries about $\pm 2.2$ % discretization uncertainty (a band of about $\pm 0.13$ in the units of $\phi$).
- Richardson extrapolation estimates the infinitely fine mesh at 6.17, 1.7 % above the fine mesh. Never report the extrapolated value *instead of* a mesh result; report it next to the GCI.
- Three meshes of 4,500, 8,000 and 18,000 cells are in the ratio 1.5 and 1.33 and are not "factor of 2" meshes. It does not matter: the method uses measured $h$, not nominal ratios.

### 7.5 Planning your own three pitzDaily meshes

Your own three meshes need cell counts. Scaling every block's cell counts in `blockMeshDict` by a ratio $r$ multiplies a 2D count by about $r^2$ (not exactly, because counts are rounded to integers). With 12,225 cells and a target ratio of 1.5:

| Mesh | Target scale | Cells (estimate) |
|---|---|---|
| 3 (coarse) | $1/1.5 \approx 0.67$ | about $12225 \times 0.444 = 5\,430$ |
| 2 (medium) | 1 | 12,225 |
| 1 (fine) | 1.5 | about $12225 \times 2.25 = 27\,500$ |

: Planned cell counts for three pitzDaily meshes {#tbl:bfs-mesh-plan}

*Source: $12{,}225\times$ scale$^2$. Status: `ARITHMETIC`; use the counts from `mesh.log`.*


Use the *actual* cell counts reported by `checkMesh` in each `mesh.log`, not these estimates, in the formulas above. Run the three cases as one sweep by giving each its own base case (three sweep files, one `base_case` each), or one after the other.

## 8. The credibility record

Open **History & Trust**. Without any recorded edit the change-history region reads "No changes recorded yet for this case." That is correct for a project whose case was not built in the wizard.

![History & Trust, with the change history, the Mesh Convergence / GCI Study region and the Credibility Record card.](img/screens/s06-history-populated-dark.png){#fig:bfs-trust width=90%}

Click **View Credibility Record** (the button then reads "Hide Credibility Record"). Choose the run in the run list. The card lists all four items, and a missing one reads **Not Done**:

| Item | State for this chapter | Why |
|---|---|---|
| Mesh convergence (GCI) | Not Done, with the reason | No study of the application ran for this case (its quantities are force coefficients); the hand GCI of section 7 is not attached to the record. |
| Iterative convergence | Done | The selected run's status is Converged. |
| Code verification basis | Choose "Roache grid convergence data set" if your GCI code path is what you want to cite | Library entry: data source "Celik et al. 2008, J. Fluids Eng. 130(7) 078001, Table 1", tolerance "1% on the GCI and the observed order (MSH-39)". |
| Validation basis | Not Done (leave at **None**) | No library entry exists for the step flow, and the application will not invent one. |

: Credibility record state for this chapter {#tbl:bfs-cred}


::: warning
A record that says "Validation basis: Not Done" is not a failure of the tool. It is the tool declining to certify what you have not done. Do not choose a library entry only to make the record green; the entry's tolerance is stated on screen and a reviewer will read it.
:::

Click **Attach to Report**. The line "Credibility record attached to the report." appears for a few seconds, and the Report Preview on Post-Processing now carries the record. File > Export Report… (Ctrl+E) writes the report.

The card also holds a section "Intended use and acceptability criteria" (type the "Intended use" and add criteria with a "Reference value" and "Tolerance", each judged Pass or Fail against the run), a register of assumptions ("Add assumption"), and the buttons **Export V&V report…**, **Export validation and analysis report…** and **Export evidence package…**. An evidence package is a folder with a manifest of SHA-256 hashes; `orion import-evidence PACKAGE DEST` checks every hash and writes the case back, ready to run again with `./Allrun`.

## What if it goes wrong

::: warning
**"Error: OpenFOAM installation … was not found."** (exit 2). You passed `--openfoam Ubuntu:12` or a typo; the message lists the valid names, for example `Use one of: Ubuntu:v2406, Ubuntu:11.`

**"Error: no OpenFOAM installation is chosen. Pass --openfoam <distribution>:<version>, or choose one in Settings > OpenFOAM."** (exit 1). Both lines are installed and neither is chosen.

**The case fails with a mesh error.** Read `mesh.log`. OpenFOAM 11's `incompressibleFluid/pitzDaily` as it ships has no `system/blockMeshDict`; copy `$FOAM_TUTORIALS/resources/blockMesh/pitzDaily` into it (section 2.2), or use `pitzDailySteady`. A case that already has only `processor*` folders is refused.

**Exit code 1 with "the mesh failed the quality check …".** The case's own mesh did not pass `checkMesh`. A tutorial mesh normally passes; an edited `blockMeshDict` may not.

**Post-Processing shows "Could not read the case: <file> is incomplete: …" with the next action "Wait for the run to finish writing it, then retry."** The case folder you copied was mid-write. Copy again after the run has ended, then click **Retry**. Two related banners: "Could not read the result fields: the results are only in the processor* directories of a parallel run." (run `reconstructPar` in the case folder) and "Could not read the mesh: the case has no constant/polyMesh." (mesh the case first).

**The solver ends but never says Converged.** The tutorial's residual control was not met before `endTime`. The status reads "Finished (not converged)". This is an outcome, not an error; the sweep still exits 0.
:::

## Variations and exercises

1. **Other installation.** Run the same case on the other OpenFOAM line. Compare the iteration counts (the repository records 281 for v2406 only), the log header (`Version:` line), and the cell count (12,225 on v2406). Why is the field difference tiny against a hand run on the *same* line but not necessarily across lines?
2. **Viscosity sweep.** Add three `[[combinations]]` rows with `kinematic_viscosity = 2e-5`, `1e-5`, `5e-6`. The Reynolds numbers are $Re_H = 12\,700$, $25\,400$, $50\,800$ (arithmetic: $0.254/\nu$). How do you expect $x_R/H$ to change? Check against the three results.
3. **Experiment geometry.** Build the Driver and Seegmiller geometry (section 6), compute its first-cell height, and report $x_R/H$ against 6.26 with the GCI beside it.
4. **Re-do section 7 with your own data.** Replace the Celik values with three reattachment lengths from your meshes. Is the asymptotic-range ratio within ±10 % of 1? If not, what should you do next?
5. **Wall-function check.** Compare the Post-Processing y+ field to your 30 target. Where on the lower wall is it furthest from the target, and why (hint: the shear stress vanishes at reattachment, so $y^+ \to 0$ there)?

## Summary

- A pitzDaily-class step flow runs headless in ORION, is recorded in the Run History as a Headless run, and can be inspected in Post-Processing after copying it into the project's case folder. The channel case itself is not built in the application.
- Repository-recorded: 12,225 cells (v2406); a v2406 run stopped by its residual criterion at iteration 281; p and U within 1e-6 relative L2 of a hand run on both OpenFOAM lines.
- The tutorial geometry (expansion 2.0) is not the experiment's (1.125); the published $x_R/H = 6.26$ applies only to the second.
- The GCI arithmetic is: $h = N^{-1/d}$, $r$, $p$ by iteration, $\phi_{\text{ext}}$, $e_a$, $\mathrm{GCI} = 1.25\,e_a/(r^p - 1)$, asymptotic check. The worked dataset (Celik et al.) gives $p = 1.53$, $\phi_{\text{ext}} = 6.17$, $\mathrm{GCI} = 2.17\%$.
- A credibility record that says Not Done is honest. Fix it by doing the work, not by choosing a basis.
