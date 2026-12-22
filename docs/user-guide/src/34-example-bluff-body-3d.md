---
title: "Example 3: Finite Circular Cylinder in Cross Flow"
---

# Example 3: Finite Circular Cylinder in Cross Flow

`BLUFF BODY · STEADY RANS · TRANSIENT RANS`

A circular cylinder in cross flow is the standard bluff body. Its flow separates from a smooth surface at a position that depends on the boundary layer, sheds vortices periodically, and produces a drag that is dominated by pressure. This chapter builds a finite cylinder in free air, solves it first with steady RANS, states plainly what the steady solution can and cannot say about a flow that is unsteady in reality, and then sets up the transient RANS family to get a force history, a time average and a shedding frequency.

::: warning
**Scope.** The steady family of Case Setup (kEpsilon or kOmegaSST) gives one converged field, not a shedding wake. The transient RANS family ("Transient incompressible RANS (pimpleFoam)") marches in time and writes force histories, a time average from a start time you choose, and the peak frequency of the lift coefficient (section 8). No run of this cylinder is recorded in the repository, so this chapter prints no drag value and no Strouhal number from ORION; the arithmetic of the chapter gives the magnitudes to expect. The classic benchmark of Schäfer and Turek [@schafer1996] is a confined two-dimensional channel case; this chapter does not reproduce it.
:::

::: note
**Status tags.** `VERIFIED`: a number from a repository verification document or test. `ARITHMETIC`: computed here from stated inputs with every step shown. `ILLUSTRATIVE`: a value chosen for the example, or a typical value not recorded by ORION. Units: SI, with US customary in parentheses for key quantities.
:::

## Objectives

- Build a closed STL of a finite cylinder and import it at the correct unit.
- Size the domain in "chords" when the body has no chord, and understand what the application measures.
- Plan a bluff-body mesh: base size, surface level, a wake refinement zone, and the cell budget.
- Set up force monitoring with reference area equal to projected area.
- Read a steady-RANS result of an unsteady flow without over-claiming.
- Set up the transient family with a time step from the shedding period, and read the averaged force coefficients and the peak lift frequency.

## Prerequisites

- Examples 1 and 2 of this part, or equivalent familiarity with the six workflow screens.
- OpenFOAM v2406 or OpenFOAM 11 selected under Settings > OpenFOAM.
- Python 3 for the STL script.
- A machine with 8 or more physical cores. The mesh in this chapter is of the order of 0.7 million cells.

## 1. Problem statement and physical expectation

A smooth cylinder of diameter $D = 100$ mm (3.94 in) and length $L = 1000$ mm (39.4 in) stands with its axis along $Z$, in a uniform stream of air along $+X$ at $U = 10$ m/s (32.8 ft/s), $\nu = 1.5\times10^{-5}$ m²/s. Both ends are free, so the flow goes around the ends as well as the sides. The aspect ratio is $L/D = 10$.

::: example
**CALC 34.1** · Reynolds number `ARITHMETIC`

Definition, diameter as length scale:

$$
Re_D = \frac{U D}{\nu}
$$

Substitute $U = 10$ m/s, $D = 0.1$ m, $\nu = 1.5\times10^{-5}$ m²/s:

$$
Re_D = \frac{10\times0.1}{1.5\times10^{-5}}
$$

Result:

$$
Re_D = 66\,667
$$

*Assumption: air at 20 °C, wizard default $\nu$.*
:::

At this Reynolds number the boundary layer on the cylinder is laminar up to separation, and the wake is turbulent: the subcritical regime. A RANS model with wall functions does not model laminar separation; it treats the boundary layer as turbulent from the stagnation point. The separation point and therefore the drag from a RANS model are model results, not predictions of the experiment. That is a limit of the model, and you should carry it into the interpretation (section 7).

::: example
**CALC 34.2** · Dynamic pressure and force per unit coefficient `ARITHMETIC`

Dynamic pressure, $\rho = 1.225$ kg/m³:

