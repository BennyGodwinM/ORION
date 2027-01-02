---
title: "Example 6: A Reproducible Study Run Headless"
---

# Example 6: A Reproducible Study Run Headless

`HEADLESS · SWEEP FILE · EXIT CODES · CI`

The graphical application is the right tool for building a case. It is the wrong tool for running thirty variants of one overnight, or for a check that must run on every commit. For that, ORION has a command: `orion run-script <sweep file> --headless`. It reads a short TOML file, makes one copy of a base case per combination of parameters, meshes and solves each, records each run in the project's Run History and reports through its exit code.

This chapter documents the command and the sweep file from the source, builds a viscosity (Reynolds-number) study on the pitzDaily tutorial from [Example 1](32-example-backward-facing-step.md), and wraps it in a script that a CI system can use.

::: note
**Status tags.** `VERIFIED`: from a repository verification document or test. `ARITHMETIC`: computed here with steps shown. `ILLUSTRATIVE`: a value chosen for the example. The text quotes messages from the source as the application prints them. Units: SI, US customary in parentheses for key quantities.
:::

## Objectives

- Write a sweep file and know every key it accepts.
- Name the parameters a sweep can vary (four numeric ones and three flow-direction and speed ones), and what each rewrites.
- Predict the output: stdout, stderr, exit code, folders.
- Run a study over Reynolds number and find the runs in Run History.
- Write a wrapper that fails on a failed case, keeps logs and can be repeated.
- Record enough to reproduce the study later.

## Prerequisites

- [Example 1](32-example-backward-facing-step.md) (the pitzDaily tutorial copied into a case folder and a project `PitzDaily` created).
- OpenFOAM v2406 or OpenFOAM 11 installed in WSL2.
- A terminal: PowerShell 5.1 or later.

## 1. The command

```text
orion run-script <sweep.toml> --headless [--openfoam <distribution>:<version>]
orion --version
```

`--headless` can also be written before the script (`--headless <script>`). `orion --version` prints `orion v<version>` (for example `orion v0.1.0` in the first build) on stdout and exits 0. `orion --help` lists every subcommand.

### 1.1 Choosing the installation

`--openfoam` takes a WSL2 distribution name and an OpenFOAM version, as in `Ubuntu:v2406` (OpenFOAM v2406) or `Ubuntu:11` (OpenFOAM 11). Without it, the command uses the installation chosen in Settings > OpenFOAM (a single detected installation is chosen automatically). The command reports the one it uses on stderr, as `Using … in WSL2 distribution 'Ubuntu'.`

If the installation cannot be settled, the command stops before any case runs. The messages are:

| Condition | Message | Exit |
|---|---|---|
| Named installation absent | `Error: OpenFOAM installation 'Ubuntu:12' was not found. Use one of: Ubuntu:v2406, Ubuntu:11.` | 2 |
| Nothing chosen, none given | `Error: no OpenFOAM installation is chosen. Pass --openfoam <distribution>:<version>, or choose one in Settings > OpenFOAM.` | 1 |
| None installed | `Error: no OpenFOAM installation was found in any WSL2 distribution. Install OpenFOAM v2406 or OpenFOAM 11 in WSL2, then run again.` | 1 |
| Chosen one vanished | `Error: the chosen OpenFOAM installation 'Ubuntu:11' at /opt/openfoam11 no longer exists. Choose another in Settings > OpenFOAM, or pass --openfoam <distribution>:<version>.` | 1 |

