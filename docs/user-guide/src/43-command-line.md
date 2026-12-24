---
title: "Command Line Reference"
summary: "Every orion command and flag: running sweeps with no GUI, exporting results and cases, post-processing, grid and template writers, and numerical-trust studies, with exit codes and output rules."
status: DRAFT
---

# Command Line Reference {#ch:command-line}

`orion` is one program. With no arguments it opens the GUI. With a subcommand it does one job in the terminal and exits, so you can call it from a script, a scheduled task or a CI pipeline. This chapter lists every command and flag. The commands are grouped by task; the option tables give each flag's default.

Run `orion --help` for the command list, and `orion <command> --help` for one command. The help text is the source of this chapter.

## Rules that apply to every command

**Exit codes.**

| Code | Meaning |
| --- | --- |
| 0 | Success. |
| 1 | An operational failure: a case or file could not be read or written, a solver run failed, a quantity is missing, WSL2 or OpenFOAM could not be reached. |
| 2 | An invalid invocation: an unknown command or flag, a missing argument, a value the command rejects up front. A few commands also use 2 for a named input they do not know (an unknown phase, body or outlet name). |

**Output streams.** `stdout` holds only the result a script would parse: result lines, a table, the name of a file written. `stderr` holds errors, warnings and diagnostics. An error names the problem and the next action. Where a command fails, it says whether it wrote anything: most writers write nothing on failure.

**Files are not overwritten silently.** Commands that write a folder need it to be new or empty. The grid writers refuse an existing `system/blockMeshDict` unless you add `--overwrite`.

**Paths.** Windows paths work as written. Put a path containing spaces in double quotes.

**Version.** `orion --version` prints `orion v<version>` and exits 0.

**Network.** No command uses the network.

::: note
Commands that run OpenFOAM (`run-script`, `time-step-study`, `compare-study`) use the installation chosen in **Settings > OpenFOAM**, or the one you name with `--openfoam <DISTRIBUTION:VERSION>`, for example `Ubuntu:v2406` or `Ubuntu:11`. Everything else reads or writes files on the host and needs neither WSL2 nor OpenFOAM, except where a command says it reads a solved case.
:::

## Starting the program

| Form | What it does |
| --- | --- |
| `orion` | Opens the GUI. |
| `orion --version` | Prints the version, exit 0. |
| `orion --headless <SCRIPT>` | The same as `orion run-script <SCRIPT> --headless`. |
| `orion --headless <SCRIPT> --openfoam <D:V>` | As above, with a chosen OpenFOAM installation. `--openfoam` is only allowed with `--headless`. |
| `orion --app-data <DIR>` | Opens the GUI with its saved state in `DIR`, under its own single-instance lock. For a system check while another copy is open; not for normal use. |
| `orion --backend wsl2\|stub` | What the GUI runs OpenFOAM through: `wsl2` (default) or `stub`, a test backend that starts no process. Not for normal use. |

`--app-data` and `--backend` cannot be combined with `--headless`. Commands cannot be combined with these top-level flags other than `--help` and `--version`.

## Run a sweep

### run-script

Runs one or more cases with no GUI from a sweep file. A case with no mesh but with a `system/blockMeshDict` is meshed first (with snappyHexMesh if it also has a `system/snappyHexMeshDict`, otherwise blockMesh alone) and must pass `checkMesh`. Each run is recorded in the project's Run History.

| Option | Meaning |
| --- | --- |
| `<FILE>` | The sweep file (TOML). Required. |
| `--headless` | Run with no GUI: results to stdout, diagnostics to stderr. |
| `--openfoam <DISTRIBUTION:VERSION>` | The OpenFOAM installation to run with. |

The sweep file names a `project`, a `base_case`, an optional `concurrency`, `case_timeout_minutes`, `cores_per_case` and `memory_cap_gb`, and one `[[combinations]]` row per variant. A row may set `end_time`, `delta_t`, `write_interval`, `kinematic_viscosity`, `alpha_deg`, `beta_deg` and `inlet_speed`. [Example 6](37-example-reproducible-study-headless.md) documents the file in full.