$$
q = \tfrac12\rho U^2 = 0.5\times1.225\times10^2 = 61.25\ \text{Pa}\ (1.28\ \text{lbf/ft}^2)
$$

Reference area is the projected area, diameter times length:

$$
A_\text{ref} = D\,L = 0.1\times1.0 = 0.1\ \text{m}^2\ (1.08\ \text{ft}^2)
$$

Force for $C_D = 1$:

$$
q\,A_\text{ref} = 61.25\times0.1 = 6.125\ \text{N}\ (1.38\ \text{lbf})
$$

*Assumption: sea-level standard density.*
:::

Drag is of the order of one coefficient unit for a long cylinder in the subcritical range, so the force is a few newtons. This is a typical textbook magnitude, not a ORION result [@schlichting2017]. A finite cylinder with free ends has a lower mean drag than an infinitely long one, because the ends relieve the pressure; by how much depends on the aspect ratio and the end conditions, so the guide gives no number. A result that is a factor of ten off $q A_\text{ref}$ is a setup error (reference area units are the usual cause).

::: example
**CALC 34.3** · Shedding frequency and period `ARITHMETIC`, Strouhal number `ILLUSTRATIVE`

Strouhal number, a value of about 0.2 is typical of the subcritical range [@roshko1954]:

$$
St = \frac{f D}{U} = 0.2
$$

Solve for frequency:

$$
f = \frac{St\,U}{D} = \frac{0.2\times10}{0.1} = 20\ \text{Hz}
$$

Period:

$$
T = \frac{1}{f} = 0.05\ \text{s}
$$

*Assumption: $St = 0.2$ from the literature, not from a ORION run. The steady solver does not produce this frequency.*
:::

## 2. Geometry

### 2.1 Generate the STL

