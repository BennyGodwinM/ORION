---
title: "Studies and Optimization"
summary: "Parametric studies in ORION: parameters, the study matrix, running cases through the queue, results, stability derivatives, designs of experiments, surrogates, optimization searches, comparison studies and branching. What exists today and what does not."
status: DRAFT
---

One run answers one question. A design question ("how does lift change from -2° to 12° angle of attack?", "which turbulence model should I trust here?") needs many runs that differ in one thing and are otherwise identical. ORION calls that a **study**. This chapter covers every study tool that exists in the application today, in the order you use them.

::: note {title="A study gives you the cases; a search gives you the best one"}
You choose the cases, ORION runs them and tabulates the answers. For a search, the **Study design and optimization** group (see Where things are) runs a program you supply once per evaluation and keeps the best. ORION has no built-in gradient or adjoint optimizer. See Not yet (@sec:studies-not-yet).
:::

## Where things are

The study tools live on the **Case Setup** tab, under the four-step wizard, in a panel named **Study**. Its sections are collapsible, and a search box (`Search Study options`) plus a **Show advanced options** switch sit above them:

| Section | What it does |
| --- | --- |
| **Parameters** | The named quantities a study can vary. |
| **Study matrix** | Which combinations of parameter values make up the study, and **Run study**. |
| **Study results** | The table and plot of the finished cases, export, measured data, merging. |
| **Stability and control derivatives** | Slopes of the coefficients against a swept parameter. |
| **Envelope load cases** | A form that fills the matrix with flight-envelope corner points. |
| **Validation ranges** | The conditions a validation comparison covers. |
| **Study design and optimization** | A Latin hypercube design, uncertainty and surrogate, an optimization search, branching a case and comparing numerical settings. |

Some tools sit elsewhere: the run queue is on **Run & Monitoring**, the study animation is on **Post-Processing**, and the mesh convergence (GCI) study is on **History & Trust**. Every tool here also has a command (see Command-line equivalents (@sec:studies-cli)).

A study starts from a case that **Case Setup has already written**. Without one, **Run study** refuses with "There is no case written from Case Setup yet. Finish Case Setup and write the case, then run the study."

## Parameters

A parameter has a **Name** (such as `alpha` or `flap`), a **Type**, a **Value** and, with advanced options on, an optional **Range** (**Lowest** and **Highest**) and **Expression**. Choose a type and its unit follows from it. The types are:

| Group | Types |
| --- | --- |
| Flow condition | Velocity, Mach number, Altitude |
| Angle | Angle of attack (alpha), Sideslip (beta), Roll (gamma) |
| Control surface deflection | Aileron, Flap, Elevator, Rudder and Gear deflection |

To add one, fill in **Parameter name**, **Parameter type** and **Parameter value**, then click **Add parameter** (or press Enter). **Remove** on a row deletes it. Parameter edits go into the change history like any other setting.

An **Expression** works a value out from other parameters, for example `2 * alpha`. The grammar is plain arithmetic: numbers, parameter names, `+ - * /`, `^` for power, parentheses, `sin cos tan` (arguments in degrees), `asin acos atan` (results in degrees), `sqrt abs min max`, and `pi`.

### What a parameter changes in the case

Only some parameters change the case files. **Run study** tells you the others cannot yet:

- **Angle of attack, sideslip and velocity** always change the case: the inflow direction, the force axes and the inflow speed.
- **Mach number** changes the speed unless a Velocity parameter is also present (velocity wins). **Altitude** acts only through a Mach number.
- **A control surface deflection** changes the case only when it has a **hinge**. Click **Set hinge** on its row, choose the **Surface** (a patch named on the Geometry tab) and the hinge point and axis. A deflection with no hinge shows "Not set: this deflection changes no geometry." and **Run study** refuses to vary it. **Clear hinge** removes it.
- **Roll (gamma)** and **Gear deflection** are not bound to a case setting; varying one is refused with a message naming the parameter.

Angles must stay within ±90°, and the inflow speed must be above 0.

## The study matrix

The matrix turns parameters into cases. Choose a **Matrix type**:

- **Full factorial**: every combination of the factors' values. Two factors with 5 and 3 values make 15 cases.
- **One factor at a time**: each factor varies in turn while the others stay at their base values.
- **Explicit list of cases**: you write each case yourself.

For the first two, click **Add factor**. Pick the parameter in **Factor n parameter** and give its values in **Factor n values**, either as a list (`0, 4, 8`) or as `first:last:count` (`-2:10:7` gives seven evenly spaced values from -2 to 10). A range needs at least two values. For an explicit list, click **Add case** and type the case's values as `name = value` pairs. **Remove** deletes a factor or a case.

