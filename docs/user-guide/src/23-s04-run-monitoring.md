---
title: "S-04 Run & Monitor"
---

# S-04 Run & Monitor {#sec:s04}

The **Run & Monitor** tab (page heading `Run & Monitor`) starts the OpenFOAM solver on the case that Case Setup wrote, shows the residuals and force coefficients as the solver produces them, stops and resumes it, and keeps a list of every run.

## Purpose

- Start the solver, on one core or several.
- Watch the residual of every solved field and, when force monitoring is on, the lift, drag and moment coefficients, with each value marked converged, not converged or diverging.
- Decide when a run counts as converged, by residuals or by a monitored quantity.
- Pause and continue a run, stop it cleanly, resume it later, or end it at once.
- Guard a run against divergence, long wall time and memory use, and keep the stored results within a size limit.
- Queue several cases and run them one after another or several at once.
- Read the convergence report, time averages and time-step check of a finished run.
- Lock, re-run, inspect the inputs of and delete entries of the Run History.

## When the tab is available

The tab is greyed out until you click **Write case** on Case Setup. After a re-mesh it is greyed out again until the next **Write case**.

If no OpenFOAM installation is chosen, **Run** is refused with a banner that has an **Open Settings** button (Chapter 21 lists the four banners). Choosing an installation clears the banner.

## Anatomy