: Installation refusals {#tbl:hl-install}

*Source: `crates/app/src/cli.rs` and its tests (`VERIFIED`). Names such as `Ubuntu:12` are the examples of the test.*

### 1.2 Exit codes

| Code | Meaning |
|---|---|
| 0 | Every case ran to completion, whether it converged or not |
| 1 | Any case failed, timed out or was cancelled; or the setup failed; or an installation refusal of the table above |
| 2 | Invalid invocation or sweep file (missing, malformed, unknown parameter) |

: Exit codes {#tbl:hl-exit}

*Source: `crates/app/src/cli.rs`; `crates/app/tests/real_headless_exit_codes.rs` (`VERIFIED`).*

The distinction between "completed" and "converged" matters for a study. Exit 0 means the solver ran to its end; a case that reached `endTime` without meeting its residual criteria is "completed (not converged)" and does not fail the sweep. Your wrapper must read the progress lines to tell the two apart (section 5).

An invalid invocation prints `Error: …` then `Try 'orion --help' for usage.` and exits 2.

## 2. The sweep file

```toml
project              = 'C:\Users\you\Documents\PitzDaily.orion.json'
base_case            = "pitzDaily"
concurrency          = 2
case_timeout_minutes = 60

[[combinations]]
kinematic_viscosity = 2e-5

[[combinations]]
kinematic_viscosity = 1e-5

[[combinations]]
kinematic_viscosity = 5e-6
```

| Key | Type | Meaning |
|---|---|---|
| `project` | path | The project file, ending `.orion.json`. Its folder must exist. Relative paths are resolved against the sweep file's folder |
| `base_case` | path | The case folder copied once per combination. Same resolution rule |
| `concurrency` | integer ≥ 1 | The number of cases in flight at once |
| `case_timeout_minutes` | number > 0, optional | One time budget per case, for meshing and solving together. Absent means no limit |
| `cores_per_case` | whole number ≥ 1, optional | Runs each case's solver decomposed over this many cores (`decomposePar`, `mpirun`, `reconstructPar`). Default 1 (single process) |
| `memory_cap_gb` | number ≥ 0.1, optional | A case whose solver uses more memory than this stops with a final write |
| `[[combinations]]` | table rows | One row is one case. Rows are listed explicitly; there is no cartesian product |

: Sweep file keys {#tbl:hl-keys}

*Source: `crates/run-control/src/sweep.rs` (`parse_sweep_file`).*

Write Windows paths as TOML literal strings, in single quotes: backslashes then need no escaping. A path in double quotes needs doubled backslashes.

A row may be empty, as in [Example 1](32-example-backward-facing-step.md), to run the base case unchanged.

### 2.1 The sweepable parameters

| Parameter | Rewrites | In |
|---|---|---|
| `end_time` | `endTime` | `system/controlDict` |
| `delta_t` | `deltaT` | `system/controlDict` |
| `write_interval` | `writeInterval` | `system/controlDict` |
| `kinematic_viscosity` | `nu` | `constant/transportProperties` and `constant/physicalProperties` (whichever exists) |
| `alpha_deg` | angle of attack, degrees (absolute value below 90; may be negative or 0) | `0/U` inflow, and the `forceCoeffs` lift, drag and pitch axes |
| `beta_deg` | sideslip angle, degrees (absolute value below 90) | same |
| `inlet_speed` | inflow speed, m/s (> 0) | `0/U` inflow and `magUInf` |

: Sweepable parameters {#tbl:hl-params}

*Source: `SWEEP_PARAMETERS` and `FLOW_PARAMETERS` in `crates/run-control/src/sweep.rs`.*

The flow parameters write the inflow as speed × (cos α cos β, sin β, sin α cos β) into `0/U` and rewrite the force axes to match, using the application's axes convention (x downstream, y span, z up; α turns the flow from +x toward +z). A base case made by ORION's Case Setup works unchanged; a hand-made case needs a `forceCoeffs` entry and a uniform inlet in `0/U`.

Every value must be a number greater than 0 (the two angles must be numbers with an absolute value below 90). Anything else is a sweep-file error and the command exits 2 before any case starts. The messages name the cause and the action:

- `sweep file is invalid: combination 2 sets unknown parameter 'angle_of_attack'. Use only end_time, delta_t, write_interval, kinematic_viscosity, alpha_deg, beta_deg, inlet_speed, then try again.`
- `sweep file is invalid: it lists no [[combinations]]. Add at least one combination and try again.`
- `sweep file is invalid: concurrency must be at least 1. Set concurrency to 1 or more and try again.`
- `sweep file not found. Check the path and try again.`

The base case must already contain the entry to rewrite. A base case that has no `endTime` produces: the base case's `system/controlDict` has no 'endTime' entry. Boundary-condition values other than the inflow, schemes, turbulence model and geometry are not sweep parameters. To vary one of those, make several base cases and several sweep files, or use `orion compare-study` for schemes and turbulence models. For a polar, sweep `alpha_deg` and then run `orion export-polar` on the variants folder, as in [Example 2](33-example-airfoil-2d-naca0012.md).

### 2.2 What `kinematic_viscosity` does not change

It rewrites the viscosity in the dictionary. It does not change anything derived from it: the inlet turbulence of the base case stays as written, and the first-cell $y^+$ of the mesh changes in proportion to $\nu$. A Reynolds sweep by viscosity at fixed geometry and speed is valid for the physics, and the mesh is a fixed mesh. Compute the $y^+$ drift before you trust the low-viscosity end (section 4.3).

## 3. What the command does

For each combination:

1. Copies `base_case` to `<sweep folder>\<sweep stem>-variants\case-0001`, `case-0002`, … The output folder must **not exist** when the sweep starts. A leftover one is refused: `the case variants folder '<sweep stem>-variants' already exists from an earlier sweep. Move or delete it, then run the sweep again.` This is deliberate: a leftover variant would resume from the earlier sweep's results.
2. Rewrites the combination's parameters in the variant and writes `sweep_params.json` beside them, recording the row.
3. If the variant has no mesh but has `system/blockMeshDict`, meshes it: `snappyHexMesh` when `system/snappyHexMeshDict` exists, `blockMesh` alone otherwise. The mesh must pass `checkMesh`, or the case fails (`the mesh failed the quality check …`). A case that has a mesh is not re-meshed. A case that has only decomposed `processor*` folders fails; meshing deletes `constant/polyMesh` and `processor*`.
4. Runs the solver. Mesh output goes to `mesh.log` and solver output to `run.log` in the variant.
5. Appends the run to `<project>.runs.json`, with Source "Headless" and the sweep's name as the hover text. The Run History table of Run & Monitor shows these rows, Interactive and Headless alike.

### 3.1 Cores

The meshing core count is the default meshing core count divided among the concurrent cases, at least 1. The solver runs on **1 core** unless the sweep sets `cores_per_case`. With `concurrency = 4`, each case meshes on the default meshing core count (physical cores minus 1) divided among the concurrent cases, at least 1, and solves on 1. Set `cores_per_case = 4` to decompose every case over four cores; then size `concurrency` so that `concurrency × cores_per_case` fits the machine.

## 4. A Reynolds-number study of the step flow

### 4.1 The plan

The step-height Reynolds number of the pitzDaily tutorial is $Re_H = U H/\nu$ with $U = 10$ m/s and $H = 25.4$ mm:

::: example
**CALC 37.1** · Step-height Reynolds number against viscosity `ARITHMETIC`

Definition, with $U H = 10\times0.0254 = 0.254$ m²/s:

$$
Re_H = \frac{0.254}{\nu}
$$

$\nu = 2\times10^{-5}$ m²/s:

$$
Re_H = 0.254/(2\times10^{-5}) = 12\,700
$$

$\nu = 1\times10^{-5}$ m²/s (the tutorial value):

$$
Re_H = 0.254/(1\times10^{-5}) = 25\,400
$$

$\nu = 5\times10^{-6}$ m²/s:

$$
Re_H = 0.254/(5\times10^{-6}) = 50\,800
$$

*Assumption: tutorial $U$ and $H$ as recalled in Example 1 ([chapter](32-example-backward-facing-step.md)); confirm in your copy.*
:::

### 4.2 The mesh and $y^+$ drift

The tutorial mesh is fixed. The wall-function target moves in proportion to $\nu$ (at a given speed and length, $y^+\propto 1/\nu$ for the same cell; here the friction velocity also changes through $C_f$).

::: example
**CALC 37.2** · First-cell $y^+$ at fixed wall distance `ARITHMETIC`

At $y^+ = 30$ for $\nu = 10^{-5}$ m²/s the planned wall distance is 0.63 mm ([Example 1](32-example-backward-facing-step.md), CALC 32.4). Hold that distance fixed, $y = 0.63$ mm, and change $\nu$ with the friction velocity from the correlation $C_f = 0.026\,Re_L^{-1/7}$ at $L = 0.2$ m.

$\nu = 2\times10^{-5}$: $Re_L = 10\times0.2/(2\times10^{-5}) = 1.0\times10^{5}$,

$$
C_f = 0.026\times(10^5)^{-1/7} = 0.005020,\quad u_\tau = 10\sqrt{0.005020/2} = 0.5010\ \text{m/s},\quad
y^+ = \frac{0.5010\times0.00063}{2\times10^{-5}} = 15.8
$$

$\nu = 5\times10^{-6}$: $Re_L = 4.0\times10^{5}$,

$$
C_f = 0.026\times(4\times10^5)^{-1/7} = 0.004118,\quad u_\tau = 0.4538\ \text{m/s},\quad
y^+ = \frac{0.4538\times0.00063}{5\times10^{-6}} = 57.2
$$

*Assumption: flat-plate correlation, development length 0.2 m, first-cell distance 0.63 mm. For planning only; read the real field in Post-Processing.*
:::

Over a factor of four in Reynolds number the $y^+$ of a fixed mesh moves from about 16 to about 57. The study spans the range in which wall functions are well used (30 to 300) and the range below. Report that with the results.

### 4.3 Run it

Create the sweep file of section 2 (with a `base_case` of `pitzDaily`, the folder of [Example 1](32-example-backward-facing-step.md)) in `C:\cfd\bfs-re\`, and copy the base case into that folder. Then:

```text
cd C:\cfd\bfs-re
orion run-script sweep.toml --headless --openfoam Ubuntu:v2406
echo $LASTEXITCODE
```

Expected output, from the format in `crates/app/src/cli.rs`:

stdout, three lines, one per case (the line is `case-000N: completed` or `case-000N: failed`). When stdout and stderr both go to the terminal, these lines are left out, because stderr has already shown each case's result; redirect stdout (`> results.txt`) or pipe it to read them:

```text
case-0001: completed
case-0002: completed
case-0003: completed
```

stderr, in order: the installation line, `Starting sweep: 3 case(s), concurrency 2.`, a `case-000N: started` line per case, a `case-000N: completed (converged)`, `completed (not converged)` or `failed (<reason>)` line per case as each ends, and `Sweep finished: 3 completed, X converged, Y failed, of 3 total.` With any failure, one further line, `Error: the sweep did not run every case to completion: …`, then exit code 1.

The Example 1 run on the unchanged tutorial is recorded in the repository: 12,225 cells and convergence by `residualControl` at iteration 281 on OpenFOAM v2406, and a headless run whose pressure and velocity fields agree with a hand run to within 1e-6 relative L2 norm on both OpenFOAM lines, with a log ending `End` (`VERIFIED`). The results at the three viscosities are not recorded anywhere, and the guide gives none. Read the final iteration counts and the reattachment length from your own runs.

### 4.4 The results

- Open the project in ORION and click **Run & Monitor**. The Run History table lists the three runs with Source "Headless"; hover the Source for the sweep's name. Click a run's ID to open its log.
- The variant folders hold the fields. Post-Processing reads the open project's own case folder (`<project name>.case` next to the project file). To view a variant in the application, copy it over that case folder in a scratch project, or compare two variants without the GUI: `orion compare <case1> <case2> --out diff.vtu` prints the maximum and RMS difference of each field and writes a file for ParaView.
- Each variant's `sweep_params.json` records the viscosity of that case.

## 5. A wrapper that fails properly

The exit code tells you whether the sweep ran. It does not say how many cases converged. A wrapper:

```powershell
# run-study.ps1  (PowerShell 5.1+)
param(
  [string]$Sweep = "sweep.toml",
  [string]$OpenFoam = "Ubuntu:v2406"
)
$ErrorActionPreference = "Stop"
$stem    = [IO.Path]::GetFileNameWithoutExtension($Sweep)
$variants = "$stem-variants"
if (Test-Path $variants) { throw "Remove $variants first (the sweep refuses to reuse it)." }

$null = New-Item -ItemType Directory -Force logs
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$err   = "logs\$stamp-stderr.txt"

& orion --version            | Out-File "logs\$stamp-version.txt"
Get-FileHash $Sweep -Algorithm SHA256 | Out-File "logs\$stamp-sweep-hash.txt"

orion run-script $Sweep --headless --openfoam $OpenFoam 2> $err | Tee-Object "logs\$stamp-stdout.txt"
$code = $LASTEXITCODE

$finished = Select-String -Path $err -Pattern "^Sweep finished:" | Select-Object -Last 1
$notConv  = (Select-String -Path $err -Pattern "completed \(not converged\)").Count
Write-Host $finished.Line
if ($notConv -gt 0) { Write-Warning "$notConv case(s) completed without converging." }

exit $code
```

Three decisions are in it. It refuses to start if the variants folder exists, with a message in your words rather than the application's. It saves the version, a hash of the sweep file and the full stderr next to the results. And it separates two outcomes that exit 0 hides: a case that did not converge produces a warning, and whether that fails the study is your policy. A study in which a non-converged case is a defect should `exit 3` there.

### 5.1 In CI

On a self-hosted Windows runner with WSL2 and OpenFOAM installed, call the script as a step; the step fails on any non-zero code. A hosted runner without WSL2 cannot run OpenFOAM, and the command exits 1 with the installation message of table @tbl:hl-install.

### 5.2 Interruption

Press Ctrl+C once: running cases are stopped, the command exits 1, and each stopped case is reported as `cancelled by Ctrl+C … and was stopped; run the sweep again to finish it`, or `not started: the sweep was cancelled by Ctrl+C; …`. Press it a second time and the command quits without waiting, with a warning that processes may remain in the WSL2 distribution; `wsl --shutdown` ends them. A timeout is reported as `timed out after 60 minutes … and was stopped; check the case, or raise case_timeout_minutes in the sweep file, then run it again`.

After an interruption, delete the variants folder before running the sweep again: it exists.

## 6. Reproducing a study later

A headless study is reproducible when you can state what produced it. Keep:

| Item | Where |
|---|---|
| Sweep file | in version control with the base case |
| Base case folder | in version control, or a hash of it |
| ORION version | `orion --version` output |
| OpenFOAM installation | the `Using …` stderr line, and the `Build:`/`Version:` header of `run.log` |
| Distribution and version flags | the command line |
| Per-run record | `sweep_params.json`, `mesh.log`, `run.log` in each variant |
| The runs | `<project>.runs.json` (Run History) |

: What to keep {#tbl:hl-keep}

*Source: file names from `crates/run-control/src/sweep.rs` and the run history writer.*

The evidence for reproducibility in the repository is the pitzDaily gate: the headless fields agree with a hand run to 1e-6 relative L2 norm on both OpenFOAM lines (`VERIFIED`). It does not follow that a different core count or a different installation gives identical numbers; compare to a tolerance and say which.

## 7. What if it goes wrong

::: warning
**Exit 2 and a message beginning `sweep file is invalid:`.** The text names the key and the fix. Check that every parameter is one of the seven listed in section 2.1 and every value a positive number (angles: below 90 in magnitude).

**`the case variants folder … already exists from an earlier sweep.`** Delete or move `<stem>-variants`. Each rerun needs a fresh folder.

**`the base case folder '…' does not exist.`** A relative `base_case` is resolved against the sweep file's folder, not the working directory.

**Exit 1 with `the mesh failed the quality check`.** The case's mesh fails `checkMesh`. Read `mesh.log`. A viscosity or end-time sweep does not change the mesh, so a mesh failure is in the base case.

**A case fails with a solver floating-point error.** Read `run.log`. The repository's exit-code test uses `kinematic_viscosity = 1e300` to cause one: an absurd value fails the case and the sweep exits 1 (`VERIFIED`).

**All cases `completed (not converged)`.** `endTime` is too small for the case. Add an `end_time` row, or raise it in the base case.

**A case has only `processor*` folders.** It fails; reconstruct the case first.

**The sweep hangs on the first case.** The WSL2 distribution is stopped or unreachable: `WSL2 distribution '…' could not be reached`. Start it with `wsl -d <name>`.
:::

## 8. Variations and exercises

1. **Time budget.** Set `case_timeout_minutes = 1` on a case that needs longer. Read the failure line, the exit code and the state of the variant folder.
2. **End-time study.** Run `end_time` = 100, 200, 400 on the same case. How does the residual at the end change? At what row does the status turn from "not converged" to converged?
3. **Concurrency.** Run six cases with `concurrency` 1, 2 and 6. Time each. Compare against the core division of section 3.1.
4. **Exit codes.** Run a sweep with a misspelled parameter, a sweep with a missing file, and a sweep with `--openfoam Ubuntu:12`. Tabulate the exit codes against table @tbl:hl-exit before you run.
5. **Your wrapper.** Extend the script of section 5 to write a CSV with one line per case: the case number, the viscosity from `sweep_params.json`, the status from stderr and the iteration count from the last `Time =` line of `run.log`.

## Summary

- `orion run-script <sweep.toml> --headless` runs a set of case variants from one base case, one row per case.
- A sweep can vary seven numbers: `end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`, `alpha_deg`, `beta_deg` and `inlet_speed`. For schemes or turbulence models use `orion compare-study`; all else is a different base case.
- Exit 0 means completion, not convergence; read stderr for the difference. Exit 1 is a failure; exit 2 is an invalid sweep file or invocation.
- The variants folder must be new, the solver uses one core unless `cores_per_case` says otherwise, and the meshing cores are divided between concurrent cases.
- The runs appear in Run History as Headless rows; Post-Processing reads the open project's own case folder.
- Keep the sweep file, the base case, the version and the logs with the results.
