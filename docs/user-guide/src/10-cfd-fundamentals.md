---
title: "CFD Fundamentals"
---

# CFD Fundamentals {#ch:cfd-fundamentals}

## What you will learn

- How a fluid is treated as a [continuum]{.idx}, and which properties ORION asks you for.
- The conservation laws behind every case you will run: mass, momentum, and the [Navier–Stokes]{.idx} equations.
- What the Stokes-flow limit is, why it is a useful analytic check, and what the application actually solves.
- How the [Reynolds number]{.idx} sorts flows into regimes, and where steady RANS is appropriate.
- What incompressible means, and when that assumption stops being safe.
- What each boundary-condition type means physically and which ones the application writes for each patch role.
- How dimensional analysis lets you compare a model with a full-size body, and how the application handles units.

This chapter is the physical background for the rest of the guide. It contains no menu instructions. When a later chapter says that a case "needs a pressure outlet" or "has a Reynolds number of 4 × 10^5^", this chapter explains what that means.

## Fluids as a continuum

A real fluid is a crowd of molecules. CFD does not follow them. It treats the fluid as a continuum: a medium in which density, velocity, pressure and temperature have well-defined values at every point and vary smoothly from point to point [@batchelor1967]. The assumption holds when the length scale of the flow is much larger than the mean free path of the molecules. For air at sea level the mean free path is about 70 nanometres, so a boundary layer 1 mm thick is far inside the continuum regime. Rarefied gas flow, such as a spacecraft in the upper atmosphere, is outside it, and ORION does not address it.

Three properties describe the fluid in the cases this guide covers.

**Density**, $\rho$ [kg/m^3^], is mass per unit volume. Air at 20 °C and sea-level pressure is 1.204 kg/m^3^ (0.0752 lb/ft^3^). The guide's examples use 1.225 kg/m^3^ (0.0765 lb/ft^3^), the standard-atmosphere value at 15 °C. Water is 998 kg/m^3^ (62.3 lb/ft^3^).

**Dynamic viscosity**, $\mu$ [Pa·s], measures how strongly a fluid resists being sheared. For a Newtonian fluid the shear stress is proportional to the velocity gradient:

$$
\tau = \mu \frac{\partial u}{\partial y}
$$

Air is about $1.8\times10^{-5}$ Pa·s; water about $1.0\times10^{-3}$ Pa·s ($2.1\times10^{-5}$ lbf·s/ft^2^). Honey and engine oil are orders of magnitude higher. Viscosity is the reason a fluid sticks to a wall (the [no-slip]{.idx} condition) and the reason boundary layers exist at all.

**Kinematic viscosity**, $\nu = \mu/\rho$ [m^2^/s], is the ratio that actually appears in the equations of an incompressible flow. Air at 20 °C has $\nu \approx 1.5\times10^{-5}$ m^2^/s ($1.6\times10^{-4}$ ft^2^/s). That is the default the case wizard offers, taken from the property table in Çengel and Cimbala [@cengel2018]. Water at 20 °C is about $1.0\times10^{-6}$ m^2^/s, fifteen times smaller than air, even though water is 55 times more viscous in the dynamic sense. The difference matters: at the same speed and size, a water flow has a Reynolds number fifteen times larger.

::: note
ORION asks for kinematic viscosity, not dynamic viscosity. If a datasheet gives you $\mu$, divide by $\rho$ first. The [kinematic viscosity]{.idx} field takes SI units, m^2^/s.
:::

A fluid is **Newtonian** when $\mu$ does not depend on the rate of shear. Air, water and most gases and thin liquids are Newtonian. Polymer melts, blood in small vessels and slurries are not. The application writes a constant-viscosity Newtonian model only.

## Conservation of mass and momentum

Every CFD code solves statements of conservation. Pick a fixed region of space, the **[control volume]{.idx}** $V$, bounded by a closed surface $S$ (@fig:control-volume). Whatever happens to mass, momentum or energy inside $V$ must be explained by what crosses $S$ and by what acts on the fluid inside.

