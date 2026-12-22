---
title: "Example 2: NACA 0012 Wing, a Lift Polar over Angle of Attack"
---

# Example 2: NACA 0012 Wing, a Lift Polar over Angle of Attack

External aerodynamics is the case ORION was designed for: an STL body in a large air box, a wall-function boundary layer, forces and moments with the right reference values, and a number you can compare with a book. This chapter builds the classic version, the NACA 0012 section, and takes it through domain sizing, $y^+$ planning, a lift polar over angle of attack made with the Study panel, and an honest comparison with published section data.

::: warning
**Scope: this is a wing, not a true two-dimensional airfoil.** The Geometry-to-Mesh pipeline of ORION meshes an STL body in a three-dimensional box with snappyHexMesh. So the model here is a *rectangular wing of aspect ratio 5* with a closed flat tip, a chord of 1 m (3.28 ft) and a span of 5 m (16.4 ft). The aspect-ratio effect is a known amount that this chapter calculates by hand, and the chapter then shows how to remove it to compare with 2D section data.

A true one-cell-thick section exists as a separate route: `orion airfoil-grid CASE` writes a 2D O-grid `system/blockMeshDict` around a NACA four-digit airfoil (patches `airfoil`, `farfield`, and `front` and `back` of type `empty`), and you run `blockMesh` on it. Section 7.3 says what the repository has recorded for it. The step-by-step path of this chapter does not use it.

**Angle of attack is an input.** Case Setup has an "Angle of attack (deg)" and a "Sideslip angle (deg)" field. The inflow turns in the x-z plane, with positive angle of attack giving lift along +Z, and the force axes follow it. So one STL, drawn at zero angle, serves every point of the polar.
:::

::: note
**Status tags.** `VERIFIED` marks a number taken from a repository verification document or test. `ARITHMETIC` marks a number computed in this chapter from stated inputs, with every step shown. `ILLUSTRATIVE` marks a value chosen for the example. Units are SI, with US customary in parentheses for key quantities.
:::

## Objectives

- Size a flow domain in chords and read the numbers ORION shows.
- Plan the near-wall mesh from a target $y^+$ with the y-plus calculator and the boundary-layer settings, and know what first-cell $y^+$ you will actually get.
- Set the reference values of the force coefficients correctly (reference length, reference area, moment centre, force directions).
- Run a polar from one mesh with the Study panel: one case per angle, queued and collected in a table.
- Convert 3D-wing results to 2D-section equivalents with a lifting-line correction, and compare with published section data without over-claiming.
- Name the usual pitfalls of steady RANS near stall.

## Prerequisites

- The earlier chapters of this guide on the workflow bar (Geometry, Mesh, Case Setup, Run & Monitor, Post-Processing, History & Trust), and Example 1 for the headless run mechanics.
- OpenFOAM v2406 or OpenFOAM 11 chosen in Settings > OpenFOAM.
- Python 3 (any recent version) to generate the STL files. No packages are needed.
- A machine with at least 8 physical cores and 16 GB of RAM for the 1.5-million-cell mesh of section 4. The first-pass mesh of section 4.1 is about a third of that.

## 1. Problem statement and physical expectation

### 1.1 The flow

Air at 20 °C, $\nu = 1.5\times10^{-5}$ m²/s, $\rho = 1.225$ kg/m³. The section is a NACA 0012, a symmetric 12 %-thick section. The wing chord is $c = 1$ m. The chord Reynolds number is chosen at the *lower* end of the range of the NASA Langley low-turbulence-tunnel data for this section, which covers Mach numbers 0.05 to 0.36 and Reynolds numbers 3 to 12 million [@ladson1988]:

::: example
**CALC 33.1** · Chord speed from Reynolds number `ARITHMETIC`

Definition, solved for speed:

$$
U = \frac{Re_c\,\nu}{c}
$$

Substitute $Re_c = 3\times10^{6}$, $\nu = 1.5\times10^{-5}$ m²/s, $c = 1$ m:

$$
U = \frac{3\times10^{6}\times1.5\times10^{-5}}{1}
$$

Result:

$$
U = 45\ \text{m/s}\ (148\ \text{ft/s})
$$

*Source: choice of $Re_c$ at the lower end of the range of [@ladson1988]. Assumption: air at 20 °C, $\nu$ is the wizard default.*
:::


With a speed of sound near 340 m/s, $M = 45/340 = 0.13$. The flow is incompressible for engineering purposes (the compressibility correction to lift is below 1 %), which is what the steady incompressible RANS family assumes. Dynamic pressure:

::: example
**CALC 33.2** · Dynamic pressure `ARITHMETIC`

Definition:

$$
q = \tfrac12\rho U^2
$$

Substitute $\rho = 1.225$ kg/m³, $U = 45$ m/s:

$$
q = 0.5\times1.225\times45^2
$$

Result:

$$
q = 1240\ \text{Pa}\ (25.9\ \text{lbf/ft}^2)
$$

*Assumption: sea-level standard density.*
:::


With the reference area $S = c\times b = 1\times5 = 5$ m², one unit of lift coefficient is $q S = 6{,}202$ N (1,394 lbf), and a drag coefficient of 0.01 is 62 N (13.9 lbf). Keep these two numbers; they let you sanity-check the force plot without a calculator.

### 1.2 Lift expectation, by hand

A 2D symmetric section at small angles has lift-curve slope $a_0 \approx 2\pi$ per radian, thin-airfoil theory [@anderson2017; @abbott1959]. That is $2\pi\times\pi/180 = 0.1097$ per degree. Real NACA 0012 data run a little below this in the linear range; this is why the section values in section 8 are compared with a *range*, not with this number.

A finite wing has a lower slope. For an elliptic lift distribution, lifting-line theory gives

::: example
**CALC 33.3** · Aspect ratio and finite-wing lift slope `ARITHMETIC`

Aspect ratio from span $b = 5$ m and area $S = 5$ m²:

$$
AR = \frac{b^2}{S} = \frac{5^2}{5} = 5
$$

Lifting-line slope, elliptic loading:

$$
a = \frac{a_0}{1 + a_0/(\pi\,AR)}
$$

*Source: [@anderson2017]. $a_0$ is the 2D slope, $a$ the 3D slope, both per radian.*
:::


With $a_0 = 2\pi$:

::: example
**CALC 33.4** · Elliptic-loading slope for $a_0 = 2\pi$ `ARITHMETIC`

Substitute $a_0 = 6.283$ per radian:

$$
a = \frac{6.283}{1 + 6.283/(\pi\times5)}
$$

Evaluate the denominator:

$$
a = \frac{6.283}{1 + 0.4}
$$

Result, per radian and per degree:

$$
a = 4.488\ \text{rad}^{-1} = 0.0783\ \text{deg}^{-1}
$$

*Assumption: thin-airfoil $a_0$ [@anderson2017]; elliptic loading gives the upper bound for a rectangular wing.*
:::


A rectangular wing is less efficient than an elliptic one. Anderson's form, $a = a_0/[1 + (a_0/\pi AR)(1+\tau)]$, takes a correction $\tau$ that is of the order of 0.1 for this aspect ratio; with $\tau = 0.1$ (an assumed value, to show the sensitivity) the slope is $6.283/(1 + 0.4\times1.1) = 4.363$ per radian or 0.0762 per degree. So expect, for your 3D wing:

| $\alpha$ | $C_L$ (elliptic, upper bound) | $C_L$ ($\tau = 0.1$) | Lift force at $q S = 6{,}202$ N |
|---|---|---|---|
| 2° | 0.157 | 0.152 | about 945 to 970 N |
| 4° | 0.313 | 0.305 | about 1,890 to 1,940 N |
| 6° | 0.470 | 0.457 | about 2,830 to 2,910 N |
| 8° | 0.627 | 0.609 | about 3,780 to 3,890 N |

