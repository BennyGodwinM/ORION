---
title: "Forces and Coefficients"
---

# Forces and Coefficients {#ch:forces-and-coefficients}

## What you will learn

- How the force on a body arises from pressure and viscous stress.
- How drag, lift and pitching moment are defined, and what each reference value does to the result.
- Which axes and sign conventions the application uses.
- What the application writes into the case to compute forces, and which values you must supply.
- How to read the force breakdown, and how units depend on whether a density was entered.
- How to check a coefficient by hand.

## Surface forces

A fluid acts on the surface of a body through two stresses. Pressure acts normal to the surface. Viscous shear, caused by the no-slip condition at the wall, acts along it. The total force on the body is the integral of both over its wetted surface $S_b$:

$$
\mathbf{F} = \underbrace{\int_{S_b} -p\,\mathbf{n}\,dA}_{\mathbf{F}_p}
+ \underbrace{\int_{S_b} \boldsymbol{\tau}\cdot\mathbf{n}\,dA}_{\mathbf{F}_v}
$$

Here $\mathbf{n}$ is the unit normal pointing out of the body into the fluid, $p$ is the static pressure, and $\boldsymbol{\tau}$ is the stress tensor at the wall. In a RANS calculation $\boldsymbol{\tau}$ includes the modelled turbulent stress as well as the molecular stress [@white2011]. The term $\mathbf{F}_p$ is the **[pressure force]{.idx}** (or form force) and $\mathbf{F}_v$ the **viscous force** (or friction force).

OpenFOAM computes the integral as a sum over the boundary faces of each wall patch. Each face contributes its pressure times its area vector, and the wall shear stress times its area. The application reads and reports both parts separately.

The split matters for interpretation. A streamlined body, such as an airfoil at low angle of attack, has a large viscous fraction of drag. A bluff body, such as a cylinder or the rear of a truck, has mostly pressure drag. If the pressure part changes with refinement and the viscous part does not, the wake or separation is what you should investigate.

## Moments

The moment of a surface force about a point $\mathbf{x}_0$ is $\mathbf{r}\times d\mathbf{F}$, where $\mathbf{r}$ is the vector from $\mathbf{x}_0$ to the surface element. Summed over the surface,

$$
\mathbf{M} = \int_{S_b} (\mathbf{x}-\mathbf{x}_0)\times d\mathbf{F}
$$

$\mathbf{x}_0$ is the **moment centre**. It has no default in the application; you must enter it, in metres (feet: multiply by 3.281). Its position changes the moment but not the force. To move the centre from $\mathbf{x}_0$ to $\mathbf{x}_1$:

$$
\mathbf{M}_1 = \mathbf{M}_0 + (\mathbf{x}_0-\mathbf{x}_1)\times\mathbf{F}
$$

The pitching moment of an aircraft is usually taken about the quarter-chord point or the centre of gravity. For a car it is about a point on the ground between the axles. Choose the point that your reference data used. A coefficient without its [moment centre]{.idx} cannot be compared with anything.

## Coefficients

Force and moment scale with the speed, size and fluid density. Dividing by those leaves a **coefficient** that depends on the shape, the Reynolds number and the angle of attack and not on the units (Chapter 10, dimensional analysis). The scale for force is the [dynamic pressure]{.idx} times an area.

**Dynamic pressure:**

$$
q = \tfrac12\,\rho_\infty\,U_\infty^{2}
$$

where $\rho_\infty$ is the freestream density and $U_\infty$ the freestream speed. The application passes $U_\infty$ as the inlet speed.

**Drag and lift coefficients:**

$$
C_D = \frac{\mathbf{F}\cdot\hat{\mathbf{d}}}{q\,A_\mathrm{ref}},
\qquad
C_L = \frac{\mathbf{F}\cdot\hat{\mathbf{l}}}{q\,A_\mathrm{ref}}
$$

where $\hat{\mathbf{d}}$ is the unit **drag direction**, $\hat{\mathbf{l}}$ the unit **lift direction**, and $A_\mathrm{ref}$ the **[reference area]{.idx}**.

**Pitching-moment coefficient:**

$$
C_m = \frac{\mathbf{M}\cdot\hat{\mathbf{p}}}{q\,A_\mathrm{ref}\,l_\mathrm{ref}},
\qquad
\hat{\mathbf{p}} = \frac{\hat{\mathbf{l}}\times\hat{\mathbf{d}}}{|\hat{\mathbf{l}}\times\hat{\mathbf{d}}|}
$$