![A control volume V bounded by surface S. Mass crosses the surface where the velocity has a component along the outward normal n.[^cv]](img/figures/control-volume.svg){#fig:control-volume width=80%}

[^cv]: Schematic. Symbols as defined in the equations below: $V$ volume, $S$ surface, $\mathbf{n}$ outward unit normal, $\mathbf{u}$ velocity.

### Mass

The mass inside $V$ changes only by flow across $S$:

$$
\frac{d}{dt}\int_V \rho \, dV + \oint_S \rho\, \mathbf{u}\cdot\mathbf{n}\, dA = 0
$$

Here $\mathbf{u}$ is the velocity and $\mathbf{n}$ the outward unit normal. Applying the divergence theorem and shrinking the volume to a point gives the differential form, the **continuity equation** [@white2011]:

$$
\frac{\partial \rho}{\partial t} + \nabla\cdot(\rho\,\mathbf{u}) = 0
$$

### Momentum

Newton's second law applied to the fluid in $V$: the rate of change of momentum equals the force on it. The forces are pressure acting on the surface, viscous stress acting on the surface, and body forces such as gravity. In differential form, for a Newtonian fluid,

$$
\frac{\partial (\rho\mathbf{u})}{\partial t} + \nabla\cdot(\rho\,\mathbf{u}\otimes\mathbf{u})
= -\nabla p + \nabla\cdot\boldsymbol{\tau} + \rho\,\mathbf{g}
$$

with the viscous stress tensor

$$
\boldsymbol{\tau} = \mu\left(\nabla\mathbf{u} + (\nabla\mathbf{u})^{T}\right) - \tfrac{2}{3}\mu\,(\nabla\cdot\mathbf{u})\,\mathbf{I}
$$

This is the **Navier–Stokes** momentum equation, named for Claude-Louis Navier, who derived it in 1822 on molecular grounds, and for George Gabriel Stokes, who obtained it in its present continuum form [@stokes1851]. Together with continuity it is a closed set for $\mathbf{u}$ and $p$ when density and viscosity are known constants. The term on the left, $\nabla\cdot(\rho\mathbf{u}\otimes\mathbf{u})$, is **convection**: momentum carried along by the flow. It is nonlinear in $\mathbf{u}$ and is the source of nearly all the difficulty in fluid mechanics, from turbulence to the iteration needed to solve the discretised system.

For compressible flow the energy equation and an equation of state are added. ORION does not solve those in its current solver family, so this guide does not derive them.

### Incompressible form

When density is uniform and constant, continuity reduces to a constraint on the velocity field alone:

$$
\nabla\cdot\mathbf{u} = 0
$$

and the momentum equation divided by $\rho$ becomes

$$
\frac{\partial \mathbf{u}}{\partial t} + \nabla\cdot(\mathbf{u}\otimes\mathbf{u})
= -\nabla\!\left(\frac{p}{\rho}\right) + \nu\,\nabla^{2}\mathbf{u}
$$

Two simplifications are folded into this. The viscous term collapsed to $\nu\nabla^2\mathbf{u}$ because $\nabla\cdot\mathbf{u}=0$ and $\nu$ is constant. And gravity was dropped. In a constant-density fluid gravity is the gradient of a potential, so it can be absorbed into the pressure: the velocity field is unchanged and only the pressure field is shifted by the hydrostatic part. For external aerodynamics in air this is the standard treatment, and the pressure you read is the pressure relative to the undisturbed surroundings.

Notice what has happened to pressure. In the compressible equations pressure is a thermodynamic variable tied to density. Here it has no thermodynamic meaning; it is whatever field makes the velocity divergence-free. That is why incompressible solvers have a pressure equation derived from continuity (Chapter 13), and why OpenFOAM's incompressible solvers carry the **[kinematic pressure]{.idx}** $p/\rho$ in units of m^2^/s^2^. The application's Case Setup and its post-processing both use kinematic pressure. To get pascals, multiply by the density.

### Steady state

All the cases in the current application are **steady**: $\partial/\partial t = 0$. The solver iterates toward a state that no longer changes, and it reports that state as the answer. A steady formulation is a modelling decision, not a property of nature. A flow past a bluff body may be physically unsteady, shedding vortices, and a steady solution then represents a time average or a poorly converged compromise. Chapter 11 returns to this point.

## The Stokes-flow limit

Scale the incompressible equations with a length $L$ and a speed $U$. Writing dimensionless variables $\mathbf{u}^* = \mathbf{u}/U$, $\mathbf{x}^*=\mathbf{x}/L$ and $p^* = p/(\rho U^2)$, the momentum equation becomes

$$
\frac{\partial \mathbf{u}^*}{\partial t^*} + \nabla^*\!\cdot(\mathbf{u}^*\otimes\mathbf{u}^*)
= -\nabla^* p^* + \frac{1}{\mathrm{Re}}\,\nabla^{*2}\mathbf{u}^*,
\qquad \mathrm{Re} = \frac{U L}{\nu}
$$

All of the physics of the flow lives in one number, $\mathrm{Re}$, the Reynolds number [@reynolds1895]. It is the ratio of inertial forces (convection) to viscous forces (diffusion).

When $\mathrm{Re}\ll 1$ the convective term is negligible. Scaling the pressure on viscous stress instead of dynamic pressure, the equations become linear:

$$
\nabla p = \mu\,\nabla^{2}\mathbf{u}, \qquad \nabla\cdot\mathbf{u}=0
$$

These are the **[Stokes equations]{.idx}**, and flows that obey them are **Stokes flow** or creeping flow [@happel1965]. They describe bacteria swimming, sediment settling in oil, and flow in microchannels. They have remarkable properties. They are linear, so solutions superpose. They are reversible: reverse the boundary motion and every fluid particle retraces its path exactly. And there is no wake. Flow past a sphere is fore-aft symmetric.

The best-known result is Stokes's drag on a sphere of radius $a$:

$$
F = 6\pi\mu a U
\quad\Longleftrightarrow\quad
C_D = \frac{F}{\tfrac12\rho U^2\,\pi a^2} = \frac{24}{\mathrm{Re}_d},
\qquad \mathrm{Re}_d = \frac{U\,2a}{\nu}
$$

The algebra is short. Divide $6\pi\mu aU$ by $\tfrac12\rho U^2\pi a^2$ to get $12\mu/(\rho U a)$, which equals $24\nu/(U\,2a)=24/\mathrm{Re}_d$. The formula is accurate to a few percent up to $\mathrm{Re}_d\approx 1$ and then underpredicts drag increasingly.

::: note
**What the application solves.** ORION does not solve the Stokes equations. It drives OpenFOAM on Reynolds-averaged Navier–Stokes cases, typically at Reynolds numbers from tens of thousands to tens of millions, where inertia dominates and the Stokes limit is far away. The Stokes limit is useful to you as an analytic check. A solver that cannot reproduce $C_D = 24/\mathrm{Re}$ for a sphere at $\mathrm{Re}=0.1$ has a bug.
:::

## Reynolds number and flow regimes

The Reynolds number decides what a flow looks like. As $\mathrm{Re}$ grows, a flow passes through qualitatively different states. Flow past a circular cylinder is the standard illustration (@fig:reynolds-regimes). The boundaries below are approximate and depend on freestream turbulence, surface roughness and end effects [@lienhard1966].

![Regimes of flow past a circular cylinder on a logarithmic Reynolds axis. Steady RANS is used at the turbulent end.[^rr]](img/figures/reynolds-regimes.svg){#fig:reynolds-regimes width=80%}

[^rr]: Boundaries are approximate for a smooth, infinite circular cylinder in a quiet stream [@lienhard1966]. Roughness, freestream turbulence and end effects shift them.

| Reynolds number $\mathrm{Re}_d$ | What the flow does |
|---|---|
| below about 1 | Creeping flow. No separation. Fore-aft symmetric. |
| 1 to about 40 | Attached flow gives way to a pair of steady, closed eddies behind the body. |
| about 40 to 200 | The wake becomes unsteady and sheds a regular vortex street. Still laminar. |
| about 200 to $3\times10^5$ | Subcritical. The boundary layer on the body is laminar and separates early; the wake is turbulent. Drag coefficient near 1.2. |
| about $3\times10^5$ to $3.5\times10^6$ | Critical, the drag crisis. The boundary layer turns turbulent before separating, the separation point moves aft and the drag coefficient falls sharply. |
| above $3.5\times10^6$ | Supercritical. Turbulent boundary layer, narrow wake. |

Three practical consequences follow.

1. **Steady versus unsteady.** A laminar flow past a bluff body above $\mathrm{Re}\approx 40$ is physically unsteady, so a steady solver will not converge to a physical answer. If you set up a low-speed, small-body case and the residuals oscillate forever, the flow may be telling you something.
2. **Turbulence.** Above the transition Reynolds number the flow is turbulent. On a flat plate, transition begins near $\mathrm{Re}_x\approx 5\times10^5$ with a smooth surface and a quiet freestream [@schlichting2017]. In a pipe it begins near $\mathrm{Re}_D \approx 2300$. The case wizard's two turbulence models both assume a fully turbulent flow.
3. **Scale.** A wing chord $L=0.2$ m (7.9 in) at $U=30$ m/s (67 mph) in air, $\nu=1.5\times10^{-5}$ m^2^/s:

   Definition:
   $$\mathrm{Re} = \frac{UL}{\nu}$$
   Substitute:
   $$\mathrm{Re} = \frac{30\times 0.2}{1.5\times10^{-5}}$$
   Evaluate:
   $$\mathrm{Re} = 4.0\times10^{5}$$

A car at 30 m/s with $L=4$ m has $\mathrm{Re}=8\times10^{6}$. An airliner wing at cruise is above $10^{7}$. These are the numbers that drive the mesh requirements in Chapter 12.

## Incompressible versus compressible

Density changes in a moving gas are governed by the [Mach number]{.idx}, $\mathrm{Ma}=U/c$, where $c$ is the speed of sound (about 343 m/s in air at 20 °C). Pressure changes in a flow scale as $\rho U^2$, and the fractional density change as roughly $\mathrm{Ma}^2/2$ [@anderson2016]. At $\mathrm{Ma}=0.3$ that is 4.5 %; at $\mathrm{Ma}=0.1$ it is 0.5 %. The conventional rule is that a gas flow can be treated as incompressible below $\mathrm{Ma}\approx0.3$, which in air at sea level is about 100 m/s (225 mph).

| Medium | Typical limit for incompressible treatment |
|---|---|
| Air, external aerodynamics | $\mathrm{Ma} < 0.3$, speed below about 100 m/s |
| Water (a liquid) | Almost always incompressible unless acoustics or cavitation matter |
| Low-speed gas in a duct or room | Incompressible unless large temperature differences drive density change |

The default solver family is "Steady incompressible RANS (simpleFoam)", which has no energy equation and no heat transfer. Case Setup also offers a transient incompressible family (pimpleFoam) and compressible families (rhoSimpleFoam, rhoPimpleFoam) that add the energy equation; choose a compressible family when your case exceeds $\mathrm{Ma}\approx 0.3$. With an incompressible family above that Mach number the results are not wrong in a way you can see in the residuals: the equations omit physics that matters, such as shock waves and the density change across a boundary layer.

::: warning
Check the Mach number before you trust a result. At 80 m/s (179 mph) in air, $\mathrm{Ma}=0.23$ and the incompressible assumption holds. At 150 m/s (336 mph), $\mathrm{Ma}=0.44$ and it does not.
:::

## Boundary conditions

The Navier–Stokes equations describe how the flow behaves inside the domain. To select one solution from the infinite family the equations admit, you must say what happens at its edges. A **[boundary condition]{.idx}** is that statement. The mathematics offers two basic forms, and a mixture of the two:

- **[Dirichlet]{.idx}** (fixed value): the field takes a given value on the boundary. Example: velocity zero on a wall.
- **[Neumann]{.idx}** (fixed gradient): the normal derivative of the field takes a given value, usually zero. Example: velocity does not change in the direction normal to an outlet. OpenFOAM calls the zero-gradient case `zeroGradient`.
- **Mixed** conditions blend the two, for example according to whether flow is entering or leaving.

Physically the conditions fall into four groups.

**Inlet.** Fluid enters. You know, or can estimate, the velocity and the turbulence level. Velocity is fixed. Pressure is left free (zero gradient), because pressure at an inlet is part of the answer.

**Outlet.** Fluid leaves. You usually know the pressure, often the ambient pressure, which can be set to zero as a reference. Pressure is fixed. Velocity is left free: zero gradient, so the flow leaves without being forced.

**Wall.** A solid surface. For a viscous fluid the fluid sticks to the wall, so $\mathbf{u}=0$ relative to the wall. This is the **no-slip** condition. Pressure has zero normal gradient there, an approximation that follows from the momentum equation in the thin boundary layer.

**Far field.** A boundary far enough from the body that the flow there is the undisturbed freestream, but where the flow direction may not be known in advance, or which is neither clearly inlet nor clearly outlet. OpenFOAM's `freestreamVelocity` and `freestreamPressure` conditions behave like a fixed value where flow enters the domain and like a zero-gradient condition where it leaves, switching with the local flow direction.

Why does the pressure outlet need to fix pressure? In an incompressible flow only pressure differences appear in the momentum equation. If every boundary has a zero-gradient pressure, the solution is determined up to an arbitrary constant, and the linear system for pressure is singular. One boundary, or one reference cell, must pin the level. The case writer does it with the outlet, and also writes `pRefCell 0; pRefValue 0;` in `fvSolution` for the case in which no patch fixes pressure.

### What the application writes

Each patch gets a role: Inlet, Outlet, Wall or Freestream. Patches of constraint type (`empty`, `symmetry`, `symmetryPlane`, `wedge`, `cyclic`, `cyclicAMI`) need no role. They are geometric statements, not physical ones. An `empty` patch, for example, marks the direction in which a two-dimensional case has a single cell. The single outer patch that `blockMesh` creates, named `domain`, takes the Freestream role.

![The four patch roles and the boundary conditions the case writer sets on velocity, pressure and turbulence fields for each.[^pr]](img/figures/patch-roles.svg){#fig:patch-roles width=80%}

[^pr]: Source: boundary conditions written by the case-writer crate for the steady incompressible solver family. $p$ is kinematic pressure.

| Role | Velocity $\mathbf{U}$ | Pressure $p$ | Turbulence fields ($k$, $\varepsilon$ or $\omega$) | $\nu_t$ |
|---|---|---|---|---|
| Inlet | `fixedValue`, $(U_x, 0, 0)$ | `zeroGradient` | `fixedValue` from intensity and length scale | `calculated` |
| Outlet | `zeroGradient` | `fixedValue` 0 | `inletOutlet` | `calculated` |
| Wall | `noSlip` | `zeroGradient` | wall function | `nutkWallFunction` |
| Freestream | `freestreamVelocity` | `freestreamPressure` | `inletOutlet` | `calculated` |

Several details deserve comment.

- The inlet velocity points along $+x$. The wizard takes a speed, not a vector. If your flow must come from another direction, rotate the geometry, not the flow.
- `inletOutlet` on turbulence quantities at an outlet means: if flow leaves, behave as zero gradient; if backflow enters, impose the freestream value. This avoids feeding zero turbulence back into the domain through an outlet in a recirculating flow.
- Pressure here is kinematic ($\mathrm{m^2/s^2}$). An outlet value of 0 means "gauge pressure zero": results are pressures relative to ambient.
- The wall function names refer to Chapter 11. They exist so that the same wall treatment is used at either of two mesh resolutions.

::: tip
An airfoil in open air, a car in a virtual tunnel and a pipe with an inlet and outlet are all handled by the same four roles. Use Freestream for the outer box in external aerodynamics, where you do not want the box walls to behave like tunnel walls. Use Inlet and Outlet for internal flows and for external flows in a deliberately confined domain.
:::

## Dimensional analysis and similarity

Dimensional analysis answers the question "which combinations of parameters matter?" without solving anything. The [Buckingham]{.idx} $\Pi$ theorem states that a physical relation among $n$ dimensional variables with $k$ independent fundamental dimensions can be rewritten as a relation among $n-k$ dimensionless groups [@white2011].

Take a body in a steady incompressible flow. The drag force depends on speed $U$, a size $L$, fluid density $\rho$ and viscosity $\mu$. That is five variables ($F$, $U$, $L$, $\rho$, $\mu$) and three dimensions (mass, length, time), leaving two groups:

$$
C_D = \frac{F}{\tfrac12\rho U^2 L^2} = f(\mathrm{Re})
$$

Add roughness, Mach number, or the shape's angle of attack and more groups appear, but the principle is the same: a dimensionless drag coefficient depends on a small number of dimensionless parameters, not on speed, size and viscosity separately. Table @tbl:groups lists the groups you will meet.

| Group | Definition | Compares | Where it appears |
|---|---|---|---|
| Reynolds | $UL/\nu$ | inertia and viscous force | all cases |
| Mach | $U/c$ | speed and speed of sound | limits incompressible assumption |
| Pressure coefficient | $(p-p_\infty)/\tfrac12\rho U_\infty^2$ | local pressure and dynamic pressure | surface pressure plots |
| Force coefficients | $F/(q A_{ref})$ | force and dynamic pressure times area | Chapter 14 |
| Turbulence intensity | $u'/U$ | fluctuation and mean speed | inflow (Chapter 11) |
| $y^+$ | $y u_\tau/\nu$ | wall distance and viscous length | near-wall mesh (Chapter 11) |

: Dimensionless groups used in this guide. {#tbl:groups}

### Similarity

Two flows are **[dynamically similar]{.idx}** if their geometry is similar and their dimensionless groups match. Then their coefficients are equal, and one can stand in for the other. This is the principle behind wind tunnel and towing tank testing, and behind model-scale CFD validation.

::: example
**Scaling a model.** A wing of chord 0.2 m flies at 30 m/s in air, $\nu=1.5\times10^{-5}$ m^2^/s, so $\mathrm{Re}=4\times10^5$. A half-scale model has chord $L_m=0.1$ m. Find the model speed $U_m$ that keeps Re.

Set Re equal:
$$U_m L_m/\nu = 4\times10^{5}$$
Solve for $U_m$:
$$U_m = \frac{4\times10^{5}\,\nu}{L_m}$$
Substitute:
$$U_m = \frac{4\times10^{5}\times1.5\times10^{-5}}{0.1}$$
Evaluate:
$$U_m = 60\ \mathrm{m/s}\ (134\ \mathrm{mph})$$
Check the Mach number, $c=343$ m/s:
$$\mathrm{Ma} = 60/343 = 0.17$$

This is incompressible. A quarter-scale model needs 120 m/s, $\mathrm{Ma}=0.35$, which breaks the incompressible assumption. Wind tunnels are pressurised or cooled to raise Re without raising Ma.
:::

The same logic applies to your CFD cases. A simulation at a smaller scale and a different fluid is valid for the full-size problem if Re, and any other relevant group, match. In practice, compute at the real conditions: the mesh does not care about the size of the tunnel.

## Units in ORION

OpenFOAM works in SI units and has no unit conversion layer: whatever you write in the case files is interpreted as metres, kilograms and seconds. The application adds a unit choice on top, but a narrow one.

**Geometry** is where units enter. CAD files carry no unit information that can be trusted; a mesh of coordinates 0 to 1000 might be millimetres or metres. Each project therefore has a length unit, chosen when the project is created, with three options:

| Length unit | Metres per unit |
|---|---|
| mm | 0.001 |
| m | 1 |
| in | 0.0254 |

The application converts every dimension to metres when it writes the case, so a 1000 mm wing box reaches OpenFOAM as 1.0 m. The inch is defined as exactly 0.0254 m, so no rounding enters the conversion beyond ordinary floating-point precision.

**Everything else** is entered in SI units, whatever the project length unit: speed in m/s, turbulence intensity in percent, kinematic viscosity in m^2^/s, density in kg/m^3^, reference area in m^2^, reference length and moment centre in metres.

::: warning
The length unit applies to geometry and sizes in the Geometry and Mesh workspaces. It does not change the units of the Case Setup fields. A reference area of 200 cm^2^ must be entered as 0.02 m^2^, not 200, regardless of whether the project uses millimetres. The specification for the application anticipates a fuller SI/Imperial switch for physical quantities; it is not part of the current build.
:::

### Mixing units safely

Most unit errors in CFD arise at the edges of a workflow, not in the solver. Four habits catch most of them.

1. Check the size of what you imported. If a car appears 4 000 units long, you chose the wrong unit when you created the project.
2. Compute the Reynolds number by hand before you mesh. If the value is a factor of 1000 off from what you expect, a unit has slipped.
3. Read the reference area and length back after you type them, in SI.
4. Look at the force output. The post-processing force breakdown shows newtons and newton-metres when you have entered a density, and kinematic values (m^4^/s^2^, m^5^/s^2^) when not, for example when you open an older case written with per-unit-density forces. Numbers that are a factor of $\rho$ off are the usual symptom.

## Key points

- A continuum model describes the fluid by density, viscosity and fields of velocity and pressure. The application takes kinematic viscosity in m^2^/s.
- Conservation of mass and momentum gives the Navier–Stokes equations. For constant density they reduce to $\nabla\cdot\mathbf{u}=0$ and a momentum balance with kinematic pressure.
- The Stokes-flow limit ($\mathrm{Re}\ll1$) is linear and gives $C_D = 24/\mathrm{Re}$ for a sphere. The application does not solve it. It targets turbulent flows at high Reynolds number.
- Reynolds number $UL/\nu$ determines the regime. Steady RANS is a suitable model at high Re and for flows without strong unsteady shedding.
- Treat a gas as incompressible only below about $\mathrm{Ma}=0.3$.
- Inlet fixes velocity, outlet fixes pressure, wall enforces no-slip, and freestream switches by local flow direction. Pressure is kinematic.
- Dynamically similar flows have equal dimensionless groups. Matching Re is usually the one that matters.
- Project length units are mm, m or in, all converted to metres on writing. Other inputs are SI only.

## Check your understanding

1. A water flow ($\nu = 1.0\times10^{-6}$ m^2^/s) past a 0.05 m cylinder runs at 0.5 m/s. What is $\mathrm{Re}_d$, and is steady RANS appropriate?
2. Why does an incompressible case need either a fixed-pressure boundary or a reference pressure cell?
3. A case written by the application has `freestreamPressure` on its outer patch. What does the patch do where flow leaves the domain?
4. A colleague enters a reference area of 200 in a project whose length unit is mm. The body's frontal area is 200 cm^2^. What value should be entered, and in which unit?
5. At what speed in air at 20 °C does $\mathrm{Ma}=0.3$, taking the speed of sound as 343 m/s?

::: note
**Answers.**

1. $\mathrm{Re}_d = 0.5\times0.05/10^{-6} = 2.5\times10^{4}$. This is subcritical for a cylinder: laminar boundary layer, turbulent wake, unsteady shedding. A steady RANS answer represents a mean flow with a modelled wake and carries more uncertainty than a result at the same Re on a streamlined body.
2. Only pressure gradients appear in the incompressible momentum equation, so adding a constant to $p$ changes nothing. With no fixed-value boundary the pressure equation is singular. The outlet fixes the level, or `pRefCell`/`pRefValue` fix it in one cell.
3. It does not impose a single behaviour. `freestreamPressure` is a mixed condition that changes between fixed-value and zero-gradient behaviour with the local flow direction relative to the freestream value. The details of the blending are in the OpenFOAM documentation for your version.
4. 0.02, in m^2^: $200\ \mathrm{cm^2} = 200\times10^{-4}\ \mathrm{m^2}$. Case Setup fields are SI whatever the project length unit.
5. $0.3\times343 = 102.9$ m/s, about 370 km/h.
:::