The script below writes a closed cylinder with 96 side segments, axis along $Z$, centred at $x = 50$ mm, $y = 0$, units mm. It was run for this chapter. The model has 384 triangles, every edge is shared by exactly two triangles with opposite directions, the enclosed volume is $7.848\times10^6$ mm³ (the cylinder's exact volume is $7.854\times10^6$ mm³, so the 96-gon is 0.07 % small) and the surface area is 329,800 mm².

```python
import math
D, Lz, n = 100.0, 1000.0, 96
R = D / 2
ring = [(R + R*math.cos(2*math.pi*i/n), R*math.sin(2*math.pi*i/n)) for i in range(n)]
tris = []
for i in range(n):
    j = (i + 1) % n
    a0, a1 = (*ring[i], 0.0), (*ring[j], 0.0)
    b0, b1 = (*ring[i], Lz),  (*ring[j], Lz)
    tris += [(a0, a1, b1), (a0, b1, b0)]
    tris.append(((R, 0.0, 0.0), (*ring[j], 0.0), (*ring[i], 0.0)))
    tris.append(((R, 0.0, Lz), (*ring[i], Lz), (*ring[j], Lz)))
with open("cylinder.stl", "w") as f:
    f.write("solid cylinder\n")
    for a, b, c in tris:
        u = [b[k]-a[k] for k in range(3)]; v = [c[k]-a[k] for k in range(3)]
        m = (u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0])
        s = math.sqrt(sum(t*t for t in m)) or 1.0
        f.write("facet normal %g %g %g\nouter loop\n" % tuple(t/s for t in m))
        for p in (a, b, c):
            f.write("vertex %.6f %.6f %.6f\n" % p)
        f.write("endloop\nendfacet\n")
    f.write("endsolid cylinder\n")
```

A 96-sided polygon is a geometry approximation of the circle. The mesh will resolve about 50 faces around the circumference at the surface level chosen below (section 3), so the polygon is finer than the mesh and does not limit it.

### 2.2 Project, import, patch

1. **New Project**: name `CylinderCrossFlow`, units `mm`, **Create**. The STL has no unit field; leave "File unit" at "Automatic (file, else project)" so the numbers are read in the project unit (or choose mm explicitly; a file in another unit than the project's is scaled on import).
2. **Import Geometry…**, choose `cylinder.stl`. The tree should read 384 triangles and a watertight check of 0 open-edge loops.
3. In the 2D top-down preview drag a box around the outline, right-click, **Name as patch…**, "Patch name" `cylinder`, **Create**. The tree reads "Patch cylinder — 384 faces".

Splitting the end caps into their own patches would give force contributions of the sides and ends separately in the Force Breakdown table. Select the cap faces from the face list (Ctrl-click adds a face), click **Name selection as patch…** and name them, then name the rest of the surface as another patch.

### 2.3 Domain

The application measures a chord as the X extent of the geometry. For a cylinder that is the diameter, 100 mm. Set "Upstream (chords)" to 50 and "Downstream (chords)" to 100. The upstream margin applies on the sides too.

| Axis | From (mm) | To (mm) | Length (mm) |
|---|---|---|---|
| X | −5,000 | 10,100 | 15,100 |
| Y | −5,050 | 5,050 | 10,100 |
| Z | −5,000 | 6,000 | 11,000 |

: Domain extents for $D = 100$ mm with 50 chords upstream and at the sides and 100 downstream {#tbl:cyl-domain}

*Source: Domain & Refinement rules of the Geometry Workspace; body at $x\in[0,100]$, $y\in[-50,50]$, $z\in[0,1000]$. Status: `ARITHMETIC`.*

The blockage of the body (frontal area over domain cross-section) is $0.1\times1.0/(10.1\times11.0) = 0.0009$, so under 0.1 %, and the far field is 500 diameters away. These margins are generous for the case and cost only a handful of coarse cells. For a cylinder, margins measured in diameters are what matters, which is why the chord (the X extent) is a sensible length here.

Enter a material point of $(−2500, 0, 500)$ mm: inside the domain, outside the cylinder.

## 3. Mesh planning

### 3.1 Background and surface level

::: example
**CALC 34.4** · Background mesh at base cell size 200 mm `ARITHMETIC`

Cells per axis, domain length over base size, rounded up:

$$
n_x = \lceil 15100/200 \rceil = 76,\quad
n_y = \lceil 10100/200 \rceil = 51,\quad
n_z = \lceil 11000/200 \rceil = 55
$$

Total:

$$
76\times51\times55 = 213\,180\ \text{cells}
$$

Achieved sizes (domain length over cell count):

$$
15100/76 = 198.68\ \text{mm},\quad 10100/51 = 198.04\ \text{mm},\quad 11000/55 = 200.00\ \text{mm}
$$

*Source: the Mesh screen shows these as "Achieved background cell size". Status: `ARITHMETIC`.*
:::

Surface level $L$ gives a cell edge of $200/2^L$ mm. The first boundary layer follows the relative sizes of the Mesh screen (3 layers, expansion ratio 1.2, final layer 0.3, so first layer $= 0.3/1.2^2\,\Delta = 0.2083\,\Delta$).

::: example
**CALC 34.5** · Wall distance for $y^+$ targets `ARITHMETIC`

Reynolds number on the diameter:

$$
Re = 66\,667
$$

Skin friction, the correlation of the y-plus calculator:

$$
C_f = 0.026\,Re^{-1/7} = 0.005319
$$

Friction velocity:

$$
u_\tau = U\sqrt{C_f/2} = 10\sqrt{0.0026596} = 0.5157\ \text{m/s}
$$

Wall distance, $y = y^+\nu/u_\tau$:

$$
y^+=1:\ 0.0291\ \text{mm},\quad y^+=30:\ 0.873\ \text{mm},\quad y^+=50:\ 1.454\ \text{mm}
$$

*Assumption: a flat-plate correlation applied to a cylinder, for planning only. On a bluff body the boundary layer separates and the skin friction on the lee side is small, so the real $y^+$ varies strongly around the circumference.*
:::

| Surface level | Cell edge $\Delta$ (mm) | First layer $t_1$ (mm) | First-cell-centre $y^+$ | Faces around circumference |
|---|---|---|---|---|
| 4 | 12.5 | 2.604 | 44.8 | 25 |
| 5 | 6.25 | 1.302 | 22.4 | 50 |
| 6 | 3.125 | 0.651 | 11.2 | 101 |

: Surface level against first-cell $y^+$ and circumferential resolution, base 200 mm {#tbl:cyl-levels}

*Source: CALC 34.5; $y^+ = (t_1/2)\,u_\tau/\nu$; faces = $\pi D/\Delta$. Status: `ARITHMETIC`.*

Level 4 puts the first cell centre in the log layer at the stagnation region but gives only 25 faces around the cylinder; the circle is poorly represented. Level 5 gives 50 faces and a first-cell $y^+$ of 22, slightly below the 30 that wall functions are designed for. A cylinder needs the circumferential resolution more than it needs the $y^+$ to be perfect, because separation happens from the shoulder of the circle. Use **level 5** and accept the lower $y^+$ on the front face; check the field after the run (section 5).

### 3.2 Wake zone and cell budget

The wake is where the flow is changing fast and where the force on the body is set (through the base pressure). Add a refinement zone: on the Mesh screen, **Refinement zones**, **Add Zone**, **Box**, with these extents in mm: $x$ from 50 to 1050, $y$ from −300 to 300, $z$ from −200 to 1200, and "Level" 4 (12.5 mm cells). Set "Level" to 4 (the default for a box is 2).

::: example
**CALC 34.6** · Cell budget `ARITHMETIC` with an `ILLUSTRATIVE` surface factor

Surface faces at level 5, area 329,800 mm²:

$$
\frac{329\,800}{6.25^2} = 8\,445\ \text{faces}
$$

Cells added by surface refinement, at the 5.72 cells per face measured in the repository wing-box case (`VERIFIED` for that case):

$$
8\,445\times5.72 = 48\,300
$$

Layer cells at about 2.6 per face (the wing-box layer coverage, `VERIFIED` for that case):

$$
8\,445\times2.6 = 22\,000
$$

Wake zone volume and cells at level 4:

$$
V = 1000\times600\times1400 = 8.4\times10^8\ \text{mm}^3,\quad
\frac{V}{12.5^3} = 430\,080\ \text{cells}
$$

Total, background plus surface plus layers plus wake:

$$
213\,180 + 48\,300 + 22\,000 + 430\,080 \approx 7.1\times10^5
$$

*Assumption: factors from a different body apply here to an order of magnitude. Read the real count from the log (View log) after meshing.*
:::

The wake box dominates. Dropping it to level 3 (25 mm) gives $8.4\times10^8/25^3 = 53\,760$ cells and a total near $3.4\times10^5$, which is a reasonable first pass.

## 4. Meshing and Case Setup

### 4.1 Mesh

1. **Mesh** tab. "Parallel core count": default or your choice.
2. "Base cell size (mm)": 200. Confirm the line "Achieved background cell size: 198.68 mm along X, 198.04 mm along Y, 200.00 mm along Z", and read the line "Estimated mesh: about N cells before layers, about X GB of memory to mesh" against the budget of CALC 34.6.
3. "Min level (cylinder)" and "Max level (cylinder)": 5 and 5.
4. Add the wake zone of section 3.2.
5. Click **Mesh**. Read the Mesh Check table: Named patches (0 failed), Non-orthogonality (max 70), Skewness (max 4), Aspect ratio (max 1000), Min volume, Volume ratio. Read the Layer Coverage table for the cylinder patch.

![Mesh workspace after a run: the summary strip with the cell count, the checks passed and the gate. The Mesh Check and Layer Coverage tables are further down the screen.](img/screens/s02-mesh-populated-dark.png){#fig:cyl-mesh width=90%}

On a smooth curved surface expect fewer than three layers on some faces and a Layer Coverage percentage below 100 %. This is typical, not recorded for this case. If Named patches fails, `cylinder` has no faces: lower the base cell size.

### 4.2 Case Setup

| Field | Value | Note |
|---|---|---|
| Patch `domain` | Freestream | |
| Patch `cylinder` | Wall | |
| Inlet velocity (m/s) | 10 | |
| Turbulence intensity (%) | 1 | `ILLUSTRATIVE` |
| Turbulence length scale (m) | 0.007 | default $0.07\times$ chord = 0.07 × 0.1 m |
| Kinematic viscosity (m^2/s) | 1.5e-5 | |
| Turbulence model | kOmegaSST | |

: Boundary conditions for the cylinder {#tbl:cyl-bc}

*Source: Case Setup labels; values are choices of this example.*

::: example
**CALC 34.7** · Freestream turbulence at $I = 1\,\%$, $\ell = 0.007$ m `ARITHMETIC`

Turbulent kinetic energy:

$$
k = 1.5\,(U I)^2 = 1.5\times(10\times0.01)^2 = 0.015\ \text{m}^2/\text{s}^2
$$

Specific dissipation, $C_\mu = 0.09$:

$$
\omega = \frac{\sqrt{k}}{C_\mu^{1/4}\,\ell} = \frac{0.1225}{0.5477\times0.007} = 31.95\ \text{s}^{-1}
$$

Viscosity ratio:

$$
\frac{\nu_t}{\nu} = \frac{k}{\omega\,\nu} = \frac{0.015}{31.95\times1.5\times10^{-5}} = 31.3
$$

*Source: formulas written by the wizard (design note 60). A ratio of tens is acceptable for a body whose drag does not depend on laminar-turbulent transition.*
:::

Tick **Monitor forces and moments** and enter, in mm:

| Field | Value |
|---|---|
| Moment centre X / Y / Z | 50 / 0 / 500 |
| Freestream density (kg/m^3) | 1.225 |
| Reference length | 100 |
| Reference area | 100000 |
| Force axes follow the inflow (alpha, beta) | unticked |
| Drag direction (x, y, z) | 1, 0, 0 |
| Lift direction (x, y, z) | 0, 1, 0 |

: Force monitoring fields {#tbl:cyl-force}

*Source: reference length is the diameter, reference area is $D\,L = 100\times1000$ mm². Moment centre at the cylinder's mid-length.*

By default the force axes follow the inflow: lift is +Z, which for this cylinder is its own axis. The cross-stream force that a cylinder in cross flow shows is along Y, so untick **Force axes follow the inflow (alpha, beta)** and type the Lift direction yourself. The screen then derives "Pitch axis (lift x drag)" as $(0,1,0)\times(1,0,0) = (0,0,-1)$.

The side force along $Y$ ("lift") is zero in the mean for a symmetric body and fluctuates in reality; in a steady solution it should be small compared with drag. A large steady side force tells you the solution has settled in an asymmetric state (section 7).

Step 3 (Numerics) at defaults and Step 4 (Review) as usual. The written `endTime` is the "Number of iterations", 1000 by default.

## 5. Run and read

1. **Run & Monitor**, "Core count" as you like, **Run** (F5).
2. Watch the residual plot and the "Force coefficients" plot (Cl, Cd, Cm).
3. After convergence the application switches to Post-Processing. Open **Force Breakdown**, "Along the case axes". Compare the drag with $q A_\text{ref}\,C_D$ from CALC 34.2: one unit of $C_D$ is 6.125 N.

Judge the run on the force history, not on the word "Converged". A steady RANS solution of an unsteady flow often either converges to a symmetric attached recirculation (which has no shedding), or fails to converge and the force coefficients oscillate with an amplitude that does not decay. In the second case the oscillation is a numerical echo of the physical shedding, and neither its period nor its amplitude is a prediction. Typical behaviour; not recorded for this case.

In Post-Processing open the **Field** selector, choose **y+**, add a cut plane, and read values at a few points with **Pick at Plane Centre**. Expect lower values on the front face and in the lee than the planning figure of 22, because the planning figure assumes a flat plate.

## 6. What if it goes wrong

::: warning
**The run converges quickly to a symmetric wake.** That is the steady solution of a flow that does not exist in steady form. Report it as such: a base-pressure-dependent drag from a steady model, not the time-averaged drag.

**Forces oscillate and do not settle.** Expected near the shedding limit. Do not average a window and report it as a mean; the window is not a time average of a physical signal.

**Drag differs from $q A_\text{ref}$ by a factor of ten or more.** Reference area. It is entered in the project unit squared: 100000 mm², not 0.1.

**The mesh looks like a polygon.** Level 4 gives 25 faces around the circle. Use level 5 or 6.

**Named patches fails.** The base cell size is so large that no cell was snapped to the cylinder.
:::

## 7. Interpreting the result

A steady RANS drag of a cylinder at $Re_D = 66{,}667$ is a model output with three known sensitivities: the turbulence model (kOmegaSST against kEpsilon changes separation), the inlet turbulence (CALC 34.7), and the wall treatment (the wall functions treat the boundary layer as turbulent; a laminar boundary layer is not modelled). Run the case with both models and with $\ell$ changed, and report the spread as the *model uncertainty* alongside the numerical uncertainty from the mesh study. The spread of drag from these effects can be large for a bluff body; do not hide it behind a single quoted number.

The GCI study of History & Trust is built for a case like this one (force coefficients): **New Convergence Study…**, Refinement ratio √2 (1.41), Output quantities Cd, GCI tolerance (%) 3. Run the base case on Run & Monitor first, and the project needs a core count. It reports whether the discretization error is under the tolerance for the steady solution. It says nothing about the steady-versus-transient modelling error, which is larger.

## 8. The transient cylinder

The steady solution of section 5 cannot show shedding. The transient family can try. This section sets the case up with the time step planned from the shedding period, and says how to read what comes out.

::: example
**CALC 34.8** · Time step and run length for a shedding simulation `ARITHMETIC`, shedding period `ILLUSTRATIVE`

Time step as one hundredth of the shedding period (CALC 34.3):

$$
\Delta t = T/100 = 0.05/100 = 5\times10^{-4}\ \text{s}
$$

Courant number at the finest cell, level 5, $\Delta = 6.25$ mm:

$$
Co = \frac{U\,\Delta t}{\Delta} = \frac{10\times5\times10^{-4}}{6.25\times10^{-3}} = 0.8
$$

Run length for 30 periods:

$$
30\,T = 1.5\ \text{s} \quad\Rightarrow\quad 1.5/(5\times10^{-4}) = 3000\ \text{steps}
$$

*Assumption: $St = 0.2$. Discard the first several periods before averaging; the statistics of the rest need a stated start time and window.*
:::

### 8.1 Set it up

1. In Case Setup, under **Physics** set "Time treatment" to Transient (keep Incompressible and RANS), and choose the solver family "Transient incompressible RANS (pimpleFoam)". On OpenFOAM 11 it runs `foamRun -solver incompressibleFluid`.
2. Patch roles, inflow, turbulence and force monitoring are as in section 4.2.
3. Step 3 (Numerics) now shows the transient controls instead of the iteration count: "End time (s)" 1.5, "Time step (s)" 5e-4, "Maximum Courant number" 1 and "Write interval (s)" (the simulated time between written results, for example 0.01), and the checkbox "Adjust the time step to the maximum Courant number". The wizard writes `maxCo` as 80 % of the number you type and, with the adjustable step on, starts `deltaT` at a fifth of your time step, because the first step from a uniform start overshoots (CHANGELOG, PHY-06.1: on a real OpenFOAM v2406 pitzDaily run the largest Courant number was then 0.81 at a limit of 1). To hold your time step fixed, untick the adjustable step; the Courant number you then get is $U\Delta t/\Delta$ of CALC 34.8, and you check it in the log.
4. In the **Function objects** list tick probes ("Probes (p and U at points, every iteration)") and type a point in the wake, for example 300 0 500 mm: the spectrum below needs one. Field averaging (mean U and p) is in the same list.

Solve it from Run & Monitor as before. The case is bigger than the steady one in time, not in cells: 3000 steps on a mesh of this size is a long run, so set "Core count" under **Run settings** deliberately.

### 8.2 Read the run

Run & Monitor plots the force coefficients against time. On a finished transient run the screen has a line "Averaging start (transient run)" with the suggested start time ("From N s (the suggested averaging start; type another start to change it)"). Type your own "Average from (s)" (for this case, a few shedding periods in, for example 0.3 s) and read the mean and RMS of Cd, Cl and Cm about the mean, and the line "CL spectrum: peak at X Hz (amplitude Y)". The Strouhal number is then $St = f D/U$ with $f$ that peak frequency, $D = 0.1$ m, $U = 10$ m/s; CALC 34.3 gives 20 Hz for $St = 0.2$ as the expectation to compare with, not a target. The same numbers are available from a terminal:

```text
orion average CylinderCrossFlow.case --from 0.3
orion spectrum CylinderCrossFlow.case --field U --probe 0 --component y --from 0.3 --out spectrum.csv
```

`orion average` prints `from <T>` and one `<name> mean <m> rms <r>` line for each of CD, CL and Cm; without `--from` it starts from the averaging start that the run suggests. `orion spectrum` reads a probed field (here the Y component of `U` at probe 0, which needs the probes function object of step 8.1) and writes `frequency_hz,amplitude` rows plus `peak_hz` and `peak_amplitude` on stdout. A time-step study of the transient case (three copies at $\Delta t$, $r\Delta t$ and $r^2\Delta t$, with the order of convergence, the extrapolated value and the time-step GCI) is `orion time-step-study CASE --dt 5e-4 --coefficient cd`.

Whether a steady-solver-derived URANS case sheds at all depends on the model and the mesh: a RANS model can damp the shedding completely and give a steady wake, or give a periodic one. Report what you see, and say which. None of this chapter's numbers for the transient case comes from a ORION run.

The Schäfer and Turek 2D benchmark [@schafer1996] gives reference ranges at $Re = 100$ for the confined case of the maximum drag coefficient, 3.22 to 3.24, and the maximum lift coefficient, 0.99 to 1.01. The repository does not run this benchmark. A two-dimensional cylinder mesh exists (`orion o-grid`, graded cells and curved edges around a cylinder, one cell thick when `--span-cells` is 1), but a confined channel with an offset cylinder is a different block structure, so the numbers are context, not a comparison target for this chapter.

## 9. Variations and exercises

1. **Model spread.** Run kEpsilon and kOmegaSST at level 5. Tabulate Cd for each and the spread as a percentage.
2. **Mesh level.** Run levels 4 and 5 with the same wake zone. Compare Cd, the faces around the circle, and the number of iterations to convergence.
3. **Aspect ratio.** Shorten the cylinder to $L = 500$ mm (aspect ratio 5; change the script, and Reference area to 50000 mm²). How does the drag per unit projected area change?
4. **Wake zone.** Reduce the wake zone to level 3. Does Cd change by more than the GCI tolerance?
5. **Convergence study.** Run the GCI study of section 7 and attach the credibility record (View Credibility Record, **Attach to Report**).

## Summary

- The case is a finite cylinder with $Re_D = 66{,}667$, built from an STL generated by a short script; the chord the application sees is the diameter.
- Mesh: base 200 mm gives 213,180 background cells; level 5 gives 50 faces around the circle; a wake box at level 4 dominates the budget at roughly 430,000 cells; the total is of the order of 0.7 million.
- Reference area is projected area, 100,000 mm²; one unit of $C_D$ is 6.125 N.
- A steady RANS solution of a shedding flow is a model result with a spread; report it as that.
- The transient family ("Transient incompressible RANS (pimpleFoam)") gives force histories, a time average from a start you choose, and the peak frequency of the lift coefficient; the time step of section 8 is planned from the expected shedding period. No transient cylinder result is recorded in the repository.