where $l_\mathrm{ref}$ is the **[reference length]{.idx}** and $\hat{\mathbf{p}}$ the **pitch axis**.

These are OpenFOAM's `forceCoeffs` definitions. The application does not recompute $C_D$, $C_L$ or $C_m$ from the forces. It writes the settings, OpenFOAM computes the coefficients, and the application reads them.

### What to choose as reference values

The coefficient depends on three arbitrary choices. Changing any of them rescales the result by a constant.

| Quantity | Symbol | Common choices |
|---|---|---|
| Reference area | $A_\mathrm{ref}$ | Wing: planform area. Car or truck: frontal area. Sphere, cylinder in 3D: frontal area $\pi d^{2}/4$. |
| Reference length | $l_\mathrm{ref}$ | Wing: mean aerodynamic chord. Car: wheelbase. |
| Density | $\rho_\infty$ | The value used by the physical case, for example 1.225 kg/m^3^ (0.0765 lb/ft^3^). |

: Typical reference values. {#tbl:reference}

The application leaves all of these empty. None is estimated from the geometry. This is deliberate: a plausible default would give plausible wrong numbers.

::: warning
For a two-dimensional case, the mesh has one cell across the `empty` direction. The force the solver reports is for that thickness. $A_\mathrm{ref}$ must be chord times that thickness, or $C_D$ will be wrong by the ratio. It is a common error.
:::

### Worked example

A wing section of chord 1 m (3.28 ft) and span 0.2 m (0.656 ft) is held at $U_\infty = 30$ m/s (67.1 mph) in air with $\rho_\infty=1.225$ kg/m^3^. The solver reports a drag force of 25 N (5.62 lbf), a lift of 110.25 N (24.8 lbf) and a moment about the quarter-chord of $-1.8$ N·m (−1.33 lbf·ft) about the pitch axis. The reference area is $A_\mathrm{ref}=0.2$ m^2^ (planform, chord × span $=1\times0.2$), and $l_\mathrm{ref}=1$ m.

Dynamic pressure:
$$q = \tfrac12\times1.225\times30^{2} = 551.25\ \mathrm{Pa}\ (11.51\ \mathrm{lbf/ft^2})$$
Drag coefficient:
$$C_D = \frac{25}{551.25\times0.2} = \frac{25}{110.25} = 0.2268$$
Lift coefficient:
$$C_L = \frac{110.25}{551.25\times0.2} = \frac{110.25}{110.25} = 1.000$$
Moment coefficient:
$$C_m = \frac{-1.8}{551.25\times0.2\times1} = \frac{-1.8}{110.25} = -0.01633$$
Lift-to-drag ratio:
$$C_L/C_D = 110.25/25 = 4.41$$

Source: the definitions above, applied with the numbers shown. Assumes the force is computed with the same density and speed that the coefficient uses.

A negative $C_m$ is a nose-down moment in the convention below.

## Axes and sign conventions

The application describes the flow direction and the lift direction as unit vectors that you enter. The application writes them into the case after scaling to unit length, and it verifies that they are perpendicular (the dot product must be zero within $10^{-6}$). If they are not, the settings are rejected.

![The drag direction $\hat{\mathbf{d}}$, lift direction $\hat{\mathbf{l}}$ and pitch axis $\hat{\mathbf{p}}$, and the sign of a positive pitching moment.[^fa]](img/figures/force-axes.svg){#fig:force-axes width=80%}

[^fa]: Convention as written by the case-writer crate: $\hat{\mathbf{p}}=\hat{\mathbf{l}}\times\hat{\mathbf{d}}$.

The inflow in the application is along $+x$. The usual choices follow.

| Setting | Aerodynamics (side view) |
|---|---|
| Drag direction $\hat{\mathbf{d}}$ | $(1,0,0)$ |
| Lift direction $\hat{\mathbf{l}}$ | $(0,0,1)$ |
| Pitch axis $\hat{\mathbf{p}}=\hat{\mathbf{l}}\times\hat{\mathbf{d}}$ | $(0,1,0)$ |

: Axis defaults for an aircraft or car with $x$ downstream and $z$ up. {#tbl:axes}

The calculation of $\hat{\mathbf{p}}$ for these choices:

Cross product:
$$\hat{\mathbf{l}}\times\hat{\mathbf{d}} = (0,0,1)\times(1,0,0)$$
Components:
$$(0\cdot0-1\cdot0,\; 1\cdot1-0\cdot0,\; 0\cdot0-0\cdot1) = (0,1,0)$$

With $\hat{\mathbf{p}}=+y$, a positive moment follows the right-hand rule about $+y$, which lifts the nose and drops the tail. A lift force acting ahead of the moment centre therefore gives a positive moment. As a check, take a lift force $F_z=+10$ N acting at $\mathbf{r}=(-0.1,0,0)$ m from the centre, ahead of it with the flow along $+x$:

$$M_y = r_z F_x - r_x F_z = 0 - (-0.1)(10) = +1\ \mathrm{N\cdot m}$$

Nose-up is positive. If your reference data use the opposite sign, which is common for ground vehicles, multiply by $-1$ when comparing.

Drag acts along $\hat{\mathbf{d}}$. For a body in a freestream along $+x$, a positive $C_D$ means the body is pushed downstream. A negative $C_D$ would mean the body is pulled upstream and almost always indicates a sign or direction error. A **negative lift** on an inverted wing or on a race car is **[downforce]{.idx}**: it has the same meaning in both and is not an error.

::: tip
The inflow is fixed along $+x$, so the drag direction is $(1,0,0)$. If the flow meets your geometry at another angle, rotate the geometry. For an angle of attack $\alpha$, rotate the body about $y$ by $\alpha$ and keep the force axes in Table @tbl:axes.
:::

## What the application writes

When you enable **Monitor forces and moments** in Case Setup, these inputs are required: moment centre, density $\rho_\infty$, reference length, reference area, drag direction and lift direction. The application requires at least one patch with the Wall role.

It then writes a `functions` block in `controlDict` with:

- **`forceCoeffs1`**, a `forceCoeffs` function object over the Wall-role patches. It carries `rho` ($\rho_\infty$), `liftDir`, `dragDir`, `pitchAxis` ($=\hat{\mathbf{l}}\times\hat{\mathbf{d}}$), `magUInf` (the inlet speed), `lRef`, `Aref` and `CofR`, all in SI. It writes every time step (`writeControl timeStep`) with 12 digits.
- **`<patch>_forces`**, one `forces` function object per wall patch, written at every write time. These give the per-patch breakdown.

Both OpenFOAM versions the application supports write the results to different files, in different layouts. The application knows both.

| Version | Coefficients | Forces and moments |
|---|---|---|
| OpenFOAM v2406 | `coefficient.dat`, with columns read by header name (`Cd`, `Cl`, `CmPitch`) | `force.dat` and `moment.dat`, flat columns |
| OpenFOAM 11 | `forceCoeffs.dat`, with columns `Cm`, `Cd`, `Cl` | `forces.dat`, with the vectors in nested parentheses |

: Result files by version. {#tbl:force-result-files}

## Reading the results

The Post-Processing workspace shows a force breakdown, and the case writes the coefficient history to the files in Table @tbl:force-result-files.

**Final value.** The mesh study of Chapter 15 takes each coefficient from the last row of the coefficient file. For a steady case it is the converged value. For an oscillating case the last row is a sample from the oscillation and not its mean. If the plot shows a regular wiggle, take the mean over a whole number of cycles from the file.

**Force breakdown.** One row per wall patch, plus a **Total**, each with a pressure part and a viscous part. The workspace projects the vectors on the axes you entered:

$$
D = \mathbf{F}\cdot\hat{\mathbf{d}},\qquad L = \mathbf{F}\cdot\hat{\mathbf{l}},\qquad M_p = \mathbf{M}\cdot\hat{\mathbf{p}}
$$

The breakdown tells you which part of a body produces the force. On a wing with a flap, you would expect the flap patch to take a large fraction of lift. A patch that carries a large pressure drag and a small area is often a trailing-edge or cavity problem.

### Units: SI and kinematic

OpenFOAM's incompressible solvers carry kinematic pressure ($p/\rho$). The force from `forces` is then a force per unit density unless a density is passed to it. The case written by the current application passes $\rho_\infty$, so the breakdown is in **newtons** and **newton-metres** (1 N = 0.2248 lbf; 1 N·m = 0.7376 lbf·ft).

A case written by an earlier version, or created by hand without a density, produces kinematic values: m^4^/s^2^ for force and m^5^/s^2^ for moment. The workspace labels them accordingly. To convert a kinematic force to newtons, multiply by $\rho$. The coefficients are the same either way when the dynamic pressure is computed consistently:

$$
C_D = \frac{F/\rho}{\tfrac12 U^{2}A_\mathrm{ref}}
$$

::: note
A force that is wrong by a factor of 1.225 (or 1000 for water) is a density error. A coefficient wrong by a factor like 1.5 to 3 is more often a reference area or reference length error.
:::

## Checking a coefficient

Before you trust a coefficient, check it against something independent.

1. **Order of magnitude.** Compare with typical values. A streamlined airfoil section at low angle has $C_D$ of order 0.01. A sphere at high Reynolds number has about 0.2 to 0.5, and a cylinder about 0.4 to 1.2 depending on regime. A passenger car has about 0.3.
2. **Hand calculation.** Take the force from the breakdown and compute $C_D$ yourself, as in the worked example.
3. **Flat plate.** For a thin plate aligned with a flow, the viscous drag should match the skin-friction correlation of Chapter 11 within the model's accuracy: $C_f = 0.026\,\mathrm{Re}^{-1/7}$ for the turbulent case. The built-in `flat-plate-forces` reference case (Chapter 15) checks a computed plate against published values with a 1 % tolerance.
4. **Sensitivity.** Vary the reference values, one at a time. The coefficient should scale as expected.
5. **Mesh and iteration.** A coefficient that changes in the third digit between the last two hundred iterations is not converged, regardless of the residuals (Chapter 13). A coefficient that changes between meshes carries a discretisation uncertainty (Chapter 15).

## Pressure coefficient

The local analogue of a force coefficient is the **[pressure coefficient]{.idx}**:

$$
C_p = \frac{p-p_\infty}{q}
$$

With the kinematic pressure that the solver carries, $\rho$ cancels and no density is needed:

$$
C_p = \frac{p_k-p_{k,\infty}}{\tfrac12 U_\infty^{2}}
$$

where $p_k=p/\rho$. At a stagnation point in incompressible flow the pressure rises by exactly $q$ above the freestream, so $C_p=1$. Where the flow accelerates, $C_p$ is negative. On an airfoil, the suction peak near the leading edge reaches $C_p$ of $-1$ to $-5$ depending on angle of attack. A computed $C_p$ above 1 anywhere in an incompressible steady flow is a sign of error: the stagnation value is the maximum.

Integrating $C_p$ over the surface, with the area vector, gives the pressure part of the force. A plot of $C_p$ along the chord is therefore the most direct check of where the lift comes from, and is a standard comparison with wind tunnel data.

::: example
**Dynamic pressure check.** At $U_\infty=30$ m/s (67.1 mph) the kinematic dynamic pressure is $\tfrac12U_\infty^2=450$ m^2^/s^2^. A kinematic stagnation pressure of 450 m^2^/s^2^ with the outlet at 0 gives $C_p=450/450=1$. Multiplying by $\rho=1.225$ kg/m^3^ gives 551.25 Pa (0.0799 psi).
:::

## Key points

- Force is the surface integral of pressure and viscous stress. The application reports pressure and viscous parts per patch and in total.
- $C_D=F_d/(qA_\mathrm{ref})$, $C_L=F_l/(qA_\mathrm{ref})$, $C_m=M_p/(qA_\mathrm{ref}l_\mathrm{ref})$, with $q=\tfrac12\rho_\infty U_\infty^2$. OpenFOAM computes them.
- Moment centre, density, reference length, reference area, drag direction and lift direction are all required and none is pre-filled.
- Lift must be perpendicular to drag. The pitch axis is $\hat{\mathbf{l}}\times\hat{\mathbf{d}}$. With drag along $+x$ and lift along $+z$, a positive moment is nose-up.
- The mesh study takes the last row of the coefficient file. Average an oscillating coefficient over whole cycles.
- With a density entered, forces are in N and moments in N·m. Without it, they are kinematic.
- In a 2D case, the reference area must include the thickness of the single cell layer.

## Check your understanding

1. A car with frontal area 2.2 m^2^ at 30 m/s in air ($\rho=1.225$ kg/m^3^) has a drag of 390 N. What is $C_D$?
2. With $\hat{\mathbf{d}}=(1,0,0)$ and $\hat{\mathbf{l}}=(0,1,0)$, what is the pitch axis?
3. You move the moment centre 0.2 m downstream along $x$. A force of 100 N acts in $+z$ at the old centre. Does the moment about $y$ change, and by how much?
4. Why does the application refuse drag and lift directions that are not perpendicular?
5. A 2D case has one cell, 0.1 m thick, in the `empty` direction. The chord is 1 m. What reference area gives a coefficient per chord of the airfoil section?

::: note
**Answers.**

1. $q = \tfrac12\times1.225\times30^2 = 551.25$ Pa. $C_D = 390/(551.25\times2.2) = 390/1212.75 