Behaviour to know:

- The solver of each case runs on one core, or on `cores_per_case` cores, decomposed and reconstructed.
- `case_timeout_minutes` is one budget for the whole case, meshing plus solving. A case that exceeds it is stopped and reported as timed out; the sweep goes on.
- Ctrl+C stops every running case and starts no more; a second Ctrl+C quits at once.
- Meshing replaces the case's mesh. It deletes `constant/polyMesh` and every `processor<N>` folder, including results of a parallel run that were never reconstructed. A case whose only mesh is decomposed fails instead of being re-meshed.
- Exit 0 when every case ran to completion (converged or not). Exit 1 when any case failed, timed out or was cancelled. Exit 2 for a missing or invalid sweep file or a bad flag.
- `stdout` has only the result lines; `stderr` names each failure.

```text
orion run-script study.toml --headless
orion --headless study.toml --openfoam Ubuntu:v2406
```

### run-container

Runs a case inside the container image of the OpenFOAM environment instead of WSL2: `blockMesh` when the case has no mesh, `checkMesh`, then the solver named by `application` in `system/controlDict`. Each step runs in its own short-lived container with the case folder mounted, and its output is in `log.<step>` in the case. Build the image once from `docker/openfoam-v2406` (its README says how, also behind a proxy).

Arguments: `<CASE>`; `--image <IMAGE>` (default `orion-openfoam:v2406`); `--engine docker|podman` (default `docker`). stdout gets one `step` line per step. Exit 1 when a step fails, or the engine or image is missing (stderr names the fix), 2 for an invalid invocation.

```text
orion run-container C:\cases\cavity
orion run-container /data/cases/cavity --engine podman
```

## Copy, branch and package cases

### export-case

Writes a clean, portable copy of a case: `system/`, `constant/` (mesh included) and `0/`, with no processor folders, later time folders, logs or `postProcessing`, plus an `Allrun` that runs it from a plain WSL terminal. If the case belongs to a project with a [handling marking](42-standards-and-credibility.md), the marking goes on every text file.

Arguments: `<CASE> <DEST>`. `DEST` must not exist or must be an empty folder. Exit 1 when the case has no `controlDict` or mesh, or `DEST` is not usable.

```text
orion export-case C:\cases\wing C:\handoff\wing-clean
```

### branch-case

Copies a case to a new folder with one parameter changed. The mesh (`constant/polyMesh`, `constant/triSurface`) is hard-linked, so a large case branches in seconds; across drives it is copied. The branch keeps `branch_case.json`, naming its parent and the change. Re-meshing a branch first makes its mesh private.

| Option | Meaning |
| --- | --- |
| `<CASE>` | The case to branch. |
| `--out <DIR>` | The new case folder; must not exist or be empty. |
| `--set <NAME=VALUE>` | The one change: `speed` (inlet speed, m/s), `alpha`, `beta` (degrees), `end_time`, `delta_t`, `write_interval` or `kinematic_viscosity`. |

```text
orion branch-case C:\cases\wing --out C:\cases\wing-40ms --set speed=40
```

### import-evidence

Reads an evidence package exported from the credibility record, checks the SHA-256 of every file against its manifest and writes its case to `DEST`, ready to run again with `./Allrun`. Nothing is written when a hash does not match; `stderr` names each file. Arguments: `<PACKAGE> <DEST>`.

```text
orion import-evidence C:\evidence\run-3 C:\cases\run-3-rerun
```

### version-description

Writes the software version description of this build as Markdown: version, build identifier (`ORION_BUILD_ID`), delivered files with sizes and SHA-256, the release notes section, known problems and build environment.

| Option | Meaning |
| --- | --- |
| `<FILES>...` | One or more delivered files (installer, binary). Required. |
| `--out <FILE>` | The Markdown file to write. Required. |

```text
orion version-description ORION-setup.exe --out svd.md
```

## Export results

### export-polar