: Expected lift coefficient and force of the AR 5 wing, arithmetic only {#tbl:wing-cl}

*Source: slope per degree times angle (CALC 33.3, 33.4). Lift force is $C_L\,qS$ with $qS = 6{,}202$ N (1,394 lbf). Status: `ARITHMETIC`, no solver result.*


(The table is arithmetic: slope per degree times $\alpha$. It does not contain any solver result.)

### 1.3 Drag expectation, by hand

Induced drag is $C_{D,i} = C_L^2/(\pi\,AR\,e)$. For $C_L = 0.313$ and $e = 0.9$ (a typical rectangular-wing value; assumed):

::: example
**CALC 33.5** · Induced drag at $C_L = 0.313$ `ARITHMETIC`

Definition:

$$
C_{D,i} = \frac{C_L^2}{\pi\,AR\,e}
$$

Substitute $e = 0.9$ (assumed):

$$
C_{D,i} = \frac{0.313^2}{\pi\times5\times0.9}
$$

Evaluate numerator and denominator:

$$
C_{D,i} = \frac{0.0980}{14.14}
$$

Result:

$$
C_{D,i} = 0.0069
$$

*Assumption: span efficiency $e = 0.9$, a typical value for a rectangular wing, not computed here.*
:::


Profile drag by a flat-plate estimate. Turbulent flat-plate skin friction at $Re = 3\times10^6$ with the same correlation the ORION y-plus calculator uses, $C_f = 0.026\,Re^{-1/7}$, is 0.00309. Two sides and a thickness form factor $1 + 2(t/c) + 60(t/c)^4 = 1.25$ for $t/c = 0.12$ (a Hoerner-type formula; an assumed engineering estimate) give

::: example
**CALC 33.6** · Profile drag, flat-plate estimate `ARITHMETIC`

Skin friction, same correlation as the y-plus calculator:

$$
C_f = 0.026\,Re^{-1/7} = 0.00309
$$

Form factor for $t/c = 0.12$:

$$
FF = 1 + 2(t/c) + 60(t/c)^4 = 1.25
$$

Two sides:

$$
C_{D,0} \approx 2\times0.00309\times1.25 = 0.0077
$$

*Assumption: Hoerner-type form factor, an engineering estimate not cited in the bibliography.*
:::


So the total at 4° is of the order of $0.0069 + 0.0077 = 0.015$, about 93 N. A converged RANS result within a factor of 1.5 of this is plausible. A result of 0.1 or 0.001 is a setup error.

The pitching moment about the quarter-chord of a symmetric section is close to zero at small angles. A moment coefficient that is not close to zero when you put the moment centre at 25 % chord is a sign that the moment centre is in the wrong place (units!) or the pitch axis has the sign you did not expect.

## 2. The geometry

### 2.1 Generate the STL

ORION imports STL, and STEP through the `orion-step.exe` helper. This chapter uses STL so that nothing but Python is needed. The script below writes a closed rectangular wing with the 4-digit thickness distribution of Abbott and von Doenhoff [@abbott1959], with the trailing-edge coefficient $-0.1036$ that closes the trailing edge to a sharp point:

$$
y_t = 5t\,(0.2969\sqrt{x} - 0.1260x - 0.3516x^2 + 0.2843x^3 - 0.1036x^4),\quad t = 0.12,
$$

with $x$ and $y_t$ in chords. The chord runs along X, the thickness along Z and the span along +Y, which is the layout Case Setup's wind axes expect (lift along +Z). Save it as `naca_wing.py`:

```python
import math, sys

def loop(chord=1000.0, n=60):
    xs = [0.5 * (1.0 - math.cos(math.pi * i / n)) for i in range(n + 1)]
    yt = lambda x: 0.6 * (0.2969*math.sqrt(x) - 0.1260*x - 0.3516*x**2
                          + 0.2843*x**3 - 0.1036*x**4)
    up = [(x*chord,  yt(x)*chord) for x in xs]                 # LE -> TE
    lo = [(x*chord, -yt(x)*chord) for x in reversed(xs)]       # TE -> LE
    return up + lo[1:-1]

def wing(span=5000.0, chord=1000.0, n=60):
    # Section in the x-z plane (x along the chord, z up), span along +y,
    # so that lift is along +z, as Case Setup's wind axes expect.
    pts = loop(chord, n)
    m, t = len(pts), []
    for i in range(m):
        j = (i + 1) % m
        p0, p1 = (pts[i][0], 0.0, pts[i][1]), (pts[j][0], 0.0, pts[j][1])
        q0, q1 = (pts[i][0], span, pts[i][1]), (pts[j][0], span, pts[j][1])
        t += [(p0, p1, q1), (p0, q1, q0)]                       # side
    c = (0.30 * chord, 0.0)                                     # interior fan centre
    for i in range(m):
        j = (i + 1) % m
        a, b = pts[i], pts[j]
        t.append(((c[0], 0.0, c[1]), (b[0], 0.0, b[1]), (a[0], 0.0, a[1])))       # root cap
        t.append(((c[0], span, c[1]), (a[0], span, a[1]), (b[0], span, b[1])))     # tip cap
    return t

def write(path, tris):
    with open(path, "w") as f:
        f.write("solid wing\n")
        for a, b, c in tris:
            u = [b[k]-a[k] for k in range(3)]; v = [c[k]-a[k] for k in range(3)]
            n = (u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0])
            L = math.sqrt(sum(s*s for s in n)) or 1.0
            f.write("facet normal %g %g %g\nouter loop\n" % tuple(s/L for s in n))
            for p in (a, b, c):
                f.write("vertex %.6f %.6f %.6f\n" % p)
            f.write("endloop\nendfacet\n")
        f.write("endsolid wing\n")

write("naca0012.stl", wing())
```

Run `python naca_wing.py`. You get one file, `naca0012.stl`. The section is at zero angle of attack; the angle is set in Case Setup (section 5), so no rotated copies are needed. The unit is millimetres: the STL has no unit field of its own, so the project's unit (or the "File unit" you pick at import) decides the scale.

The script was run for this chapter and its output tested for watertightness (every edge shared by exactly two triangles with opposite directions), positive enclosed volume ($4.083\times10^8$ mm³, that is 0.408 m³, a section area of about 0.0817 $c^2$) and surface area (10.36 m²). The bounding box is $x\in[0, 1000]$, $y\in[0, 5000]$, $z\in[-60.005, 60.005]$ mm. In ORION the Geometry Workspace should report **480 triangles** and **Watertight check: 0 open-edge loops**.

Because the wing is never rotated, the chord ORION measures (the X extent of the bounding box) is 1000 mm at every angle, and so are the domain and the default turbulence length scale. **The reference length and area in the force coefficients are yours to enter**, not taken from the bounding box: use 1000 mm and 5,000,000 mm².

### 2.2 Create the project and import

1. **New Project**: name `Naca0012Wing`, units `mm`, **Create**.
2. Click **Import Geometry…** and choose `naca0012.stl`. Leave "File unit" at "Automatic (file, else project)" (the STL declares no unit, so the project's mm is used). The geometry tree shows the file with 480 triangles and the watertight check line. If it reports open-edge loops, your STL was damaged in transit; regenerate it. (The **Repair** button closes loops; with this model you should not need it.)
3. Check the geometry in the viewport. The wing is 5 m long along Y with its chord along X.

### 2.3 Name the wing patch

1. In the 2D top-down preview, drag a box around the whole wing outline (or select the faces in the face list and click **Name selection as patch…**).
2. Right-click the selection and choose **Name as patch…**. In the "Name as patch" dialog type `wing` in "Patch name" and click **Create**.

The tree now reads "Patch wing — 480 faces". The patch is the whole wing surface and is the only wall. In Case Setup it will have the Wall role. Splitting the tip cap or the root cap into their own patches would give you a force breakdown per patch; select those faces separately from the face list and name them the same way.

### 2.4 Size the domain in chords

In **Domain & Refinement** set "Upstream (chords)" to 10 and "Downstream (chords)" to 20. The application measures the chord as the X extent of the geometry (1000 mm here) and shows the result, "Domain: 10000.00 mm upstream · 20000.00 mm downstream". The upstream margin also applies at the sides (±Y and ±Z); the downstream margin applies in +X only. So the domain is:

| Axis | From | To | Length (mm) |
|---|---|---|---|
| X | −10,000 | 21,000 | 31,000 |
| Y | −10,000 | 15,000 | 25,000 |
| Z | −10,060 | 10,060 | 20,120 |

: Domain extents, 10 chords upstream and sides, 20 downstream {#tbl:wing-domain}

*Source: Domain & Refinement rules of the Geometry Workspace; chord 1000 mm (39.4 in) = X extent. Status: `ARITHMETIC`.*


(The wing occupies $x \in [0, 1000]$, $y \in [0, 5000]$, $z \in [-60, 60]$.)

These are standard choices for a subsonic airfoil: 10 chords upstream and to the sides keeps the far-field boundary from interfering with the induced flow (the lift of a wing induces an upwash that decays as the inverse of distance); 20 downstream lets the wake leave the domain cleanly. The numbers are conventions, not derivations; the convergence study (exercise 5) is how you check them.

The material point is checked before meshing: it must be inside the flow domain and outside the wing. Enter (−5000, 2500, 0) mm. A point inside the geometry or outside the domain is refused before any mesh run, with a message that names the field.

Add a refinement box with **Add Refinement Box**. It is sized from the body: the body bounds plus 0.5 chords of margin upstream and at the sides and 1.5 chords in the wake, clipped to the domain. For this wing that is $x \in [-500, 2500]$, $y \in [-500, 5500]$, $z \in [-560, 560]$ mm, a volume of $3000\times6000\times1120 = 2.016\times10^{10}$ mm³. The box's refinement level is set on the Mesh screen.

![Geometry workspace with the wing imported, the wing patch named and the domain shown.](img/screens/s01-geometry-populated-dark.png){#fig:wing-geometry width=90%}

At the end of this section the screen should show the elements of @fig:wing-geometry: the geometry tree, the patch row and the "Domain & Refinement" section.

## 3. Planning the near-wall mesh

### 3.1 The target

The wizard writes **wall functions** on every wall patch (`kqRWallFunction`, `epsilonWallFunction` or `omegaWallFunction`, `nutkWallFunction`). A wall function is meant to be used with the first cell centre in the logarithmic layer, $30 \lesssim y^+ \lesssim 300$. A first-cell $y^+$ near 1 is wall-resolved practice and is not what these boundary conditions are for; and a $y^+$ between about 5 and 30 is a poor zone for any wall treatment. Plan for a **first-cell-centre $y^+$ of 30 to 100**.

### 3.2 The y-plus calculator

On the Mesh screen, **Mesh resolution** contains the y-plus calculator. The inputs and the arithmetic for this case are:

| Field | Value |
|---|---|
| Freestream speed (m/s) | 45 |
| Reference length (m) | 1 |
| Density (kg/m^3) | 1.225 |
| Kinematic viscosity (m^2/s) | 1.5e-5 |
| Target y-plus | 30, 50, 100 |

: y-plus calculator inputs {#tbl:wing-yplus-in}

*Source: CALC 33.1, 33.2 and the case air properties.*


::: example
**CALC 33.7** · Wall distance for a target $y^+$ `ARITHMETIC`

Reynolds number:

$$
Re = 3.0\times10^{6}
$$

Flat-plate skin friction:

$$
C_f = 0.026\,Re^{-1/7} = 0.003088
$$

Friction velocity:

$$
u_\tau = U\sqrt{C_f/2} = 45\sqrt{0.001544} = 1.768\ \text{m/s}
$$

*Source: the correlation of the Mesh screen y-plus calculator. Compare with the calculator output.*
:::


::: example
**CALC 33.8** · Wall distance by target `ARITHMETIC`

Definition:

$$
y = \frac{y^+\,\nu}{u_\tau}
$$

$y^+ = 1$:

$$
y = 0.0085\ \text{mm}
$$

$y^+ = 30$:

$$
y = 0.254\ \text{mm}\ (0.010\ \text{in})
$$

$y^+ = 50$:

$$
y = 0.424\ \text{mm}
$$

$y^+ = 100$:

$$
y = 0.848\ \text{mm}
$$

*Assumption: result is the distance of the first cell centre.*
:::


(Press **Calculate** and compare with these. It is a good habit to confirm the calculator against hand arithmetic once.) The result is a *distance*. The formula $y = y^+\nu/u_\tau$ is the distance from the wall at which that $y^+$ occurs, so treat it as the target for the **first cell centre**. If your first layer is a prism of thickness $t_1$, its centre is at $t_1/2$, and the layer thickness you request is twice the calculator's answer.

### 3.3 What the layer settings give

The boundary-layer settings of **Boundary layers (every wall patch)** are relative to the local cell size (the defaults are 3 layers, expansion ratio 1.2, final layer thickness 0.3 and minimum thickness 0.1, all relative to the cell). With these defaults the first layer is

::: example
**CALC 33.9** · First layer thickness with relative sizes `ARITHMETIC`

Final layer 0.3, 3 layers, expansion ratio 1.2:

$$
t_1 = \frac{0.3}{1.2^{2}}\,\Delta
$$

Result, with $\Delta$ the local surface cell edge:

$$
t_1 = 0.2083\,\Delta
$$

*Source: the Mesh screen defaults (Boundary layers (every wall patch)); relative sizes on.*
:::


where $\Delta$ is the surface cell edge, and the whole stack is $0.3(1 + 1/1.2 + 1/1.44)\Delta = 0.758\,\Delta$. The surface cell edge for level $L$ is the base cell size over $2^L$. So $y^+$ at the first cell centre is a result of the surface refinement level, not a free choice:

| Surface level | Cell edge $\Delta$ (mm), base 500 mm | $t_1$ (mm) | First-cell-centre $y^+$ | Layer stack (mm) |
|---|---|---|---|---|
| 5 | 15.625 | 3.255 | 191.9 | 11.85 |
| 6 | 7.8125 | 1.628 | 95.9 | 5.92 |
| 7 | 3.906 | 0.814 | 48.0 | 2.96 |
| 8 | 1.953 | 0.407 | 24.0 | 1.48 |

: Surface level, first layer and first-cell-centre y-plus {#tbl:wing-levels}

*Source: CALC 33.7 and 33.9; base cell size 500 mm. $y^+ = (t_1/2)\,u_\tau/\nu$. Status: `ARITHMETIC`.*


($y^+$ computed as $(t_1/2)\,u_\tau/\nu$ with $u_\tau = 1.768$ m/s and $\nu = 1.5\times10^{-5}$ m²/s.) So **levels 6 and 7 hit the 30 to 100 target; level 5 is at the top of the log layer; level 8 is below 30.** The flat-plate $C_f$ is only a planning value; the real $y^+$ varies over the wing (low near the stagnation point, high on the suction peak). You will check the real field in section 6.4.

A level is also a surface-cell size for the geometry. At 7.8 mm, level 6 has about 15 cells across the 120 mm maximum thickness of the section. That is coarse for the leading-edge radius (about 15.9 mm at the chord of 1 m, from the 4-digit formula $1.1019\,t^2c = 1.1019\times0.0144\times1000$). Level 7 gives 4 cells across the leading-edge radius; level 8 gives 8. For a first learning pass use level 5 or 6; for numbers to compare, use level 7.

### 3.4 Mesh cost, by hand

The Mesh Workspace shows a line "Estimated mesh: about N cells before layers, about X GB of memory to mesh" before you press **Mesh**. The estimate was checked against real snappyHexMesh runs on five reference geometries, and was +6.2 % from the real count on a NACA 0012 wing (`VERIFIED`, CHANGELOG entry MSH-18, OpenFOAM v2406); the limit was 25 %. The hand arithmetic below shows where such a number comes from, and lets you check the line on the screen. Read the real count from the log afterwards.

**Background mesh.** The "Base cell size (mm)" default is half the largest extent of the geometry (here 2500 mm). Set it to **500 mm**. The number of background cells along each axis is the domain length divided by 500 and rounded up: $31{,}000/500 = 62$, $25{,}000/500 = 50$, $20{,}120/500 = 40.24 \to 41$. So $62\times50\times41 = 127{,}100$ cells, with an achieved size of 500 mm along X, 500 mm along Y and 490.73 mm along Z ($20{,}120/41$). The screen shows these as "Achieved background cell size: 500.00 mm along X, 500.00 mm along Y, 490.73 mm along Z".

**Surface cells.** The wing's area is $10.36\times10^6$ mm². Count surface faces as area over cell edge squared (the wing-box case in the repository gives 10,352 faces for a $6.4\times10^5$ mm² area at an edge of about 7.8 mm, within 2 % of this rule):

| Level | Surface faces | Layer cells (about 2.6 per face) |
|---|---|---|
| 5 | 42,400 | 110,000 |
| 6 | 169,700 | 440,000 |
| 7 | 679,000 | 1.77 million |

: Surface face and layer-cell counts {#tbl:wing-faces}

*Source: area $10.36\times10^6$ mm² from the STL script; faces = area/$\Delta^2$; 2.6 layer cells per face from the repository wing-box coverage (2.64 average layers, `VERIFIED`). Status: `ARITHMETIC`.*


**Cells added by snappyHexMesh.** The wing-box verification case in the repository went from 813,564 background cells to 872,818 castellated cells at level 5, that is 59,254 added cells for 10,352 faces: **5.72 added cells per surface face**. Apply that factor (it depends on geometry and on the transition-buffer setting, so it is an order-of-magnitude figure) and add the layers:

| Level | Added by refinement | + layers | + background | **Order-of-magnitude total** |
|---|---|---|---|---|
| 5 | 0.24 million | 0.11 million | 0.13 million | about 0.5 million |
| 6 | 0.97 million | 0.44 million | 0.13 million | about 1.5 million |
| 7 | 3.88 million | 1.77 million | 0.13 million | about 5.8 million |

: Order-of-magnitude cell count by surface level {#tbl:wing-cells}

*Source: 5.72 added cells per surface face = 59,254/10,352 from the repository wing-box case (`VERIFIED`); applied to this wing as an assumption. Read the real count from the log.*


Refinement boxes and shells add to this. The refinement box above at level 3 (62.5 mm) is $2.016\times10^{10}/62.5^3 = 82{,}600$ cells; at level 4, 660,000.

::: warning
These totals are estimates from a scaling rule and one reference case, not predictions; compare them with the "Estimated mesh" line, and read the real count after meshing from the Mesh Check section and from `mesh-run.log` (**View log**). The application refuses an estimate above 50,000,000 cells for the shell setting, and a mesh of six million cells wants a machine with more memory than a laptop.
:::

**Choice for this chapter.** First pass: base 500 mm, wing levels 5/5, no shells, about 0.5 million cells. Production pass: base 500 mm, wing levels 6/6 with refinement shells, about 1.5 million cells plus the shell cells. A mesh-convergence study (exercise 5) will tell you which one you can trust.

## 4. Meshing step by step

1. Click the **Mesh** tab.
2. **Parallel core count**: leave the default (physical cores minus one), or type a number from 1 to 256.
3. **Mesh resolution**: set "Base cell size (mm)" to 500. Below it, for the surface `wing`, "Min level (wing)" and "Max level (wing)" to 5 and 5 (first pass). Confirm "Achieved background cell size: 500.00 mm along X, 500.00 mm along Y, 490.73 mm along Z".
4. Leave the layer settings at their defaults (3 layers, expansion ratio 1.2, final layer 0.3, minimum 0.1).
5. Click **Mesh**. The status line moves through "Running blockMesh", the parallel stages and "Generating mesh…". If it runs longer than ten seconds a **Cancel** button appears (and **Kill now** after one click).
6. When the run ends, the Mesh Check table appears. Look at the columns Check, Value, Limit and Status.

![Mesh workspace after a run: the summary strip with the cell count, the checks passed and the gate. The Mesh Check table, with limits and status per check, is further down the screen.](img/screens/s02-mesh-populated-dark.png){#fig:wing-mesh width=90%}

Compare what you see with @fig:wing-mesh. Rows to read in order:

- **Named patches**: must show 0 failed. If `wing` has 0 faces in the mesh (typically because the base cell size is so large that nothing snapped), the check fails and **Case Setup stays locked**. There is no override for this check.
- **Non-orthogonality** (limit: max 70), **Skewness** (max 4), **Aspect ratio** (max 1000), **Min volume** (> 0), **Volume ratio** (min 0.01). For a snapped airfoil mesh expect these to pass at level 5, with the trailing edge the place where non-orthogonality and skewness are largest if any fail (typical behaviour, not a recorded result).
- **Layer Coverage**: Patch, Faces, Average layers, Layer thickness (% of requested). The defaults request three layers. The repository's wing-box real-solver runs obtained 2.61 average layers and 85.6 % of requested thickness on v2406 and 2.92 and 97 % on OpenFOAM 11, so **less than the requested 3.0 layers is normal on a sharp-edged body**. Layers thin out or drop at sharp edges, which is why the application reports the coverage per patch rather than assuming it.

If a quality row fails, click the failed row. The viewport shows "Highlighting N failed cells in the viewport." and, for non-orthogonality at a sharp feature, the **Suggested Fix** card offers a refinement level at the feature, applied by **Apply and Re-mesh**. If you override the quality gate ([Short Recipes](31-short-recipes.md), recipe on overriding), the justification you type is written to the change history.

## 5. Case setup

Click **Case Setup**. Under **Physics** leave "Physics type" at Incompressible, "Time treatment" at Steady and "Turbulence" at RANS (or click **Help Me Choose** to be asked five questions), then open "Solver family" (it reads "Select a solver family") and choose "Steady incompressible RANS (simpleFoam)". The header then reads "Step 1 of 4 · Patch Roles · Steady incompressible RANS (simpleFoam)".

**Step 1, Patch Roles.** `domain` is the outer boundary. Set it to **Freestream**. Set `wing` to **Wall**.

**Step 2, Boundary Conditions.**

| Field | Value | Why |
|---|---|---|
| Inlet velocity (m/s) | 45 | $Re_c = 3\times10^6$ |
| Turbulence intensity (%) | 0.5 | wind-tunnel-like freestream; assumed |
| Turbulence length scale (m) | 0.001 | gives a freestream viscosity ratio near 10 (below) |
| Kinematic viscosity (m^2/s) | 1.5e-5 | air at 20 °C |
| Turbulence model | kOmegaSST | adverse pressure gradients, separation |
| Angle of attack (deg) | 4 | the first angle of the polar; 0 for the symmetry check |
| Sideslip angle (deg) | 0 | no yaw |

: Boundary conditions, Case Setup step 2 {#tbl:wing-bc}

*Assumption: 0.5 % intensity and 1 mm length scale are choices of this example. The angle fields are in degrees and must lie strictly between −90 and 90.*

The inflow vector written to `0/U` is $U(\cos\alpha\cos\beta,\ \sin\beta,\ \sin\alpha\cos\beta)$: the angle of attack turns the flow from +X towards +Z, the sideslip from +X towards +Y. At 4° the inlet velocity of 45 m/s therefore has components (44.89, 0, 3.14) m/s.


**The turbulence length scale needs a decision.** The field's default is 0.07 × chord, shown as "Default: 0.07 × chord (… m)", that is 0.07 m for the 1 m chord. With the wizard's formulas the freestream turbulence is

::: example
**CALC 33.10** · Freestream turbulence from intensity and length scale `ARITHMETIC`

Turbulent kinetic energy:

$$
k = \tfrac32 (U I)^2
$$

Specific dissipation, $C_\mu = 0.09$:

$$
\omega = \frac{\sqrt{k}}{C_\mu^{1/4}\,\ell}
$$

Viscosity ratio:

$$
\frac{\nu_t}{\nu} = \frac{k}{\omega\,\nu}
$$

*Source: formulas written by the Case Setup wizard (design note 60).*
:::


| $I$ | $\ell$ | $k$ (m²/s²) | $\omega$ (1/s) | $\nu_t/\nu$ |
|---|---|---|---|---|
| 1 % | 0.07 m (default) | 0.304 | 14.4 | about 1,400 |
| 0.1 % | 0.07 m | 0.00304 | 1.44 | about 140 |
| 0.5 % | 0.001 m | 0.0759 | 503 | about 10 |

: Freestream turbulence and viscosity ratio {#tbl:wing-visc}

*Source: CALC 33.10 at $U = 45$ m/s, $\nu = 1.5\times10^{-5}$ m²/s. Status: `ARITHMETIC`.*


A freestream eddy viscosity of a thousand times the molecular value is far more than a clean wind tunnel (or free air) has, and it thickens the boundary layer from the start. A viscosity ratio of order 10 is the usual external-aerodynamics practice (a convention; not derived here). Choose the intensity and length scale that deliver it. This is the single most common reason a RANS airfoil result is wrong in drag while the lift looks fine.

::: note
Changing the length scale from its default is recorded in History & Trust as an edit of "Turbulence length scale" like any Case Setup value, and is suppressible there ([Example 5](36-example-design-iteration-with-history.md)).
:::

**Monitor forces and moments.** Tick **Monitor forces and moments**. The monitoring fields appear:

| Field | Value (project unit is mm) |
|---|---|
| Moment centre X / Y / Z | 250 / 2500 / 0 (quarter chord, mid-span) |
| Freestream density (kg/m^3) | 1.225 |
| Reference length | 1000 |
| Reference area | 5000000 (mm², chord × span) |
| Force axes follow the inflow (alpha, beta) | ticked (the default) |

: Force and moment monitoring fields {#tbl:wing-force}

*Source: Case Setup labels; values are choices of this example (quarter chord, mid-span, chord 1000 mm, area 5,000,000 mm²).*


With **Force axes follow the inflow (alpha, beta)** ticked, the screen shows the computed "Drag direction" and "Lift direction" as text, and "Pitch axis (lift x drag)". Drag points along the inflow, lift is perpendicular to it in the x-z plane, $(-\sin\alpha,\ 0,\ \cos\alpha)$, and the pitch axis is the unit vector along lift × drag. At $\alpha = 0$ these are $(1,0,0)$, $(0,0,1)$ and $(0,1,0)$: lift is +Z, and a nose-up moment is positive about +Y, so a positive pitching moment coefficient is nose-up, the aeronautical convention. At 4° the drag direction is (0.9976, 0, 0.0698) and the lift direction (−0.0698, 0, 0.9976). Untick the box if you want to type "Drag direction (x, y, z)" and "Lift direction (x, y, z)" yourself, for example for body axes.

The force coefficients are non-dimensionalised with the freestream speed (the inlet velocity), the density you give, and your reference length and area. Check that the area is in mm² (the unit's square) before you click Next. A value of 5 where 5,000,000 is meant gives coefficients a million times too large.

**Step 3, Numerics.** The defaults are the **Robust** scheme preset (Gauss upwind for divergence, Gauss linear for gradient, Gauss linear corrected for the Laplacian). First-order upwind is robust and diffusive. It shifts lift slightly and increases drag. For comparison data, a second-order scheme is better: choose the **Balanced** preset (second-order `linearUpwind` with limited gradients) or **Accurate** (`limitedLinear`, needs a good mesh) in "Scheme preset". Treat that as a decision to document (see [Example 5](36-example-design-iteration-with-history.md)) and repeat the case to see its effect. The step also holds the solver controls: "Number of iterations" (default 1000), the residual targets (p 1e-4, U and the turbulence fields 1e-5) and the relaxation factors.

**Step 4, Review.** The review step lists every value, including "Force and moment monitoring: on". **Solve** is disabled until every field is valid.

The written case has `endTime 1000` ("Number of iterations"), a `writeInterval` of a twentieth of the run (50 for 1000 iterations) and `purgeWrite 5`, so the disk holds only the five newest written times. The force coefficients are written every iteration. The `fvSolution` residual controls are $10^{-4}$ for p and $10^{-5}$ for the others. A steady RANS wing at 4° needs several hundred to over a thousand iterations; if the run ends at 1000 "Finished (not converged)", raise "Number of iterations" in step 3 and solve again, or use the `end_time` row of a sweep (section 7).

## 6. Run and judge

### 6.1 One interactive run at 4° to learn the case

For the first run use the interactive route (the Run & Monitor screen takes a core count). The case of sections 2 to 5 is already at 4°.

1. Click **Run & Monitor**. Under **Run settings** set "Core count" to your physical core count minus one (the default).
2. Optionally tick **Stop on monitored quantity**, choose Cl, a "Tolerance (%)" of 0.5 and a "Window (iterations)" of 50, and click **Apply**. The run then stops when Cl changes by less than that tolerance across the window. Use it only after you have seen one run to the end without it, because a lift coefficient that has flattened is not the same as a converged drag or moment.
3. Click **Run** (or press F5).

![Run & Monitor while the run converges, showing the residual plot and the force-coefficient plot.](img/screens/s04-run-converged-dark.png){#fig:wing-run width=90%}

On @fig:wing-run you see two plots. The residual plot (axes Iteration and Residual) shows one line per field. The "Force coefficients" plot shows Cl, Cd and Cm.

### 6.2 What a healthy run looks like

The following describes typical steady-RANS behaviour. It is not a recorded ORION result.

- The first tens of iterations are violent: residuals near one and force coefficients swinging by large factors. That is the initial transient from a uniform field and is normal.
- By a few hundred iterations the residuals fall steadily and the force coefficients flatten. A *drifting* drag coefficient after the lift has flattened is common: drag converges more slowly than lift.
- A run that "Converged" on residuals while Cd is still sloping has stopped early. A run that reaches `endTime` with a flat Cl and a slightly oscillating Cd is a **separation-driven unsteadiness** that a steady solver cannot settle (section 9).

### 6.3 Read the force numbers

When the run ends, Run & Monitor switches to Post-Processing on convergence. Open **Force Breakdown**. It shows a table by Patch, Quantity, Part and components x/y/z, and the "Along the case axes" table with Drag, Lift and Pitching moment. The axis system can be Body axes (the case's own x, y, z), Stability axes or Wind axes. At 4° the force components along the case x and z are *not* drag and lift; read Drag and Lift in the wind-axes view, or from the force-coefficient history. For the wing at 4°, compare:

| Quantity | Hand estimate (section 1) |
|---|---|
| Lift | about 1,890 to 1,940 N |
| Drag | about 93 N, plausible range 60 to 140 N |
| Pitching moment about quarter chord | close to zero relative to $q S c = 6{,}202$ N·m |

: Hand estimates to compare with the force breakdown at 4° {#tbl:wing-expect}

*Source: CALC 33.5 and 33.6; $qSc = 6{,}202$ N·m. Status: `ARITHMETIC`.*


If you have the coefficient history, the last row of `coefficient.dat` (v2406) or `forceCoeffs.dat` (OpenFOAM 11) in the case's `postProcessing` folder gives Cd, Cl and Cm directly; the header line shows the column order.

### 6.4 Check $y^+$

In Post-Processing open **Colour by**, then the **Field** selector, and choose **y+** (this field needs a valid kinematic viscosity). Click **Add Cut Plane** on the mid-span plane and use **Pick at Plane Centre** or click in the viewport to read the field value on the wing surface at a few chordwise positions. The planning value was 96 at level 6 and 192 at level 5; expect real values to scatter around the plan, lower near the leading edge and higher over the suction peak. If most of the wing is below 30 or above 300, change the surface level and re-mesh.

## 7. The polar

### 7.1 One mesh, one case per angle: the Study panel

A polar is the same case at several angles. The angle is a Case Setup input, so the mesh does not change from one angle to the next. The Study sections of Case Setup (Parameters, Study matrix, Study results) turn that into one action.

1. Finish Case Setup as in section 5 and click **Solve** once, so that the case is written (you can stop that run; the study copies the written case, and it needs the mesh).
2. In the **Parameters** section of Case Setup enter "Parameter name" `alpha`, choose "Parameter type" "Angle of attack (alpha)", leave "Parameter value" at 0 and click **Add parameter**.
3. In **Study matrix** choose "Matrix type" **Full factorial**, click **Add factor**, choose `alpha` as "Factor 1 parameter" and type the values `0, 2, 4, 6, 8, 10` ("Factor 1 values"; `0:10:6` means start:stop:count and gives the same six). The preview lists the six cases.
4. Click **Run study**. ORION copies the written case six times into `Naca0012Wing.study\case-NNN` beside the project file, rewrites each copy's inflow and force axes for its angle, records the values in each case's `study_case.json`, and adds the six cases to the run queue. A study whose cases differ only in the flow shares one mesh, so six copies do not mean six meshes.
5. Open **Run & Monitor**. In the **Run queue** panel "Cases at once" (1 to 64) sets how many run together; the queue goes on after a failed case.
6. When the cases have finished, return to **Study results** and click **Refresh**. It plots any coefficient against any parameter, lists every case in a table with its parameter values, and writes the table with **Export results (CSV)…**.

An out-of-date case (its Case Setup changed since it was made) is marked "out of date" in the table, and **Remake out-of-date cases…** offers to delete and remake it, with Cancel as the default.

The study makes only the cases the matrix asks for: edit the matrix, press **Run study** again, and only new or out-of-date cases are made.
### 7.2 The same polar, unattended

A sweep file can carry the angle too: `alpha_deg` (and `beta_deg`, `inlet_speed`) are sweep parameters next to the four dictionary ones ([Example 6](37-example-reproducible-study-headless.md)).

```toml
# sweep-polar.toml
project              = 'C:\Users\you\Documents\Naca0012Wing.orion.json'
base_case            = 'C:\Users\you\Documents\Naca0012Wing.case'
concurrency          = 1
cores_per_case       = 4
case_timeout_minutes = 600

[[combinations]]
alpha_deg = 0.0

[[combinations]]
alpha_deg = 2.0

[[combinations]]
alpha_deg = 4.0
```

```powershell
orion run-script sweep-polar.toml --headless --openfoam Ubuntu:v2406
```

Each row is a copy of the base case in `sweep-polar-variants\case-000N` whose `0/U` and `forceCoeffs` axes were rewritten for that angle. Exit code 0 means every case ran to completion, converged or not; 1 means a case failed; 2 means an invalid sweep file or invocation. `cores_per_case` decomposes each solve over that many cores; without it a headless solve uses one. The base case must already be meshed (a case that has a mesh is not re-meshed).

Then export the polar:

```powershell
orion export-polar sweep-polar-variants --out polar
```

It reads each case's `forceCoeffs` output at the angle of attack of its freestream, takes the mean wind-axis CL, CD and Cm of the last 50 samples, and writes `polar.csv`, `polar.json` and, when a fit with at least two angles is possible, `aero_cfd.toml` (format: `docs/contracts/polar-format.md` in the repository). A case with fewer than 50 samples, or whose CL or CD did not settle over them, is reported as unsettled on stderr and in the files; read those warnings before you trust a point.

### 7.3 What the repository has recorded

No three-dimensional NACA 0012 wing run is recorded in the repository, so the polar sheet below is empty by design.

For the two-dimensional section the repository does record one run: a turbulent NACA 0012 on an `orion airfoil-grid` style O-grid (24 × 64 cells, one cell thick), 10 m/s, 300 iterations, solved on OpenFOAM v2406 by the comparison-study test `real_compare_study`. Its drag coefficient was 0.02927, 0.03826 and 0.02706 for first-order upwind, second-order `linearUpwind` and limited `limitedLinear` convection (a spread of 35.5 % of the mean), and 0.02927, 0.02742 and 0.03539 for kEpsilon, kOmegaSST and SpalartAllmaras (a spread of 26.0 %) (`VERIFIED`, CHANGELOG entries NUM-08 and NUM-10). Those runs are 300 iterations of a coarse grid, a demonstration that the spread between options is large, not a result to compare with section data. The same comparison is available as `orion compare-study CASE --setup FILE --vary schemes|turbulence`.

### 7.4 Collect the polar

Whichever route you took, fill in a table from your own runs (Study results' CSV, or `polar.csv`):

| $\alpha$ | Cl | Cd | Cm (quarter chord) | Final iteration | Converged? |
|---|---|---|---|---|---|
| 0° | your result | your result | your result | | |
| 2° | | | | | |
| 4° | | | | | |
| 6° | | | | | |
| 8° | | | | | |
| 10° | | | | | |

: Polar result sheet to fill from your own runs {#tbl:wing-polar}

*Status: empty by design. No NACA 0012 wing run is recorded in the repository.*


This chapter does not list expected values for the unfilled cells. The guide does not invent a result. Sections 1.2 and 8 give the ranges your results should fall into.

## 8. Comparing with published data

### 8.1 What the data are

The standard reference for section data is Abbott and von Doenhoff's catalogue [@abbott1959]. The NASA Langley low-turbulence pressure tunnel gave NACA 0012 data at Reynolds numbers from 3 to 12 million [@ladson1988]. NASA's own review found that no single experiment is complete enough to be called the reference [@mccroskey1987], which is why published CFD comparisons typically quote a band rather than a point. Do not compare to a single curve and call a 5 % difference an error; the experimental scatter is of that order.

### 8.2 Compare like with like

Your results are for an AR 5 wing, and the data are for a 2D section. Three comparisons are meaningful:

1. **Lift-curve slope, 3D versus the lifting-line estimate.** Fit your $C_L(\alpha)$ over 0° to 6° to get $a$ per degree. It should be about 0.076 to 0.078 per degree (section 1.2). A slope that is 20 % lower points to a mesh that is too coarse around the leading edge, a poorly resolved tip vortex, or a domain that is too small.
2. **Section slope recovered from the wing.** Invert the lifting-line relation, $a_0 = a/(1 - a/(\pi AR))$. For $a = 4.488$/rad this gives 6.283/rad: it recovers $2\pi$ (the check that the inversion is the right algebra). Apply it to your fitted slope and compare with the section data's slope in the linear range. Because the real slope is below $2\pi$, a recovered slope a few percent below 0.1097 per degree is normal.
3. **Zero lift and zero moment.** A symmetric section has $C_L(0) = 0$ and zero pitching moment about any chordwise point. Your 0° run should return values near zero. A nonzero lift at 0° that is a few hundredths points to the mesh being asymmetric about the chord (the Z extents of the box are symmetric about the chord line here, because the section is symmetric) or to a convergence artifact. Check this first, because it costs a single run.

A 3D drag cannot be compared with a 2D drag without removing induced drag. The induced contribution you computed in section 1.3 is a correction of the order of 0.007 at 4°; section profile drag is the remainder.

### 8.3 Stall

A steady RANS solution tracks the lift curve well into the linear range and then overpredicts lift in the stall region. The section stall angle is in the mid-teens of degrees at these Reynolds numbers (a "typical" range from the published polars; the exact value depends on the data set, [@ladson1988]). With the wing's finite span, stall begins at the root and spreads. For this reason the polar of section 7 stops at 10°: beyond that, the steady solution is no longer a trustworthy single answer (section 9).

## 9. What if it goes wrong

::: warning
**Named patches fails and Case Setup is locked.** The patch `wing` has no faces in the mesh. The usual cause is a base cell size so large that snappyHexMesh did not snap to the surface, or a material point that lies in the wrong place. Lower the base cell size or raise the surface levels, and check the material point (−5000, 2500, 0).

**Mesh refused before it starts.** The material point is inside the geometry or outside the domain; or the domain does not enclose all the patches. Read the message, fix the field it names, click **Mesh** again.

**Lift at 0° is not zero.** Check the symmetry of your STL (regenerate it), that "Angle of attack (deg)" is 0, and that "Force axes follow the inflow (alpha, beta)" is ticked (or that a typed Lift direction is (0, 0, 1)).

**Pitching moment is huge.** The moment centre is in the wrong units. The field is in the project's unit (mm): 250, 2500, 0, not 0.25, 2.5, 0.

**Coefficients are off by a constant factor.** The reference area or length. They are values you typed, not read from the geometry.

**Drag is much too high.** Freestream viscosity ratio (section 5) and a first-cell $y^+$ in the buffer region (section 6.4) are the two commonest causes.

**The run ends at 1000 iterations as "Finished (not converged)".** That is the written "Number of iterations". Raise it in Case Setup step 3 and solve again, use a sweep row with a larger `end_time` (section 7.2), or click **Resume** if the run was only stopped.

**Residuals plateau at about $10^{-3}$ and the forces oscillate.** Separation-driven unsteadiness (stall approaching, or a poorly resolved trailing edge). A steady solver cannot represent it. Lower the angle, refine the mesh at the trailing edge, or acknowledge that the case needs a transient solver (the "Transient incompressible RANS (pimpleFoam)" family, [Example 3](34-example-bluff-body-3d.md)).

**Layers fail at the trailing edge.** The Layer Coverage table shows fewer than three average layers or a thickness percentage below 100 %. It is normal at a sharp edge (the repository's wing-box runs are at 85 to 97 %). It is a problem when the percentage is below about 50 % on the whole wing: reduce the layer count or the expansion ratio.
:::

## 10. Variations and exercises

1. **Level study at one angle.** Run 4° at surface levels 5, 6 and 7. Tabulate Cl, Cd, the number of cells (from the log) and the first-cell $y^+$ at three points. Which of the three changes most with level, Cl or Cd?
2. **Domain size.** Re-run 4° with 5 chords upstream and 10 downstream. The domain becomes $16{,}000\times15{,}000\times10{,}120$ mm, about 16 % of the original volume (arithmetic from the table in section 2.4). Does Cl change by more than the mesh effect?
3. **Viscosity ratio.** Re-run 4° with the default length scale. How large is the drag change? (You will learn how much of the "drag problem" in section 9 is yours.)
4. **A Reynolds sweep.** Use the sweep's `kinematic_viscosity` parameter to scale the Reynolds number at fixed 4° and fixed mesh: $\nu = 7.5\times10^{-6}$ gives $Re_c = 6\times10^6$, $\nu = 3.75\times10^{-6}$ gives $12\times10^6$. This changes $Re$ at *fixed mesh*, so the first-cell $y^+$ changes in proportion: compute it before you run.
5. **Mesh convergence with the application's own study.** In **History & Trust**, **New Convergence Study…**, choose a refinement ratio of √2 (1.41), the output quantities Cd and Cl, and a GCI tolerance (%) of 3, then **Start study**. A study needs a converged run of this case and force monitoring on; it makes three meshes of the case in `convergence-study-<id>\mesh-0` to `mesh-2` and reports the GCI per quantity with an asymptotic-range check. This is a 3D case, which is the case the study is built for. Budget for three solves.
6. **Credibility record.** After exercise 5, open **View Credibility Record** and **Attach to Report**. Which of the four items still read "Not Done"? (The Validation basis will, because the library has no entry for an airfoil polar.)

## Summary

- The NACA 0012 wing is a 3D case with an aspect ratio of 5; a one-cell-thick 2D section needs `orion airfoil-grid`. The 3D effect is a known correction; calculate it before comparing.
- Domain: 10 chords upstream and at the sides, 20 downstream. The application measures the chord as the geometry's X extent.
- Wall functions need $y^+$ of 30 to 100 at the first cell centre; at a base size of 500 mm, surface levels 6 and 7 give 96 and 48.
- Set the force reference values (length, area, moment centre) by hand, in the project unit; the force axes follow the angle of attack. Check lift at 0° and the quarter-chord moment first.
- Set the inlet viscosity ratio deliberately. The default length scale gives about 1,400, an order of magnitude more than you want.
- A polar is one geometry, one mesh and one case per angle: the Study panel (Parameters, Study matrix, **Run study**) or a sweep file with `alpha_deg` rows makes the cases, and `orion export-polar` collects them.
- No ORION NACA 0012 wing result is recorded in the repository, so none is printed; the only recorded NACA 0012 numbers are the 2D option comparison of section 7.3. The ranges in this chapter are arithmetic from lifting-line theory and cited data.
