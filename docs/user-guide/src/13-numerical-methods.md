---
title: "Numerical Methods"
---

# Numerical Methods {#ch:numerical-methods}

## What you will learn

- How the [finite-volume method]{.idx} turns a conservation law into algebraic equations on a mesh.
- What the discretisation schemes in `fvSchemes` do, and what the application's first-order default costs.
- How the [SIMPLE]{.idx} algorithm solves a steady incompressible flow, and how PISO and PIMPLE differ.
- What [under-relaxation]{.idx} is, and why the application's relaxation factors for $p$ and $\mathbf{U}$ sum to 1.
- What the linear solvers and their tolerances control.
- What a [residual]{.idx} is, which residual the application plots, and the two separate convergence tests that stop a run.
- How a run is stopped on a monitored quantity, and what happens to the case files afterwards.
- How parallel decomposition works.

## The finite-volume method

The finite-volume method (FVM) starts from the integral form of a conservation law, the same form as in Chapter 10, not from the differential form [@versteeg2007; @moukalled2016]. It divides the domain into cells (@fig:fv-cell) and requires conservation over each one.

![Two cells P and N sharing a face f. The face area vector $\mathbf{S}_f$ points out of P. $\mathbf{d}$ joins the centres.[^fc]](img/figures/fv-cell.svg){#fig:fv-cell width=80%}

[^fc]: Symbols: $P$, $N$ cell centres; $f$ face; $\mathbf{S}_f$ face area vector; $\mathbf{d}$ centre-to-centre vector.

For a transported scalar $\phi$ with velocity $\mathbf{u}$ and diffusivity $\Gamma$, in steady state:

$$
\int_V \nabla\cdot(\mathbf{u}\,\phi)\,dV
= \int_V \nabla\cdot(\Gamma\nabla\phi)\,dV + \int_V S_\phi\,dV
$$

The divergence theorem turns each volume integral of a divergence into a sum over the cell's faces. Write $\mathbf{S}_f$ for the outward area vector of face $f$, $\phi_f$ for the value of $\phi$ on it, and $F_f=\mathbf{u}_f\cdot\mathbf{S}_f$ for the volumetric flux through it:

$$
\sum_{f} F_f\,\phi_f
= \sum_{f} \Gamma_f\,(\nabla\phi)_f\cdot\mathbf{S}_f + S_\phi V_P
$$

Here $V_P$ is the cell volume and $S_\phi$ is the source per unit volume. This is exact if the face values are exact. The method works by approximating $\phi_f$ and $(\nabla\phi)_f$ from the values stored at the cell centres. Three properties follow.

1. **Conservation.** The flux leaving one cell through a face enters its neighbour. The sum over all cells cancels all internal fluxes, so the global balance is satisfied to machine precision on any mesh, however poor.
2. **Locality.** Each equation couples a cell with its face neighbours only. The resulting matrix is sparse.
3. **Mesh generality.** The formulation does not depend on the cell shape, only on faces and their areas, which is why it applies to the polyhedral meshes of Chapter 12 [@weller1998].

The cost is accuracy: the quality of the face approximations depends on the mesh shape, which is why non-orthogonality and skewness matter [@jasak1996].

Assembling the equations for every cell gives a linear system $A\boldsymbol{\phi}=\mathbf{b}$, with one row per cell. For the momentum equation each velocity component has its own system, and the unknowns are $\mathbf{u}$ at every cell centre.

## Discretisation schemes

OpenFOAM keeps the choice of each approximation in `system/fvSchemes`. The application writes this file, and you can edit three scheme strings: the gradient, the divergence (convection) and the Laplacian (diffusion) scheme.

| Entry | Term | Application default |
|---|---|---|
| `ddtSchemes` | $\partial/\partial t$ | `steadyState` |
| `gradSchemes` | $\nabla\phi$ | `Gauss linear` |
| `divSchemes`: `div(phi,U)`, `div(phi,k)`, `div(phi,epsilon)` or `div(phi,omega)` | $\nabla\cdot(\mathbf{u}\phi)$ | `bounded Gauss upwind` |
| `divSchemes`: `div((nuEff*dev2(T(grad(U)))))` | stress transpose term | `Gauss linear` |
| `laplacianSchemes` | $\nabla\cdot(\Gamma\nabla\phi)$ | `Gauss linear corrected` |
| `interpolationSchemes` | cell to face | `linear` |
| `snGradSchemes` | normal gradient on face | `corrected` |
| `wallDist` | distance to wall | `meshWave` |

: Schemes written by the case writer. {#tbl:schemes}

The key decision is how to find the convected face value $\phi_f$.

**Upwind.** Take the value from the cell the flow comes from: $\phi_f=\phi_P$ if $F_f>0$, otherwise $\phi_N$. It is first-order accurate, bounded (no overshoot) and very stable. It adds **[numerical diffusion]{.idx}**.

**Linear (central).** Take the average of the two cell values, weighted by distance. It is second-order accurate and unbounded. It can produce oscillations when convection dominates.

**Limited and TVD schemes** (for example `limitedLinear`) blend the two, using linear where the field is smooth and [upwind]{.idx} where it changes sharply.

The prefix `bounded` removes a spurious source term, $\phi\,\nabla\cdot\mathbf{u}$, that appears in a steady equation if continuity is not yet satisfied. It helps convergence in the early iterations.

### What first-order costs

Upwinding is equivalent to the central scheme plus an extra diffusion term. For flow aligned with the mesh, the added diffusivity is approximately

$$
\Gamma_\mathrm{num} = \tfrac12\,U\,\Delta x
$$

::: example
**Size of the numerical diffusion.** $U=10$ m/s (32.8 ft/s), cell size $\Delta x = 7.8125$ mm (0.308 in), the surface cell of Chapter 12.

Substitute:
$$\Gamma_\mathrm{num} = \tfrac12\times10\times0.0078125$$
Evaluate:
$$\Gamma_\mathrm{num} = 0.0391\ \mathrm{m^2/s}$$
Ratio to the laminar viscosity of air, $\nu=1.5\times10^{-5}$ m^2^/s:
$$\Gamma_\mathrm{num}/\nu = 0.0391/1.5\times10^{-5} = 2.6\times10^{3}$$
:::

Source: the truncation-error analysis of the upwind scheme [@ferziger2002]. Assumes a uniform mesh and flow aligned with a grid line. At an angle to the mesh the effect differs.

Numerical diffusion of this size is comparable to a turbulent eddy viscosity ($\nu_t/\nu$ of order $10^3$, Chapter 11). It is not negligible. The effect is to smear shear layers and wakes, thicken boundary layers and underpredict separation. The application's default is first order because it converges reliably. It is the right choice for a first run. For a result you intend to report, switch the divergence schemes to a second-order option and compare. That is also what the mesh study of Chapter 15 measures. With first-order convection the **observed order** is expected to be close to 1, not 2, and the study reports it.

::: warning
Changing a scheme string changes the numerical method, and your results with it. The application records the edit in the change history, as for any Case Setup field. When you compare two runs, check that their schemes are the same.
:::

## Pressure–velocity coupling

For an incompressible flow there is no equation for pressure. Pressure appears in the momentum equations, and the constraint $\nabla\cdot\mathbf{u}=0$ has no pressure in it. The standard remedy is to derive a pressure equation from continuity.

Write the discretised momentum equation for cell $P$ as

$$
a_P\,\mathbf{u}_P = \mathbf{H}(\mathbf{u}) - \nabla p
$$

where $a_P$ is the diagonal coefficient and $\mathbf{H}(\mathbf{u})$ collects the neighbour contributions and sources. Solve for the velocity:

$$
\mathbf{u}_P = \frac{\mathbf{H}(\mathbf{u})}{a_P} - \frac{1}{a_P}\nabla p
$$

Interpolate to the faces and impose zero divergence. The result is a Poisson equation for pressure:

$$
\nabla\cdot\!\left(\frac{1}{a_P}\nabla p\right) = \nabla\cdot\!\left(\frac{\mathbf{H}(\mathbf{u})}{a_P}\right)
$$

The face flux is formed from $\mathbf{H}/a_P$ and the pressure gradient at the face, not by plain interpolation of the cell velocity. Plain interpolation lets a checkerboard pressure pattern survive; the face-based form of Rhie and Chow suppresses it [@rhiechow1983].

### SIMPLE

The Semi-Implicit Method for Pressure-Linked Equations of Patankar and Spalding [@patankar1972] solves the steady problem by iteration. OpenFOAM's `simpleFoam` follows it (@fig:simple-loop).

![The SIMPLE loop. Each pass is one iteration.[^sl]](img/figures/simple-loop.svg){#fig:simple-loop width=80%}

[^sl]: Flow of OpenFOAM `simpleFoam` as described in the literature [@patankar1972; @versteeg2007]. The application runs the solver unchanged.

In every iteration:

1. **Momentum predictor.** Solve the momentum equation with the current pressure. The velocity that results does not satisfy continuity.
2. **Pressure equation.** Build and solve the Poisson equation above, using the predicted velocity.
3. **Correction.** Compute the face fluxes from the new pressure. These now satisfy continuity. Correct the cell velocity with the new pressure gradient.
4. **Turbulence.** Solve the transport equations for $k$ and $\varepsilon$ or $\omega$, then update $\nu_t$.
5. **Test.** If the residuals are below the targets, write the results and stop. Otherwise repeat.

SIMPLE converges only if the changes made in each pass are limited, because the pressure correction derived from an inaccurate velocity is itself inaccurate. That is the purpose of under-relaxation.

### SIMPLEC, PISO and PIMPLE

- **[SIMPLEC]{.idx}** modifies the correction with a consistent approximation, which permits larger relaxation factors [@vandoormaal1984].
- **PISO** (Pressure-Implicit with Splitting of Operators) [@issa1986] is a transient algorithm. Each time step has one momentum predictor and two or more pressure corrections, with no iteration at the outer level. It needs small time steps (Courant number below 1).
- **PIMPLE** merges the two: outer SIMPLE-like iterations inside each time step. It tolerates larger time steps.

The application's solver is steady, so SIMPLE applies. The case writer writes both a `SIMPLE` and a `PIMPLE` block into `fvSolution`, with `nNonOrthogonalCorrectors 0`, `pRefCell 0` and `pRefValue 0` and the same residual targets in each, so that the file is valid for the two OpenFOAM versions the application supports. Only one block is used by a given solver.

::: note
`nNonOrthogonalCorrectors 0` means no extra pressure-equation pass to correct for non-orthogonality. For meshes with non-orthogonality above about 40°, one corrector is the usual advice [@jasak1996]. This is not a field in the application's Case Setup in its current version; if you need it, the file can be edited by hand.
:::

## Under-relaxation

Under-relaxation damps the change of a quantity between iterations. For a field,

$$
\phi^{\,n+1} = \phi^{\,n} + \alpha\,\left(\phi^{*} - \phi^{\,n}\right)
$$

where $\phi^{*}$ is the newly computed value and $0<\alpha\le1$. With $\alpha=1$ the new value replaces the old. With $\alpha=0.3$ only 30 % of the change is taken. For an equation, the damping is built into the matrix by increasing the diagonal, which also makes the system better conditioned.

The application writes:

| Quantity | Type | Factor $\alpha$ |
|---|---|---|
| $p$ | field | 0.3 |
| $\mathbf{U}$ | equation | 0.7 |
| $k$, $\varepsilon$ or $\omega$ | equation | 0.7 |

: Relaxation factors. {#tbl:relax}

For SIMPLE the pair $\alpha_{\mathbf{U}}+\alpha_p\approx1$ is the classical consistent choice [@patankar1980]. The application's 0.7 and 0.3 satisfy it. Lower values are more stable and slower. If a run diverges, the first step is to reduce both, to 0.5 and 0.2 for example. This is a numerical change that does not alter the converged answer, only the path to it, so it is not a modelling decision. If a run is stable but slow, higher values (0.8 and 0.2) may speed it up.

## Linear solvers

Each equation produces a large sparse system $A\mathbf{x}=\mathbf{b}$ that must be solved at every iteration. The application chooses:

| Field | Solver | Smoother | Absolute tolerance | Relative tolerance |
|---|---|---|---|---|
| $p$ | `GAMG` | `GaussSeidel` | $10^{-6}$ | 0.1 |
| $\mathbf{U}$, $k$, $\varepsilon$ or $\omega$ | `smoothSolver` | `symGaussSeidel` | $10^{-8}$ | 0.1 |

: Linear solver settings. {#tbl:linear}

**[GAMG]{.idx}** is a geometric-algebraic multigrid solver. It solves on a hierarchy of coarser meshes to remove long-wavelength errors, which simple smoothing removes very slowly. It is the usual choice for the pressure Poisson equation, which is the most expensive part of an iteration. **smoothSolver** applies a smoother until a tolerance is met, which is enough for the momentum and turbulence systems, which are diagonally dominant.

Two tolerances stop the linear solver. The solve stops when the residual falls below the **absolute tolerance**, or when it has fallen to a fraction of its initial value given by the **relative tolerance**, whichever comes first. A relative tolerance of 0.1 means each linear solve reduces the error by a factor of 10 only. That is deliberate. In a SIMPLE iteration the equation will change again in the next pass, so solving it accurately wastes effort. In a transient or a final polish a tighter value is used.

## Residuals

A **residual** measures how far the current fields are from satisfying the discretised equation. For the system $A\mathbf{x}=\mathbf{b}$ it is $\mathbf{r}=\mathbf{b}-A\mathbf{x}$. OpenFOAM reports a normalised version of the sum of absolute values, so that residuals of different equations are comparable. A residual of zero means the current fields satisfy that equation exactly.

Each time OpenFOAM solves an equation it prints two numbers:

```
Solving for Ux, Initial residual = 0.0123, Final residual = 0.00098, No Iterations 2
```

The **[initial residual]{.idx}** is the residual before the linear solver starts, using the fields from the end of the previous iteration. It measures how much the non-linear problem still has to change: it is what falls to zero as the iteration converges. The **final residual** is the residual after the linear solve. It measures only how accurately that one linear system was solved. With a relative tolerance of 0.1, the final residual is about a tenth of the initial residual and is not an independent measure of convergence.

### What the application plots

::: warning
The application parses the lines `Time = N` (or `Time = Ns` for OpenFOAM 11) and `Solving for <field>, Initial residual = X, Final residual = Y`, and records and plots the **final** residual. The curve you see in Run & Monitor is the final residual. For a run that is well behaved the two curves have the same shape, but the plotted values are lower than the initial residuals by roughly the relative tolerance. When you compare the plot with the `residualControl` targets, remember that OpenFOAM tests those against the initial residuals.
:::

![Residual history for a steady run. Illustrative data.[^rh]](img/figures/residual-history.svg){#fig:residual-history width=80%}

[^rh]: The figure uses synthetic data. It is not a recorded run. The dashed lines mark the application's own convergence thresholds.


### Two convergence tests

There are two separate tests, and they do not use the same numbers.

**OpenFOAM's own test.** `fvSolution` contains `residualControl`:

| Field | Target on the initial residual |
|---|---|
| $p$ | $10^{-4}$ |
| $\mathbf{U}$ | $10^{-5}$ |
| $k$, $\varepsilon$, $\omega$ | $10^{-5}$ |

: `residualControl` written by the case writer. {#tbl:residualcontrol}

When every listed field falls below its target in the same iteration, the solver ends the run and writes results. If the targets are not reached, the run continues until `endTime`. The case writer sets `endTime` to 1000, which is the iteration cap for a steady run.

**The application's test.** Independently, the application looks at the final residuals it has parsed. It calls the run **Converged** when all velocity components present (`Ux`, `Uy`, `Uz`) have a final residual below $10^{-4}$ and the pressure has a final residual below $10^{-3}$. A two-dimensional case has no `Uz` entry, which is accepted. A run that ends without meeting this test is shown as **Finished**, not Converged, and the credibility record (Chapter 15) reports iterative convergence as not done.

These are two different criteria on two different quantities, so a run can stop on OpenFOAM's test but still be shown as Finished, or the reverse. Final residuals are lower than initial residuals, so the application's thresholds are looser than the same numbers applied to initial residuals.

### What residuals do not tell you

Low residuals are necessary and insufficient. A run can reach $10^{-5}$ while the drag is still changing in the third decimal, and a run can sit at $10^{-3}$ with a drag that has been constant for 500 iterations. The residual is normalised in a way that depends on the starting guess, so its absolute level varies from case to case. Look at the monitored force coefficients as well.

## Monitored-quantity convergence

When force monitoring is on (Chapter 14), the application can stop the run when a monitored coefficient has settled. You set a **tolerance** (default 0.1 %) and a **window** (default 100 iterations). At each iteration the application takes the last `window` samples of the coefficient and computes the spread:

$$
\text{spread} = \frac{\max - \min}{\max(|\text{mean}|,\,10^{-6})}\times100\ \%
$$

The coefficient is converged when the spread is below the tolerance.

::: example
**A converged Cd.** The last 100 values of $C_d$ lie between 0.3244 and 0.3251, with mean 0.32475.

Range:
$$0.3251-0.3244 = 0.0007$$
Spread:
$$\text{spread} = \frac{0.0007}{0.32475}\times100 = 0.216\ \%$$

This is above the default tolerance of 0.1 %. The run continues. If the range fell to 0.00032, the spread would be 0.099 % and the monitor would trigger.
:::

The $10^{-6}$ floor in the denominator keeps the test finite for a coefficient whose mean is near zero. For such a coefficient, for example a lift coefficient near 0 on a symmetric body, the denominator is $10^{-6}$ and the range would have to fall below about $10^{-9}$ to meet a 0.1 % tolerance. The test is then practically never met. Use a monitored quantity whose value is not close to zero as the stopping criterion.

### The stop sequence

When the monitor triggers, the application does not kill the solver. It runs a **final write**:

1. Set `stopAt writeNow` in `controlDict`, so that OpenFOAM writes the current fields and stops.
2. Wait up to 120 s for the write to complete. The stop request itself has a 30 s timeout.
3. Restore the previous `stopAt` setting, set `startFrom latestTime` so that a later run continues from the last write, and reconstruct the fields if the run was parallel.

The sequence ensures that the stored fields are the ones the monitor judged, not an earlier write.

## Parallel decomposition

A mesh of several million cells does not fit in the time budget of a single core. OpenFOAM parallelises by **[domain decomposition]{.idx}**: it splits the mesh into subdomains, one per processor, and each process solves its own cells and exchanges values on the shared boundaries by MPI.

The application's sequence for a run on $N>1$ cores:

1. `decomposePar` splits the case into $N$ processor directories, using `method scotch; numberOfSubdomains N;` in `decomposeParDict`. `scotch` partitions by graph connectivity to minimise the number of faces on processor boundaries without any input from you.
2. `mpirun simpleFoam -parallel` (or `foamRun -solver incompressibleFluid -parallel` for OpenFOAM 11) runs the solver.
3. `reconstructPar` merges the result into the single case.

With one core, the solver runs in serial and none of these steps occurs. The default core count is the number of physical cores minus one, which leaves a core for the application itself. Meshing uses the same sequence: `decomposePar`, `snappyHexMesh -parallel`, `reconstructParMesh`.

Parallel efficiency falls when a core has too few cells, because communication takes a larger share of the time. As a rule of thumb, keep at least 20 000 to 50 000 cells per core. A run on a mesh of 200 000 cells gains little beyond 4 to 8 cores.

::: note
A parallel run is not bit-identical to a serial one. Linear solvers and the order of floating-point sums change with the partition. Results differ at the level of the iterative tolerance, not the discretisation error. Do not compare results from different core counts at the fourth significant figure.
:::

## Key points

- The finite-volume method balances fluxes over every cell. It conserves exactly, and its accuracy depends on face approximations.
- The application defaults to first-order upwind convection. It is stable and diffusive. For a reported result, compare with a second-order scheme.
- SIMPLE iterates momentum predictor, pressure equation, correction and turbulence until the residuals fall. Under-relaxation limits each change: $\alpha_p=0.3$, $\alpha_U=0.7$.
- Linear solver tolerances control the accuracy of each solve, not the convergence of the non-linear iteration.
- The initial residual measures non-linear convergence. The application plots the final residual.
- Two tests apply: OpenFOAM's `residualControl` on initial residuals ($p$ $10^{-4}$, others $10^{-5}$) and the application's Converged label on final residuals (velocity $10^{-4}$, pressure $10^{-3}$).
- A monitored coefficient is converged when its spread over the window is below the tolerance. A final write follows.
- Parallel runs use `scotch` decomposition and reconstruct at the end.

## Check your understanding

1. Why does a finite-volume discretisation conserve mass exactly on a poor mesh?
2. Using $\Gamma_\mathrm{num}=\tfrac12U\Delta x$, estimate the numerical diffusivity for $U=30$ m/s and $\Delta x=2$ mm.
3. A run shows final residuals of $5\times10^{-5}$ for $U_x$ and $U_y$ and $8\times10^{-4}$ for $p$, and an OpenFOAM `residualControl` test not yet met. What does the application show, and what happens next?
4. The last 50 samples of $C_l$ have a range of 0.004 and a mean of 0.35. What is the spread? Is it converged at the default tolerance?
5. Why does the application's relaxation of 0.7 for $\mathbf{U}$ pair with 0.3 for $p$?

::: note
**Answers.**

1. The flux through a shared face is computed once and used with opposite signs in the two neighbouring cells. Summing over all cells cancels every internal face, whatever the cell shape.
2. $\Gamma_\mathrm{num}=\tfrac12\times30\times0.002 = 0.03$ m^2^/s.
3. All velocity final residuals are below $10^{-4}$ and the pressure is below $10^{-3}$, so the application labels the run Converged. OpenFOAM continues iterating until its own test is met or `endTime` is reached.
4. $\text{spread}=0.004/0.35\times100 = 1.14\ \%$. This is above 0.1 %, so it is not converged.
5. In SIMPLE the pair $\alpha_U+\alpha_p\approx1$ is the consistent choice that stops the pressure correction from over- or under-correcting the damped velocity.
:::