Exports the drag polar of a set of finished cases, one per angle of attack: `polar.csv`, `polar.json` and `aero_cfd.toml`. Each case gives the mean wind-axis CL, CD and Cm of its last 50 `forceCoeffs` samples at the angle of attack of its `0/U` freestream. A folder with no `system/controlDict` is taken as a folder of cases (a sweep's variants folder). The files carry the configuration identity ([Standards, Credibility and Evidence](42-standards-and-credibility.md)), and the cases' handling marking if they have one.

| Option | Meaning |
| --- | --- |
| `<CASES>...` | The case folders, or one folder that holds them. Required. |
| `--out <DIR>` | The folder for the files (made if missing). Required. |

`stdout` has one line per file written; `stderr` has warnings (unsettled cases, no fit). If any case cannot be read, nothing is written.

```text
orion export-polar C:\cases\naca0012-sweep-variants --out C:\results\polar
```

### export-loads

Exports a finished case's surface pressure loads for a structural tool: `--out` gets one row per wall face (`face,patch,x,y,z,ax,ay,az,p,fx,fy,fz`) and `<stem>-sections.csv` beside it the sectional loads, both headed by the load-case label and flight condition. Loads are pressure only unless the latest time holds a `wallShearStress` field; the header says which. Axes are the case frame.

| Option | Meaning |
| --- | --- |
| `<CASE>` | The finished case. |
| `--out <FILE>` | The face CSV to write. Required. |
| `--patches <A,B>` | Wall patches to export; every wall patch if omitted. |
| `--axis x\|y\|z` | The axis the sections are cut along. Default `y`. |
| `--sections <N>` | The number of equal strips, 1 to 10000. Default 20. |
| `--label <NAME>` | The load-case label; the case folder's name if omitted. |

```text
orion export-loads C:\cases\wing-a8 --out C:\results\wing-a8-loads.csv --patches wing --sections 40
```

### export-alder

Writes the ALDER aero exchange (`orion-to-alder`, schema 0.1) of a finished case: forces per wall patch and in total, CL, CD and Cm, frames and references, the ORION and OpenFOAM identity, whether the run settled, the SHA-256 of each source file, and the sectional loads. Import it with `alder import orion`.

It takes `<CASE>`, `--out <FILE>` (the TOML to write, required) and the same `--patches`, `--axis`, `--sections` and `--label` as `export-loads`, plus:

| Option | Meaning |
| --- | --- |
| `--surface <NAME>` | The ALDER surface name the sectional loads are filed under; it must match a surface in the contract the importer adds them to. The patch names joined with `+` if omitted. |
| `--time latest` | Which results to export. Only `latest` is supported. |

```text
orion export-alder C:\cases\wing-a8 --out C:\results\wing-a8.toml --surface wing
```

### merge-studies

Merges two studies' results tables (the CSV from **Export results (CSV)** on Study results) into one with no duplicate rows. A `study` column comes first. Rows with identical parameter values are duplicates; the finished row (`status` ok) is kept, otherwise the second table's row. Arguments: `<FIRST> <SECOND> --out <FILE>`.

```text
orion merge-studies old.csv new.csv --out merged.csv
```

### study-derivatives

Computes static stability and control derivatives of a finished study (a sweep over angle of attack, sideslip or a control deflection) and writes them with their axis systems, sign convention and reference values.

| Option | Meaning |
| --- | --- |
| `<STUDY>` | The study folder (`<project name>.study`). |
| `--out <FILE>` | The CSV to write. Required. |
| `--sweep <PARAMETER>` | The swept parameter: `alpha`, `beta` or a control surface's name. Default `alpha`. |
| `--alpha-param`, `--beta-param <PARAMETER>` | The study parameters holding each case's angle of attack and sideslip. Defaults `alpha`, `beta`. |
| `--alpha0`, `--beta0 <DEG>` | The reference angles the stability and wind axes are fixed at. Default 0. |
| `--axes <A,B>` | Axis systems to report: `body`, `stability`, `wind`. Default `stability,body`. |

```text
orion study-derivatives C:\work\wing.study --out derivs.csv --sweep alpha --axes stability,body
```

## Post-process a finished case

### compare

Compares two runs on the same mesh as a difference field (second minus first, at each run's latest time). `stdout` has one `<field> max_abs <m> rms <r>` line per field both runs wrote; `stderr` names fields only one run wrote. Two identical runs give zero. Exit 1 if a run cannot be loaded or the meshes differ.

| Option | Meaning |
| --- | --- |
| `<FIRST> <SECOND>` | The reference case, then the case to compare. |
| `--out <FILE>` | Also write `<field>_diff` cell data to a `.vtu` file for ParaView. |

```text
orion compare C:\cases\base C:\cases\modified --out diff.vtu
```

### average

The time average and RMS of the fluctuation of a transient run from time `FROM` on. Without `--field` it averages CD, CL and Cm. `stdout` has `from <T>` and one `<name> mean <m> rms <r>` line per signal. Uneven time steps are weighted by the time they cover.

| Option | Meaning |
| --- | --- |
| `<CASE>` | The case folder. |
| `--from <TIME>` | Average from this time, s. Default: the averaging start the convergence check suggests; if it has none, give `--from`. |
| `--field <NAME>` | Average a probed field instead. |
| `--probe <N>` | The probe, counting from 0. Default 0. |
| `--component x\|y\|z\|mag` | For a vector field. Default `mag`. |

```text
orion average C:\cases\cylinder --from 20
```

### spectrum

The frequency spectrum of a probe signal: one-sided amplitude, Hann window, evenly resampled. It writes `frequency_hz,amplitude` rows to `--out`; `stdout` gets the file name, then `peak_hz` and `peak_amplitude`.

| Option | Meaning |
| --- | --- |
| `<CASE>` | The case folder. |
| `--field <NAME>` | The probed field. Default `p`. |
| `--probe <N>` | The probe, from 0. Default 0. |
| `--component x\|y\|z\|mag` | For a vector field. |
| `--from <TIME>` | Leave out samples before this time, s. |
| `--out <FILE>` | The CSV to write. Required. |

```text
orion spectrum C:\cases\cylinder --field p --probe 0 --from 20 --out p-spectrum.csv
```

### flow-balance

Reads a solved case and prints the mass flow of each inlet and outlet patch and the balance error. With `--from` and `--to` it also prints the static and total pressure drop and the loss coefficient between two patches; this needs the `surfaceAverage_<patch>` outputs of the run.

Options: `<CASE>`, `--density <KG_M3>` (default 1, for incompressible solvers' kinematic flux and pressure), `--from <PATCH>`, `--to <PATCH>` (each needs the other).

### scalar-balance

The scalar flow into and out of a solved pipe case that has a passive scalar (see `pipe-case --tracer-core`): both flows and the balance error in percent. Options: `<CASE>`, `--name <NAME>` (default `tracer`). Exit 1 if the case has no solved scalar.

### shock-check

Checks the shock zone of a solved compressible blunt-body case (its latest `p`) against the recommended cell size (Billig's standoff distance over 10). It prints the shock faces and the largest spacing across the shock, and a warning and fix if it is too coarse. Exit 0 when checked, with or without a warning.

Options: `<CASE>`, `--mach <M>` (above 1, required), `--nose-radius <M>` (required), `--body cylinder|sphere` (default `cylinder`; an unknown body is exit 2).

## Numerical-trust studies

### time-step-study

A time-step convergence study of a transient, already meshed case: three copies in a new `time-step-study-<n>` folder beside it, with time steps `DT`, `RATIO`×`DT` and `RATIO`²×`DT` (`adjustTimeStep` off, same end time), each solved in turn. The chosen quantity at the end time gives the observed order of convergence, the extrapolated value and the time-step GCI, checked against the order of the case's time scheme. The report goes to `stdout`.

| Option | Meaning |
| --- | --- |
| `<CASE>` | The transient case with its mesh. |
| `--dt <S>` | The finest time step, s. Required. |
| `--ratio <R>` | The ratio between consecutive steps. |
| `--probe-field <FIELD>` | The quantity: a probed field (`probes` function object). |
| `--probe <N>`, `--component x\|y\|z` | Which probe (from 0), and a vector's component (default magnitude). |
| `--coefficient cd\|cl\|cm` | The quantity: a force coefficient (`forceCoeffs` object). Not with `--probe-field`. |
| `--openfoam <D:V>` | The OpenFOAM installation. |

Exit 2 for an invalid step or ratio, an end time that is not a whole number of the coarsest step, or no quantity.

```text
orion time-step-study C:\cases\cylinder --dt 0.001 --coefficient cd
```

### compare-study

A comparison of one setting over a written, meshed case: `--vary schemes` (first-order upwind, linearUpwind, limitedLinear) or `--vary turbulence` (kEpsilon, kOmegaSST, SpalartAllmaras). One case per option is made in a new `compare-<setting>-<n>.study` folder beside the case and solved. `stdout` holds the comparison table as CSV (each case's final force coefficients, then the max-min and percent-of-mean spread); the study folder holds `comparison-table.csv` and `comparison-plot.pdf`.

| Option | Meaning |
| --- | --- |
| `<CASE>` | The written, meshed case. |
| `--setup <FILE>` | The case's Case Setup file (TOML; **Export setup** in Case Setup). Required. |
| `--vary schemes\|turbulence` | What to vary. Required. |
| `--length-unit mm\|cm\|m\|in\|ft` | The unit of the setup's lengths. Default `m`. |
| `--parallel <N>` | Cases solved at once. Default 1. |
| `--openfoam <D:V>` | The OpenFOAM installation. |

```text
orion compare-study C:\cases\wing --setup wing-setup.toml --vary turbulence
```

### validate

Runs a case of the validation library and compares it with published data: it writes the case, meshes it, solves it and prints a table. The five cases are a flat plate, a cylinder, a NACA 0012 airfoil, a backward-facing step and a supersonic wedge. It needs OpenFOAM v2406. All five take about 15 minutes on one core each.

| Option | Meaning |
| --- | --- |
| `<CASE_ID>` | `flat-plate`, `cylinder`, `airfoil`, `backward-step` or `wedge`. |
| `--all` | Run every case. |
| `--list` | List the cases with their published values, tolerances and citations. |
| `--into <DIR>` | Folder for the case files. Default: a new `validation-run-<n>` folder. |
| `--openfoam <D:V>` | The OpenFOAM installation. |

Exit 0 when every case passes, 1 when one fails or cannot run, 2 for an unknown case.

```text
orion validate flat-plate --openfoam Ubuntu:v2406
```

### check-references

Reads the written definition of each reference case of an implementation phase and prints one line per case with its open data source, quantity and tolerance. Exit 0 when all five fields are filled for every case, 1 when one is blank, 2 for an unknown phase. This checks the reference-case catalogue, not your case. There is no `orion check <case>` command.

Option: `--phase <0-9|8a|8b>`; without it every case is read.

## Actions and plugins

### record-actions

Writes the actions made in a project as one plain-text script. Every change the app makes is already in the project's change history with a snapshot of the case after it; this file holds them in order, each with the writes it made and a checksum of the case after it. An imported geometry goes in a folder named like the script with `.objects` added.

Arguments: `<PROJECT_DIR> <NAME>` and `--out <FILE>` (an existing file is never overwritten). Exit 1 when the project has no recorded changes or a change was made before snapshots were kept.

### replay-actions

Replays a script into a new project and records the same history. Each action's result is checked against the recorded one, and a script that was edited stops at the first action that differs. With `--write-case <CASE>` the Case Setup files are written into a meshed case folder as the Solve button writes them, so two sessions can be compared file by file.

Arguments: `<SCRIPT> <PROJECT_DIR> <NAME>`. Exit 2 for a script that cannot be read or a project name already in use, 1 for an action that does not give the recorded case.

```text
orion record-actions C:\projects wing --out C:\scripts\wing-session.json
orion replay-actions C:\scripts\wing-session.json C:\projects wing-copy --write-case C:\projects\wing-copy.case
```

### plugins

A plugin is a folder of plain files with a `plugin.toml`, in `%APPDATA%\ORION\plugins` (or the folder named by `ORION_PLUGINS` or `--plugins`). It holds no code, so installing one runs nothing. A plugin can add solver templates, which show in the New Project list and in `new-case`, and mesh recipes. `orion plugins` lists what is installed, one line per part, and prints each problem with its fix on stderr. A plugin that names a post-processing tool or a report is listed with a note that this version does not read it; the rest of it works. `docs/examples/sample-plugin` is a working sample: a lid-driven cavity template and a finer-mesh recipe.

### apply-mesh-recipe

Copies a mesh recipe's files into a case's `system` folder. A file the case already has is kept unless `--replace` is given. Arguments: `<CASE> <PLUGIN>/<RECIPE>`; exit 1 when the case cannot take it, 2 for an unknown recipe.

```text
orion plugins
orion new-case C:\cases\cavity --template plugin:sample/cavity
orion apply-mesh-recipe C:\cases\cavity sample/cavity-40 --replace
```

## Write meshes

These commands write a `system/blockMeshDict` into `<CASE>` (made if missing). Run `blockMesh` there afterwards. `stdout` gets the file written and `blocks <n> cells <m>`. They exit 1 on an out-of-range input or an existing dictionary without `--overwrite`.

| Command | Writes | Options (defaults) |
| --- | --- | --- |
| `o-grid` | A multi-block O-grid around a cylinder on the z axis; patches `cylinder`, `farfield`, `front`, `back`. | `--radius` and `--outer-radius` (m, required); `--span` (0.1); `--sectors` (4, at least 3); `--radial-cells` (40); `--cells-per-sector` (20); `--span-cells` (1 = 2D); `--radial-grading` (10); `--overwrite` |
| `airfoil-grid` | A 2D O-grid around a symmetric NACA 4-digit airfoil, leading edge at the origin, chord along +x; patches `airfoil`, `farfield`, `front`, `back`. | `--chord` (1); `--thickness` (0.12 = NACA 0012); `--outer-radius` (20, at least 2 chords); `--span` (0.1); `--radial-cells` (60); `--cells-per-sector` (40); `--radial-grading` (200); `--overwrite` |
| `wedge-pipe` | An axisymmetric wedge mesh of a pipe along x; patches `front`, `back`, `wall`, `inlet`, `outlet`. | `--radius` and `--length` (m, required); `--angle` (2, between 0 and 5 degrees); `--radial-cells` (20); `--axial-cells` (100); `--radial-grading` (1); `--overwrite` |

```text
orion o-grid C:\cases\cyl --radius 0.5 --outer-radius 20 --radial-cells 60
orion airfoil-grid C:\cases\naca0012 --thickness 0.12 --overwrite
orion wedge-pipe C:\cases\pipe --radius 0.025 --length 2
```

## Write case templates

These commands write a complete case into `<CASE>` and print the quantities to check the run against. Exit 1 names each invalid input and the fix; nothing is written. Several have a `--report` form that reads the solved case and prints measured against analytic values.

| Command | Writes | Main options |
| --- | --- | --- |
| `new-case` | A ready-made case template: `external-aero` (NACA 0012 at 4 degrees, kOmegaSST), `internal-flow` (a straight water pipe) or `icing-prep` (a cylinder in a 50 m/s stream, with `droplets.json`). Each runs with `blockMesh` and `simpleFoam` and no edit; prints the steps. | `<CASE>`, `--template <NAME>` (or `plugin:<plugin>/<template>`); `--list` prints the names, plugin templates too; `--plugins <DIR>` |
| `pipe-case` | An axisymmetric `simpleFoam` straight-pipe case; prints the Reynolds number, Moody friction factor and predicted pressure drop. | `--diameter`, `--length` (m, required); `--flow-rate` or `--pressure-drop` (one of them); `--fluid water\|air` or `--density` with `--viscosity`; `--roughness`; `--power-law-consistency` with `--power-law-index` and `--density` (laminar); `--developed-inlet` (pipe of at least 4 diameters); `--tracer-core <0-1>` |
| `bend-case` | A 90 degree pipe bend with straight pipes before and after; prints Reynolds number and friction factor. | `--diameter`, `--bend-radius` (at least the diameter), `--inlet-length`, `--outlet-length`, `--flow-rate` (all required); `--fluid` (default water) |
| `venturi-case` | An axisymmetric `interPhaseChangeFoam` venturi cavitation case; prints throat velocity and the Bernoulli throat pressure. | `--inlet-diameter` (0.05), `--throat-diameter` (0.025), `--converging-length`, `--diverging-length` (0.1), `--inlet-velocity` (4.5), `--outlet-pressure` (100000) |
| `forward-step-case` | A `rhoCentralFoam` forward-facing step; prints freestream speed and first time step. | `--mach` (3), `--pressure` (100000), `--temperature` (300), `--step-height` (0.2), `--cells-per-step` (16), `--flux kurganov\|tadmor`, `--limiter van-leer\|van-albada\|minmod`, `--gas`, `--outlet`, `--end-time`, `--max-co` (0.2), `--delta-t`, `--write-interval`, `--time-scheme euler\|backward`; gas and Sutherland options |
| `pulse-case` | A 1D acoustic pulse case with the outlet condition under test. | `--outlet non-reflecting\|fixed-pressure\|supersonic`, `--relaxation-length` (1), `--report` |
| `porous-case` | A 1D channel with a Darcy-Forchheimer zone, or a screen. | `--darcy` (1e6), `--forchheimer` (100), `--zone-length` (0.2), `--screen-k`, `--velocity` (1), `--report` |
| `abl-case` | A 2D flat-terrain case with a log-law atmospheric boundary layer inlet; prints friction velocity and speeds at 10 heights. | `--u-ref` (10), `--z-ref` (20), `--z0` (0.1), `--displacement` (0) |
| `heated-plate` | A conjugate heat transfer case, a heated plate under still air; prints analytic temperatures. | `--heat-flux` (1000), `--solid-thickness` (0.01), `--solid-conductivity` (1), `--fluid-thickness` (0.002), `--report` |
| `droplet-case` | The droplet tracking files for a copy of a solved flow case, from a JSON file with the icing condition and release window. | `--conditions <FILE>` (required) |
| `ice-shape` | The analytical rime ice shape of a solved droplet case: `ice-shape.csv`, `.stl` and `.json`. | `--patch <PATCH>` and `--out <DIR>` (required); `--ice-density` (kg/m3, rime ice 600 to 900) |

```text
orion pipe-case C:\cases\pipe --diameter 0.05 --length 2 --flow-rate 0.002 --fluid water
orion forward-step-case C:\cases\step --mach 3
orion pulse-case C:\cases\pulse --outlet non-reflecting --report
```

With `--tracer-core`, `pipe-case` adds a passive scalar `tracer`; read it back with `scalar-balance`. `forward-step-case` and `pulse-case` exit 2 on an unknown scheme, limiter or outlet name.

### gas-properties

Prints a gas model's viscosity, conductivity and Cp at each temperature, beside the published air values (Lemmon and Jacobsen 2004) and the difference in percent. With `--write <CASE>` it also writes `constant/thermophysicalProperties` into that case. Exit 1 when the model cannot be written for the energy variable.

| Option | Meaning |
| --- | --- |
| `--model` | `air-polynomial` (default; sensible enthalpy only), `air-sutherland-fitted`, `air-sutherland` or `air-constant`. |
| `--temperature <K>` | A temperature to print, in K. Repeat the flag for several. Default 300 and 1000. |
| `--energy enthalpy\|internal` | The energy variable. Default `enthalpy`. |
| `--write <CASE>` | Write the dictionary into this case folder. |

```text
orion gas-properties --model air-sutherland --temperature 250 --temperature 600
```

## Not in this list

A few commands exist for ORION's own tests (`self-check-logging`, and flags that begin `--stub-` in debug builds). They are hidden from `--help`, are not part of the supported interface and may change.