The cases appear in a preview table (columns **Case**, **Folder**, **Settings**), at most 200 rows shown. A full factorial that would exceed 10 000 cases is refused with a message to use fewer values. **Export cases (CSV)…** saves the case list to a file you can open in a spreadsheet or check in with your records.

### Running the study

Click **Run study**. ORION makes one folder per case inside `<project name>.study`, next to the project, writes each case's `study_case.json` (its parameter values), and puts the cases in the run queue. A progress line reads "Copying n study cases: x of y MB". **Cancel study copy** (or Escape) stops the copy. If ORION closed during the copy, the next **Run study** removes the unfinished folder and starts again.

The cases do **not** start by themselves. The message after a successful **Run study** says "Open Run & Monitoring and press Run queue to run them." The run queue solves several cases at once, one core each; a case that fails does not stop the others, and you can cancel one running case without stopping the rest.

Three behaviours save time:

- **Shared mesh.** When the study changes only the flow (no control surface turns), the mesh is copied once into `<project name>.study/shared-polyMesh` and every case links to it. Cases with a turning control surface each get their own mesh, because the geometry differs.
- **Re-running updates, it does not redo.** Press **Run study** on a study that already exists and only the cases no existing case has (same parameter values) are made and queued, numbered after the others. Existing cases are not touched, and cases you removed from the matrix are kept.
- **Warm start.** Tick **Warm start: begin each case from the nearest completed case**. Each case then maps the solution of the nearest finished case (nearest in the parameter values) instead of starting from the inflow values. It needs the cases to share one mesh. A case with no completed neighbour yet starts cold, and its `study_case.json` says why.

## Your first study: an alpha sweep

This walk-through varies angle of attack on a case you have already meshed and set up (the NACA 0012 of [Example 2](33-example-airfoil-2d-naca0012.md) is a good one).

1. Open **Case Setup**, finish the wizard and write the case, so the case folder has a `system/controlDict` and a `0/U`.
2. In the **Study** panel, open **Parameters**. Type `alpha` as the **Parameter name**, choose **Angle of attack (alpha)** as the type, enter `0` as the value, and click **Add parameter**.
3. Open **Study matrix**. Leave **Matrix type** on **Full factorial** and click **Add factor**. Choose `alpha` as the parameter and enter `-2:10:7` as the values (seven cases, every 2°).
4. Check the preview table: seven rows, case folders `case-001` to `case-007`. Click **Export cases (CSV)…** if you want the list on file.
5. Tick **Warm start** if you like, then click **Run study**. Wait for the copy to finish.
6. Go to **Run & Monitoring** and press **Run queue**. Watch the cases solve.
7. Return to **Case Setup > Study > Study results**. Press **Refresh** if the table is empty. Under **Plot**, choose a coefficient (for example `Cl`) and `alpha` under **against** to see the lift curve. Click a column header to sort the table by it. **Export results (CSV)…** saves the table.

To add more angles later, add values to the factor and click **Run study** again: only the new cases are made.

## Reading the results

**Study results** reads each case folder's force-coefficient file and shows:

- a **table** of case, settings, parameters, time (iteration), every coefficient and a status; up to 500 rows are shown, and clicking a header sorts by that column;
- a **plot** of any coefficient against any parameter (**Plot** … **against** …);
- for every coefficient, a `<coefficient> uncertainty` column and, once measured data is loaded, a `<coefficient> comparison error` column. The uncertainty is the combination of the mesh (GCI), iteration and time-step parts that have been estimated (shown under **Numerical uncertainty (NUM-09)**). It reads `unquantified` when none exists; it is never blank and never 0 for "unknown". See [Numerical trust](15-numerical-trust.md).

The panel says "Reading the study's results…" while it loads and shows an empty message ("No study results yet. Press Run study above, run the queued cases …") before there is anything to read.

### Out-of-date cases

Each case remembers the Case Setup it was made from. If you change Case Setup afterwards, the affected cases are listed as `out of date` with a note above the table. **Remake out-of-date cases…** opens a confirmation: "Delete and remake" removes each listed case folder, results included, and makes it again from the current setup, then queues it. **Cancel** is the default. A case no longer in the matrix is kept.

### Measured data

Click **Load measured data…** to overlay wind-tunnel or flight-test points on the plot. The file is a table with one header line naming its columns (`alpha,CL`); commas, semicolons, tabs or spaces separate the fields; lines starting with `#` are comments. Columns are matched by name (case does not matter), and a two-column file is read as x then y. Comment lines such as `# source: …`, `# uncertainty: …` and `# conditions: …` are kept as the data's pedigree.

**Difference from measured data** lists, at each measured point, the CFD value (linearly interpolated between the two nearest cases, never extrapolated: a point outside the study range is marked "outside the study's range") and the difference. **Export differences (CSV)…** writes it. **Remove measured data** clears the overlay.

### Merging two studies

