---
title: "Numerical Trust"
---

# Numerical Trust {#ch:numerical-trust}

## What you will learn

- The difference between [verification]{.idx} and validation, and what each can and cannot show.
- The sources of error in a CFD result, and which ones a mesh study measures.
- What discretisation error is, how it scales with cell size, and how [Richardson]{.idx} extrapolation estimates it.
- How the application computes the [observed order]{.idx} and the Grid Convergence Index (GCI), step by step, with a worked example.
- The refinement-ratio requirements and the safety factors, and the tests that flag an unreliable study.
- How to report a result with its numerical uncertainty.
- What the [credibility record]{.idx} contains, what "Not Done" means, and what an out-of-date mesh does to a result.
- How a time-step study, a numerical uncertainty and an ASME V&V 20 validation comparison extend the mesh study.

## Why a number needs more than a converged run

A CFD solver always returns a number. Residuals fall, the drag settles to a value, the post-processor draws a smooth pressure field. None of that says the number is right. Two questions decide whether it is:

1. Does the program solve the chosen equations accurately? That is **verification**.
2. Do the chosen equations describe the real flow? That is **validation**.

Roache's short form is that verification asks whether the equations are solved right, and validation asks whether the right equations are solved [@roache1998]. The standards of the field, ASME V&V 20 and AIAA G-077, use the same split [@asme2009; @aiaa1998; @oberkampf2010].

