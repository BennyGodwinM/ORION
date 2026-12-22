---
title: "Turbulence and RANS"
---

# Turbulence and RANS {#ch:turbulence-and-rans}

## What you will learn

- Why turbulence cannot be solved directly for engineering problems and what Reynolds averaging trades away.
- What the [Reynolds stress]{.idx} is, and what the closure problem means.
- How [eddy viscosity]{.idx} turns the closure problem into transport equations, and how the k-epsilon and k-omega SST models differ.
- Where [Spalart–Allmaras]{.idx} fits, and why the application does not offer it.
- What the law of the wall says, what $y^+$ measures, and which $y^+$ ranges suit which mesh.
- How the application turns a [turbulence intensity]{.idx} and a length scale into the inlet values of $k$, $\varepsilon$ and $\omega$, with a worked example.
- How to estimate the first cell height for a target $y^+$.
- What [LES]{.idx} and DES are, and why they are not in the current application.

## Why turbulence needs a model

At high Reynolds number a flow does not stay smooth. Small disturbances grow, the flow breaks into eddies of many sizes, and velocity and pressure at a point fluctuate irregularly in time [@pope2000]. This is turbulence. It is three-dimensional and unsteady even when the average flow is two-dimensional and steady, and it mixes momentum far faster than molecular viscosity alone.

The Navier–Stokes equations of Chapter 10 describe turbulence correctly. Solving them without modelling is called **[direct numerical simulation]{.idx}** (DNS). The cost is the obstacle. The largest eddies are about the size of the body, $L$. The smallest are the Kolmogorov scale $\eta \sim L\,\mathrm{Re}^{-3/4}$. A mesh fine enough to resolve both needs of the order of $\mathrm{Re}^{9/4}$ cells in three dimensions, and the time step must resolve the fastest eddies, so the total work grows roughly as $\mathrm{Re}^{3}$. For a wing at $\mathrm{Re}=4\times10^5$ that is about $10^{17}$ cell-updates per unit of flow time. DNS is a research tool for $\mathrm{Re}$ in the thousands, such as the channel-flow database of Kim, Moin and Moser [@kim1987].

Engineering CFD therefore does not resolve turbulence. It models it. Reynolds-averaged Navier–Stokes (**RANS**) gives up the fluctuations altogether and solves for the mean flow. That is the approach in the application's current solver family.

## Reynolds averaging

Osborne Reynolds proposed splitting each flow variable into a mean and a fluctuation [@reynolds1895]:

$$
\mathbf{u}(\mathbf{x},t) = \overline{\mathbf{u}}(\mathbf{x}) + \mathbf{u}'(\mathbf{x},t),
\qquad
p = \overline{p} + p',
\qquad
\overline{\mathbf{u}'} = 0
$$

where the bar is a time average over an interval long compared with the turbulent fluctuations but short compared with any slow change of the mean (@fig:reynolds-decomposition). For a statistically steady flow the mean does not depend on time.

![A velocity signal at one point. The dashed line is the mean; the vertical arrow is the fluctuation about it at one instant. RANS solves for the dashed line.[^rd]](img/figures/reynolds-decomposition.svg){#fig:reynolds-decomposition width=80%}

[^rd]: Synthetic signal drawn for illustration. It is not measured or computed data.

Substitute the split into the incompressible Navier–Stokes equations and average. Continuity is linear and carries over unchanged: $\nabla\cdot\overline{\mathbf{u}}=0$. The momentum equation gains one new term, because the average of the nonlinear convection term does not equal the convection of the averages:

$$
\nabla\cdot(\overline{\mathbf{u}}\otimes\overline{\mathbf{u}})
= -\nabla\frac{\overline{p}}{\rho}
+ \nabla\cdot\left(\nu\,\left[\nabla\overline{\mathbf{u}}+(\nabla\overline{\mathbf{u}})^{T}\right]\right)
- \nabla\cdot\overline{\mathbf{u}'\otimes\mathbf{u}'}
$$

The final term is the divergence of the **Reynolds stress tensor**, $\overline{u_i' u_j'}$. Physically, fluctuating eddies carry momentum across the mean flow. Averaged, that transport acts like an additional stress. It is a symmetric tensor with six independent components, and the equations contain no information that fixes them. We have gained a steady, smooth problem and lost closure: four equations (continuity and three momentum components) now contain ten unknowns (the mean pressure, three mean velocities and six stresses). This is the **closure problem** [@wilcox2006]. Every RANS model is a recipe for expressing the Reynolds stress in terms of mean-flow quantities and a small number of extra transported variables.

## Eddy viscosity

The simplest recipe, due to Boussinesq in 1877, assumes that turbulent stresses behave like viscous stresses with an enhanced, flow-dependent viscosity:

$$
-\overline{u_i' u_j'} = \nu_t\left(\frac{\partial \overline{u}_i}{\partial x_j}+\frac{\partial \overline{u}_j}{\partial x_i}\right) - \frac{2}{3}k\,\delta_{ij},
\qquad
k = \tfrac12\overline{u_i' u_i'}
$$

$\nu_t$ is the **eddy viscosity** (or turbulent viscosity) in m^2^/s, and $k$ the **turbulent kinetic energy** per unit mass in m^2^/s^2^. The mean momentum equation then looks exactly like the laminar equation with $\nu$ replaced by an effective viscosity $\nu_\mathrm{eff} = \nu+\nu_t$. That is what the case's `fvSchemes` expresses with its `nuEff` term. Unlike $\nu$, the eddy viscosity is not a fluid property. It is large where turbulence is strong, such as in a wake, and goes to zero at a wall.

The eddy-viscosity assumption is convenient and has known failure modes. It makes the stress aligned with the strain rate, so it cannot represent the stress-induced secondary flows in square ducts, strongly curved or swirling flows, or flows with rapid changes in direction. Models that go beyond it (Reynolds stress models) solve transport equations for each stress and are not offered by the application.

What remains is to find $\nu_t$. Dimensionally it is a velocity times a length. Two-equation models transport two turbulence quantities and build both scales from them.

### The k-epsilon model

The **k-epsilon** model solves for $k$ and for $\varepsilon$, the rate at which turbulent kinetic energy is dissipated to heat, in m^2^/s^3^ [@launder1972; @launder1974]. The velocity scale is $\sqrt{k}$ and the length scale $k^{3/2}/\varepsilon$, so

$$
\nu_t = C_\mu \frac{k^{2}}{\varepsilon}
$$

The standard model equations, with $P_k = 2\nu_t\,\overline{S}_{ij}\overline{S}_{ij}$ the production of turbulence by mean shear and $\overline{S}_{ij}$ the mean strain-rate tensor, are

$$
\frac{Dk}{Dt} = \nabla\cdot\left[\left(\nu+\frac{\nu_t}{\sigma_k}\right)\nabla k\right] + P_k - \varepsilon
$$

$$
\frac{D\varepsilon}{Dt} = \nabla\cdot\left[\left(\nu+\frac{\nu_t}{\sigma_\varepsilon}\right)\nabla \varepsilon\right] + C_{1\varepsilon}\frac{\varepsilon}{k}P_k - C_{2\varepsilon}\frac{\varepsilon^{2}}{k}
$$

with the standard constants $C_\mu=0.09$, $C_{1\varepsilon}=1.44$, $C_{2\varepsilon}=1.92$, $\sigma_k=1.0$, $\sigma_\varepsilon=1.3$. Each equation has the same structure: the quantity is carried by the mean flow (left), diffused (first term on the right), produced and destroyed. These are the OpenFOAM defaults, and the application does not change them.

The model is robust, converges readily and is well documented. Its weaknesses: it overpredicts turbulence in stagnation regions, handles adverse pressure gradients and separation poorly, and as formulated is valid only away from walls, where the turbulence Reynolds number is high. It is therefore always paired with wall functions (below).

### The k-omega SST model

The **k-omega** family transports $k$ and the specific dissipation rate $\omega$, in 1/s, with $\nu_t\sim k/\omega$ and $\varepsilon = \beta^* k\omega$ where $\beta^*=0.09$. Wilcox's original k-omega is accurate through the boundary layer, including adverse pressure gradients, but sensitive to the freestream value of $\omega$. The k-epsilon model is the opposite: poor near walls, insensitive in the freestream.

Menter's **shear stress transport** (SST) model blends the two [@menter1994]. A blending function $F_1$ equals 1 near a wall, where the model is k-omega, and 0 away from it, where the equations are switched to a k-epsilon form written in terms of $\omega$. A cross-diffusion term appears in the $\omega$ equation in the outer region to make the switch consistent. The eddy viscosity is limited so that the shear stress in the boundary layer cannot exceed a fixed fraction of $k$:

$$
\nu_t = \frac{a_1 k}{\max\left(a_1\omega,\; F_2\,S\right)}, \qquad a_1 = 0.31
$$

where $S$ is the strain-rate magnitude and $F_2$ a second blending function that is nonzero only in the boundary layer. The limiter is why SST predicts the onset and extent of separation in adverse pressure gradients better than a pure two-equation model. It is the standard choice for aerodynamic external flows.

### Spalart–Allmaras

The **Spalart–Allmaras** model solves one transport equation, for a viscosity-like variable $\tilde\nu$, with no length-scale equation [@spalart1992]. It was designed for aerospace flows with mild separation, and is cheap and robust. It appears in the requirements specification for this application as a planned option. **The application currently offers k-epsilon (the default) and k-omega SST only.** The case wizard does not write the extra files that Spalart–Allmaras needs, so choosing a model other than those two is not possible.

### Choosing between the two

| | k-epsilon | k-omega SST |
|---|---|---|
| Transported variables | $k$, $\varepsilon$ | $k$, $\omega$ |
| Strengths | Robust, fast, good for free shear flows and flows away from walls | Boundary layers, adverse pressure gradients, separation onset |
| Weaknesses | Poor in strong adverse pressure gradients, stagnation overprediction of $k$ | More sensitive to inlet values of turbulence, slower to converge, needs a better mesh |
| Typical use | Internal flow, bluff-body wakes, early exploration | Aerodynamic surfaces, airfoils, diffusers, any case where separation matters |
| In the application | Default | Alternative |

: Model choice. {#tbl:models}

No turbulence model is right everywhere. [@pope2000] puts it directly: the closure assumptions are calibrated on simple flows and extended by judgement. Where the physics is outside that calibration (strongly separated flow, strong curvature, transition, rotation), the model uncertainty is large, and Chapter 15 explains why mesh refinement does not remove it.

## Near-wall turbulence and $y^+$

Walls are where the largest gradients are, and where turbulence models are most strained. Moving from a wall into the flow, a turbulent boundary layer has three regions, set by the **[friction velocity]{.idx}**

$$
u_\tau = \sqrt{\frac{\tau_w}{\rho}}
$$

where $\tau_w$ is the wall shear stress. Distance and velocity are made dimensionless with viscous scales:

$$
y^{+} = \frac{y\,u_\tau}{\nu}, \qquad u^{+}=\frac{\overline{u}}{u_\tau}
$$

$y^+$ is a local Reynolds number based on wall distance and friction velocity. Equal $y^+$ means equal position in the boundary layer, whatever the speed.

| Region | $y^+$ | Behaviour |
|---|---|---|
| Viscous sublayer | below about 5 | Viscous stress dominates. $u^+ = y^+$. |
| Buffer layer | about 5 to 30 | Viscous and turbulent stresses comparable. No simple formula. |
| Log-law region | about 30 to 300 | Turbulent stress dominates. $u^+ = \frac1\kappa\ln y^+ + B$, $\kappa\approx0.41$, $B\approx5.2$. |
| Outer layer | above about 300 | Wake of the boundary layer. Depends on pressure gradient. |

: Zones of a turbulent boundary layer. {#tbl:yplus-zones}

![Spalding's single formula for $u^+$ against $y^+$, with the sublayer and log-law asymptotes and the two meshing strategies below the axis.[^by]](img/figures/boundary-layer-yplus.svg){#fig:boundary-layer-yplus width=80%}

[^by]: Spalding's law [@spalding1961] with $\kappa=0.41$, $B=5.2$, evaluated numerically. Region limits are conventional round numbers, not sharp boundaries [@pope2000].

@fig:boundary-layer-yplus draws the profile. The solid line is Spalding's single formula that joins the sublayer and log law through the buffer region [@spalding1961], with $\kappa=0.41$ and $B=5.2$. Distances are only meaningful as multiples of the viscous length $\nu/u_\tau$, which is tiny: for air at 50 m/s (164 ft/s) over a 1 m plate, $\nu/u_\tau\approx 7.7\times10^{-6}$ m, about eight micrometres.

### Two strategies

The mesh next to the wall can follow one of two strategies.

**Wall-resolved.** Put the first cell centre at $y^+\approx1$ and enough layers (about 10 to 20) that the whole boundary layer, including the sublayer and the [buffer layer]{.idx}, is resolved. The turbulence model integrates through the wall region. This is the approach for accurate drag, separation and heat transfer, and is far more expensive: cells at $y^+=1$ are very thin, and the aspect ratio of adjacent cells is high.

**Wall-function.** Put the first cell centre in the log layer, $y^+$ between 30 and 100 or so, and bridge the near-wall region with an algebraic formula. The solver takes the wall shear stress from the log law instead of resolving the sublayer. This is cheap and works well for attached flows. It is unreliable for separation, strong pressure gradients, and for any quantity that depends on the detail of the inner layer.

| Strategy | $y^+$ of first cell centre | Layers | What to avoid |
|---|---|---|---|
| Wall-resolved (SST, low-Re) | about 1; up to 5 is often tolerated | 10 to 20 | $y^+$ between 5 and 30 |
| Wall-function (k-epsilon) | 30 to 100; up to 300 acceptable | 3 to 5 | $y^+$ below 30 and above 300 |
| Either, as a compromise | not recommended | | The buffer layer, 5 to 30 |

: Recommended first-cell $y^+$. The buffer layer is the weak zone for both strategies. {#tbl:yplus-ranges}

### What the application writes

The case writer sets wall functions for both turbulence models. On a wall patch it writes `nutkWallFunction` for $\nu_t$, `kqRWallFunction` for $k$, and `epsilonWallFunction` or `omegaWallFunction` for $\varepsilon$ or $\omega$. OpenFOAM's `nutkWallFunction` computes the wall eddy viscosity from $k$ near the wall. Where the dimensionless distance $y^*$ falls below the laminar-turbulent intersection of the log law (about 11), it sets the wall $\nu_t$ to zero, so the viscous stress alone acts. Above it, it uses the log law. The same case files therefore work at either strategy. A mesh with $y^+\approx 1$ gives a wall-resolved answer; a mesh with $y^+$ between 30 and 100 gives a conventional wall-function answer. A mesh with $y^+$ near 10 to 20 falls in the buffer layer, where neither treatment is reliable.

::: note
This describes the OpenFOAM wall functions, not the application's own code. The application only writes the boundary-condition names; the solver does the rest. If you use the SST model with the first cell at $y^+\approx1$, the [wall function]{.idx} reduces to the viscous-sublayer branch and the near-wall flow is resolved.
:::

### Estimating the first cell height

Before meshing you can estimate the first-layer thickness from a flat-plate skin-friction correlation. The Mesh Workspace has a calculator that does this from four inputs: speed, a reference length, density and kinematic viscosity, plus a target $y^+$. It evaluates

$$
\mathrm{Re}_L=\frac{UL}{\nu},\qquad
C_f = 0.026\,\mathrm{Re}_L^{-1/7},\qquad
\tau_w = C_f\,\tfrac12\rho U^{2},\qquad
u_\tau=\sqrt{\tau_w/\rho},\qquad
y_1 = \frac{y^{+}\,\nu}{u_\tau}
$$

where $y_1$ is the distance from the wall to the first cell centre that gives the target $y^+$. The skin-friction law is a standard turbulent flat-plate correlation [@schlichting2017]. The calculator starts blank, with no assumed speed, length or target. Its source states that the correlation has not been checked against a real boundary-layer solve. Treat the result as an estimate, and check the achieved $y^+$ after the run.

::: example
**Worked example.** Air, $U=50$ m/s (164 ft/s), $L=1$ m (3.28 ft), $\rho=1.225$ kg/m^3^, $\nu=1.5\times10^{-5}$ m^2^/s. Target $y^+=1$.

Reynolds number:
$$\mathrm{Re}_L = \frac{50\times1}{1.5\times10^{-5}} = 3.333\times10^{6}$$
Skin-friction coefficient:
$$C_f = 0.026\times(3.333\times10^{6})^{-1/7} = 0.0030418$$
Wall shear stress:
$$\tau_w = 0.0030418\times\tfrac12\times1.225\times50^2 = 4.6578\ \mathrm{Pa}$$
Friction velocity:
$$u_\tau=\sqrt{4.6578/1.225} = 1.9499\ \mathrm{m/s}$$
First wall distance:
$$y_1 = \frac{1\times1.5\times10^{-5}}{1.9499} = 7.693\times10^{-6}\ \mathrm{m}$$

| Target $y^+$ | First wall distance $y_1$ |
|---|---|
| 1 | $7.69\times10^{-6}$ m (7.7 micrometres; $3.0\times10^{-4}$ in) |
| 30 | $2.31\times10^{-4}$ m (0.23 mm; 0.009 in) |
| 100 | $7.69\times10^{-4}$ m (0.77 mm; 0.030 in) |

At $U=10$ m/s and $L=0.5$ m, the same steps give $u_\tau=0.4597$ m/s and $y_1=3.26\times10^{-5}$ m for $y^+=1$, and $9.79\times10^{-4}$ m for $y^+=30$.
:::

Source: meshing crate, first-layer calculator. Assumes a flat-plate turbulent boundary layer with $C_f=0.026\,\mathrm{Re}_L^{-1/7}$ [@schlichting2017].

Chapter 12 shows how to turn a first-cell target into the layer settings the mesher takes. The user does not type a first-layer thickness. You choose the number of layers, the expansion ratio and the final-layer thickness as a fraction of the neighbouring cell, and the first layer follows from them.

### $y^+$ in post-processing

When you view $y^+$ after a run, the application computes it from the velocity field, not from the solver's wall function. It takes the tangential velocity in the first cell, assumes a linear profile between the wall and the cell centre to get the wall shear stress $\tau_w = \nu\,|U_t|/d$ (kinematic, with $d$ the distance from the owner cell centre to the wall), and then $u_\tau=\sqrt{\tau_w}$ and $y^+ = d\,u_\tau/\nu$. If the first cell is in the [viscous sublayer]{.idx} the assumption is accurate. If the first cell is in the log layer it underestimates the shear and so the $y^+$. The solver's own value, written by the wall function, can differ. When a result matters, use both as a cross-check, and treat a number close to the limits of Table @tbl:yplus-ranges as a warning.

## Inlet turbulence

Both transported variables must be given a value at an inlet, and an initial value in the interior. The usual way is to estimate two physical quantities and derive the rest.

**[Turbulence intensity]{.idx}** $I$ is the ratio of the root-mean-square velocity fluctuation to the mean speed:

$$
I = \frac{u'}{U}, \qquad u' = \sqrt{\tfrac23 k}
$$

assuming isotropic turbulence, so $k = \tfrac32 (UI)^2$. In the wizard $I$ is entered as a percentage. There is no default, because the right value depends on the facility or environment.

| Situation | Typical $I$ |
|---|---|
| Good wind tunnel or flight in free air | 0.05 % to 1 % |
| Free air near the ground, low atmospheric turbulence | 1 % to 5 % |
| Fully developed pipe or duct flow, behind a grid or a moving vehicle | 5 % to 10 % |
| High-turbulence internal flows, combustors | 10 % to 20 % or more |

: Typical turbulence intensities. {#tbl:intensity}

**Turbulence length scale** $L_t$ is the size of the energy-containing eddies. The application uses a default of $0.07\times$ the chord, where the chord is the extent of the geometry along $x$ in metres. The 0.07 factor comes from fully developed pipe flow, where the length scale is about 7 % of the hydraulic diameter [@versteeg2007]. Its use as a default for external flow is a convention, not a derivation, so check it. The input can be changed.

From $I$ and $L_t$, the application writes the following inlet values, with $C_\mu=0.09$:

$$
k = \tfrac32 (U I)^{2},\qquad
\varepsilon = \frac{C_\mu^{3/4}\,k^{3/2}}{L_t},\qquad
\omega = \frac{\sqrt{k}}{C_\mu^{1/4}\,L_t}
$$

The formula for $\varepsilon$ follows from the k-epsilon relations above: $L_t=C_\mu^{3/4}k^{3/2}/\varepsilon$. The formula for $\omega$ follows from $\omega=\varepsilon/(C_\mu k)$. $k$ and $\varepsilon$ are written for k-epsilon, $k$ and $\omega$ for SST. The same $k$ is used in both.

::: example
**Worked example.** $U=10$ m/s (32.8 ft/s), $I=5\ \%$, $L_t=0.07$ m (2.76 in), the default for a 1 m chord.

Turbulent kinetic energy:
$$k = 1.5\times(10\times0.05)^2 = 0.375\ \mathrm{m^2/s^2}$$
Dissipation rate:
$$\varepsilon = \frac{0.09^{0.75}\times0.375^{1.5}}{0.07} = \frac{0.16432\times0.22964}{0.07} = 0.5391\ \mathrm{m^2/s^3}$$
Specific dissipation rate:
$$\omega = \frac{\sqrt{0.375}}{0.09^{0.25}\times0.07} = \frac{0.61237}{0.54772\times0.07} = 15.97\ \mathrm{1/s}$$

Same case at other intensities, $L_t=0.07$ m:

| $I$ | $k$ (m^2^/s^2^) | $\varepsilon$ (m^2^/s^3^) | $\omega$ (1/s) | $\nu_t/\nu$ |
|---|---|---|---|---|
| 0.5 % | 0.00375 | 0.000539 | 1.597 | 157 |
| 1 % | 0.015 | 0.00431 | 3.194 | 313 |
| 5 % | 0.375 | 0.5391 | 15.97 | 1565 |
| 10 % | 1.5 | 4.312 | 31.94 | 3131 |
:::

Source: case-writer crate, inflow turbulence. Assumes isotropic turbulence and $C_\mu=0.09$ [@versteeg2007].

The last column of the table is the **eddy viscosity ratio** $\nu_t/\nu = C_\mu k^2/(\varepsilon\nu)$ at the inlet. Check it every time. These ratios are in the hundreds to thousands, because a 7 cm eddy at 10 m/s is large next to a viscosity of $1.5\times10^{-5}$ m^2^/s. In external aerodynamics the real freestream ratio is usually between 1 and 10. A large ratio at the inlet can artificially thicken a boundary layer and delay separation, so for an airfoil in quiet air, reduce the length scale (say to a few millimetres) or the intensity, and see how much your result moves. That sensitivity is itself a result worth recording.

## Where steady RANS is the wrong tool

The averaged equations describe the mean flow. They give no direct information about the fluctuations, and the steady formulation assumes that the mean does not change.

- **Bluff bodies and unsteady wakes.** Cylinders, buildings and the rear of a car shed vortices. Steady RANS usually converges to a symmetrical, over-stable wake and predicts the drag with large error.
- **Massive separation.** Models calibrated on attached flows lose accuracy.
- **Noise and loads that depend on the fluctuations** cannot be obtained from a mean-flow solution.
- **Transition.** Both offered models assume the boundary layer is turbulent from the leading edge. If a significant part of your surface is laminar, drag will be overpredicted.

Always read the residual history alongside these points. A solution that never settles, with residuals oscillating, is often unsteady physics rather than a defective mesh.

## Beyond RANS: LES and DES (preview)

Large-eddy simulation (**LES**) resolves the large, energy-carrying eddies directly and models only those smaller than the mesh. Filtering the equations at the mesh scale leaves a subgrid stress that is modelled, the simplest being the eddy viscosity of Smagorinsky [@smagorinsky1963], $\nu_{sgs} = (C_s\Delta)^2|\overline{S}|$ with $\Delta$ the filter width (the cell size). LES is unsteady and three-dimensional, and a wall-resolved LES needs a mesh that grows as roughly $\mathrm{Re}^{1.8}$ [@pope2000], which is an order of magnitude more than RANS.

**Detached-eddy simulation** (DES) [@spalart2009] is a hybrid: RANS in the attached boundary layer, where it is efficient, and LES-like behaviour in massively separated regions, where it is needed. The same mesh must serve both roles, which makes DES sensitive to how the mesh is built.

Neither LES nor DES is part of the application's current solver family. If your flow is dominated by large unsteady structures, the results of a steady RANS run are an estimate of the mean, and a transient or scale-resolving method is a separate project.

## Key points

- RANS replaces the instantaneous flow by a mean flow and a model for the Reynolds stress. The closure problem is that this stress is not determined by the averaged equations.
- Eddy-viscosity models express the stress as $\nu_t$ times the mean strain. $\nu_t$ is not a property of the fluid.
- The application offers k-epsilon (default; robust, wall-function based) and k-omega SST (better for boundary layers and separation). Spalart–Allmaras is not offered.
- $y^+ = y\,u_\tau/\nu$. Aim for about 1 (wall-resolved) or 30 to 100 (wall functions). The buffer layer, 5 to 30, is the weak zone.
- The application derives inlet $k$, $\varepsilon$ and $\omega$ from speed, intensity and length scale: $k=\tfrac32(UI)^2$, $\varepsilon=C_\mu^{3/4}k^{3/2}/L_t$, $\omega=\sqrt k/(C_\mu^{1/4}L_t)$, $C_\mu=0.09$.
- Always check the eddy viscosity ratio at the inlet.
- The first cell height calculator is an estimate from a flat-plate correlation. Verify $y^+$ after the run, knowing that the post-processing $y^+$ and the solver's are computed differently.
- Steady RANS suits attached and mildly separated flows. Bluff-body wakes, massive separation and transition are outside its reliable range.

## Check your understanding

1. What is the closure problem, and what does the Boussinesq assumption do about it?
2. For air at 20 °C ($\nu=1.5\times10^{-5}$ m^2^/s), $U=20$ m/s and $I=2\ \%$, what is $k$?
3. You want $y^+=1$ in a case where $u_\tau=1.4$ m/s. How far from the wall must the first cell centre be?
4. A colleague meshes with the first cell centre at $y^+ = 15$ and says it is a good compromise between the two strategies. What is the problem?
5. Why is it risky to leave the default turbulence length scale for a small body at low turbulence intensity?

::: note
**Answers.**

1. Averaging the nonlinear convection term produces the Reynolds stress, whose six components are new unknowns; there are more unknowns than equations. The Boussinesq assumption writes the stress as an eddy viscosity times the mean strain rate, so only $\nu_t$ (and $k$) must be found, which two-equation models do with transport equations.
2. $k = 1.5\times(20\times0.02)^2 = 1.5\times0.16 = 0.24$ m^2^/s^2^.
3. $y_1 = y^+\nu/u_\tau = 1\times1.5\times10^{-5}/1.4 = 1.07\times10^{-5}$ m, about 11 micrometres.
4. $y^+=15$ is in the buffer layer, which neither the sublayer assumption nor the log law describes. The wall function sees a first cell at the transition and is least accurate there. Refine to about 1 or coarsen to above 30.
5. The default is 7 % of the chord, which gives a large eddy viscosity ratio at the inlet for a small body. The freestream turbulence is then much stronger than the value of $I$ suggests, and a boundary layer may thicken or separation may be suppressed. Compute $\nu_t/\nu$ and test the sensitivity.
:::