**Merge another study…** combines the results table with a second exported table. The merged table has a `study` column first. Two rows with the same value for every parameter are duplicates; ORION keeps the one with results, and otherwise the one from the second (newer) table. The command line does the same: `orion merge-studies FIRST.csv SECOND.csv --out merged.csv`.

### Animation

On **Post-Processing**, **Export study animation…** shows each study case in turn, in case order, and writes one frame per case that has results.

## Stability and control derivatives

For a study that varies angle of attack, sideslip or a control deflection, **Stability and control derivatives** gives the slope of each coefficient against the swept parameter.

1. Choose the **Swept parameter** (alpha, beta, or the control surface's name). Choose the parameters that hold each case's angle of attack and sideslip if they are not named `alpha` and `beta`; `(none, 0°)` means the angle is zero.
2. Set **Reference alpha0 (deg)** and **beta0 (deg)**: the stability and wind axes are fixed at this condition and do not move with the sweep.
3. Tick the **Axes** you want: **Body**, **Stability**, **Wind**. At least one is needed.
4. Click **Compute derivatives**. Every derivative (CX, CY, CZ, Cl, Cm, Cn) appears per degree and per radian.
5. **Export derivatives (CSV)…** writes the file, with the sign convention, axes and reference values as comment lines at the top.

Each derivative is a least-squares slope over the cases that share every other varied parameter, and each row carries the number of points and the **largest fit residual**, so you can see when the response is not linear over your range. Needing at least two distinct values of the swept parameter, a one-case "sweep" gives nothing. The derivatives file has no separate uncertainty column; the fit residual is its measure of quality. The headless version is `orion study-derivatives <study folder> --out FILE --sweep alpha|beta|<control>`, with `--alpha-param`, `--beta-param`, `--alpha0`, `--beta0` and `--axes body,stability,wind`.

## Envelope load cases

For certification-style load cases, **Envelope load cases** fills the matrix with the corner points of a flight envelope. Enter **V_A (m/s)**, **V_C (m/s)**, **V_D (m/s)**, **Positive load factor** and **Negative load factor**, the **Gust points** as `name speed delta_n` entries separated by semicolons (`C 130 0.8; D 160 0.6`), and the **Altitudes (m)**. Optionally give **Wing loading (Pa, optional)**, **Lift slope (per deg)** and **Zero-lift angle (deg)** so each case also gets an angle of attack. The study needs a Mach number and an altitude parameter first; the form tells you if either is missing. **Make load cases** replaces the matrix with an explicit list: the manoeuvre corner points A, D, E and F and the gust points at each altitude, each labelled (`A at 0 m, n = 2.5`) in the matrix, the study case record and the cases CSV.

**Validation ranges** records the conditions a validation comparison covers (**Add range**, or **Use measured data**). The results table then gets a **Validation** column marking each case as within range or extrapolated.

## Compare studies: schemes and turbulence models

A comparison study asks "how much does this modelling choice change my answer?". In the window, open **Study design and optimization** and **Compare numerical settings**. Choose what to compare, then press **Make comparison cases**. ORION copies the meshed case once per option from Case Setup and queues the copies. Run the queue on **Run & Monitor**. When the cases finish, press **Read comparison** to see the table and write the plot. The same study from the command line:

```text
orion compare-study CASE --setup case-setup.toml --vary schemes
orion compare-study CASE --setup case-setup.toml --vary turbulence
```

`CASE` is a written, meshed case; `--setup` is the file from **Case Setup > Export setup** (the window uses the setup on screen). ORION makes one case per option in a new `compare-<setting>-<n>.study` folder beside the case, keeping the mesh and rewriting each case from the setup with only that setting changed:

- `--vary schemes`: first-order upwind, second-order linearUpwind, limited limitedLinear;
- `--vary turbulence`: kEpsilon, kOmegaSST, SpalartAllmaras (each with its own `0/` fields).

Other options are `--length-unit` (mm, cm, m, in, ft; default m), `--parallel n` (cases at once; default 1) and `--openfoam DISTRIBUTION:VERSION`. The cases are solved, then each case's final force coefficients are printed to stdout as CSV with `max-min` and `percent-of-mean` spread rows. The study folder also holds `comparison-table.csv` and `comparison-plot.pdf`, and each case's `study_case.json` records its option, so **Study results** reads the folder too. Exit code 0 means the study completed, 1 a failed run, 2 an invalid input (unknown `--vary`, unreadable setup).

The spread is the point: a 35 % spread across three schemes tells you the answer is scheme-dependent, whatever the individual numbers say.

## Branching a case

To try one change without touching the original, branch it. In the window, open **Branch a case**, choose the parameter, type the new value and press **Branch case**; the folder defaults to a name beside the case. From the command line:

```text
orion branch-case CASE --out NEWDIR --set speed=40
```

The copy keeps the mesh by hard link (falling back to a copy), so a large case branches in seconds, and changes one setting in the copy only. `--set` takes `speed` (inlet speed, m/s), `alpha`, `beta` (degrees), `end_time`, `delta_t`, `write_interval` or `kinematic_viscosity`. `branch_case.json` in the new folder names the parent and the change. `NEWDIR` must not exist or be empty. If you re-mesh the branch, its mesh is made private first, so the two cases never affect each other.

## Refining the mesh between runs

After a run, the **Run queue** offers **Refine from result**: it picks the cells where a field's gradient is largest (you choose the fraction), splits them, copies the case, and maps the solution onto the finer mesh for the next run. Use it to put resolution where the flow needs it. Check the second run's first residuals: the mapped solution is piecewise constant inside each split cell, so they start higher than the first run's last ones, and a re-run from it is not the same as a clean start on a fine mesh.

## Mesh convergence (GCI) study

A parametric study varies the *flow*. A convergence study varies the *mesh* to show that your answer does not depend on it. On **History & Trust**, **New Convergence Study…** opens a form with **Refinement ratio**, **Output quantities** and **GCI tolerance (%)**; **Start study** copies the case into three meshes ("Preparing meshes — copying the case for the three-mesh study…") and runs them. Each mesh records its mesh version, and a study whose mesh has changed on disk is flagged with the instruction to start a new one. The result feeds the mesh part of the numerical uncertainty above. [Numerical trust](15-numerical-trust.md) explains the method; the command-line `orion time-step-study` does the same for the time step of a transient case.

## Design of experiments, uncertainty, surrogates and search

The **Study design and optimization** group holds the tools that go beyond a fixed list of cases. Each part calls the same code as its command.

- **Latin hypercube design.** Type one parameter per line, as `alpha=-2:8` for a uniform range or `speed=normal:40:2` for a normal spread, then the number of samples and a seed. **Make design** works out the cases. **Use in study** puts them into the study matrix as a list of cases, and **Export design (CSV)…** saves the table. A parameter the study does not have is named, so you can add it under **Parameters** first.
- **Uncertainty and surrogate.** After the cases have run and the results are read, choose a coefficient. **Propagate uncertainty** gives its mean and variance over the cases. **Fit surrogate** interpolates it over the varied parameters and reports the model error, measured by leaving each case out in turn. Type `alpha=3` under **Predict at** for a prediction. A point outside the cases is called an extrapolation, and the model error does not apply there.
- **Optimization.** Give the bounds, one parameter per line, and a program. ORION runs the program once per evaluation with each parameter as a `NAME=VALUE` argument. The program prints the objective to minimize as its last line. **Run search** shows progress, **Stop search** ends it after the evaluation in progress, and **Export search (CSV)…** saves every evaluation and the best one. An external optimizer program can take over the search through JSON lines on its standard input and output.

Each evaluation may run a solver, so a long search can take hours. The window stays responsive while it runs.

## Command-line equivalents {#sec:studies-cli}

| Task | Command |
| --- | --- |
| Run a list of flow combinations with no GUI | `orion run-script SWEEP.toml --headless` (or `orion --headless SWEEP.toml`) |
| Compare schemes or turbulence models | `orion compare-study CASE --setup FILE --vary schemes\|turbulence` |
| Branch a case with one change | `orion branch-case CASE --out DIR --set name=value` |
| Latin hypercube design | `orion lhs-design --var alpha=-2:8 --samples 20 --out FILE` |
| Mean and variance of a sampled study | `orion propagate-uncertainty STUDY --coefficient Cd` |
| Surrogate of a coefficient | `orion surrogate STUDY --coefficient Cl --at alpha=3` |
| Search with an evaluator program | `orion optimize --var alpha=-2:8 --evaluator PROGRAM --evals 20` |
| New case from a template | `orion new-case CASE --template external-aero` |
| Derivatives from a finished study | `orion study-derivatives STUDY --out FILE --sweep alpha` |
| Merge two results tables | `orion merge-studies FIRST.csv SECOND.csv --out FILE` |

There is no `orion sweep` command; the headless sweep is `run-script`. A sweep file lists its combinations explicitly (no cartesian product) and may vary `end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`, `alpha_deg`, `beta_deg` and `inlet_speed`. [Example 6](37-example-reproducible-study-headless.md) documents the file and the exit codes (0 success, 1 operational failure, 2 invalid invocation).

## Not yet {#sec:studies-not-yet}

Not built: a gradient-based or adjoint optimizer (the search is ORION's simplex or an external program you supply), a multi-objective search, and derivative uncertainty columns. A search needs an evaluator program: ORION does not yet wrap a study as one. Planned items are tracked in [Limitations and roadmap](54-limitations-and-roadmap.md).