![Verification compares the computed result with the mathematical model. Validation compares it with reality.[^vv]](img/figures/verification-validation.svg){#fig:verification-validation width=80%}

[^vv]: After Roache [@roache1998] and Oberkampf and Roy [@oberkampf2010].

The distinction decides what you may claim. A mesh study can show that the numerical error is small. It cannot show that the k-epsilon model is right for your flow. A comparison with a wind-tunnel result can show agreement, and agreement obtained on an unconverged coarse mesh is a coincidence of two errors.

## Sources of error

| Source | Cause | Measured by |
|---|---|---|
| Modelling error | The equations (RANS, eddy viscosity, wall functions, steady state) differ from the physics | Validation against experiment |
| Discretisation error | Finite cell size | Mesh convergence study (this chapter) |
| Iterative error | The non-linear iteration has not reached its fixed point | Residuals and monitored quantities (Chapter 13) |
| Round-off error | Finite-precision arithmetic | Small, ignored in practice |
| Input error | Wrong geometry, boundary values, units, material properties | Checking (Chapter 10) |

: Error sources. {#tbl:errors}

The errors are cumulative and they interact. A result can be converged and mesh-independent and still wrong, because of the model. It can also agree with the experiment only because a coarse mesh adds numerical diffusion that mimics what the turbulence model lacks. Separating the errors, one at a time, in this order, is the purpose of the application's trust tools.

1. Remove the input error by checking.
2. Remove the iterative error by converging.
3. Estimate the discretisation error by refinement.
4. Only then compare with experiment to judge the modelling error.

## Discretisation error and its order

Let $\phi_\text{exact}$ be the exact solution of the discretised model equations on an infinitely fine mesh, and $\phi(h)$ the value computed with a representative cell size $h$. For a consistent scheme and a smooth solution, the error behaves as a power of $h$:

$$
\phi(h) = \phi_\text{exact} + C\,h^{p}+\text{higher-order terms}
$$

$p$ is the **order of accuracy** and $C$ is a constant that depends on the problem. A second-order scheme has $p=2$: halving $h$ cuts the error by four. A first-order scheme, such as the application's default `upwind` convection, has $p=1$.

The **formal order** is the order the scheme has on paper. The **observed order** is what the data show. The two can differ: unstructured meshes, non-orthogonal cells, limiters, wall functions, turbulence models and discontinuities in the geometry all lower the observed order. It is the observed order that the study reports.

Richardson's idea [@richardson1911] is that if you know the form of the error, you can use results from two meshes to remove its leading term. With three meshes you can also estimate $p$. The method needs the meshes to be refined systematically: same topology and a constant ratio between neighbouring sizes.

### Cell size

For an unstructured mesh with $N$ cells in $d$ dimensions the representative cell size is

$$
h = N^{-1/d}
$$

(up to a constant that cancels in ratios). $d$ is 3 for a three-dimensional case and 2 for a case with one cell across. The application sets $d=2$ when the case has an `empty` or `wedge` patch.

Meshes are labelled by their size: **1** fine, **2** medium, **3** coarse, so $h_1<h_2<h_3$. The refinement ratios are

$$
r_{21}=\frac{h_2}{h_1},\qquad r_{32}=\frac{h_3}{h_2}
$$

Both must be greater than 1. The application stops with an error otherwise.

::: warning
A refinement ratio of 1.1 produces differences between meshes that are smaller than the noise from changes in mesh topology. Celik et al. recommend at least 1.3 [@celik2008]. The requirement in the product specification is a constant ratio of at least 1.3. The application's study uses a ratio of $\sqrt2=1.41$ or $2.0$, both above the limit.
:::

## The observed order and the GCI

The procedure of Celik et al. [@celik2008], which the application follows, uses a key quantity $\phi$, such as $C_D$, from the three meshes.

**Step 1. Differences.**

$$
\varepsilon_{21}=\phi_2-\phi_1,\qquad \varepsilon_{32}=\phi_3-\phi_2
$$

**Step 2. Sign.**

$$
s=\operatorname{sign}\!\left(\frac{\varepsilon_{32}}{\varepsilon_{21}}\right)
$$

$s=+1$ means monotonic convergence: the values move the same way at each refinement. $s=-1$ means oscillatory convergence, which breaks the method (see below).

**Step 3. Observed order.** The order $p$ solves

$$
p=\frac{1}{\ln r_{21}}\left|\ln\left|\frac{\varepsilon_{32}}{\varepsilon_{21}}\right|+q(p)\right|,
\qquad
q(p)=\ln\!\left(\frac{r_{21}^{\,p}-s}{r_{32}^{\,p}-s}\right)
$$

$p$ appears on both sides. The application solves it by fixed-point iteration to a tolerance of $10^{-12}$ with a limit of 500 iterations. If it does not converge, the study reports an error. It does not return a default. When the refinement ratio is constant, $r_{21}=r_{32}=r$ and $q=0$, and the expression reduces to $p=\ln(\varepsilon_{32}/\varepsilon_{21})/\ln r$.

**Step 4. Extrapolated value.**

$$
\phi_\text{ext}=\frac{r_{21}^{\,p}\,\phi_1-\phi_2}{r_{21}^{\,p}-1}
$$

This is the estimate of $\phi$ at $h\to0$.

**Step 5. Errors.** The approximate relative error and the extrapolated relative error between the two finest meshes:

$$
e_a^{21}=\left|\frac{\phi_1-\phi_2}{\phi_1}\right|,\qquad
e_\text{ext}^{21}=\left|\frac{\phi_\text{ext}-\phi_1}{\phi_\text{ext}}\right|
$$

**Step 6. Grid Convergence Index.**

$$
\mathrm{GCI}_\text{fine}^{21}=\frac{F_s\,e_a^{21}}{r_{21}^{\,p}-1}
$$

$F_s$ is the safety factor. The application uses $F_s=1.25$, the value for a three-mesh study, and no other. The index is the half-width of an error band about the fine-mesh value. It is an estimate of the numerical uncertainty in $\phi_1$, expressed as a fraction of $\phi_1$.

The same formula on the coarser pair gives $\mathrm{GCI}_{32}$.

**Step 7. Asymptotic check.** If the meshes are in the [asymptotic range]{.idx}, where the leading error term dominates, then

$$
\frac{\mathrm{GCI}_{32}}{r_{21}^{\,p}\,\mathrm{GCI}_{21}}\approx1
$$

The application passes this when the ratio is within 0.10 of 1.

### Safety factors

| Safety factor $F_s$ | Used when | Source |
|---|---|---|
| 1.25 | Three or more meshes, observed order determined | Celik et al. [@celik2008]; used by the application |
| 3.0 | Two meshes, order assumed from the formal order | Roache's original [@roache1994]; not used by the application |

: GCI safety factors. {#tbl:fs}

The factor reflects how much confidence the data deserve. With three meshes the order is measured. With two it is assumed, and the larger factor compensates for the missing evidence. A GCI computed with 1.25 is not directly comparable with a published GCI computed with 3.0. State the factor.

### Worked example

A three-dimensional external-flow case gives $C_D$ on three meshes whose cell counts and results are:

| Mesh | Cells $N$ | $C_D$ ($\phi$) |
|---|---|---|
| 1, fine | 1 986 420 | 0.32460 |
| 2, medium | 702 845 | 0.32920 |
| 3, coarse | 247 312 | 0.33910 |

: Mesh study data. {#tbl:example}

The calculations, with $d=3$. Intermediate values are shown to the digits that the application keeps; the final numbers are rounded.

Cell sizes:
$$h_1=1986420^{-1/3}=7.955\times10^{-3},\quad h_2=702845^{-1/3}=1.1247\times10^{-2},\quad h_3=247312^{-1/3}=1.5931\times10^{-2}$$
Refinement ratios:
$$r_{21}=\frac{1.1247\times10^{-2}}{7.955\times10^{-3}}=1.4139,\qquad r_{32}=\frac{1.5931\times10^{-2}}{1.1247\times10^{-2}}=1.4165$$
Differences:
$$\varepsilon_{21}=0.32920-0.32460=+0.00460,\qquad \varepsilon_{32}=0.33910-0.32920=+0.00990$$
Ratio and sign:
$$\frac{\varepsilon_{32}}{\varepsilon_{21}}=\frac{0.00990}{0.00460}=2.1522,\qquad s=+1$$
Observed order, fixed-point iteration (converged after 6 iterations):
$$p=\frac{\ln 2.1522+q(p)}{\ln 1.4139}\;\Rightarrow\;p=2.1913$$
Powers of the ratios:
$$r_{21}^{\,p}=1.4139^{2.1913}=2.1359,\qquad r_{32}^{\,p}=1.4165^{2.1913}=2.1446$$
Extrapolated value:
$$\phi_\text{ext}=\frac{2.1359\times0.32460-0.32920}{2.1359-1}=\frac{0.36411}{1.1359}=0.32055$$
Approximate relative error:
$$e_a^{21}=\left|\frac{0.32460-0.32920}{0.32460}\right|=0.01417=1.417\ \%$$
Extrapolated relative error:
$$e_\text{ext}^{21}=\left|\frac{0.32055-0.32460}{0.32055}\right|=0.01263=1.263\ \%$$
Grid Convergence Index, fine pair:
$$\mathrm{GCI}_\text{fine}^{21}=\frac{1.25\times0.01417}{2.1359-1}=\frac{0.017713}{1.1359}=0.01559=1.559\ \%$$
Grid Convergence Index, coarse pair, with $e_a^{32}=0.00990/0.32920=3.007\ \%$:
$$\mathrm{GCI}_{32}=\frac{1.25\times0.03007}{2.1446-1}=3.284\ \%$$
Asymptotic ratio:
$$\frac{\mathrm{GCI}_{32}}{r_{21}^{\,p}\,\mathrm{GCI}_{21}}=\frac{3.284}{2.1359\times1.559}=0.9860$$

Source: numerical-trust crate procedure, which follows Celik et al. [@celik2008]. A Python script that reproduces every line is `docs/user-guide/figures-src/gci_example.py`.

Reading the result. The observed order $p=2.19$ is close to a second-order scheme, so the study is consistent with the formal accuracy. The asymptotic ratio 0.986 is within the band of $\pm0.10$, so the meshes are in the asymptotic range. The drag on the fine mesh is $C_D=0.3246$ with a numerical uncertainty of 1.56 %:

$$
C_D=0.3246\pm0.0051\quad(0.3195\text{ to }0.3297)
$$

The extrapolated value is 0.3206. Against a tolerance of 2 %, the verdict is Pass. Against 1 %, it is Fail. The tolerance is your decision. It depends on what you use the number for.

![Drag coefficient on three meshes, with the fitted curve, the Richardson value and the GCI bar at the fine mesh.[^gc]](img/figures/gci-convergence.svg){#fig:gci-convergence width=80%}

[^gc]: Data from Table @tbl:example. Curve: $\phi(h)=\phi_\text{ext}+C h^{p}$ through the three points.

### A published check

The implementation is checked against the worked example in Celik et al. [@celik2008], Table 1: three meshes with 18 000, 8 000 and 4 500 cells in two dimensions, with results 6.063, 5.972 and 5.863. The application gives:

| Quantity | Application | Published |
|---|---|---|
| $r_{21}$, $r_{32}$ | 1.5, 1.3333 | 1.5, 1.33 |
| $p$ | 1.5340 | 1.53 |
| $\phi_\text{ext}$ | 6.1685 | 6.1685 |
| $e_a^{21}$ | 1.501 % | 1.5 % |
| $e_\text{ext}^{21}$ | 1.710 % | 1.7 % |
| $\mathrm{GCI}_\text{fine}^{21}$ | 2.175 % | 2.2 % |

: Check against the published example. {#tbl:celik}

The built-in reference `roache-gci` repeats this comparison with a tolerance of 1 % on the GCI and the order. A change to the numerical code that moved either would fail it.

### When the method does not apply

The application refuses to compute a number in the following cases, and reports the reason. It does not substitute a default.

| Condition | Reason |
|---|---|
| $\varepsilon_{21}=0$ or $\varepsilon_{32}=0$ (zero difference) | The data show no change, so the order is undefined |
| $\phi_1=0$ | The relative error divides by zero |
| A ratio that the logarithm needs is not positive | The calculation is undefined |
| A value is not finite | Missing or corrupt result |
| $d$ not 2 or 3 | Unknown dimension |
| Fixed point does not converge | $p$ not found within 500 iterations |
| $r_{21}\le1$ or $r_{32}\le1$ | Meshes are not ordered by size |

: Conditions that stop the calculation. {#tbl:stop}

Two further outcomes need a judgement from you.

**Oscillatory convergence** ($s=-1$). The values alternate: up, then down. The formula above handles the sign through $s$, but the estimate is less reliable. The application flags it. A common cause is that the meshes are too different in structure, or the solution is too noisy. Refine again.

**Asymptotic ratio far from 1.** The meshes are not yet in the asymptotic range, and the GCI is not trustworthy. Use a finer set.

::: note
A very high observed order, such as $p=5$ for a scheme that is formally second order, is a warning, not a bonus. It usually comes from a coarse mesh in the pre-asymptotic range or from error cancellation. A low order, such as $p=0.5$, points at an inconsistency: the mesh topology, a limiter, or iterative error larger than the difference between the meshes.
:::

## The application's mesh study

You start a study on **History & Trust** with **New Convergence Study…** (Chapter 25), from a case that has been meshed and run. The application takes the case, which must have a mesh, and builds two more meshes from it.

1. **Mesh 0** is the original mesh, and is the coarsest.
2. **Mesh 1** and **Mesh 2** are made by scaling the cell counts in the `blockMeshDict` by the refinement ratio $r$ and by $r^2$ (a two-dimensional case keeps its single-cell axis), then meshing again through the usual stages.
3. Each case is solved.
4. The coefficient from each, taken from the **last row** of the force-coefficient file, goes into the GCI calculation.

Because `snappyHexMesh` does not give exactly the cell count that scaling implies, the application reads the actual cell counts from each mesh. The largest owner index plus one in `constant/polyMesh/owner` is the number of cells. The effective $h$-ratio is computed from those counts, so the reported order refers to what was run and not to what was planned.

You choose the refinement ratio, $\sqrt2$ or 2.0, one or more coefficients ($C_D$, $C_L$, $C_m$) and a tolerance above 0 and up to 100 %. Each coefficient gets its own result line and a plot of its value against cell size with the GCI error bars and the extrapolated value. The verdict is **Pass** when the GCI in percent is at most the tolerance, and Fail otherwise. A GCI that equals the tolerance passes.

A study is all or nothing. If one of the three cases fails to mesh or solve, the study stops with no partial GCI. Studies are stored in `<project>.convergence.json`, and each mesh is linked to the mesh version it was built from, so the screen warns when a mesh on disk no longer matches.

::: tip
For $C_D=0.32$ a 2 % tolerance means an uncertainty of about 0.006, so differences in drag between design variants of less than that cannot be distinguished. Choose the tolerance from the size of the effect you wish to resolve.
:::

### Limits of the study

The GCI estimates the discretisation error of the model as it is set up, in the quantity you chose. It does not measure:

- the error of the turbulence model or the wall functions, which does not shrink with the mesh (Chapter 11);
- the error in other quantities. A $C_D$ study says nothing on the pressure at one point or on the separation location;
- the iterative error. Run each case to convergence first (Chapter 13);
- errors from the geometry, for example a cleaned-up CAD that no longer matches the object.

A study on the application's default first-order convection gives an observed order near 1 and a larger GCI than the same case with a second-order scheme. That is the expected sign of the numerical diffusion computed in Chapter 13. It is a measurement and not a fault.

## Reporting numerical uncertainty

Celik et al. propose a short table for each variable [@celik2008]. Report at least:

| Item | Content |
|---|---|
| Dimension $d$, cell counts $N_1,N_2,N_3$ | Mesh sizes and dimension |
| Refinement ratios $r_{21}$, $r_{32}$ | How the meshes were refined |
| Variable values $\phi_1,\phi_2,\phi_3$ | Results, with the variable named |
| Observed order $p$ | And whether convergence was monotonic |
| $\phi_\text{ext}^{21}$ | Extrapolated value |
| $e_a^{21}$, $e_\text{ext}^{21}$ | Relative errors |
| $\mathrm{GCI}_\text{fine}^{21}$ and $F_s$ | The uncertainty and the factor |

: What to report. {#tbl:report}

A result is then stated in the form

$$
C_D = 0.3246 \pm 1.6\ \%\quad(\text{GCI, }F_s=1.25,\ \text{fine mesh, }N=1\,986\,420)
$$

and not as 0.3246 alone.

## The time step

A transient case has a time-step error the mesh study does not measure. Two tools address it.

**Time-step report.** When a transient run ends, Run & Monitor shows a folded time-step check headed by the run's largest and mean Courant number, read from the solver log, with the time step compared with the case's convective time scale $l_\text{ref}/U_\infty$ (from the `forceCoeffs` reference length and speed). A time step that gives fewer than 20 steps per time scale, or a high Courant number, is flagged in a warning above the fold. A steady run has no report.

**Time-step convergence study.** `orion time-step-study <case> --dt <S> [--ratio R] (--coefficient cd|cl|cm | --probe-field <field>)` copies a meshed transient case three times into a new `time-step-study-<n>` folder beside it, with time steps $\Delta t$, $R\,\Delta t$ and $R^2\Delta t$ (`adjustTimeStep` off, ratio 2 by default), solves each to the same end time, and applies the same Richardson procedure as above with the time step in place of the cell size. The observed order is compared with the order of the case's time scheme (Euler 1; backward and CrankNicolson 2), and the report states whether it is within 10 %. The end time must be a whole number of the coarsest step. Exit code 0 when the study completes, 1 when a run fails or the quantity cannot be read, 2 for an invalid input.

## Numerical uncertainty and validation

The numerical uncertainty of a coefficient combines three parts as a root sum of squares:

$$
u_\text{num}=\sqrt{u_\text{mesh}^2+u_\text{iter}^2+u_{\Delta t}^2}
$$

$u_\text{mesh}$ is the fine-mesh GCI of the latest completed mesh study times the coefficient's value, $u_\text{iter}$ is the end-of-run iterative-error estimate from the coefficient history (the convergence report on Run & Monitor), and $u_{\Delta t}$ is the time-step uncertainty of a time-step study. A part that was not estimated is named as missing, never taken as zero. In a parametric study, the **Numerical uncertainty (NUM-09)** fold of the Study results section shows how each case's value was combined.

A validation comparison follows ASME V&V 20 [@asme2009]. The comparison error is $E=S-D$ (CFD minus measured). The validation uncertainty combines the numerical, input and measurement standard uncertainties:

$$
u_\text{val}=\sqrt{u_\text{num}^2+u_\text{input}^2+u_D^2}
$$

When $|E|\le u_\text{val}$ the comparison cannot resolve a model error. When $|E|>u_\text{val}$ it can, and the table says `no: larger than the validation uncertainty`. In the Study results section, **Load measured data (CSV)…** overlays measured data on the results plot and lists the difference at each measured point (**Difference from measured data**); entering the three uncertainties adds the **Validation uncertainty** and **Within validation uncertainty** columns. A measured-data file gives its pedigree (source, citation, date, uncertainty, conditions, distribution) in `#` comment lines such as `# source: NASA Langley 14x22 ft tunnel`; a missing item is named in the exported CSV.

**Validation ranges.** The **Validation ranges** part of the Study results section records the Mach number, Reynolds number, angle of attack, sideslip and configuration a measured data set covers (**Add range**, or **Fill from measured data**), saved in `<project>.validation.json`. A study case whose conditions lie outside every range of its configuration is marked extrapolated and the parameter outside is named; a configuration with no range is marked not validated.

## The credibility record

The application keeps a **credibility record** for each run. It lists four items. An item is either **Done**, with the evidence, or **Not Done**, with the reason. Nothing is left blank, and nothing is assumed.

| Item | Done when |
|---|---|
| Mesh convergence (GCI) | A completed convergence study covers this very run. Text: "Done — 1.6 % (Cd), verdict Pass (tolerance 2 %)" |
| Iterative convergence | The run's status is Converged (Chapter 13) |
| Code verification basis | You chose a case from the built-in reference library below for this run |
| Validation basis | You chose a case from the built-in reference library below for this run |

: Credibility items. {#tbl:credibility}

A study covers a run when it was made from that run. The reasons that the first item can give for Not Done include: "no completed convergence study for this case", "the latest convergence study of this case covers run 3, not this run", and an unbound legacy study. A study from last week on a mesh you have since changed does not count for today's run.

The last two items refer to the built-in **[reference library]{.idx}**, a set of cases with published answers that the application checks itself against. The ids and what each checks:

| Id | Checks | Tolerance |
|---|---|---|
| `roache-gci` | The GCI calculation against Celik et al., Table 1 | 1 % on GCI and order |
| `flat-plate-forces` | Force coefficients on a flat plate | 1 % |
| `flat-plate-yplus` | Solved $y^+$ on a flat plate | 10 % |
| `pipe-wedge` | Laminar pipe flow in a wedge: velocity profile | 2 % |
| `flat-plate-mach6` | Heat flux, Mach 6 flat plate (Eckert) | 15 % |

: Reference library. {#tbl:library}

These show that the program reproduces known answers. They are code verification and a first level of validation evidence. They are not a validation of your case: your flow, your mesh and your model are different, and you need your own comparison with experiment.

The two bases are picked per run on History & Trust; with `None` chosen the item reads `Not Done`. The choices are stored in `<project>.credibility.json` and the record is printed in reports under the heading "Credibility record — run N".

Beyond the four items, the same card on History & Trust holds what a reviewer asks for next (Chapter 25 has the steps):

- **Intended use and acceptability criteria.** What the results are for, and pass/fail criteria on CL, CD or Cm (a reference value and a tolerance, in percent of the reference or absolute), each judged against the mean of the last 10 % of the run's force-coefficient samples.
- **Assumptions and limitations.** A register that fills itself from the setup (steady or transient, incompressible or compressible, the turbulence model, wall functions or a resolved wall, symmetry planes, two-dimensional or axisymmetric meshes) and takes your own entries.
- **Compliance claim.** A 14 CFR section, means of compliance, plan item and statement linked to the run.
- **Exports.** A V&V report, a validation and analysis report and an evidence package: a folder holding the case, the change history, the logs and the credibility documents with a SHA-256 manifest, which `orion import-evidence` checks and turns back into a runnable case.

A project can also carry a handling marking (distribution statement, export-control warning, CUI banner), which is put on every report and export.

### Out-of-date meshes

A result is only as good as the mesh it was computed on. Suppose you roll back a geometry change, or suppress a refinement-box edit (Chapter 16). The mesh in the project no longer corresponds to the case inputs. The application then marks the mesh and every result built on it **out of date**. The credibility record reports results built on an out-of-date mesh as such, and a new run is refused, with a message that names the change and the next step, until you re-mesh. The mark clears only when a comparison of the inputs shows that they are identical to those the mesh was built from.

Chapter 16 describes this behaviour.

## Key points

- Verification asks whether the equations are solved correctly. Validation asks whether they are the right equations. A mesh study is verification.
- Discretisation error scales as $C\,h^{p}$. The observed order $p$ is measured from three meshes.
- Cell size is $h=N^{-1/d}$ with $d=2$ for cases with an `empty` or `wedge` patch, otherwise 3.
- GCI $=F_s\,e_a/(r^{p}-1)$ with $F_s=1.25$ for three meshes. It is an uncertainty band on the fine-mesh value.
- Checks: monotonic sign ($s=+1$), asymptotic ratio within 0.10 of 1, a sensible order.
- The application's refinement ratio is $\sqrt2$ or 2. The verdict compares the GCI in percent with your tolerance.
- The credibility record always lists four items and gives a reason for each Not Done.
- Report a coefficient with its GCI, the [safety factor]{.idx} and the mesh size.

## Check your understanding

1. Three meshes have 80 000, 28 000 and 10 000 cells in 3D. Compute $h_1$, $h_2$, $h_3$ (relative to each other) and $r_{21}$.
2. $\phi$ is 2.000, 2.100, 2.300 on the fine, medium and coarse meshes with a constant ratio $r=2$. What is $p$?
3. Why does the GCI use $F_s=1.25$ for three meshes and a higher factor for two?
4. A study reports $\mathrm{GCI}=0.8\ \%$ and an asymptotic ratio of 1.6. How much do you trust the 0.8 %?
5. A colleague says "the GCI is 1 %, so my drag is within 1 % of the wind tunnel". What is wrong with that?

::: note
**Answers.**

1. Using $h\propto N^{-1/3}$: $h_1:h_2:h_3 = 80000^{-1/3}:28000^{-1/3}:10000^{-1/3}=0.02321:0.03293:0.04642$. $r_{21}=0.03293/0.02321=1.419$ (equivalently $(80000/28000)^{1/3}=2.857^{1/3}=1.419$).
2. $\varepsilon_{21}=0.100$, $\varepsilon_{32}=0.200$. With constant $r$, $p=\ln(0.200/0.100)/\ln2=1$. This is first-order convergence.
3. With three meshes the order is measured, so the data support the estimate. With two meshes the order is assumed, and the larger factor (3.0) covers the extra uncertainty.
4. Little. The ratio is far from 1, so the meshes are not in the asymptotic range and the GCI formula's assumption fails. Refine further.
5. The GCI is an estimate of the discretisation error only. It says how far the result is from the mesh-independent value of the same model. The distance to the wind tunnel also includes the turbulence-model error, the geometry and boundary condition errors and the experimental uncertainty. That is a validation question.
:::