![The Run & Monitor screen with a running solver.](img/screens/s04-run-running-dark.png){#fig:s04-running width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

| Region | Content |
|---|---|
| Banners | A refusal or failure banner (with **Retry**, **Open Settings** or **Dismiss**); the unconfirmed-process warning with **Solver is gone**; notes about the residuals or an archived decomposition. |
| Status line | `Iteration N · Status: Running`, or the other statuses below. A spinner appears during parallel decompose, reconstruct and stop stages. |
| Run controls | **Run** (or **Stop**, **Pause** or **Continue** and **Stop now** while running, or **Resume** after a stop). After a run ends, the restart options and the **Convergence report**. |
| **Residual** plot | One curve per solved field, residual against iteration, with **Show residuals** checkboxes, **Residual shown** (initial or final) and **Reset view**. |
| **Convergence state** | A fold listing each plotted value with its latest value, its criterion and its state. |
| **Force coefficients** plot | Cl, Cd and Cm against iteration. |
| Further plots | Continuity errors, time-step continuity error, field minimum and maximum, probes and surface averages, when the solver wrote them. |
| **Monitoring layouts** | Save and delete named arrangements of the plots. |
| **Live field view** | A fold with the fields of the latest time, following the solver. |
| **Solver log** | The log as the solver writes it. |
| **Run settings** (Empty and Error states) | Sections **Parallel run**, **Guards and warnings**, **Run limits** and **Convergence**, under a search box. |
| **Run History** | The table of all runs of this project. |
| **Queued runs** | The run queue. |

: Anatomy. {#tbl:23-1-anatomy}

## The four states

| State | What you see | How you get there |
|---|---|---|
| **Empty** | `No run started yet.` and **Run**; **Run settings**; **Run History**. | The first visit, before any run in this session. |
| **Loading** | `Starting solver…` with a spinner. After 10 seconds a **Cancel** button appears. | Right after **Run**, until the first residual sample arrives. |
| **Populated** | Status line, controls, the two plots, the Run History. | While a run is going, and after it ends. |
| **Error** | A banner describing the failure, with **Retry** or **Open Settings**; then Run settings and Run History. | A run that cannot start or ends abnormally. |

: The four states. {#tbl:23-2-the-four-states}

![A run that has converged.](img/screens/s04-run-converged-dark.png){#fig:s04-converged width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

![A run that failed.](img/screens/s04-run-failed-dark.png){#fig:s04-failed width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

![The Empty state with Run settings and an empty history.](img/screens/s04-run-idle-dark.png){#fig:s04-idle width=90%}

*Source: ORION 0.1.0, dark theme. Values shown depend on the project and the OpenFOAM installation used.*

## Procedure: start a run

1. Open **Run & Monitor**.
2. In **Run settings > Parallel run**, check **Core count**. It is the same number as **Parallel core count** on the Mesh screen; changing one changes the other. The default is your physical cores minus one. For a core count above 1, choose the **Decomposition method**.
3. Optionally set guards, limits and a stopping rule (below).
4. Click **Run** (or press F5).

**Expected result.** `Starting solver…`, then `Iteration N · Status: Running` and the plots start to fill. The tab you are on does not matter: ORION polls the run on every frame, so you may go to another tab and come back.

**How you know it worked.** The iteration number rises and the **Residual** plot grows. Every solver-start failure shows one of the banners in "Messages" below.

### What runs

| Core count | Programs |
|---|---|
| 1 | The solver alone: the application of the case's solver family (`simpleFoam`, `pimpleFoam`, `rhoSimpleFoam`, `rhoPimpleFoam` or `icoFoam` on v2406; `foamRun -solver <module>` on OpenFOAM 11). |
| 2 to 256 | `decomposePar`, then `mpirun` with the solver in parallel, then the reconstruct step for the final time. The status line names the stage: `Decomposing the case`, `Reconstructing the final time`. |

: What runs. {#tbl:23-3-what-runs}

For a parallel run, ORION writes `system/decomposeParDict` for you. If the case folder already has `processor<N>` folders from an earlier run or from meshing, they are moved to a folder `.orion-decompositions` inside the case, and the screen shows `Earlier parallel results kept in .orion-decompositions/<id>; reconstruct them from there if needed. Archives are never deleted automatically and take disk space: remove old ones yourself when they are no longer needed.`

**Restart from.** When a run has ended or been stopped, the control offers **Latest time** (carry on from the last written time), **Selected time** (choose a written time under **Restart time**) or **Start** (begin again from the initial fields). **Clear results written after the restart time** deletes later times so old and new results do not mix; it asks first in **Clear later results?** with the safe option default. A run that already reached its end time has nothing left to compute: choose **Start**, or change the end time in Case Setup.

The first run starts at time 0. Before every run the preflight check of Chapter 22 runs on the case files.

## Status lines

| Text | Meaning |
|---|---|
| `Starting solver…` | The solver process has been launched; no residual yet. |
| `Iteration N · Status: Running` | Iterating. |
| `Iteration N · Status: Decomposing the case…` and similar | A parallel stage is running. |
| `Iteration N · Status: Paused` | You pressed **Pause**. |
| `Status: <quantity> converged — writing the final time step` | A monitored quantity met its criterion; the solver was asked to write once more and stop. |
| `Iteration N · Status: Stopping the solver…` | You pressed **Stop**; the solver is ending. |
| `Status: Converged` | The run met the residual criteria at the end. |
| `Status: Converged — Cd` | The monitored quantity (Cd, Cl or Cm) met its criterion. |
| `Status: Finished (not converged)` | The solver ended normally but did not meet the criteria. |
| `Iteration N · Status: Stopped (resumable)` | You stopped it; the written times are kept. |
| `Status: Failed` | The solver or a stage ended abnormally. |

: Status lines. {#tbl:23-4-status-lines}

## Convergence: two rules

**Residual convergence.** When the solver ends normally (exit code 0), the run is `Converged` if the last residual sample is below the residual targets of the case: the velocity components that were solved, `p` and the turbulence fields must each be under their target. The targets are the ones written into `residualControl` in `system/fvSolution` from Case Setup's **Residual target** fields (defaults `p` 1e-4, `U` 1e-5, turbulence 1e-5). Otherwise the run is `Finished (not converged)`. OpenFOAM also stops on its own at those targets, or at the end of the run. If the residuals cannot be read from the solver's output, convergence on residuals cannot be detected, and the screen says so: `Residuals could not be read from this solver's output (unrecognised time format '<value>'), so convergence on residuals cannot be detected.`

**Convergence state.** The fold `Convergence state: N converged, N not converged, N diverging` lists each plotted value (residuals, force coefficients and others) with **Latest**, **Criterion** and **State**. A residual is judged against its target; a coefficient against a tolerance in percent over a window (`Tolerance of <value> in percent over the window`). You can edit a value's criterion there.

**Monitored quantity.** This rule can end a run early. In **Run settings > Convergence**, tick **Stop on monitored quantity** and fill in:

| Field | Default | Range | Meaning |
|---|---|---|---|
| **Quantity** | `Cl` | `Cl`, `Cd`, `Cm` | The coefficient to watch. Force monitoring must be on in Case Setup. |
| **Tolerance (%)** | 0.1 | greater than 0 | The allowed spread. |
| **Window (iterations)** | 100 | whole number greater than 0 | How many of the latest samples to look at. |
| **Apply** | | | Validates and stores the rule. |

: Convergence: two rules. {#tbl:23-5-convergence-two-rules}

The run counts as converged when, over the last `Window` samples,

$$\frac{\max - \min}{\max(|\text{mean}|,\; 10^{-6})} \times 100 < \text{Tolerance}.$$

The floor of $10^{-6}$ on the denominator lets a quantity that oscillates around zero (typical for Cm) be judged on its absolute spread. When the rule fires, ORION asks the solver to write once more (`stopAt writeNow`), waits up to 120 seconds for it to finish, then marks the run `Converged — <quantity>`. If the final write cannot be requested or times out, the solver is stopped instead, a note says so (for example `The solver did not finish its final write within 120 s, so it was stopped; it resumes from its last written time directory.`), and the run still ends as converged.

| Message next to Apply | Cause |
|---|---|
| `Enter a valid tolerance percentage (a number such as 0.1).` | Not a number. |
| `Enter a tolerance percentage greater than 0.` | Zero or negative. |
| `Enter a valid iteration window (a whole number such as 100).` | Not a whole number. |
| `Enter an iteration window greater than 0.` | Zero. |

: Convergence: two rules. {#tbl:23-6-convergence-two-rules}

When any run converges, ORION switches to the **Post-Processing** tab by itself and loads the fields.

## Pausing, stopping and resuming

### Pause and Continue

While a run is going, **Pause** freezes the solver where it is without stopping it (`Status: Paused`), and **Continue** lets it go on from where it stopped.

### Stop

Click **Stop** (or press Shift+F5). The solver is asked to write its final results and end; the status shows `Status: Stopping the solver…` and **Stop** is greyed out so it cannot be pressed twice. The solver gets 30 seconds to end its current step and, for a parallel run, for `mpirun` to end its ranks. After that it is killed. When the process has really ended, the status becomes `Stopped (resumable)`, and **Resume** appears. The times already written are kept; an incomplete, half-written reconstructed time is removed.

If the stop was not clean, a banner explains, for example `The run was stopped, but not cleanly: <note>` with `Click Resume to continue from the last written time.` or `The run is stopping, but <problem>` with `Fix that, then click Resume.`

### Stop now

While the run is running or stopping, **Stop now** ends the solver and every process it started at once, without a final write and without waiting out the 30 seconds.

### Resume

**Resume** starts the solver again from the restart time you chose (the latest written time by default). Parallel runs restart on the same core count. The Solver log continues the earlier log below a line that says the stopped run's log ends there.

### Closing the application during a run

Closing the window while a solve runs opens **A solve is still running** with **Keep running and close**, **Stop and close** and **Stop now and close**.

### Notifications

When a run finishes, fails or converges, ORION raises a Windows notification (`ORION: run converged`, `ORION: run finished` or `ORION: run failed`) that names the project and the next action. A sound can be turned on in Settings > General.

### When the process cannot be confirmed gone

If a stopped or killed process cannot be confirmed ended, ORION writes a marker file `.orion-unconfirmed-process` into the case folder and refuses every run, resume and mesh in it. A warning is shown on both the Mesh and Run screens:

`A solver or mesher that was stopped in this case could not be confirmed ended, so running, resuming and meshing are off. End it with 'wsl --shutdown' in a terminal first: clicking 'Solver is gone' while it is still alive can corrupt the case.`

The button **Solver is gone** removes the marker. Use it only after you have ended the process, for example with `wsl --shutdown` in a Windows terminal. The marker survives a restart of ORION, because it is a file.

::: warning
Clicking **Solver is gone** while a solver is still writing to the case can corrupt the case. `wsl --shutdown` ends every WSL2 distribution, including other things you may be running in them.
:::

## The plots

The **Residual** plot shows the residual of each solved field against iteration, with one line per field; for a transient run it takes one sample per time step. **Residual shown** switches between the initial residual (before each solve) and the final one (after it). The checkboxes under **Show residuals** hide or show a field's line at once. The plots are interactive: drag to pan, scroll to zoom, hover a line to read the exact stored value, and **Reset view** (or a double click) fits the plot to all values again. They update as new samples arrive, from files read without disturbing the solver that is still writing them.

The plots export from the buttons under each: **Export residuals (CSV)…** and **Export residual plot…**, and the same for force coefficients, continuity errors and field minimum and maximum.

Further plots appear when the solver wrote the data: **Continuity errors** (the axis reads "Continuity error"), **Field minimum and maximum** (switched on by the function object in Case Setup), **Probes** and **Surface averages**.

**Probes.** Under **Probes**, **Add probe at x y z (metres)** adds a probe during a run; probes can be removed again. The probed values are plotted per probe.

**Monitoring layouts.** Type a **Layout name** and click **Save layout** to keep the current arrangement of plots (which are shown, residual kind). Saving over an existing name asks **Replace layout** or **Keep existing layout**. **Delete layout** asks before deleting (**Keep layout** is the safe choice).

**Live field view.** The folded **Live field view** shows the fields of the latest time directory, following the solver while it runs and showing the final time after it ends. Large cases use a low-quality live view to stay responsive.

The **Force coefficients** plot shows Cl, Cd and Cm as the solver writes them. Before there are samples it reads `No force-coefficient data yet — Cl, Cd and Cm are plotted as the solver writes them.` If you left **Monitor forces and moments** off in Case Setup, there is nothing to plot, and the Monitored quantity rule cannot work.

## Guards, limits and warnings

Under **Run settings**, the sections **Guards and warnings** and **Run limits** protect a run. All are off or empty by default.

| Setting | Effect |
|---|---|
| **Stop if the run diverges** with **Residual limit** | Stops the solver, without a write, when an initial residual passes the limit or is not a number, or when the continuity error (`sum local`) goes above 1 and a thousand times its earlier low (initial residuals are normalised and can stay below 1 while the fields run away), and keeps the last good time. |
| **Warn above Courant number** | The monitoring view warns when the maximum Courant number passes the value. |
| **Wall-time limit (minutes)** | The run stops with a final write once the solver has run this long. |
| **Memory cap (GB)** | The run stops with a final write once the solver, all its processes together, uses this much memory. |
| **Results storage limit (GB)** | Warns when the stored time folders grow past the limit and offers **Remove older times…**, which asks in **Remove older times?** and never removes the latest valid time. |

: Guards and limits. {#tbl:s04-guards}

**Run warnings.** The heading **Run warnings** collects what the run shows: residual growth, a high Courant number and negative values in fields that must be positive; it reads `No warnings.` when there are none. Queued runs and headless sweeps get the same guards and record their inputs.

**Change run parameters.** While a transient run is going, the fold **Change run parameters** lets you edit run parameters and click **Apply to solver**; the solver reads the new values at its next time step and the change is recorded.

## The finished run

When a run has ended, three folds appear under the controls.

- **Convergence report: PASS** or **FAIL**: each field's final residual against its target, each force coefficient's change over the last 10 % of iterations against your tolerance, an estimate of each coefficient's remaining iterative error, and one verdict. A transient run adds the suggested time to start averaging.
- A time-step check headed by the largest and mean Courant number, with warnings when the Courant number is above its limit or the time step is too large for the case's physical time scale.
- **Time averages and spectrum (transient run)**: type **Average from (s)** (or take the suggested start) to see the time average and RMS of the force coefficients and the lift coefficient's peak frequency. The same numbers come from `orion average` and `orion spectrum` (Chapter 26).

A note under the plots shows `Time remaining:` with the estimated time left and its accuracy while a run goes.

## Messages and what to do

| Message | Cause | What to do |
|---|---|---|
| `Could not start the solver: WSL2 distribution '<d>' was not found.` / `Open Settings > OpenFOAM to choose a distribution, then click Retry.` | The chosen distribution no longer exists or was renamed. | Choose another in Settings, then **Retry**. |
| `Could not start the solver: <message>` / `Click Retry once that is fixed.` | The process could not be created. | Read the message; **Retry**. |
| `Could not start the solver: the run settings have no core count.` / `Enter a core count from 1 to 256 in "Core count", then click Retry.` | The core-count field is empty or invalid. | Enter a whole number from 1 to 256. |
| `Could not start the solver: the chosen OpenFOAM installation is missing from WSL2 distribution '<d>' (no <bashrc>).` | The installation was removed. | Choose another in Settings. |
| `The case cannot run yet: <problem>` / `Fix it, then click Run again.` | The preflight check found a missing field, a patch without a boundary condition or an incomplete `fvSchemes`. | Fix what it names, usually in Case Setup. |
| `Could not start the solver: <program> was not found in the OpenFOAM installation in WSL2 distribution '<d>'.` | An incomplete installation. | Reinstall it, or choose another. |
| `The solver process stopped unexpectedly: WSL2 distribution became unreachable.` / `Open Settings > OpenFOAM to check the distribution.` | WSL was shut down or crashed. | Check WSL, then **Retry**. |
| `The solver process stopped unexpectedly: <program> exited with code <n>.` / `Click this run's row in Run History to open its solver log and see why, then click Retry.` | The solver crashed or diverged, or a dictionary was wrong. | Open the log (below), find the first `FOAM FATAL` message, fix the cause. |
| `The solver process stopped unexpectedly: the next stage could not start (<message>)` / `Click Retry to run the case again.` | A later stage of a parallel run could not start. | Read the message; **Retry**. |
| `A run is already in progress.` / `Stop the current run, then click Re-run.` | You clicked **Re-run** on a history row while a run was going. | Stop it first. |
| `The solver log could not be written (<error>).` | The case folder is not writable. | Fix the folder. |
| `The run history could not be saved: <error>.` | The `<name>.runs.json` file is not writable. | Check the project folder. |
| `The Run History could not be read: <problem>.` | The file is damaged. | Close other programs using the project folder, open the tab again. |

: Messages and what to do. {#tbl:23-7-messages-and-what-to-do}

Clicking **Retry** clears the banner and starts the case again. On refusals that offer **Open Settings** nothing starts.

## Run History

At the bottom of the screen the **Run History** table lists every run of the project, from interactive runs and from headless sweeps.

| Column | Content |
|---|---|
| **Run ID** | A name such as `run-1-12345`. Click it to open that run's solver log in the Windows text viewer. |
| **Started** | UTC start time. |
| **Status** | `Running`, `Converged`, `Finished (not converged)`, `Failed` or `Stopped`. |
| **Source** | `Interactive`, or `Headless` (hover shows `Sweep: <script name>`). |
| (button) | **Lock** or **Unlock**. |
| (button) | **Re-run**. |
| (button) | **Inputs…**, which rebuilds the exact inputs the run used (Chapter 25). |
| (button) | **Delete**. |

: Run History. {#tbl:23-8-run-history}

With no runs the table reads `No runs recorded yet.` Every run is linked to the exact case inputs that made it (a hash of the inputs is shown), so they can be rebuilt later.

- **Lock** protects a run. A locked run refuses **Re-run** and **Delete** with `this run is locked` and `Click Unlock on <id>'s row to re-run it.` (or `delete`). **Unlock** removes the protection.
- **Re-run** starts a new run of the case that is in the case folder now. It does not restore the settings of the old row. It is refused while a run is in progress.
- **Delete** opens **Delete run?** with `Delete <id> from the Run History? This cannot be undone.` and **Cancel** (the default) and **Delete run**. It removes the row from the history. It does not delete the case files or the log.

The run records are stored in `<project>.runs.json` in the project folder. Runs started from a headless script (Chapter 26) appear after you reopen the tab.

## Run queue

Under **Queued runs**, **Add case folder…** adds a case folder (it must contain `system/controlDict`) and **Run queue** runs the cases. Each row has a priority and **Move up**, **Move down** and **Cancel**; stopping a running case asks `Stop this running case?` with **Keep running** and **Stop it**. **Cases at once** (1 to 64) sets how many cases run at the same time. With no queue the panel says `No cases queued. Add a case folder to run it after the others, one at a time.` Cases from **Run study** on Case Setup are queued here, and each entry shows the hash of its inputs.

**Refine from result** refines the mesh from the case's latest result: **Cells to refine (percent)** (above 0, at most 100, for example 20) refines that share of cells where the velocity changes most, and the next run uses the refined mesh.

## Tips

- Turn on **Monitor forces and moments** when you want the run to stop by itself. Without force data the monitored-quantity rule cannot work.
- Use a window of 50 to 100 iterations for a first guess, and a tolerance of 0.1 to 1 percent.
- A rising residual is not always failure. Look at the whole curve and at the force plot.
- If the residual plot stays empty while the status says `Running`, read the notice above it. It states when the solver's output could not be read.
- Parallel runs: more cores help only above a few tens of thousands of cells per core.
- Click a Run ID to read the log. It is the first thing to read after a failure.

## Common mistakes

- Pressing **Run** twice. The second press does nothing while a run is going.
- Expecting **Re-run** to repeat an old configuration.
- Clicking **Solver is gone** without checking.
- Deleting a run and expecting its case files to disappear.
